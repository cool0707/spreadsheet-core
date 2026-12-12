// a:blip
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
    helper::const_str::{
        DRAWING_MAIN_NS,
        REL_OFC_NS,
    },
    reader::driver::{
        get_attribute,
        xml_read_loop,
    },
    structs::{
        MediaObject,
        Relationships,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Blip {
    image:   MediaObject,
    cstate:  Box<str>,
    /// Its effects (`a:alphaModFix`, `a:grayscl`, `a:lum`, …) and
    /// extensions (`a14:imgProps`, `a14:useLocalDpi`), as read.
    unknown: crate::tree::Unknown,
    /// Read from a file: its children are those kept. (A new one is
    /// written with `a14:useLocalDpi`, as Excel does.)
    read:    bool,
}

impl Blip {
    #[inline]
    #[must_use]
    pub fn image(&self) -> &MediaObject {
        &self.image
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use image()")]
    pub fn get_image(&self) -> &MediaObject {
        self.image()
    }

    #[inline]
    pub fn image_mut(&mut self) -> &mut MediaObject {
        &mut self.image
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_mut()")]
    pub fn get_image_mut(&mut self) -> &mut MediaObject {
        self.image_mut()
    }

    #[inline]
    pub fn set_image(&mut self, value: MediaObject) -> &mut Self {
        self.image = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn cstate(&self) -> &str {
        &self.cstate
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cstate()")]
    pub fn get_cstate(&self) -> &str {
        self.cstate()
    }

    #[inline]
    pub fn set_cstate<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cstate = value.into().into_boxed_str();
        self
    }

    /// Its effects and extensions, as read.
    #[inline]
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    #[inline]
    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    /// Written with what it keeps only, as one read is (not with the
    /// `a14:useLocalDpi` of a new one).
    pub(crate) fn set_plain(&mut self) -> &mut Self {
        self.read = true;
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        drawing_relationships: &Relationships<'_>,
        empty_flag: bool,
    ) {
        if let Some(v) = get_attribute(e, b"cstate") {
            self.set_cstate(v);
        }
        self.read = true;
        self.unknown
            .read_attributes(e, &[b"cstate", b"r:embed", b"r:link"]);

        let picture_id = get_attribute(e, b"r:embed").unwrap();
        if let Some(related) = drawing_relationships.related(&picture_id) {
            self.image_mut().set_image_name(related.file_name());
            self.image_mut().set_image_data(related.data);
        }

        if empty_flag {
            return;
        }

        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                unknown.seen(e);
                unknown.keep(reader, e, false);
            },
            Event::Empty(ref e) => {
                unknown.seen(e);
                unknown.keep(reader, e, true);
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"a:blip" {
                    unknown.finish_into(&mut self.unknown);
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:blip")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // a:blip
        let r_id_str = self.image.rid(rels);
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        attributes.push(("xmlns:r", REL_OFC_NS).into());
        attributes.push(("r:embed", &r_id_str).into());
        if !&self.cstate.is_empty() {
            attributes.push(("cstate", &self.cstate).into());
        }
        self.unknown.write_attributes(&mut attributes);
        if self.read {
            let empty = self.unknown.children().next().is_none();
            write_start_tag(writer, "a:blip", attributes, empty);
            if !empty {
                for tree in self.unknown.children() {
                    crate::tree::write_tree(tree, writer);
                }
                write_end_tag(writer, "a:blip");
            }
            return;
        }
        write_start_tag(writer, "a:blip", attributes, false);

        // a:extLst
        write_start_tag(writer, "a:extLst", vec![], false);

        // a:ext
        write_start_tag(
            writer,
            "a:ext",
            vec![("uri", "{28A0092B-C50C-407E-A947-70E740481C1C}").into()],
            false,
        );

        // a14:useLocalDpi
        write_start_tag(
            writer,
            "a14:useLocalDpi",
            vec![("xmlns:a14", DRAWING_MAIN_NS).into(), ("val", "0").into()],
            true,
        );
        write_end_tag(writer, "a:ext");
        write_end_tag(writer, "a:extLst");
        write_end_tag(writer, "a:blip");
    }
}
