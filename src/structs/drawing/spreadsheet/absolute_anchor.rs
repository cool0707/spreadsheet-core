// xdr:absoluteAnchor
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
    Extent,
    GroupShape,
    Picture,
    Shape,
};
use crate::{
    reader::driver::{
        get_attribute,
        xml_read_loop,
    },
    structs::Relationships,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

/// An object placed at a point of the sheet (`xdr:absoluteAnchor`): it does
/// not move nor size with the cells.
#[derive(Clone, Default, Debug)]
pub struct AbsoluteAnchor {
    /// Where it is, in EMU from the top left of the sheet (`xdr:pos`).
    x:                  i64,
    y:                  i64,
    extent:             Extent,
    pub(crate) content: super::AnchorContent,
    /// The parts what it holds refers to.
    parts:              Option<Box<super::AnchorParts>>,
}

impl AbsoluteAnchor {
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

    /// Where it is, in EMU from the top left of the sheet: (x, y).
    #[must_use]
    pub fn position(&self) -> (i64, i64) {
        (self.x, self.y)
    }

    pub fn set_position(&mut self, x: i64, y: i64) -> &mut Self {
        self.x = x;
        self.y = y;
        self
    }

    #[must_use]
    pub fn extent(&self) -> &Extent {
        &self.extent
    }

    pub fn extent_mut(&mut self) -> &mut Extent {
        &mut self.extent
    }

    #[must_use]
    pub fn group_shape(&self) -> Option<&GroupShape> {
        self.content.group_shape.as_deref()
    }

    pub fn group_shape_mut(&mut self) -> Option<&mut GroupShape> {
        self.content.group_shape.as_deref_mut()
    }

    #[must_use]
    pub fn shape(&self) -> Option<&Shape> {
        self.content.shape.as_deref()
    }

    pub fn shape_mut(&mut self) -> Option<&mut Shape> {
        self.content.shape.as_deref_mut()
    }

    #[must_use]
    pub fn connection_shape(&self) -> Option<&ConnectionShape> {
        self.content.connection_shape.as_deref()
    }

    pub fn connection_shape_mut(&mut self) -> Option<&mut ConnectionShape> {
        self.content.connection_shape.as_deref_mut()
    }

    #[must_use]
    pub fn picture(&self) -> Option<&Picture> {
        self.content.picture.as_deref()
    }

    pub fn picture_mut(&mut self) -> Option<&mut Picture> {
        self.content.picture.as_deref_mut()
    }

    /// Whether the object is printed and locked with the sheet.
    #[must_use]
    pub fn client_data(&self) -> &ClientData {
        &self.content.client_data
    }

    pub fn client_data_mut(&mut self) -> &mut ClientData {
        &mut self.content.client_data
    }

    /// The same object over the cells `from` to `to`.
    pub(crate) fn into_two_cell(
        self,
        from: super::MarkerType,
        to: super::MarkerType,
    ) -> super::TwoCellAnchor {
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
                self.content.read_child(reader, e, false, drawing_relationships);
            },
            Event::Empty(ref e) => {
                match e.name().into_inner() {
                    b"xdr:pos" | b"pos" => {
                        self.x = get_attribute(e, b"x").and_then(|v| v.parse().ok()).unwrap_or(0);
                        self.y = get_attribute(e, b"y").and_then(|v| v.parse().ok()).unwrap_or(0);
                    }
                    b"xdr:ext" | b"ext" => {
                        self.extent.set_attributes(reader, e);
                    }
                    _ => {
                        self.content.read_child(reader, e, true, drawing_relationships);
                    }
                }
            },
            Event::End(ref e) => {
                if matches!(e.name().into_inner(), b"xdr:absoluteAnchor" | b"absoluteAnchor") {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "absoluteAnchor")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        write_start_tag(writer, "xdr:absoluteAnchor", vec![], false);
        let (x, y) = (self.x.to_string(), self.y.to_string());
        write_start_tag(
            writer,
            "xdr:pos",
            vec![("x", x.as_str()).into(), ("y", y.as_str()).into()],
            true,
        );
        self.extent.write_to(writer);
        self.content.write_to(writer, rels, 0);
        write_end_tag(writer, "xdr:absoluteAnchor");
    }
}
