use std::io::{
    self,
    BufRead,
    Read,
};

use quick_xml::{
    NsReader,
    Writer,
    events::{
        BytesEnd,
        Event,
    },
    name::{
        Namespace,
        ResolveResult,
    },
};

use crate::helper::const_str::SHEET_MAIN_NS;

/// Supplies the legacy worksheet sub-readers with their unqualified element
/// names after resolving `SpreadsheetML` namespaces. Buffering one event keeps
/// lazy worksheet reads streaming, including for large sheetData sections.
/// Foreign default namespaces receive an internal prefix so the legacy parser
/// cannot confuse their local names with worksheet elements. This view is only
/// used for parsing; the stored source XML is unchanged.
pub(super) struct WorksheetNamespaceReader<R> {
    reader:   NsReader<R>,
    input:    Vec<u8>,
    output:   Vec<u8>,
    position: usize,
    finished: bool,
    /// The source is read as it is: its names are already those the
    /// sub-readers know ([`names_are_plain`]).
    plain:    bool,
}

/// Whether the worksheet XML `source` already has the names
/// [`WorksheetNamespaceReader`] gives the sub-readers, so that it has nothing
/// to rewrite: at most one default namespace is declared, it is
/// `SpreadsheetML`'s, and no prefix is bound to that namespace (what Excel
/// and most writers save). Anything else — also anything this cannot tell
/// for certain — is false, and is read through the namespaces.
pub(super) fn names_are_plain(source: &[u8]) -> bool {
    const SPACE: [u8; 4] = [b' ', b'\t', b'\r', b'\n'];
    let main = SHEET_MAIN_NS.as_bytes();
    let count = |needle: &[u8]| {
        let mut n = 0;
        let mut at = 0;
        while let Some(i) = find(&source[at..], needle) {
            n += 1;
            at += i + needle.len();
        }
        n
    };
    let skip = |mut rest: &[u8]| -> usize {
        let mut n = 0;
        while let [b, tail @ ..] = rest {
            if !SPACE.contains(b) {
                break;
            }
            rest = tail;
            n += 1;
        }
        n
    };
    // The default namespaces declared (`xmlns`, then `=`).
    let mut defaults = 0;
    let mut default_is_main = false;
    let mut at = 0;
    while let Some(i) = find(&source[at..], b"xmlns") {
        at += i + 5;
        let mut rest = &source[at..];
        rest = &rest[skip(rest)..];
        let [b'=', tail @ ..] = rest else {
            continue;
        };
        rest = &tail[skip(tail)..];
        defaults += 1;
        default_is_main = match rest {
            [quote @ (b'"' | b'\''), value @ ..] => {
                value.starts_with(main) && value.get(main.len()) == Some(quote)
            }
            _ => false,
        };
    }
    match defaults {
        0 => count(main) == 0,
        1 => default_is_main && count(main) == 1,
        _ => false,
    }
}

