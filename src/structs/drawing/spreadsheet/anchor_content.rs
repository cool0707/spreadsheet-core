//! What an anchor of a drawing holds, however it is placed (over two
//! cells, at one cell, at a point of the sheet): its object and whether it
//! is printed and locked.

use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::{
    ClientData,
    ConnectionShape,
    GraphicFrame,
    GroupShape,
    Picture,
    Shape,
};
use crate::{
    structs::{
        MediaObject,
        raw::RawRelationships,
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
    pub(crate) graphic_frame:    Option<Box<GraphicFrame>>,
    pub(crate) shape:            Option<Box<Shape>>,
    pub(crate) connection_shape: Option<Box<ConnectionShape>>,
    pub(crate) picture:          Option<Box<Picture>>,
    /// An object the model does not read, as read: a frame of another kind
    /// than a chart (a `SmartArt` diagram...), a part of ink
    /// (`xdr14:contentPart`). What refers to a relationship in it refers to
    /// those of the anchor read (`KeptShape`).
    pub(crate) other:            Option<Box<Tree>>,
    pub(crate) client_data:      ClientData,
}

/// The kind of graphic data of a chart the model reads.
const CHART_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

impl AnchorContent {
    /// Whether its object is the mirror of a control (or of an embedded
    /// object): a shape with an `a14:compatExt`.
    pub(crate) fn mirrors_control(&self) -> bool {
        self.shape.as_ref().is_some_and(|s| {
            s.non_visual_shape_properties()
                .non_visual_drawing_properties()
                .control_shape_id()
                != 0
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
        rels: Option<&RawRelationships>,
        charts: bool,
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
                if charts && local == b"graphicFrame" && is_chart(&tree) {
                    if let Some(frame) = model_frame(&tree, rels) {
                        self.graphic_frame = Some(Box::new(frame));
                        return true;
                    }
                }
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
        ole_id: usize,
    ) {
        if let Some(v) = &self.group_shape {
            v.write_to(writer, rels);
        }
        if let Some(v) = &self.graphic_frame {
            v.write_to(writer, rels);
        }
        if let Some(v) = &self.shape {
            v.write_to(writer, rels, ole_id);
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

    /// Whether it holds a picture or a group (what the drawing lists as an
    /// image).
    pub(crate) fn is_image(&self) -> bool {
        self.picture.is_some() || self.group_shape.is_some()
    }
}

/// Whether a frame read holds a chart of the kind the model reads.
fn is_chart(tree: &Tree) -> bool {
    tree.descendants(tree.root()).any(|n| {
        tree.local_name(n) == Some("graphicData") && tree.attribute(n, "uri") == Some(CHART_URI)
    })
}

/// A chart's frame read into the model from its tree (`None` when the
/// model cannot read it).
fn model_frame(tree: &Tree, rels: Option<&RawRelationships>) -> Option<GraphicFrame> {
    rels?;
    let xml = tree.to_xml();
    let mut reader = Reader::from_reader(xml.as_bytes());
    reader.config_mut().trim_text(true);
    let start = loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => break e.into_owned(),
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
    };
    let _scope = crate::tree::NamespaceScope::enter(&start);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut frame = GraphicFrame::default();
        frame.set_attributes(&mut reader, &start, rels);
        frame
    }))
    .ok()
}
