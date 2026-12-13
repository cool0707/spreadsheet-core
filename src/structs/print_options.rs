use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use super::BooleanValue;
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
    },
    writer::driver::write_start_tag,
};

#[derive(Clone, Default, Debug)]
pub struct PrintOptions {
    horizontal_centered: BooleanValue,
    vertical_centered:   BooleanValue,
    headings:            BooleanValue,
    grid_lines:          BooleanValue,
    grid_lines_set:      BooleanValue,
}

impl PrintOptions {
    #[inline]
    #[must_use]
    pub fn horizontal_centered(&self) -> bool {
        self.horizontal_centered.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use horizontal_centered()")]
    pub fn get_horizontal_centered(&self) -> bool {
        self.horizontal_centered()
    }

    #[inline]
    pub fn set_horizontal_centered(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it: one read from a file is kept.)
        if value {
            self.horizontal_centered.set_value(value);
        } else {
            self.horizontal_centered.remove_value();
        }
        self
    }

    #[inline]
    #[must_use]
    pub fn vertical_centered(&self) -> bool {
        self.vertical_centered.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use vertical_centered()")]
    pub fn get_vertical_centered(&self) -> bool {
        self.vertical_centered()
    }

    #[inline]
    pub fn set_vertical_centered(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it: one read from a file is kept.)
        if value {
            self.vertical_centered.set_value(value);
        } else {
            self.vertical_centered.remove_value();
        }
        self
    }

    /// Whether the row and column headings are printed.
    #[inline]
    #[must_use]
    pub fn headings(&self) -> bool {
        self.headings.value()
    }

    #[inline]
    pub fn set_headings(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it: one read from a file is kept.)
        if value {
            self.headings.set_value(value);
        } else {
            self.headings.remove_value();
        }
        self
    }

    /// Whether the gridlines are printed.
    #[inline]
    #[must_use]
    pub fn grid_lines(&self) -> bool {
        self.grid_lines.value()
    }

    #[inline]
    pub fn set_grid_lines(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it: one read from a file is kept.)
        if value {
            self.grid_lines.set_value(value);
        } else {
            self.grid_lines.remove_value();
        }
        self
    }

    /// The attributes it has (those set to their defaults are not kept: see the setters).
    fn attributes(&self) -> crate::structs::AttrCollection<'_> {
        let mut out: crate::structs::AttrCollection = Vec::new();
        for (name, value) in [
            ("horizontalCentered", &self.horizontal_centered),
            ("verticalCentered", &self.vertical_centered),
            ("headings", &self.headings),
            ("gridLines", &self.grid_lines),
            ("gridLinesSet", &self.grid_lines_set),
        ] {
            if value.has_value() {
                out.push((name, value.value_string()).into());
            }
        }
        out
    }

    #[inline]
    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        _reader: &mut Reader<R>,
        e: &BytesStart,
    ) {
        set_string_from_xml!(self, e, horizontal_centered, "horizontalCentered");
        set_string_from_xml!(self, e, vertical_centered, "verticalCentered");
        set_string_from_xml!(self, e, headings, "headings");
        set_string_from_xml!(self, e, grid_lines, "gridLines");
        set_string_from_xml!(self, e, grid_lines_set, "gridLinesSet");
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        let attributes = self.attributes();
        if !attributes.is_empty() {
            // printOptions
            write_start_tag(writer, "printOptions", attributes, true);
        }
    }
}
