// mruColors
use std::io::Cursor;

use quick_xml::Writer;

use super::Color;
use crate::writer::driver::{
        write_end_tag,
        write_start_tag,
    };

#[derive(Clone, Default, Debug)]
pub(crate) struct MruColors {
    color: Vec<Color>,
}

impl MruColors {
    #[inline]
    pub(crate) fn color(&self) -> &[Color] {
        &self.color
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        if !self.color.is_empty() {
            // mruColors
            write_start_tag(writer, "mruColors", vec![], false);

            // color
            for color in &self.color {
                color.write_to_color(writer);
            }

            write_end_tag(writer, "mruColors");
        }
    }
}
