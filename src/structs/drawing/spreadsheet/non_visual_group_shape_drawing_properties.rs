// xdr:cNvGrpSpPr
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::super::GroupShapeLocks;
use crate::{
    reader::driver::xml_read_loop,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct NonVisualGroupShapeDrawingProperties {
    group_shape_locks: Option<GroupShapeLocks>,
    /// What it has that is not read (`a:extLst`).
    unknown:           crate::tree::Unknown,
}

impl NonVisualGroupShapeDrawingProperties {
    #[inline]
    #[must_use]
    pub fn group_shape_locks(&self) -> Option<&GroupShapeLocks> {
        self.group_shape_locks.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use group_shape_locks()")]
    pub fn get_group_shape_locks(&self) -> Option<&GroupShapeLocks> {
        self.group_shape_locks()
    }

    #[inline]
    pub fn group_shape_locks_mut(&mut self) -> Option<&mut GroupShapeLocks> {
        self.group_shape_locks.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use group_shape_locks_mut()")]
    pub fn get_group_shape_locks_mut(&mut self) -> Option<&mut GroupShapeLocks> {
        self.group_shape_locks_mut()
    }

    #[inline]
    pub fn set_group_shape_locks(&mut self, value: GroupShapeLocks) -> &mut Self {
        self.group_shape_locks = Some(value);
        self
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
                if e.name().into_inner() == b"a:grpSpLocks" {
                    let mut obj = GroupShapeLocks::default();
                    obj.set_attributes(reader, e);
                    self.set_group_shape_locks(obj);
                } else {
                    unknown.keep(reader, e, true);
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"xdr:cNvGrpSpPr" {
                    unknown.finish_into(&mut self.unknown);
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "xdr:cNvGrpSpPr")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        let is_empty = self.group_shape_locks.is_none() && self.unknown.children().next().is_none();
        // xdr:cNvGrpSpPr
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "xdr:cNvGrpSpPr", attributes, is_empty);
        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // a:grpSpLocks
        if let Some(v) = &self.group_shape_locks {
            v.write_to(writer);
        }
        unknown.after(writer, "a:grpSpLocks");
        unknown.finish(writer);

        if !is_empty {
            write_end_tag(writer, "xdr:cNvGrpSpPr");
        }
    }
}
