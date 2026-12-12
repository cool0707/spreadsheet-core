use std::io::Cursor;

use quick_xml::Writer;

use super::{
    office::ConnectValues,
    shape::{
        read_unknown,
        write_leaf,
    },
};
use crate::{
    structs::EnumValue,
    tree::{
        Node,
        Tree,
        Unknown,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Path {
    connection_point_type: EnumValue<ConnectValues>,
    /// The attributes and children it does not read.
    unknown:               Unknown,
}
impl Path {
    #[must_use]
    pub fn connection_point_type(&self) -> &ConnectValues {
        self.connection_point_type.value()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use connection_point_type()")]
    pub fn get_connection_point_type(&self) -> &ConnectValues {
        self.connection_point_type()
    }

    pub fn set_connection_point_type(&mut self, value: ConnectValues) -> &mut Self {
        self.connection_point_type.set_value(value);
        self
    }

    /// Reads the element `node` of `tree`.
    pub(crate) fn read_node(&mut self, tree: &Tree, node: Node) {
        if let Some(v) = tree.attribute(node, "o:connecttype") {
            self.connection_point_type.set_value_string(v);
        }
        self.unknown = read_unknown(tree, node, &["o:connecttype"]);
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // v:path
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.connection_point_type.has_value() {
            attributes.push(("o:connecttype", self.connection_point_type.value_string()).into());
        }
        write_leaf(writer, "v:path", attributes, &self.unknown);
    }
}