/// Where `needle` is in `haystack` first.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let (&first, rest) = needle.split_first()?;
    let mut from = 0;
    while let Some(i) = haystack[from..].iter().position(|&b| b == first) {
        let at = from + i;
        if haystack[at + 1..].starts_with(rest) {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

impl<R: BufRead> WorksheetNamespaceReader<R> {
    pub(super) fn new(source: R) -> Self {
        Self::with_plain_names(source, false)
    }

    /// `plain`: `source` is read as it is (the caller found that
    /// [`names_are_plain`]): reading a large sheet through the namespaces
    /// took a fifth of the time of reading the workbook.
    pub(super) fn with_plain_names(source: R, plain: bool) -> Self {
        Self {
            reader: NsReader::from_reader(source),
            input: Vec::new(),
            output: Vec::new(),
            position: 0,
            finished: false,
            plain,
        }
    }

    fn next_event(&mut self) -> io::Result<()> {
        self.input.clear();
        self.output.clear();
        self.position = 0;
        let (namespace, event) = self
            .reader
            .read_resolved_event_into(&mut self.input)
            .map_err(io::Error::other)?;
        let is_spreadsheet = namespace == ResolveResult::Bound(Namespace(SHEET_MAIN_NS.as_bytes()));
        let event = match event {
            Event::Start(mut element) if is_spreadsheet && element.name().prefix().is_some() => {
                let name = element.local_name().as_ref().to_vec();
                element.set_name(&name);
                Event::Start(element)
            }
            Event::Empty(mut element) if is_spreadsheet && element.name().prefix().is_some() => {
                let name = element.local_name().as_ref().to_vec();
                element.set_name(&name);
                Event::Empty(element)
            }
            Event::End(element) if is_spreadsheet && element.name().prefix().is_some() => {
                let name = String::from_utf8(element.local_name().as_ref().to_vec())
                    .map_err(io::Error::other)?;
                Event::End(BytesEnd::new(name))
            }
            Event::Start(mut element)
                if !is_spreadsheet
                    && matches!(namespace, ResolveResult::Bound(_))
                    && element.name().prefix().is_none() =>
            {
                let mut name = b"__umya_foreign:".to_vec();
                name.extend_from_slice(element.local_name().as_ref());
                element.set_name(&name);
                if let ResolveResult::Bound(uri) = namespace {
                    element.push_attribute((b"xmlns:__umya_foreign".as_slice(), uri.as_ref()));
                }
                Event::Start(element)
            }
            Event::Empty(mut element)
                if !is_spreadsheet
                    && matches!(namespace, ResolveResult::Bound(_))
                    && element.name().prefix().is_none() =>
            {
                let mut name = b"__umya_foreign:".to_vec();
                name.extend_from_slice(element.local_name().as_ref());
                element.set_name(&name);
                if let ResolveResult::Bound(uri) = namespace {
                    element.push_attribute((b"xmlns:__umya_foreign".as_slice(), uri.as_ref()));
                }
                Event::Empty(element)
            }
            Event::End(element)
                if !is_spreadsheet
                    && matches!(namespace, ResolveResult::Bound(_))
                    && element.name().prefix().is_none() =>
            {
                let local = std::str::from_utf8(element.local_name().as_ref())
                    .map_err(io::Error::other)?
                    .to_owned();
                Event::End(BytesEnd::new(format!("__umya_foreign:{local}")))
            }
            Event::Eof => {
                self.finished = true;
                return Ok(());
            }
            other => other,
        };
        Writer::new(&mut self.output).write_event(event)?;
        Ok(())
    }
}

impl<R: BufRead> BufRead for WorksheetNamespaceReader<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.plain {
            return self.reader.get_mut().fill_buf();
        }
        while self.position == self.output.len() && !self.finished {
            self.next_event()?;
        }
        Ok(&self.output[self.position..])
    }

    fn consume(&mut self, amount: usize) {
        if self.plain {
            return self.reader.get_mut().consume(amount);
        }
        self.position = (self.position + amount).min(self.output.len());
    }
}

