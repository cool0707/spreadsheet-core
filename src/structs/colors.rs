// colors
use std::io::Cursor;

use quick_xml::Writer;

use super::MruColors;
use crate::writer::driver::{
        write_end_tag,
        write_start_tag,
    };

#[derive(Clone, Default, Debug)]
pub(crate) struct Colors {
    mru_colors: MruColors,
}

impl Colors {
    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        if self.mru_colors.color().is_empty() {
            return;
        }
        // colors
        write_start_tag(writer, "colors", vec![], false);

        // mruColors
        self.mru_colors.write_to(writer);

        write_end_tag(writer, "colors");
    }
}
