// oleObjects
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::OleObject;
use crate::{
    reader::driver::xml_read_loop,
    structs::Relationships,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct OleObjects {
    ole_object: Vec<OleObject>,
}

impl OleObjects {
    #[inline]
    #[must_use]
    pub fn ole_object(&self) -> &[OleObject] {
        &self.ole_object
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use ole_object()")]
    pub fn get_ole_object(&self) -> &[OleObject] {
        self.ole_object()
    }

    #[inline]
    pub fn ole_object_mut(&mut self) -> &mut Vec<OleObject> {
        &mut self.ole_object
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use ole_object_mut()")]
    pub fn get_ole_object_mut(&mut self) -> &mut Vec<OleObject> {
        self.ole_object_mut()
    }

    #[inline]
    pub fn set_ole_object(&mut self, value: OleObject) -> &mut Self {
        self.ole_object.push(value);
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
        relationships: &Relationships<'_>,
    ) {
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                if e.name().into_inner() == b"mc:AlternateContent" {
                    let mut obj = OleObject::default();
                    obj.set_attributes(reader, e, relationships);
                    self.set_ole_object(obj);
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"oleObjects" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "oleObjects")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
        embedded: &[Option<(&str, String)>],
        numbers: &[usize],
    ) {
        if !self.ole_object.is_empty() {
            // oleObjects
            write_start_tag(writer, "oleObjects", vec![], false);

            // mc:AlternateContent
            for (n, obj) in self.ole_object.iter().enumerate() {
                // What is embedded, and the picture shown in its place.
                let object = embedded
                    .get(n)
                    .and_then(Option::as_ref)
                    .map(|(rel_type, target)| rels.add(rel_type, target))
                    .unwrap_or_default();
                let image = obj.embedded_object_properties().image().rid(rels);
                obj.write_to(writer, &object, &image, numbers.get(n).copied().unwrap_or(1025 + n));
            }

            write_end_tag(writer, "oleObjects");
        }
    }
}
