use std::io::Cursor;

use quick_xml::Writer;

use super::shape::{
    read_unknown,
    write_leaf,
};
use crate::{
    structs::StringValue,
    tree::{
        Node,
        Tree,
        Unknown,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Stroke {
    color:      StringValue,
    color_2:    StringValue,
    dash_style: StringValue,
    /// The attributes and children it does not read.
    unknown:    Unknown,
}

impl Stroke {
    #[must_use]
    pub fn color(&self) -> &str {
        self.color.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use color()")]
    pub fn get_color(&self) -> &str {
        self.color()
    }

    pub fn set_color<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.color.set_value(value);
        self
    }

    #[must_use]
    pub fn color_2(&self) -> &str {
        self.color_2.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use color_2()")]
    pub fn get_color_2(&self) -> &str {
        self.color_2()
    }

    pub fn set_color_2<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.color_2.set_value(value);
        self
    }

    #[must_use]
    pub fn dash_style(&self) -> &str {
        self.dash_style.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use dash_style()")]
    pub fn get_dash_style(&self) -> &str {
        self.dash_style()
    }

    pub fn set_dash_style<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.dash_style.set_value(value);
        self
    }

    /// Reads the element `node` of `tree`.
    pub(crate) fn read_node(&mut self, tree: &Tree, node: Node) {
        if let Some(v) = tree.attribute(node, "color") {
            self.color.set_value_string(v);
        }
        if let Some(v) = tree.attribute(node, "color2") {
            self.color_2.set_value_string(v);
        }
        if let Some(v) = tree.attribute(node, "dashstyle") {
            self.dash_style.set_value_string(v);
        }
        self.unknown = read_unknown(tree, node, &["color", "color2", "dashstyle"]);
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // v:stroke
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.color.has_value() {
            attributes.push(("color", self.color.value_str()).into());
        }
        if self.color_2.has_value() {
            attributes.push(("color2", self.color_2.value_str()).into());
        }
        if self.dash_style.has_value() {
            attributes.push(("dashstyle", self.dash_style.value_str()).into());
        }
        write_leaf(writer, "v:stroke", attributes, &self.unknown);
    }
}
