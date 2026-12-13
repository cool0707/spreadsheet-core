//! What an anchor of a drawing holds, however it is placed (over two
//! cells, at one cell, at a point of the sheet): its object and whether it
//! is printed and locked.

use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use super::{
    ClientData,
    ConnectionShape,
    GroupShape,
    Picture,
    Shape,
};
use crate::{
    structs::{
        MediaObject,
        Relationships,
    },
    tree::Tree,
    writer::driver::write_start_tag,
};

/// The object of an anchor (one of them), and its client data.
#[derive(Clone, Default, Debug)]
pub(crate) struct AnchorContent {
    pub(crate) group_shape:      Option<Box<GroupShape>>,
    /// A chart's frame (of an anchor of two cells: those of the others are
    /// in `other`).
    pub(crate) shape:            Option<Box<Shape>>,
    pub(crate) connection_shape: Option<Box<ConnectionShape>>,
    pub(crate) picture:          Option<Box<Picture>>,
    /// An object the model does not read, as read: a frame of another kind
    /// than a chart (a `SmartArt` diagram...), a part of ink
    /// (`xdr14:contentPart`). What refers to a relationship in it refers to
    /// those the anchor keeps (`AnchorParts`).
    pub(crate) other:            Option<Box<Tree>>,
    pub(crate) client_data:      ClientData,
}

impl AnchorContent {
    /// Whether its object is the mirror of a control (or of an embedded
    /// object): a shape with an `a14:compatExt`.
    pub(crate) fn mirrors_control(&self) -> bool {
        self.control_shape_id().is_some()
    }

    /// The number of the VML shape of the control (or embedded object) its
    /// object is the mirror of.
    pub(crate) fn control_shape_id(&self) -> Option<crate::structs::ShapeId> {
        self.shape.as_ref().and_then(|s| {
            s.non_visual_shape_properties()
                .non_visual_drawing_properties()
                .control_shape_id()
        })
    }

    /// Reads the child `e` of an anchor when it is its object or its client
    /// data; whether it was. `charts`: a chart's frame is read into the
    /// model (in an anchor of two cells), else kept as read.
    pub(crate) fn read_child<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty: bool,
        rels: Option<&Relationships<'_>>,
    ) -> bool {
        let local = e.local_name().into_inner().to_vec();
        let prefix = e.name().prefix().map(|p| p.into_inner().to_vec());
        let ours = matches!(prefix.as_deref(), None | Some(b"xdr"));
        match local.as_slice() {
            b"clientData" if ours => {
                self.client_data.set_attributes(e);
                if !empty {
                    reader.read_to_end_into(e.name(), &mut Vec::new()).ok();
                }
            }
            b"grpSp" if ours && !empty => {
                let mut obj = GroupShape::default();
                obj.set_attributes(reader, e, rels);
                self.group_shape = Some(Box::new(obj));
            }
            b"sp" if ours && !empty => {
                let mut obj = Shape::default();
                obj.set_attributes(reader, e, rels);
                self.shape = Some(Box::new(obj));
            }
            b"cxnSp" if ours && !empty => {
                let mut obj = ConnectionShape::default();
                obj.set_attributes(reader, e, rels);
                self.connection_shape = Some(Box::new(obj));
            }
            b"pic" if ours && !empty => {
                let mut obj = Picture::default();
                obj.set_attributes(reader, e, rels);
                self.picture = Some(Box::new(obj));
            }
            b"from" | b"to" | b"pos" | b"ext" if ours => return false,
            _ => {
                let Some(tree) = crate::tree::read_kept(reader, e, empty) else {
                    return true;
                };
                self.other = Some(Box::new(tree));
            }
        }
        true
    }

    /// Writes the object and the client data.
    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        if let Some(v) = &self.group_shape {
            v.write_to(writer, rels);
        }
        if let Some(v) = &self.shape {
            v.write_to(writer, rels);
        }
        if let Some(v) = &self.connection_shape {
            v.write_to(writer, rels);
        }
        if let Some(v) = &self.picture {
            v.write_to(writer, rels);
        }
        if let Some(v) = &self.other {
            crate::tree::write_tree(v, writer);
        }
        write_start_tag(
            writer,
            "xdr:clientData",
            self.client_data.attributes(),
            true,
        );
    }

    /// The pictures the model writes for it (of pictures and of picture
    /// fills).
    pub(crate) fn images<'a>(&'a self, out: &mut Vec<&'a MediaObject>) {
        if let Some(v) = &self.picture {
            out.push(v.blip_fill().blip().image());
        }
        if let Some(bf) = self
            .shape
            .as_ref()
            .and_then(|v| v.shape_properties().blip_fill())
        {
            out.push(bf.blip().image());
        }
        if let Some(bf) = self
            .connection_shape
            .as_ref()
            .and_then(|v| v.shape_properties().blip_fill())
        {
            out.push(bf.blip().image());
        }
        if let Some(v) = &self.group_shape {
            v.images(out);
        }
    }
}
