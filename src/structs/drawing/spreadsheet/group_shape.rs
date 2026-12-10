// xdr:grpSp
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
    ConnectionShape,
    GroupShapeProperties,
    NonVisualGroupShapeProperties,
    Picture,
    Shape,
};
use crate::{
    reader::driver::xml_read_loop,
    structs::{
        MediaObject,
        raw::RawRelationships,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct GroupShape {
    non_visual_group_shape_properties: NonVisualGroupShapeProperties,
    group_shape_properties:            GroupShapeProperties,
    /// What it groups, in the order drawn (the last on top).
    items:                             Vec<GroupItem>,
}

/// A thing in a group (`xdr:grpSp`).
#[derive(Clone, Debug)]
pub enum GroupItem {
    Shape(Box<Shape>),
    Picture(Box<Picture>),
    Connector(Box<ConnectionShape>),
    Group(Box<GroupShape>),
    /// One the model does not read (`xdr:graphicFrame`, `xdr:contentPart`,
    /// `mc:AlternateContent`), as read.
    Other(Box<crate::tree::Tree>),
}

impl GroupItem {
    /// Its `xdr:cNvPr` (`None`: one not read).
    #[must_use]
    pub fn non_visual_drawing_properties(&self) -> Option<&super::NonVisualDrawingProperties> {
        match self {
            Self::Shape(v) => Some(
                v.non_visual_shape_properties()
                    .non_visual_drawing_properties(),
            ),
            Self::Picture(v) => Some(
                v.non_visual_picture_properties()
                    .non_visual_drawing_properties(),
            ),
            Self::Connector(v) => Some(
                v.non_visual_connection_shape_properties()
                    .non_visual_drawing_properties(),
            ),
            Self::Group(v) => Some(
                v.non_visual_group_shape_properties()
                    .non_visual_drawing_properties(),
            ),
            Self::Other(_) => None,
        }
    }
}

impl GroupShape {
    #[inline]
    #[must_use]
    pub fn non_visual_group_shape_properties(&self) -> &NonVisualGroupShapeProperties {
        &self.non_visual_group_shape_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use non_visual_group_shape_properties()")]
    pub fn get_non_visual_group_shape_properties(&self) -> &NonVisualGroupShapeProperties {
        self.non_visual_group_shape_properties()
    }

    #[inline]
    pub fn non_visual_group_shape_properties_mut(&mut self) -> &mut NonVisualGroupShapeProperties {
        &mut self.non_visual_group_shape_properties
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use non_visual_group_shape_properties_mut()")]
    pub fn get_non_visual_group_shape_properties_mut(
        &mut self,
    ) -> &mut NonVisualGroupShapeProperties {
        self.non_visual_group_shape_properties_mut()
    }

    #[inline]
    pub fn set_non_visual_group_shape_properties(&mut self, value: NonVisualGroupShapeProperties) {
        self.non_visual_group_shape_properties = value;
    }

    #[inline]
    #[must_use]
    pub fn group_shape_properties(&self) -> &GroupShapeProperties {
        &self.group_shape_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use group_shape_properties()")]
    pub fn get_group_shape_properties(&self) -> &GroupShapeProperties {
        self.group_shape_properties()
    }

    #[inline]
    pub fn group_shape_properties_mut(&mut self) -> &mut GroupShapeProperties {
        &mut self.group_shape_properties
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use group_shape_properties_mut()")]
    pub fn get_group_shape_properties_mut(&mut self) -> &mut GroupShapeProperties {
        self.group_shape_properties_mut()
    }

    #[inline]
    pub fn set_group_shape_properties(&mut self, value: GroupShapeProperties) {
        self.group_shape_properties = value;
    }

    /// What it groups, in the order drawn (the last on top).
    #[inline]
    #[must_use]
    pub fn items(&self) -> &[GroupItem] {
        &self.items
    }

    #[inline]
    pub fn items_mut(&mut self) -> &mut Vec<GroupItem> {
        &mut self.items
    }

    #[inline]
    pub fn add_item(&mut self, value: GroupItem) {
        self.items.push(value);
    }

    /// The pictures it groups (not those of the groups in it).
    pub fn picture_collection(&self) -> impl Iterator<Item = &Picture> {
        self.items.iter().filter_map(|i| match i {
            GroupItem::Picture(v) => Some(&**v),
            _ => None,
        })
    }

    pub fn picture_collection_mut(&mut self) -> impl Iterator<Item = &mut Picture> {
        self.items.iter_mut().filter_map(|i| match i {
            GroupItem::Picture(v) => Some(&mut **v),
            _ => None,
        })
    }

    #[inline]
    pub fn add_picture_collection(&mut self, value: Picture) {
        self.items.push(GroupItem::Picture(Box::new(value)));
    }

    /// The shapes it groups (not those of the groups in it).
    pub fn shape_collection(&self) -> impl Iterator<Item = &Shape> {
        self.items.iter().filter_map(|i| match i {
            GroupItem::Shape(v) => Some(&**v),
            _ => None,
        })
    }

    pub fn shape_collection_mut(&mut self) -> impl Iterator<Item = &mut Shape> {
        self.items.iter_mut().filter_map(|i| match i {
            GroupItem::Shape(v) => Some(&mut **v),
            _ => None,
        })
    }

    #[inline]
    pub fn add_shape_collection(&mut self, value: Shape) {
        self.items.push(GroupItem::Shape(Box::new(value)));
    }

    /// The pictures of all it holds (the groups in it too): those of
    /// `xdr:pic` and of picture fills.
    pub(crate) fn images<'a>(&'a self, out: &mut Vec<&'a MediaObject>) {
        for item in &self.items {
            match item {
                GroupItem::Picture(v) => out.push(v.blip_fill().blip().image()),
                GroupItem::Shape(v) => {
                    if let Some(bf) = v.shape_properties().blip_fill() {
                        out.push(bf.blip().image());
                    }
                }
                GroupItem::Connector(v) => {
                    if let Some(bf) = v.shape_properties().blip_fill() {
                        out.push(bf.blip().image());
                    }
                }
                GroupItem::Group(v) => v.images(out),
                GroupItem::Other(_) => {}
            }
        }
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
        drawing_relationships: Option<&RawRelationships>,
    ) {
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                match e.name().into_inner() {
                    b"xdr:nvGrpSpPr" => {
                        self.non_visual_group_shape_properties.set_attributes(reader, e);
                    }
                    b"xdr:grpSpPr" => {
                        self.group_shape_properties.set_attributes(reader, e, false);
                    }
                    b"xdr:pic" => {
                        let mut obj = Picture::default();
                        obj.set_attributes(reader, e, drawing_relationships);
                        self.add_picture_collection(obj);
                    }
                    b"xdr:sp" => {
                        let mut obj = Shape::default();
                        obj.set_attributes(reader, e, drawing_relationships);
                        self.add_shape_collection(obj);
                    }
                    b"xdr:cxnSp" => {
                        let mut obj = ConnectionShape::default();
                        obj.set_attributes(reader, e, drawing_relationships);
                        self.items.push(GroupItem::Connector(Box::new(obj)));
                    }
                    b"xdr:grpSp" => {
                        let mut obj = GroupShape::default();
                        obj.set_attributes(reader, e, drawing_relationships);
                        self.items.push(GroupItem::Group(Box::new(obj)));
                    }
                    _ => {
                        if let Some(tree) = crate::tree::read_kept(reader, e, false) {
                            self.items.push(GroupItem::Other(Box::new(tree)));
                        }
                    }
                }
            },
            Event::Empty(ref e) => {
                match e.name().into_inner() {
                    b"xdr:grpSpPr" => {
                        self.group_shape_properties.set_attributes(reader, e, true);
                    }
                    _ => {
                        if let Some(tree) = crate::tree::read_kept(reader, e, true) {
                            self.items.push(GroupItem::Other(Box::new(tree)));
                        }
                    }
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"xdr:grpSp" {
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "xdr:grpSp")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // xdr:grpSp
        write_start_tag(writer, "xdr:grpSp", vec![], false);

        // xdr:nvGrpSpPr
        self.non_visual_group_shape_properties.write_to(writer);

        // xdr:grpSpPr
        self.group_shape_properties.write_to(writer);

        for item in &self.items {
            match item {
                GroupItem::Shape(v) => v.write_to(writer, rels, 0),
                GroupItem::Picture(v) => v.write_to(writer, rels),
                GroupItem::Connector(v) => v.write_to(writer, rels),
                GroupItem::Group(v) => v.write_to(writer, rels),
                GroupItem::Other(v) => crate::tree::write_tree(v, writer),
            }
        }

        write_end_tag(writer, "xdr:grpSp");
    }
}