impl<R: BufRead> Read for WorksheetNamespaceReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let available = self.fill_buf()?;
        let count = available.len().min(buffer.len());
        buffer[..count].copy_from_slice(&available[..count]);
        self.consume(count);
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_prefix_rebinding_preserves_foreign_names_and_text() {
        let xml = format!(
            r#"<s:worksheet xmlns:s="{SHEET_MAIN_NS}"><s:sheetData><s:row r="1"><s:c r="A1"><s:v>7</s:v></s:c></s:row><s:row xmlns:s="urn:foreign" r="2"><s:c/></s:row><alias:row xmlns:alias="{SHEET_MAIN_NS}" r="3"/></s:sheetData><s:headerFooter><s:oddHeader>&amp;CResearch &amp; Development<![CDATA[<literal>]]></s:oddHeader></s:headerFooter></s:worksheet>"#
        );
        let mut reader = WorksheetNamespaceReader::new(xml.as_bytes());
        let mut normalized = String::new();
        reader.read_to_string(&mut normalized).unwrap();
        assert!(normalized.contains("<row r=\"1\"><c r=\"A1\"><v>7</v></c></row>"));
        assert!(normalized.contains("<s:row xmlns:s=\"urn:foreign\" r=\"2\"><s:c/></s:row>"));
        assert!(normalized.contains(&format!("<row xmlns:alias=\"{SHEET_MAIN_NS}\" r=\"3\"/>")));
        assert!(normalized.contains("&amp;CResearch &amp; Development<![CDATA[<literal>]]>"));
        assert!(normalized.ends_with("</oddHeader></headerFooter></worksheet>"));
    }

    #[test]
    fn foreign_default_namespace_does_not_become_a_spreadsheet_row() {
        let xml = format!(
            r#"<s:worksheet xmlns:s="{SHEET_MAIN_NS}"><s:sheetData><s:row r="1"/><row xmlns="urn:foreign" r="2"/><s:row r="3"/></s:sheetData></s:worksheet>"#
        );
        let mut reader =
            quick_xml::Reader::from_reader(WorksheetNamespaceReader::new(xml.as_bytes()));
        let mut buffer = Vec::new();
        let mut rows = Vec::new();
        loop {
            match reader.read_event_into(&mut buffer).unwrap() {
                Event::Empty(element) if element.name().as_ref() == b"row" => {
                    rows.push(
                        element
                            .try_get_attribute("r")
                            .unwrap()
                            .unwrap()
                            .value
                            .into_owned(),
                    );
                }
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        assert_eq!(rows, vec![b"1".to_vec(), b"3".to_vec()]);
    }

    #[test]
    fn first_event_does_not_buffer_the_complete_worksheet() {
        let xml = format!(
            "<s:worksheet xmlns:s=\"{SHEET_MAIN_NS}\"><s:sheetData>{}</s:sheetData></s:worksheet>",
            "<s:row r=\"1\"><s:c r=\"A1\"><s:v>1</s:v></s:c></s:row>".repeat(20_000),
        );
        let mut reader = WorksheetNamespaceReader::new(io::Cursor::new(xml.as_bytes()));
        assert!(reader.fill_buf().unwrap().starts_with(b"<worksheet "));
        assert!(reader.reader.get_ref().position() < 256);
        assert!(reader.input.len() < 256);
        assert!(reader.output.len() < 256);
    }

    #[test]
    fn plain_names_are_told_from_those_to_resolve() {
        let main = SHEET_MAIN_NS;
        // What Excel writes: one default namespace, the sheet's.
        assert!(names_are_plain(
            format!(
                r#"<?xml version="1.0"?><worksheet xmlns="{main}" xmlns:r="urn:r"><sheetData><row r="1"/></sheetData></worksheet>"#
            )
            .as_bytes()
        ));
        assert!(names_are_plain(
            format!("<worksheet xmlns = '{main}'/>").as_bytes()
        ));
        // No namespace at all: nothing is resolved either way.
        assert!(names_are_plain(b"<worksheet><sheetData/></worksheet>"));
        // A prefix for the sheet's namespace, with or without the default one.
        assert!(!names_are_plain(
            format!(r#"<s:worksheet xmlns:s="{main}"/>"#).as_bytes()
        ));
        assert!(!names_are_plain(
            format!(r#"<worksheet xmlns="{main}" xmlns:s="{main}"><s:sheetData/></worksheet>"#)
                .as_bytes()
        ));
        // Another default namespace, on the sheet or inside it.
        assert!(!names_are_plain(br#"<worksheet xmlns="urn:foreign"/>"#));
        assert!(!names_are_plain(
            format!(
                r#"<worksheet xmlns="{main}"><sheetData><row xmlns="urn:foreign"/></sheetData></worksheet>"#
            )
            .as_bytes()
        ));
    }

    #[test]
    fn plain_names_are_read_as_they_are() {
        let xml = format!(
            r#"<worksheet xmlns="{SHEET_MAIN_NS}"><sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData><x:ext xmlns:x="urn:x"/></worksheet>"#
        );
        assert!(names_are_plain(xml.as_bytes()));
        let (mut plain, mut resolved) = (String::new(), String::new());
        WorksheetNamespaceReader::with_plain_names(xml.as_bytes(), true)
            .read_to_string(&mut plain)
            .unwrap();
        WorksheetNamespaceReader::new(xml.as_bytes())
            .read_to_string(&mut resolved)
            .unwrap();
        assert_eq!(plain, xml);
        assert_eq!(resolved, xml);
    }
}
