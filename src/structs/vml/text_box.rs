use std::io::Cursor;

use quick_xml::Writer;

use crate::{
    structs::StringValue,
    tree::{
        Node,
        Tree,
        Unknown,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
        write_text_node_no_escape,
    },
};

#[derive(Clone, Debug)]
pub struct TextBox {
    style:   StringValue,
    innder:  StringValue,
    /// The attributes it does not read.
    unknown: Unknown,
}

impl Default for TextBox {
    fn default() -> Self {
        let mut style = StringValue::default();
        style.set_value_string("mso-direction-alt:auto");
        let mut innder = StringValue::default();
        innder.set_value_string("<div style=\"text-align:left\"/>");
        Self {
            style,
            innder,
            unknown: Unknown::default(),
        }
    }
}

impl TextBox {
    #[must_use]
    pub fn style(&self) -> &str {
        self.style.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use style()")]
    pub fn get_style(&self) -> &str {
        self.style()
    }

    pub fn set_style<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.style.set_value(value);
        self
    }

    #[must_use]
    pub fn innder(&self) -> &str {
        self.innder.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use innder()")]
    pub fn get_innder(&self) -> &str {
        self.innder()
    }

    pub fn set_innder<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.innder.set_value(value);
        self
    }

    /// The text box read from the element `node` of `tree`: what is in it
    /// as XML.
    pub(crate) fn read_node(tree: &Tree, node: Node) -> Self {
        let mut obj = Self {
            style:   StringValue::default(),
            innder:  StringValue::default(),
            unknown: Unknown::default(),
        };
        if let Some(v) = tree.attribute(node, "style") {
            obj.style.set_value_string(v);
        }
        let inner: String = tree
            .children(node)
            .map(|child| tree.node_xml(child, false))
            .collect();
        obj.set_innder(inner);
        obj.unknown.read_node_attributes(tree, node, &["style"]);
        obj
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // v:textbox
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.style.has_value() {
            attributes.push(("style", self.style.value_str()).into());
        }
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "v:textbox", attributes, false);
        write_text_node_no_escape(writer, self.innder.value_str());
        write_end_tag(writer, "v:textbox");
    }
}
