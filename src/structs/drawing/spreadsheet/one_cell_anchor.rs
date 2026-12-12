// xdr:oneCellAnchor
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
    Extent,
    GroupShape,
    MarkerType,
    Picture,
    Shape,
};
use crate::{
    reader::driver::xml_read_loop,
    structs::Relationships,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct OneCellAnchor {
    from_marker:        MarkerType,
    extent:             Extent,
    pub(crate) content: super::AnchorContent,
    /// The parts what it holds refers to.
    parts:              Option<Box<super::AnchorParts>>,
}

impl OneCellAnchor {
    /// The parts what it holds refers to (a chart, a diagram...).
    pub(crate) fn parts(&self) -> Option<&super::AnchorParts> {
        self.parts.as_deref()
    }

    pub(crate) fn parts_mut(&mut self) -> Option<&mut super::AnchorParts> {
        self.parts.as_deref_mut()
    }

    pub(crate) fn set_parts(&mut self, parts: Option<Box<super::AnchorParts>>) {
        self.parts = parts;
    }

    #[inline]
    #[must_use]
    pub fn from_marker(&self) -> &MarkerType {
        &self.from_marker
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use from_marker()")]
    pub fn get_from_marker(&self) -> &MarkerType {
        self.from_marker()
    }

    #[inline]
    pub fn from_marker_mut(&mut self) -> &mut MarkerType {
        &mut self.from_marker
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use from_marker_mut()")]
    pub fn get_from_marker_mut(&mut self) -> &mut MarkerType {
        self.from_marker_mut()
    }

    #[inline]
    pub fn set_from_marker(&mut self, value: MarkerType) -> &mut OneCellAnchor {
        self.from_marker = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn extent(&self) -> &Extent {
        &self.extent
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use extent()")]
    pub fn get_extent(&self) -> &Extent {
        self.extent()
    }

    #[inline]
    pub fn extent_mut(&mut self) -> &mut Extent {
        &mut self.extent
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use extent_mut()")]
    pub fn get_extent_mut(&mut self) -> &mut Extent {
        self.extent_mut()
    }

    #[inline]
    pub fn set_extent(&mut self, value: Extent) -> &mut OneCellAnchor {
        self.extent = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn group_shape(&self) -> Option<&GroupShape> {
        self.content.group_shape.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use group_shape()")]
    pub fn get_group_shape(&self) -> Option<&GroupShape> {
        self.group_shape()
    }

    #[inline]
    pub fn group_shape_mut(&mut self) -> Option<&mut GroupShape> {
        self.content.group_shape.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use group_shape_mut()")]
    pub fn get_group_shape_mut(&mut self) -> Option<&mut GroupShape> {
        self.group_shape_mut()
    }

    #[inline]
    pub fn set_group_shape(&mut self, value: GroupShape) -> &mut Self {
        self.content.group_shape = Some(Box::new(value));
        self
    }

    #[inline]
    #[must_use]
    pub fn shape(&self) -> Option<&Shape> {
        self.content.shape.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shape()")]
    pub fn get_shape(&self) -> Option<&Shape> {
        self.shape()
    }

    #[inline]
    pub fn shape_mut(&mut self) -> Option<&mut Shape> {
        self.content.shape.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use shape_mut()")]
    pub fn get_shape_mut(&mut self) -> Option<&mut Shape> {
        self.shape_mut()
    }

    #[inline]
    pub fn set_shape(&mut self, value: Shape) -> &mut OneCellAnchor {
        self.content.shape = Some(Box::new(value));
        self
    }

    #[inline]
    #[must_use]
    pub fn picture(&self) -> Option<&Picture> {
        self.content.picture.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use picture()")]
    pub fn get_picture(&self) -> Option<&Picture> {
        self.picture()
    }

    #[inline]
    pub fn picture_mut(&mut self) -> Option<&mut Picture> {
        self.content.picture.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use picture_mut()")]
    pub fn get_picture_mut(&mut self) -> Option<&mut Picture> {
        self.picture_mut()
    }

    #[inline]
    pub fn set_picture(&mut self, value: Picture) -> &mut Self {
        self.content.picture = Some(Box::new(value));
        self
    }

    /// Whether the object is printed and locked with the sheet.
    #[inline]
    #[must_use]
    pub fn client_data(&self) -> &ClientData {
        &self.content.client_data
    }

    #[inline]
    pub fn client_data_mut(&mut self) -> &mut ClientData {
        &mut self.content.client_data
    }

    /// The anchor of two cells from `from` to `to` with what this one holds
    /// (and, for the relationships of what is kept as read, the anchor read).
    pub(crate) fn into_two_cell(self, from: MarkerType, to: MarkerType) -> super::TwoCellAnchor {
        let mut two = super::TwoCellAnchor::default();
        two.set_from_marker(from);
        two.set_to_marker(to);
        two.content = self.content;
        two.set_parts(self.parts);
        two
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
        drawing_relationships: Option<&Relationships<'_>>,
    ) {
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                match e.name().into_inner() {
                    b"xdr:from" | b"from" => {
                        self.from_marker.set_attributes(reader, e);
                    }
                    _ => {
                        self.content.read_child(reader, e, false, drawing_relationships);
                    }
                }
            },
            Event::Empty(ref e) => {
                if matches!(e.name().into_inner(), b"xdr:ext" | b"ext") {
                    self.extent.set_attributes(reader, e);
                } else {
                    self.content.read_child(reader, e, true, drawing_relationships);
                }
            },
            Event::End(ref e) => {
                if matches!(e.name().into_inner(), b"xdr:oneCellAnchor" | b"oneCellAnchor") {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "oneCellAnchor")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // xdr:oneCellAnchor
        write_start_tag(writer, "xdr:oneCellAnchor", vec![], false);

        // xdr:from
        self.from_marker.write_to_from(writer);

        // xdr:ext
        self.extent.write_to(writer);

        self.content.write_to(writer, rels, 0);

        write_end_tag(writer, "xdr:oneCellAnchor");
    }
}
impl OneCellAnchor {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.from_marker.shift_lines(edit);
    }

    /// Whether it goes with the rows or columns removed.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        self.from_marker.removed_by(edit)
    }
}
