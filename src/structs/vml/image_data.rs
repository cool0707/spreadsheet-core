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
    },
    tree::{
        Node,
        Tree,
        Unknown,
    },
};

#[derive(Clone, Default, Debug)]
pub struct ImageData {
    image: Option<MediaObject>,
    title: StringValue,
    /// The attributes and children it does not read.
    unknown: Unknown,
}

impl ImageData {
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

    #[must_use]
    pub fn title(&self) -> &str {
        self.title.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use title()")]
    pub fn get_title(&self) -> &str {
        self.title()
    }

    pub fn set_title<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.title.set_value(value);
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
        let related = tree
            .attribute(node, "o:relid")
            .and_then(|id| rels.and_then(|rels| rels.related(id)));
        if let Some(related) = related {
            let mut obj = MediaObject::default();
            obj.set_image_name(related.file_name());
            obj.set_image_data(related.data);
            self.set_image(obj);
        }
        if let Some(v) = tree.attribute(node, "o:title") {
            self.title.set_value_string(v);
        }
        self.unknown = read_unknown(tree, node, &["o:relid", "o:title"]);
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // v:imagedata
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if let Some(image) = &self.image {
            let r_id_str = image.rid(rels);
            attributes.push(("o:relid", r_id_str).into());
        }
        if self.title.has_value() {
            attributes.push(("o:title", self.title.value_str()).into());
        }

        write_leaf(writer, "v:imagedata", attributes, &self.unknown);
    }
}
