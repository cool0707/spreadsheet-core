// a:glow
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
    super::super::Int64Value,
    EffectColor,
    PresetColor,
    RgbColorModelHex,
    SchemeColor,
};
use crate::{
    reader::driver::{
        get_attribute,
        xml_read_loop,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Glow {
    radius:              Int64Value,
    preset_color:        Option<Box<PresetColor>>,
    scheme_color:        Option<Box<SchemeColor>>,
    rgb_color_model_hex: Option<Box<RgbColorModelHex>>,
    /// The attributes and colors (`a:sysClr`, …) the struct does not
    /// model, as read.
    unknown:             crate::tree::Unknown,
}

impl Glow {
    #[inline]
    #[must_use]
    pub fn radius(&self) -> i64 {
        self.radius.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use radius()")]
    pub fn get_radius(&self) -> i64 {
        self.radius()
    }

    #[inline]
    pub fn set_radius(&mut self, value: i64) -> &mut Glow {
        self.radius.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn scheme_color(&self) -> Option<&SchemeColor> {
        self.scheme_color.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use scheme_color()")]
    pub fn get_scheme_color(&self) -> Option<&SchemeColor> {
        self.scheme_color()
    }

    #[inline]
    pub fn set_scheme_color(&mut self, value: SchemeColor) {
        self.scheme_color = Some(Box::new(value));
    }

    #[inline]
    #[must_use]
    pub fn preset_color(&self) -> Option<&PresetColor> {
        self.preset_color.as_deref()
    }

    #[inline]
    pub fn set_preset_color(&mut self, value: PresetColor) {
        self.preset_color = Some(Box::new(value));
    }

    #[inline]
    #[must_use]
    pub fn rgb_color_model_hex(&self) -> Option<&RgbColorModelHex> {
        self.rgb_color_model_hex.as_deref()
    }

    #[inline]
    pub fn set_rgb_color_model_hex(&mut self, value: RgbColorModelHex) {
        self.rgb_color_model_hex = Some(Box::new(value));
    }

    /// Its color, to change it.
    pub(crate) fn color_mut(&mut self) -> EffectColor<'_> {
        EffectColor {
            preset:  &mut self.preset_color,
            scheme:  &mut self.scheme_color,
            rgb:     &mut self.rgb_color_model_hex,
            unknown: &mut self.unknown,
        }
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flag: bool,
    ) {
        if let Some(v) = get_attribute(e, b"rad") {
            self.radius.set_value_string(v);
        }
        self.unknown.read_attributes(e, &[b"rad"]);
        if empty_flag {
            return;
        }

        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let is_empty = matches!(n, Event::Empty(_));
                unknown.seen(e);
                // (Its color: the first one.)
                let colored = self.preset_color.is_some()
                    || self.scheme_color.is_some()
                    || self.rgb_color_model_hex.is_some();
                match e.name().into_inner() {
                    b"a:prstClr" if !colored => {
                        let mut obj = PresetColor::default();
                        obj.set_attributes(reader, e, is_empty);
                        self.set_preset_color(obj);
                    }
                    b"a:schemeClr" if !colored => {
                        let mut obj = SchemeColor::default();
                        obj.set_attributes(reader, e, is_empty);
                        self.set_scheme_color(obj);
                    }
                    b"a:srgbClr" if !colored => {
                        let mut obj = RgbColorModelHex::default();
                        obj.set_attributes(reader, e, is_empty);
                        self.set_rgb_color_model_hex(obj);
                    }
                    _ => unknown.keep(reader, e, is_empty),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"a:glow" {
                    unknown.finish_into(&mut self.unknown);
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:glow")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // a:glow
        let rad = self.radius.value_string();
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.radius.has_value() {
            attributes.push(("rad", &rad).into());
        }
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "a:glow", attributes, false);
        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // a:prstClr
        if let Some(v) = &self.preset_color {
            v.write_to(writer);
            unknown.after(writer, "a:prstClr");
        }

        // a:schemeClr
        if let Some(v) = &self.scheme_color {
            v.write_to(writer);
            unknown.after(writer, "a:schemeClr");
        }

        // a:srgbClr
        if let Some(v) = &self.rgb_color_model_hex {
            v.write_to(writer);
            unknown.after(writer, "a:srgbClr");
        }
        unknown.finish(writer);

        write_end_tag(writer, "a:glow");
    }
}
