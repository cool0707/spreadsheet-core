// a:reflection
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
    StringValue,
    reader::driver::{
        get_attribute,
        xml_read_loop,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

/// The attributes of `a:reflection`, in the order of the schema.
const ATTRIBUTES: [&str; 14] = [
    "blurRad",
    "stA",
    "stPos",
    "endA",
    "endPos",
    "dist",
    "dir",
    "fadeDir",
    "sx",
    "sy",
    "kx",
    "ky",
    "algn",
    "rotWithShape",
];

#[derive(Clone, Default, Debug)]
pub struct Reflection {
    /// The values of [`ATTRIBUTES`], as written.
    values:  [StringValue; 14],
    /// What else it has, as read.
    unknown: crate::tree::Unknown,
}

/// The getter and the setter of the attribute at a place of [`ATTRIBUTES`].
macro_rules! attribute {
    ($get:ident, $set:ident, $at:expr) => {
        #[inline]
        #[must_use]
        pub fn $get(&self) -> Option<&str> {
            self.values[$at].value()
        }

        #[inline]
        pub fn $set<S: Into<String>>(&mut self, value: S) -> &mut Self {
            self.values[$at].set_value(value);
            self
        }
    };
}

impl Reflection {
    attribute!(blur_radius, set_blur_radius, 0);

    attribute!(start_opacity, set_start_opacity, 1);

    attribute!(start_position, set_start_position, 2);

    attribute!(end_opacity, set_end_opacity, 3);

    attribute!(end_position, set_end_position, 4);

    attribute!(distance, set_distance, 5);

    attribute!(direction, set_direction, 6);

    attribute!(fade_direction, set_fade_direction, 7);

    attribute!(horizontal_ratio, set_horizontal_ratio, 8);

    attribute!(vertical_ratio, set_vertical_ratio, 9);

    attribute!(horizontal_skew, set_horizontal_skew, 10);

    attribute!(vertical_skew, set_vertical_skew, 11);

    attribute!(alignment, set_alignment, 12);

    attribute!(rotate_with_shape, set_rotate_with_shape, 13);

    /// What it has that the struct does not model, as read.
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flag: bool,
    ) {
        for (value, name) in self.values.iter_mut().zip(ATTRIBUTES) {
            if let Some(v) = get_attribute(e, name.as_bytes()) {
                value.set_value(v);
            }
        }
        let known = ATTRIBUTES.map(str::as_bytes);
        self.unknown.read_attributes(e, &known);
        if empty_flag {
            return;
        }

        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                unknown.seen(e);
                unknown.keep(reader, e, matches!(n, Event::Empty(_)));
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"a:reflection" {
                    unknown.finish_into(&mut self.unknown);
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:reflection")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // a:reflection
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        for (value, name) in self.values.iter().zip(ATTRIBUTES) {
            if let Some(v) = value.value() {
                attributes.push((name, v).into());
            }
        }
        self.unknown.write_attributes(&mut attributes);
        let empty = self.unknown.children().next().is_none();
        write_start_tag(writer, "a:reflection", attributes, empty);
        if !empty {
            for tree in self.unknown.children() {
                crate::tree::write_tree(tree, writer);
            }
            write_end_tag(writer, "a:reflection");
        }
    }
}
