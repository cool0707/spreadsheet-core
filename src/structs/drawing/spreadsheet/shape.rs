// xdr:sp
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
    NonVisualShapeProperties,
    ShapeProperties,
    ShapeStyle,
    TextBody,
};
use crate::{
    reader::driver::{
        get_attribute,
        xml_read_loop,
    },
    structs::{
        StringValue,
        raw::RawRelationships,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Shape {
    anchor:                      Anchor,
    non_visual_shape_properties: NonVisualShapeProperties,
    shape_properties:            ShapeProperties,
    shape_style:                 Option<Box<ShapeStyle>>,
    text_body:                   Option<Box<TextBody>>,
    r#macro:                     StringValue,
    /// The cell (or name) its text is that of: `textlink`.
    text_link:                   Option<Box<str>>,
    /// Whether its text is locked with the sheet: `fLocksText` (default
    /// true).
    locks_text:                  Option<bool>,
    /// Read from a file: the attributes it did not have are not written
    /// (a new one is written with `macro=""` and `textlink=""`, as Excel
    /// does).
    read:                        bool,
    /// Other attributes (`fPublished`).
    unknown:                     crate::tree::Unknown,
}

/// An attribute's value as the model has it (the reader gives it escaped).
fn unescaped(value: String) -> Box<str> {
    match quick_xml::escape::unescape(&value) {
        Ok(std::borrow::Cow::Owned(v)) => v.into_boxed_str(),
        _ => value.into_boxed_str(),
    }
}

impl Shape {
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
    pub fn non_visual_shape_properties(&self) -> &NonVisualShapeProperties {
        &self.non_visual_shape_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use non_visual_shape_properties()")]
    pub fn get_non_visual_shape_properties(&self) -> &NonVisualShapeProperties {
        self.non_visual_shape_properties()
    }

    pub fn non_visual_shape_properties_mut(&mut self) -> &mut NonVisualShapeProperties {
        &mut self.non_visual_shape_properties
    }

    #[deprecated(since = "3.0.0", note = "Use non_visual_shape_properties_mut()")]
    pub fn get_non_visual_shape_properties_mut(&mut self) -> &mut NonVisualShapeProperties {
        self.non_visual_shape_properties_mut()
    }

    #[inline]
    pub fn set_non_visual_shape_properties(&mut self, value: NonVisualShapeProperties) {
        self.non_visual_shape_properties = value;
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

    #[must_use]
    pub fn shape_style(&self) -> Option<&ShapeStyle> {
        self.shape_style.as_deref()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shape_style()")]
    pub fn get_shape_style(&self) -> Option<&ShapeStyle> {
        self.shape_style()
    }

    #[inline]
    pub fn shape_style_mut(&mut self) -> Option<&mut ShapeStyle> {
        self.shape_style.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use shape_style_mut()")]
    pub fn get_shape_style_mut(&mut self) -> Option<&mut ShapeStyle> {
        self.shape_style_mut()
    }

    #[inline]
    pub fn set_shape_style(&mut self, value: ShapeStyle) {
        self.shape_style = Some(Box::new(value));
    }

    #[inline]
    #[must_use]
    pub fn text_body(&self) -> Option<&TextBody> {
        self.text_body.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use text_body()")]
    pub fn get_text_body(&self) -> Option<&TextBody> {
        self.text_body()
    }

    #[inline]
    pub fn text_body_mut(&mut self) -> Option<&mut TextBody> {
        self.text_body.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use text_body_mut()")]
    pub fn get_text_body_mut(&mut self) -> Option<&mut TextBody> {
        self.text_body_mut()
    }

    #[inline]
    pub fn set_text_body(&mut self, value: TextBody) {
        self.text_body = Some(Box::new(value));
    }

    #[inline]
    #[must_use]
    pub fn get_macro(&self) -> &str {
        self.r#macro.value_str()
    }

    #[inline]
    pub fn set_macro<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.r#macro.set_value(value);
        self
    }

    /// The cell (or name) its text is that of (`Sheet1!$A$1`).
    #[inline]
    #[must_use]
    pub fn text_link(&self) -> Option<&str> {
        self.text_link.as_deref()
    }

    #[inline]
    pub fn set_text_link<S: Into<String>>(&mut self, value: Option<S>) -> &mut Self {
        self.text_link = value.map(|v| v.into().into_boxed_str());
        self
    }

    /// Whether its text is locked with the sheet (`None`: as by default,
    /// locked).
    #[inline]
    #[must_use]
    pub fn locks_text(&self) -> Option<bool> {
        self.locks_text
    }

    #[inline]
    pub fn set_locks_text(&mut self, value: Option<bool>) -> &mut Self {
        self.locks_text = value;
        self
    }

    /// The attributes it has that are not read.
    #[inline]
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    #[inline]
    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        drawing_relationships: Option<&RawRelationships>,
    ) {
        self.read = true;
        if let Some(v) = get_attribute(e, b"macro") {
            self.r#macro.set_value_string(unescaped(v));
        }
        self.text_link = get_attribute(e, b"textlink").map(unescaped);
        self.locks_text =
            get_attribute(e, b"fLocksText").map(|v| matches!(v.as_str(), "1" | "true"));
        self.unknown
            .read_attributes(e, &[b"macro", b"textlink", b"fLocksText"]);

        xml_read_loop!(
            reader,
                Event::Start(ref e) => {
                    match e.name().into_inner() {
                        b"xdr:nvSpPr" => {
                            self.non_visual_shape_properties.set_attributes(reader, e);
                        }
                        b"xdr:spPr" => {
                            self.shape_properties.set_attributes(reader, e, drawing_relationships);
                        }
                        b"xdr:style" => {
                            let mut obj = ShapeStyle::default();
                            obj.set_attributes(reader, e);
                            self.set_shape_style(obj);
                        }
                        b"xdr:txBody" => {
                            let mut obj = TextBody::default();
                            obj.set_attributes(reader, e);
                            self.set_text_body(obj);
                        }
                        _ => (),
                    }
                },
                Event::End(ref e) => {
                    if e.name().into_inner() == b"xdr:sp" {
                        return;
                    }
                },
                Event::Eof => panic!("Error: Could not find {} end element", "xdr:sp")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
        ole_id: usize,
    ) {
        // xdr:sp
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if !self.read || self.r#macro.has_value() {
            attributes.push(("macro", self.r#macro.value_str()).into());
        }
        if !self.read || self.text_link.is_some() {
            attributes.push(("textlink", self.text_link.as_deref().unwrap_or("")).into());
        }
        if let Some(v) = self.locks_text {
            attributes.push(("fLocksText", if v { "1" } else { "0" }).into());
        }
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "xdr:sp", attributes, false);

        // xdr:nvSpPr
        self.non_visual_shape_properties.write_to(writer, ole_id);

        // xdr:spPr
        self.shape_properties.write_to(writer, rels);

        // xdr:style
        if let Some(v) = &self.shape_style {
            v.write_to(writer);
        }

        // xdr:txBody
        if let Some(v) = &self.text_body {
            v.write_to(writer);
        }

        write_end_tag(writer, "xdr:sp");
    }
}
