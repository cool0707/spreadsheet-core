// formula
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use crate::writer::driver::{
    write_end_tag,
    write_start_tag,
    write_text_node,
};

/// A formula of a conditional format (`formula`).
#[derive(Clone, Default, Debug)]
pub struct Formula {
    text: Box<str>,
}

impl Formula {
    pub(crate) fn rewrite_formulas(&mut self, host: Option<&str>, f: &mut crate::helper::formula::Rewriter<'_>) {
        if let Some(new) = f.text(host, &self.text) {
            self.text = new.into();
        }
    }

    /// The formula as the file holds it (no `=`).
    #[inline]
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[inline]
    pub fn set_text<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.text = value.into().into();
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(&mut self, reader: &mut Reader<R>, e: &BytesStart) {
        let mut buf = Vec::new();
        let text = reader.read_text_into(e.name(), &mut buf).unwrap();
        self.set_text(crate::helper::utils::unescape_xml_text(&text));
    }

    #[inline]
    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // formula
        write_start_tag(writer, "formula", vec![], false);
        write_text_node(writer, self.text());
        write_end_tag(writer, "formula");
    }
}
