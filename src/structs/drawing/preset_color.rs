// a:prstClr
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::alpha::Alpha;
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
pub struct PresetColor {
    val:     Box<str>,
    alpha:   Option<Alpha>,
    /// The attributes and transforms the struct does not model, as read.
    unknown: crate::tree::Unknown,
}

impl PresetColor {
    #[inline]
    #[must_use]
    pub fn val(&self) -> &str {
        &self.val
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use val()")]
    pub fn get_val(&self) -> &str {
        self.val()
    }

    #[inline]
    pub fn set_val<S: Into<String>>(&mut self, value: S) {
        self.val = value.into().into_boxed_str();
    }

    #[inline]
    #[must_use]
    pub fn alpha(&self) -> Option<&Alpha> {
        self.alpha.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use alpha()")]
    pub fn get_alpha(&self) -> Option<&Alpha> {
        self.alpha()
    }

    #[inline]
    pub fn alpha_mut(&mut self) -> Option<&mut Alpha> {
        self.alpha.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use alpha_mut()")]
    pub fn get_alpha_mut(&mut self) -> Option<&mut Alpha> {
        self.alpha_mut()
    }

    #[inline]
    pub fn set_alpha(&mut self, value: Alpha) {
        self.alpha = Some(value);
    }

    /// The alpha set (`None`: taken away), written after the other
    /// transforms.
    pub(crate) fn set_alpha_last(&mut self, alpha: Option<&str>) {
        self.unknown.remove_children("a:alpha");
        self.unknown.replace_after("a:alpha", None);
        self.alpha = alpha.map(|v| {
            let mut a = Alpha::default();
            a.set_val(v);
            a
        });
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flag: bool,
    ) {
        self.set_val(get_attribute(e, b"val").unwrap_or_default());
        self.unknown.read_attributes(e, &[b"val"]);
        if empty_flag {
            return;
        }

        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let is_empty = matches!(n, Event::Empty(_));
                unknown.seen(e);
                if e.name().into_inner() == b"a:alpha" && is_empty && self.alpha.is_none() {
                    let mut alpha = Alpha::default();
                    alpha.set_attributes(reader, e);
                    self.set_alpha(alpha);
                } else {
                    unknown.keep(reader, e, is_empty);
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"a:prstClr" {
                    unknown.finish_into(&mut self.unknown);
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:prstClr")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // a:prstClr
        let mut attributes: crate::structs::AttrCollection = vec![("val", &*self.val).into()];
        self.unknown.write_attributes(&mut attributes);
        let empty = self.alpha.is_none() && self.unknown.children().next().is_none();
        write_start_tag(writer, "a:prstClr", attributes, empty);
        if empty {
            return;
        }
        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // a:alpha
        if let Some(v) = &self.alpha {
            v.write_to(writer);
            unknown.after(writer, "a:alpha");
        }
        unknown.finish(writer);

        write_end_tag(writer, "a:prstClr");
    }
}
