// a:p
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::{
    ParagraphProperties,
    Run,
    RunProperties,
};
use crate::{
    reader::driver::xml_read_loop,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Paragraph {
    paragraph_properties:    ParagraphProperties,
    run:                     Vec<Run>,
    end_para_run_properties: Option<Box<RunProperties>>,
    /// It was read with an `a:pPr`: written with one, empty or not.
    has_properties:          bool,
    /// What it has that is not read: line breaks and fields among the runs
    /// (`a:br`, `a:fld`), extensions.
    unknown:                 crate::tree::Unknown,
}

impl Paragraph {
    /// Whether it is written with an `a:pPr`.
    pub(crate) fn has_properties(&self) -> bool {
        self.has_properties || !self.paragraph_properties.is_empty()
    }

    /// Written with an `a:pPr`, empty or not.
    pub(crate) fn set_has_properties(&mut self, value: bool) {
        self.has_properties = value;
    }

    #[inline]
    #[must_use]
    pub fn paragraph_properties(&self) -> &ParagraphProperties {
        &self.paragraph_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use paragraph_properties()")]
    pub fn get_paragraph_properties(&self) -> &ParagraphProperties {
        self.paragraph_properties()
    }

    #[inline]
    pub fn paragraph_properties_mut(&mut self) -> &mut ParagraphProperties {
        &mut self.paragraph_properties
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use paragraph_properties_mut()")]
    pub fn get_paragraph_properties_mut(&mut self) -> &mut ParagraphProperties {
        self.paragraph_properties_mut()
    }

    #[inline]
    pub fn set_paragraph_properties(&mut self, value: ParagraphProperties) -> &mut Self {
        self.paragraph_properties = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn run(&self) -> &[Run] {
        &self.run
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use run()")]
    pub fn get_run(&self) -> &[Run] {
        self.run()
    }

    #[inline]
    pub fn run_mut(&mut self) -> &mut [Run] {
        &mut self.run
    }

    #[inline]
    pub fn add_run(&mut self, value: Run) {
        self.run.push(value);
    }

    #[inline]
    #[must_use]
    pub fn end_para_run_properties(&self) -> Option<&RunProperties> {
        self.end_para_run_properties.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use end_para_run_properties()")]
    pub fn get_end_para_run_properties(&self) -> Option<&RunProperties> {
        self.end_para_run_properties()
    }

    #[inline]
    pub fn end_para_run_properties_mut(&mut self) -> Option<&mut RunProperties> {
        self.end_para_run_properties.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use end_para_run_properties_mut()")]
    pub fn get_end_para_run_properties_mut(&mut self) -> Option<&mut RunProperties> {
        self.end_para_run_properties_mut()
    }

    #[inline]
    pub fn set_end_para_run_properties(&mut self, value: RunProperties) -> &mut Self {
        self.end_para_run_properties = Some(Box::new(value));
        self
    }

    #[inline]
    pub fn remove_end_para_run_properties(&mut self) {
        self.end_para_run_properties = None;
    }

    /// What it has that is not read: line breaks and fields among the runs
    /// (`a:br`, `a:fld`), extensions.
    #[inline]
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    #[inline]
    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
    ) {
        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let is_empty = matches!(n, Event::Empty(_));
                unknown.seen(e);
                match e.name().into_inner() {
                    b"a:pPr" => {
                        self.has_properties = true;
                        self.paragraph_properties.set_attributes(reader, e, is_empty);
                    }
                    b"a:r" => {
                        let mut run = Run::default();
                        run.set_attributes(reader, e);
                        self.add_run(run);
                    }
                    b"a:endParaRPr" => {
                        let mut run_properties = RunProperties::default();
                        run_properties.set_attributes(reader, e, is_empty);
                        self.set_end_para_run_properties(run_properties);
                    }
                    _ => unknown.keep(reader, e, is_empty),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"a:p" {
                    self.unknown = unknown.finish();
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:p")
        );
    }

    /// Its text as it shows: its runs and fields, a line break a new line.
    pub(crate) fn plain_text(&self) -> String {
        let kept = |out: &mut String, t: &crate::tree::Tree| {
            let Some(top) = t.document_element() else {
                return;
            };
            match t.local_name(top) {
                Some("br") => out.push('\n'),
                Some("fld") => {
                    if let Some(n) = t.children(top).find(|&n| t.local_name(n) == Some("t")) {
                        out.push_str(&t.text(n));
                    }
                }
                _ => {}
            }
        };
        let placed: Vec<_> = self.unknown.placed().collect();
        let mut out = String::new();
        // (Those before the runs, then each run with those after it.)
        for (after, t) in &placed {
            if !matches!(after, Some(("a:r", _))) {
                kept(&mut out, t);
            }
        }
        for (i, run) in self.run.iter().enumerate() {
            out.push_str(run.text());
            for (after, t) in &placed {
                if *after == Some(("a:r", u32::try_from(i).unwrap_or(u32::MAX))) {
                    kept(&mut out, t);
                }
            }
        }
        out
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // a:p
        write_start_tag(writer, "a:p", vec![], false);

        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // a:pPr
        if self.has_properties || !self.paragraph_properties.is_empty() {
            self.paragraph_properties.write_to(writer);
            unknown.after(writer, "a:pPr");
        }

        // a:r
        for run in &self.run {
            run.write_to(writer);
            unknown.after(writer, "a:r");
        }

        // a:endParaRPr
        if let Some(v) = &self.end_para_run_properties {
            // (After the line breaks and fields kept that come last.)
            unknown.finish(writer);
            v.write_to_end_para_rpr(writer);
        }
        unknown.finish(writer);

        write_end_tag(writer, "a:p");
    }
}
