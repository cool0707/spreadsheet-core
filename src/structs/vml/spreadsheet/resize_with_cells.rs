use std::io::Cursor;

use quick_xml::Writer;

use crate::{
    structs::TrueFalseBlankValue,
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
pub struct ResizeWithCells {
    value: TrueFalseBlankValue,
}

impl ResizeWithCells {
    #[inline]
    #[must_use]
    pub fn value(&self) -> Option<bool> {
        self.value.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use value()")]
    pub fn get_value(&self) -> Option<bool> {
        self.value()
    }

    #[inline]
    pub fn set_value(&mut self, value: bool) -> &mut Self {
        self.value.set_value(value);
        self
    }

    #[inline]
    /// Reads the element `node` of `tree`: `True` or `False`, or nothing.
    pub(crate) fn read_node(&mut self, tree: &Tree, node: Node) {
        let text = tree.text(node);
        let text = text.trim();
        if !text.is_empty() {
            self.value.set_value_string(text);
        }
    }

    #[inline]
    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // x:SizeWithCells
        if self.value.has_value() {
            write_start_tag(writer, "x:SizeWithCells", vec![], false);
            write_text_node(writer, self.value.value_string2());
            write_end_tag(writer, "x:SizeWithCells");
        } else {
            write_start_tag(writer, "x:SizeWithCells", vec![], true);
        }
    }
}
