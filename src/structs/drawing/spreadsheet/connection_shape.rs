// xdr:cxnSp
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
    super::super::Anchor,
    NonVisualConnectionShapeProperties,
    ShapeProperties,
    ShapeStyle,
};
use crate::{
    reader::driver::xml_read_loop,
    structs::raw::RawRelationships,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct ConnectionShape {
    anchor:                                 Anchor,
    non_visual_connection_shape_properties: NonVisualConnectionShapeProperties,
    shape_properties:                       ShapeProperties,
    shape_style:                            ShapeStyle,
    r#macro:                                Option<Box<str>>,
    /// Read from a file: `macro` is written only if it had it, and
    /// `xdr:style` too.
    read:                                   bool,
    has_style:                              bool,
    /// Other attributes (`fPublished`).
    unknown:                                crate::tree::Unknown,
}

impl ConnectionShape {
    #[inline]
    #[must_use]
    pub fn anchor(&self) -> &Anchor {
        &self.anchor
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use anchor()")]
    pub fn get_anchor(&self) -> &Anchor {
        self.anchor()
    }

    #[inline]
    pub fn anchor_mut(&mut self) -> &mut Anchor {
        &mut self.anchor
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use anchor_mut()")]
    pub fn get_anchor_mut(&mut self) -> &mut Anchor {
        self.anchor_mut()
    }

    #[inline]
    pub fn set_anchor(&mut self, value: Anchor) {
        self.anchor = value;
    }

    #[inline]
    #[must_use]
    pub fn non_visual_connection_shape_properties(&self) -> &NonVisualConnectionShapeProperties {
        &self.non_visual_connection_shape_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use non_visual_connection_shape_properties()")]
    pub fn get_non_visual_connection_shape_properties(
        &self,
    ) -> &NonVisualConnectionShapeProperties {
        self.non_visual_connection_shape_properties()
    }

    #[inline]
    pub fn non_visual_connection_shape_properties_mut(
        &mut self,
    ) -> &mut NonVisualConnectionShapeProperties {
        &mut self.non_visual_connection_shape_properties
    }

    #[inline]
    #[deprecated(
        since = "3.0.0",
        note = "Use non_visual_connection_shape_properties_mut()"
    )]
    pub fn get_non_visual_connection_shape_properties_mut(
        &mut self,
    ) -> &mut NonVisualConnectionShapeProperties {
        self.non_visual_connection_shape_properties_mut()
    }

    #[inline]
    pub fn set_non_visual_connection_shape_properties(
        &mut self,
        value: NonVisualConnectionShapeProperties,
    ) {
        self.non_visual_connection_shape_properties = value;
    }

    #[inline]
    #[must_use]
    pub fn shape_properties(&self) -> &ShapeProperties {
        &self.shape_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shape_properties()")]
    pub fn get_shape_properties(&self) -> &ShapeProperties {
        self.shape_properties()
    }

    #[inline]
    pub fn shape_properties_mut(&mut self) -> &mut ShapeProperties {
        &mut self.shape_properties
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use shape_properties_mut()")]
    pub fn get_shape_properties_mut(&mut self) -> &mut ShapeProperties {
        self.shape_properties_mut()
    }

    #[inline]
    pub fn set_shape_properties(&mut self, value: ShapeProperties) {
        self.shape_properties = value;
    }

    #[inline]
    #[must_use]
    pub fn shape_style(&self) -> &ShapeStyle {
        &self.shape_style
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shape_style()")]
    pub fn get_shape_style(&self) -> &ShapeStyle {
        self.shape_style()
    }

    #[inline]
    pub fn shape_style_mut(&mut self) -> &mut ShapeStyle {
        self.has_style = true;
        &mut self.shape_style
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use stretch_mut()")]
    pub fn get_shape_style_mut(&mut self) -> &mut ShapeStyle {
        self.shape_style_mut()
    }

    #[inline]
    pub fn set_shape_style(&mut self, value: ShapeStyle) {
        self.has_style = true;
        self.shape_style = value;
    }

    /// The macro run when the object is clicked (`macro`).
    #[inline]
    #[must_use]
    pub fn get_macro(&self) -> &str {
        self.r#macro.as_deref().unwrap_or("")
    }

    #[inline]
    pub fn set_macro<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.r#macro = Some(value.into().into_boxed_str());
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        drawing_relationships: Option<&RawRelationships>,
    ) {
        // As written (escaped): the writer escapes it again.
        self.r#macro = crate::reader::driver::get_attribute(e, b"macro").map(|v| {
            quick_xml::escape::unescape(&v)
                .map_or_else(|_| v.clone(), std::borrow::Cow::into_owned)
                .into_boxed_str()
        });
        self.read = true;
        self.unknown.read_attributes(e, &[b"macro"]);
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                match e.name().into_inner() {
                    b"xdr:nvCxnSpPr" => {
                        self.non_visual_connection_shape_properties
                            .set_attributes(reader, e);
                        }
                    b"xdr:spPr" => {
                        self.shape_properties.set_attributes(reader, e, drawing_relationships);
                    }
                    b"xdr:style" => {
                        self.has_style = true;
                        self.shape_style.set_attributes(reader, e);
                    }
                    _ => (),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"xdr:cxnSp" {
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "xdr:cxnSp")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // xdr:cxnSp
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if !self.read || self.r#macro.is_some() {
            attributes.push(("macro", self.r#macro.as_deref().unwrap_or("")).into());
        }
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "xdr:cxnSp", attributes, false);

        // xdr:nvCxnSpPr
        self.non_visual_connection_shape_properties.write_to(writer);

        // xdr:spPr
        self.shape_properties.write_to(writer, rels);

        // xdr:style
        if !self.read || self.has_style {
            self.shape_style.write_to(writer);
        }

        write_end_tag(writer, "xdr:cxnSp");
    }
}
