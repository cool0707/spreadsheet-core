//! Parts read by namespace rather than by prefix: the elements and
//! attributes of the namespaces Office writes given the prefixes it gives
//! them (`xdr`, `a`, `r`, `a14`...), whatever prefixes the file gave them,
//! for the model, which reads them by their names as Office writes them.

use std::borrow::Cow;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesEnd,
        BytesStart,
        Event,
    },
};

use crate::tree::WELL_KNOWN;

/// The prefix Office gives a namespace.
fn office_prefix(uri: &[u8]) -> Option<&'static str> {
    WELL_KNOWN
        .iter()
        .find(|(_, u)| u.as_bytes() == uri)
        .map(|(p, _)| *p)
}

/// Whether a prefix is one Office gives one of its namespaces.
fn is_office_prefix(prefix: &[u8]) -> bool {
    WELL_KNOWN.iter().any(|(p, _)| p.as_bytes() == prefix)
}

/// A namespace declared on an element: its prefix as read (empty: the
/// default namespace), its name, and the prefix it is written with (empty:
/// the default namespace).
struct Binding {
    read:    Vec<u8>,
    uri:     Vec<u8>,
    written: Vec<u8>,
}

/// The attributes of markup compatibility whose values name prefixes
/// (`Ignorable="a14 x14ac"`), or qualified names.
const PREFIX_LISTS: [&[u8]; 5] = [
    b"Ignorable",
    b"MustUnderstand",
    b"ProcessContent",
    b"PreserveElements",
    b"PreserveAttributes",
];

/// The part (`xml`) with the namespaces Office knows written with Office's
/// prefixes; as it is when it uses them so already. Other namespaces keep
/// their prefixes (one that is Office's for another namespace is given
/// another).
pub(crate) fn office_prefixes(xml: &[u8]) -> Cow<'_, [u8]> {
    if !needs_renaming(xml) {
        return Cow::Borrowed(xml);
    }
    rename(xml).map_or(Cow::Borrowed(xml), Cow::Owned)
}

/// Whether a declaration of the part binds a namespace Office knows to
/// another prefix (or as the default), or a prefix of Office's to another
/// namespace.
fn needs_renaming(xml: &[u8]) -> bool {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                for a in e.attributes().with_checks(false).flatten() {
                    let key = a.key.as_ref();
                    let prefix = if key == b"xmlns" {
                        &b""[..]
                    } else if let Some(p) = key.strip_prefix(b"xmlns:") {
                        p
                    } else {
                        continue;
                    };
                    let office = office_prefix(&a.value);
                    let renamed = match office {
                        Some(p) => p.as_bytes() != prefix,
                        None => is_office_prefix(prefix),
                    };
                    if renamed {
                        return true;
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => return false,
            Ok(_) => {}
        }
    }
}

/// The scopes of the elements being read: the namespaces each declares.
#[derive(Default)]
struct Scopes {
    stack: Vec<Vec<Binding>>,
    fresh: usize,
}

impl Scopes {
    fn binding(&self, prefix: &[u8]) -> Option<&Binding> {
        self.stack.iter().rev().flatten().find(|b| b.read == prefix)
    }

    /// The prefix a prefix read is written with (`None`: not declared).
    fn written<'a>(&'a self, prefix: &'a [u8]) -> Option<&'a [u8]> {
        if prefix == b"xml" {
            return Some(prefix);
        }
        self.binding(prefix).map(|b| b.written.as_slice())
    }

    /// The qualified name `qname` written: its prefix renamed (an element
    /// without one is in the default namespace, an attribute in none).
    fn name(&self, qname: &[u8], element: bool) -> Vec<u8> {
        let (prefix, local) = match qname.iter().position(|&c| c == b':') {
            Some(i) => (&qname[..i], &qname[i + 1..]),
            None if element => (&b""[..], qname),
            None => return qname.to_vec(),
        };
        let written = self.written(prefix).unwrap_or(prefix);
        if written.is_empty() {
            return local.to_vec();
        }
        let mut out = written.to_vec();
        out.push(b':');
        out.extend_from_slice(local);
        out
    }

    /// A value that names prefixes (`a14 x14ac`, `a14:foo`) renamed.
    fn prefix_list(&self, value: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for (n, token) in value
            .split(u8::is_ascii_whitespace)
            .filter(|t| !t.is_empty())
            .enumerate()
        {
            if n > 0 {
                out.push(b' ');
            }
            match token.iter().position(|&c| c == b':') {
                Some(i) => {
                    out.extend_from_slice(self.written(&token[..i]).unwrap_or(&token[..i]));
                    out.extend_from_slice(&token[i..]);
                }
                None => out.extend_from_slice(self.written(token).unwrap_or(token)),
            }
        }
        out
    }

