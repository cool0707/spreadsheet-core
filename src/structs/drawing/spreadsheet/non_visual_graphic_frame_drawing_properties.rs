// xdr:cNvGraphicFramePr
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
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct NonVisualGraphicFrameDrawingProperties {
    /// What it has, kept as read (`a:graphicFrameLocks`, `a:extLst`).
    unknown: crate::tree::Unknown,
}
impl NonVisualGraphicFrameDrawingProperties {
    /// What it has, kept as read (the locks of the frame...).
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
        empty_flg: bool,
    ) {
        self.unknown.read_attributes(e, &[]);
        if empty_flg {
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
                if matches!(e.name().into_inner(), b"xdr:cNvGraphicFramePr" | b"cNvGraphicFramePr") {
                    unknown.finish_into(&mut self.unknown);
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "xdr:cNvGraphicFramePr")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        let is_empty = self.unknown.children().next().is_none();
        // xdr:cNvGraphicFramePr
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "xdr:cNvGraphicFramePr", attributes, is_empty);
        if is_empty {
            return;
        }
        let mut unknown = self.unknown.writer();
        unknown.start(writer);
        unknown.finish(writer);
        write_end_tag(writer, "xdr:cNvGraphicFramePr");
    }
}
