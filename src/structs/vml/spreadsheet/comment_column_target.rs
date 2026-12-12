use std::io::Cursor;

use quick_xml::Writer;

use crate::{
    structs::UInt32Value,
    tree::{
        Node,
        Tree,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
        write_text_node,
    },
};

#[derive(Clone, Default, Debug)]
pub struct CommentColumnTarget {
    value: UInt32Value,
}

impl CommentColumnTarget {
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
    /// Reads the element `node` of `tree`: its text.
    pub(crate) fn read_node(&mut self, tree: &Tree, node: Node) {
        self.value.set_value_string(tree.text(node).trim());
    }

    #[inline]
    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // x:Column
        write_start_tag(writer, "x:Column", vec![], false);
        write_text_node(writer, self.value.value_string());
        write_end_tag(writer, "x:Column");
    }
}
impl CommentColumnTarget {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.value.set_value(edit.marker_col(self.value.value()));
    }
}
