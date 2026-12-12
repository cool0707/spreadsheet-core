use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use crate::{
    structs::UInt32Value,
    writer::driver::{
        write_end_tag,
        write_start_tag,
        write_text_node,
    },
};

#[derive(Clone, Default, Debug)]
pub struct CommentRowTarget {
    value: UInt32Value,
}

impl CommentRowTarget {
    #[inline]
    #[must_use]
    pub fn value(&self) -> u32 {
        self.value.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use value()")]
    pub fn get_value(&self) -> u32 {
        self.value()
    }

    #[inline]
    pub fn set_value(&mut self, value: u32) -> &mut Self {
        self.value.set_value(value);
        self
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) fn adjustment_insert_row(&mut self, num_rows: u32) {
        let value = self.value.value() + num_rows;
        self.value.set_value(value);
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) fn adjustment_remove_row(&mut self, num_row: u32) {
        if self.value.value() > num_row {
            let value = self.value.value() - num_row;
            self.value.set_value(value);
        } else {
            self.value.set_value(1);
        }
    }

    #[inline]
    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
    ) {
        let mut buf = Vec::new();
        let text = reader.read_text_into(e.name(), &mut buf).unwrap();
        self.value
            .set_value_string(crate::helper::utils::unescape_xml_text(&text));
    }

    #[inline]
    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // x:Row
        write_start_tag(writer, "x:Row", vec![], false);
        write_text_node(writer, self.value.value_string());
        write_end_tag(writer, "x:Row");
    }
}
impl CommentRowTarget {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.value.set_value(edit.marker_row(self.value.value()));
    }
}
