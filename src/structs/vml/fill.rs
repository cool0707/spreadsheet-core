use std::io::Cursor;

use quick_xml::Writer;

use super::shape::{
    read_unknown,
    write_leaf,
};
use crate::{
    structs::{
        MediaObject,
        Relationships,
        StringValue,
        TrueFalseValue,
    },
    tree::{
        Node,
        Tree,
        Unknown,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Fill {
    color:      StringValue,
    color_2:    StringValue,
    on:         TrueFalseValue,
    focus_size: StringValue,
    image:      Option<MediaObject>,
    /// The attributes and children it does not read.
    unknown: Unknown,
}

impl Fill {
    #[inline]
    #[must_use]
    pub fn color(&self) -> &str {
        self.color.value_str()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use color()")]
    pub fn get_color(&self) -> &str {
        self.color()
    }

    #[inline]
    pub fn set_color<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.color.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn color_2(&self) -> &str {
        self.color_2.value_str()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use color_2()")]
    pub fn get_color_2(&self) -> &str {
        self.color_2()
    }

    #[inline]
    pub fn set_color_2<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.color_2.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn on(&self) -> bool {
        self.on.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use on()")]
    pub fn get_on(&self) -> bool {
        self.on()
    }

    #[inline]
    pub fn set_on(&mut self, value: bool) -> &mut Self {
        self.on.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn focus_size(&self) -> &str {
        self.focus_size.value_str()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use focus_size()")]
    pub fn get_focus_size(&self) -> &str {
        self.focus_size()
    }

    #[inline]
    pub fn set_focus_size<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.focus_size.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn image(&self) -> Option<&MediaObject> {
        self.image.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use image()")]
    pub fn get_image(&self) -> Option<&MediaObject> {
        self.image()
    }

    #[inline]
    pub fn image_mut(&mut self) -> Option<&mut MediaObject> {
        self.image.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_mut()")]
    pub fn get_image_mut(&mut self) -> Option<&mut MediaObject> {
        self.image_mut()
    }

    #[inline]
    pub fn set_image(&mut self, value: MediaObject) -> &mut Self {
        self.image = Some(value);
        self
    }

    /// Reads the element `node` of `tree` (`rels`: the relationships of the
    /// drawing, for its picture).
    pub(crate) fn read_node(
        &mut self,
        tree: &Tree,
        node: Node,
        rels: Option<&Relationships<'_>>,
    ) {
        if let Some(v) = tree.attribute(node, "color") {
            self.color.set_value_string(v);
        }
        if let Some(v) = tree.attribute(node, "color2") {
            self.color_2.set_value_string(v);
        }
        if let Some(v) = tree.attribute(node, "on") {
            self.on.set_value_string(v);
        }
        if let Some(v) = tree.attribute(node, "focussize") {
            self.focus_size.set_value_string(v);
        }
        let related = tree
            .attribute(node, "o:relid")
            .and_then(|id| rels.and_then(|rels| rels.related(id)));
        let mut known = vec!["color", "color2", "on", "focussize"];
        if let Some(related) = related {
            let mut obj = MediaObject::default();
            obj.set_image_title(tree.attribute(node, "o:title").unwrap_or_default());
            obj.set_image_name(related.file_name());
            obj.set_image_data(related.data);
            self.set_image(obj);
            known.push("o:title");
        }
        self.unknown = read_unknown(tree, node, &known);
    }

    /// We allow the `unused_assignments` lint here, because the compiler is not
    /// smart enough to see, that defining `r_id_str` outside of the `if let
    /// Some()` is necessary to avoid lifetime errors.
    #[inline]
    #[allow(unused_assignments)]
    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // v:fill
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.color.has_value() {
            attributes.push(("color", self.color.value_str()).into());
        }
        if self.color_2.has_value() {
            attributes.push(("color2", self.color_2.value_str()).into());
        }
        if self.on.has_value() {
            attributes.push(("on", self.on.value_string()).into());
        }
        if self.focus_size.has_value() {
            attributes.push(("focussize", self.focus_size.value_str()).into());
        }
        let mut r_id_str = String::new();
        if let Some(image) = &self.image {
            r_id_str = image.rid(rels);
            attributes.push(("o:title", image.image_title()).into());
            attributes.push(("o:relid", &r_id_str).into());
            // How the picture fills it, when the fill read does not say.
            for (name, value) in [("recolor", "t"), ("rotate", "t"), ("type", "frame")] {
                if !self.unknown.attributes().any(|a| a.0 == name) {
                    attributes.push((name, value).into());
                }
            }
        }
        write_leaf(writer, "v:fill", attributes, &self.unknown);
    }
}