    /// Enters an element: the namespaces it declares.
    fn enter(&mut self, e: &BytesStart) {
        let mut list = Vec::new();
        for a in e.attributes().with_checks(false).flatten() {
            let key = a.key.as_ref();
            let read = if key == b"xmlns" {
                Vec::new()
            } else if let Some(p) = key.strip_prefix(b"xmlns:") {
                p.to_vec()
            } else {
                continue;
            };
            let uri = a.value.to_vec();
            let written = match office_prefix(&uri) {
                Some(p) => p.as_bytes().to_vec(),
                None if is_office_prefix(&read) => {
                    self.fresh += 1;
                    format!("ns{}", self.fresh).into_bytes()
                }
                None => read.clone(),
            };
            list.push(Binding { read, uri, written });
        }
        self.stack.push(list);
    }

    /// The start of an element written with the prefixes renamed.
    fn start(&self, e: &BytesStart) -> BytesStart<'static> {
        let name = self.name(e.name().as_ref(), true);
        let mut out = BytesStart::new(String::from_utf8_lossy(&name).into_owned());
        let choice = e.local_name().as_ref() == b"Choice";
        for a in e.attributes().with_checks(false).flatten() {
            let key = a.key.as_ref();
            if key == b"xmlns" || key.starts_with(b"xmlns:") {
                let read = key.strip_prefix(b"xmlns:").unwrap_or(b"");
                let Some(b) = self
                    .stack
                    .last()
                    .and_then(|l| l.iter().find(|b| b.read == read))
                else {
                    continue;
                };
                let mut key = b"xmlns".to_vec();
                if !b.written.is_empty() {
                    key.push(b':');
                    key.extend_from_slice(&b.written);
                }
                out.push_attribute((key.as_slice(), b.uri.as_slice()));
                continue;
            }
            let key = self.name(key, false);
            let local = a.key.local_name();
            let lists =
                PREFIX_LISTS.contains(&local.as_ref()) || (choice && a.key.as_ref() == b"Requires");
            if lists {
                let value = self.prefix_list(&a.value);
                out.push_attribute((key.as_slice(), value.as_slice()));
            } else {
                out.push_attribute((key.as_slice(), a.value.as_ref()));
            }
        }
        out
    }
}

/// The part written with Office's prefixes (`None` when it cannot be read).
fn rename(xml: &[u8]) -> Option<Vec<u8>> {
    let mut reader = Reader::from_reader(xml);
    let mut writer = Writer::new(Vec::with_capacity(xml.len() + 64));
    let mut scopes = Scopes::default();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf).ok()? {
            Event::Start(e) => {
                scopes.enter(&e);
                writer.write_event(Event::Start(scopes.start(&e))).ok()?;
            }
            Event::Empty(e) => {
                scopes.enter(&e);
                writer.write_event(Event::Empty(scopes.start(&e))).ok()?;
                scopes.stack.pop();
            }
            Event::End(e) => {
                let name = scopes.name(e.name().as_ref(), true);
                writer
                    .write_event(Event::End(BytesEnd::new(
                        String::from_utf8_lossy(&name).into_owned(),
                    )))
                    .ok()?;
                scopes.stack.pop();
            }
            Event::Eof => break,
            event => writer.write_event(event).ok()?,
        }
    }
    Some(writer.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn renamed(xml: &str) -> String {
        String::from_utf8(office_prefixes(xml.as_bytes()).into_owned()).unwrap()
    }

    #[test]
    fn office_prefixes_kept() {
        let xml = r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><xdr:sp><a:off x="1"/></xdr:sp></xdr:wsDr>"#;
        assert!(matches!(office_prefixes(xml.as_bytes()), Cow::Borrowed(_)));
    }

    #[test]
    fn other_prefixes_renamed() {
        let xml = concat!(
            r#"<?xml version="1.0"?>"#,
            r#"<wsDr xmlns="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
            r#"xmlns:d="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:a="urn:other" xmlns:m="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
            r#"<m:AlternateContent><m:Choice xmlns:z="http://schemas.microsoft.com/office/drawing/2010/main" Requires="z">"#,
            r#"<twoCellAnchor><sp><d:t>&amp; x</d:t><a:x a:y="1"/><z:compatExt spid="s"/></sp></twoCellAnchor>"#,
            r#"</m:Choice></m:AlternateContent></wsDr>"#
        );
        assert_eq!(
            renamed(xml),
            concat!(
                r#"<?xml version="1.0"?>"#,
                r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
                r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
                r#"xmlns:ns1="urn:other" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
                r#"<mc:AlternateContent><mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14">"#,
                r#"<xdr:twoCellAnchor><xdr:sp><a:t>&amp; x</a:t><ns1:x ns1:y="1"/><a14:compatExt spid="s"/></xdr:sp></xdr:twoCellAnchor>"#,
                r#"</mc:Choice></mc:AlternateContent></xdr:wsDr>"#
            )
        );
    }
}
