// fronts
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use crate::{
    reader::driver::xml_read_loop,
    structs::{
        Font,
        Style,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub(crate) struct Fonts {
    font: Vec<Font>,
}

impl Fonts {
    #[inline]
    pub(crate) fn font(&self) -> &[Font] {
        &self.font
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) fn font_mut(&mut self) -> &mut Vec<Font> {
        &mut self.font
    }

    #[inline]
    #[allow(dead_code)]
    #[deprecated(since = "3.0.0", note = "Use font_mut()")]
    pub(crate) fn get_font_mut(&mut self) -> &mut Vec<Font> {
        self.font_mut()
    }

    #[inline]
    pub(crate) fn set_font(&mut self, value: Font) -> &mut Self {
        self.font.push(value);
        self
    }

    pub(crate) fn set_style(&mut self, style: &Style) -> u32 {
        match style.font() {
            Some(v) => {
                if let Some(id) = self.font.iter().position(|x| x == v) {
                    return u32::try_from(id).unwrap_or(u32::MAX);
                }
                let id = u32::try_from(self.font.len()).unwrap_or(u32::MAX);
                self.set_font(v.clone());
                id
            }
            None => 0,
        }
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
    ) {
        xml_read_loop!(
            reader,
            Event::Empty(ref e) => {
                if e.name().into_inner() == b"font" {
                    let obj = Font::default();
                    self.set_font(obj);
                }
            },
            Event::Start(ref e) => {
                if e.name().into_inner() == b"font" {
                    let mut obj = Font::default();
                    obj.set_attributes(reader, e);
                    self.set_font(obj);
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"fonts" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "fonts")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        if !self.font.is_empty() {
            // fonts
            write_start_tag(
                writer,
                "fonts",
                vec![
                    ("count", &self.font.len().to_string()).into(),
                    ("x14ac:knownFonts", "1").into(),
                ],
                false,
            );

            // font
            for font in &self.font {
                font.write_to_font(writer);
            }

            write_end_tag(writer, "fonts");
        }
    }
}
