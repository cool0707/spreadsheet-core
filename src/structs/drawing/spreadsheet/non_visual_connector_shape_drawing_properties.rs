// xdr:cNvCxnSpPr
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::super::{
    EndConnection,
    StartConnection,
};
use crate::{
    reader::driver::xml_read_loop,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct NonVisualConnectorShapeDrawingProperties {
    start_connection: Option<Box<StartConnection>>,
    end_connection:   Option<Box<EndConnection>>,
    /// What it has that is not read (`a:cxnSpLocks`, `a:extLst`).
    unknown:          crate::tree::Unknown,
}

const ORDER: [&str; 4] = ["a:cxnSpLocks", "a:stCxn", "a:endCxn", "a:extLst"];

impl NonVisualConnectorShapeDrawingProperties {
    #[inline]
    #[must_use]
    pub fn start_connection(&self) -> Option<&StartConnection> {
        self.start_connection.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use start_connection()")]
    pub fn get_start_connection(&self) -> Option<&StartConnection> {
        self.start_connection()
    }

    #[inline]
    pub fn set_start_connection(&mut self, value: StartConnection) {
        self.start_connection = Some(Box::new(value));
    }

    #[inline]
    pub fn remove_start_connection(&mut self) {
        self.start_connection = None;
    }

    #[inline]
    #[must_use]
    pub fn end_connection(&self) -> Option<&EndConnection> {
        self.end_connection.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use end_connection()")]
    pub fn get_end_connection(&self) -> Option<&EndConnection> {
        self.end_connection()
    }

    #[inline]
    pub fn set_end_connection(&mut self, value: EndConnection) {
        self.end_connection = Some(Box::new(value));
    }

    #[inline]
    pub fn remove_end_connection(&mut self) {
        self.end_connection = None;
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
                unknown.keep(reader, e, false);
            },
            Event::Empty(ref e) => {
                unknown.seen(e);
                match e.name().into_inner() {
                    b"a:stCxn" => {
                        let mut connection_type = StartConnection::default();
                        connection_type.set_attributes(reader, e);
                        self.set_start_connection(connection_type);
                    }
                    b"a:endCxn" => {
                        let mut connection_type = EndConnection::default();
                        connection_type.set_attributes(reader, e);
                        self.set_end_connection(connection_type);
                    }
                    _ => unknown.keep(reader, e, true),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"xdr:cNvCxnSpPr" {
                    unknown.finish_into(&mut self.unknown);
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "xdr:cNvCxnSpPr")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // xdr:cNvCxnSpPr
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        self.unknown.write_attributes(&mut attributes);
        let empty = self.start_connection.is_none()
            && self.end_connection.is_none()
            && self.unknown.children().next().is_none();
        write_start_tag(writer, "xdr:cNvCxnSpPr", attributes, empty);
        if empty {
            return;
        }
        let mut unknown = self.unknown.ordered(&ORDER);

        // a:stCxn
        if let Some(v) = &self.start_connection {
            unknown.before(writer, "a:stCxn");
            v.write_to(writer);
        }

        // a:endCxn
        if let Some(v) = &self.end_connection {
            unknown.before(writer, "a:endCxn");
            v.write_to(writer);
        }
        unknown.finish(writer);
        write_end_tag(writer, "xdr:cNvCxnSpPr");
    }
}
