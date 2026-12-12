// xdr:twoCellAnchor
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
    super::super::EnumValue,
    ClientData,
    ConnectionShape,
    EditAsValues,
    GroupShape,
    MarkerType,
    Picture,
    Shape,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
        xml_read_loop,
    },
    structs::Relationships,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct TwoCellAnchor {
    edit_as:            EnumValue<EditAsValues>,
    from_marker:        MarkerType,
    to_marker:          MarkerType,
    pub(crate) content: super::AnchorContent,
    /// The parts what it holds refers to.
    parts:              Option<Box<super::AnchorParts>>,
}

impl TwoCellAnchor {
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
    pub fn edit_as(&self) -> &EditAsValues {
        self.edit_as.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use edit_as()")]
    pub fn get_edit_as(&self) -> &EditAsValues {
        self.edit_as()
    }

    #[inline]
    pub fn set_edit_as(&mut self, value: EditAsValues) -> &mut Self {
        self.edit_as.set_value(value);
        self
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
    pub fn set_from_marker(&mut self, value: MarkerType) -> &mut Self {
        self.from_marker = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn to_marker(&self) -> &MarkerType {
        &self.to_marker
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use to_marker()")]
    pub fn get_to_marker(&self) -> &MarkerType {
        self.to_marker()
    }

    #[inline]
    pub fn to_marker_mut(&mut self) -> &mut MarkerType {
        &mut self.to_marker
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use to_marker_mut()")]
    pub fn get_to_marker_mut(&mut self) -> &mut MarkerType {
        self.to_marker_mut()
    }

    #[inline]
    pub fn set_to_marker(&mut self, value: MarkerType) -> &mut Self {
        self.to_marker = value;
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
    pub fn set_shape(&mut self, value: Shape) -> &mut Self {
        self.content.shape = Some(Box::new(value));
        self
    }

    #[inline]
    #[must_use]
    pub fn connection_shape(&self) -> Option<&ConnectionShape> {
        self.content.connection_shape.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use connection_shape()")]
    pub fn get_connection_shape(&self) -> Option<&ConnectionShape> {
        self.connection_shape()
    }

    #[inline]
    pub fn connection_shape_mut(&mut self) -> Option<&mut ConnectionShape> {
        self.content.connection_shape.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use connection_shape_mut()")]
    pub fn get_connection_shape_mut(&mut self) -> Option<&mut ConnectionShape> {
        self.connection_shape_mut()
    }

    #[inline]
    pub fn set_connection_shape(&mut self, value: ConnectionShape) -> &mut Self {
        self.content.connection_shape = Some(Box::new(value));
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

    /// Moves and sizes with the cells (no `editAs`, as Excel writes it).
    #[inline]
    pub fn remove_edit_as(&mut self) -> &mut Self {
        self.edit_as.remove_value();
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        drawing_relationships: Option<&Relationships<'_>>,
    ) {
        set_string_from_xml!(self, e, edit_as, "editAs");

        xml_read_loop!(
            reader,
            Event::Empty(ref e) => {
                self.content.read_child(reader, e, true, drawing_relationships);
            },
            Event::Start(ref e) => {
                match e.name().into_inner() {
                b"xdr:from" | b"from" => {
                    self.from_marker.set_attributes(reader, e);
                }
                b"xdr:to" | b"to" => {
                    self.to_marker.set_attributes(reader, e);
                }
                _ => {
                    self.content.read_child(reader, e, false, drawing_relationships);
                }
                }
            },
            Event::End(ref e) => {
                if matches!(e.name().into_inner(), b"xdr:twoCellAnchor" | b"twoCellAnchor") {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "twoCellAnchor")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
        ole_id: usize,
    ) {
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.edit_as.has_value() {
            attributes.push(("editAs", self.edit_as.value_string()).into());
        }
        write_start_tag(writer, "xdr:twoCellAnchor", attributes, false);

        // xdr:from
        self.from_marker.write_to_from(writer);

        // xdr:to
        self.to_marker.write_to_to(writer);

        self.content.write_to(writer, rels, ole_id);

        write_end_tag(writer, "xdr:twoCellAnchor");
    }
}
impl TwoCellAnchor {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.from_marker.shift_lines(edit);
        self.to_marker.shift_lines(edit);
    }

    /// Whether it goes with the rows or columns removed.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        self.from_marker.removed_by(edit) || self.to_marker.removed_by(edit)
    }
}
