// xdr:grpSpPr
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::super::Transform2D;
use crate::{
    reader::driver::xml_read_loop,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct GroupShapeProperties {
    transform2d: Option<Transform2D>,
    /// What it has that is not read: fills, effects, `a:scene3d`,
    /// `a:extLst`, `bwMode`.
    unknown:     crate::tree::Unknown,
}

impl GroupShapeProperties {
    #[inline]
    #[must_use]
    pub fn transform2d(&self) -> Option<&Transform2D> {
        self.transform2d.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use transform2d()")]
    pub fn get_transform2d(&self) -> Option<&Transform2D> {
        self.transform2d()
    }

    #[inline]
    pub fn transform2d_mut(&mut self) -> Option<&mut Transform2D> {
        self.transform2d.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use transform2d_mut()")]
    pub fn get_transform2d_mut(&mut self) -> Option<&mut Transform2D> {
        self.transform2d_mut()
    }

    #[inline]
    pub fn set_transform2d(&mut self, value: Transform2D) -> &mut Self {
        self.transform2d = Some(value);
        self
    }

    /// What it has that is not read.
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
        empty: bool,
    ) {
        self.unknown.read_attributes(e, &[]);
        if empty {
            return;
        }
        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                unknown.seen(e);
                if e.name().0 == b"a:xfrm" {
                    let mut obj = Transform2D::default();
                    obj.set_attributes(reader, e);
                    self.set_transform2d(obj);
                } else {
                    unknown.keep(reader, e, false);
                }
            },
            Event::Empty(ref e) => {
                unknown.seen(e);
                unknown.keep(reader, e, true);
            },
            Event::End(ref e) => {
                if e.name().0 == b"xdr:grpSpPr" {
                    unknown.finish_into(&mut self.unknown);
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "xdr:grpSpPr")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // xdr:grpSpPr
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "xdr:grpSpPr", attributes, false);
        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // a:xfrm
        if let Some(v) = &self.transform2d {
            v.write_to(writer);
        }
        unknown.after(writer, "a:xfrm");
        unknown.finish(writer);

        write_end_tag(writer, "xdr:grpSpPr");
    }
}
