// xdr:blipFill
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
    super::BooleanValue,
    Blip,
    SourceRectangle,
    Stretch,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
        xml_read_loop,
    },
    structs::raw::RawRelationships,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct BlipFill {
    rotate_with_shape: BooleanValue,
    blip:              Blip,
    source_rectangle:  Option<Box<SourceRectangle>>,
    stretch:           Stretch,
    /// Read without `a:stretch` (with `a:tile`): written without it.
    no_stretch:        bool,
    /// The children and attributes not modelled (`a:tile`, `dpi`), as read.
    unknown:           crate::tree::Unknown,
}

impl BlipFill {
    #[inline]
    #[must_use]
    pub fn rotate_with_shape(&self) -> bool {
        self.rotate_with_shape.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use rotate_with_shape()")]
    pub fn get_rotate_with_shape(&self) -> bool {
        self.rotate_with_shape()
    }

    #[inline]
    pub fn set_rotate_with_shape(&mut self, value: bool) -> &mut BlipFill {
        self.rotate_with_shape.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn source_rectangle(&self) -> Option<&SourceRectangle> {
        self.source_rectangle.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use source_rectangle()")]
    pub fn get_source_rectangle(&self) -> Option<&SourceRectangle> {
        self.source_rectangle()
    }

    #[inline]
    pub fn source_rectangle_mut(&mut self) -> Option<&mut SourceRectangle> {
        self.source_rectangle.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use source_rectangle_mut()")]
    pub fn get_source_rectangle_mut(&mut self) -> Option<&mut SourceRectangle> {
        self.source_rectangle_mut()
    }

    #[inline]
    pub fn set_source_rectangle(&mut self, value: SourceRectangle) -> &mut BlipFill {
        self.source_rectangle = Some(Box::new(value));
        self
    }

    #[inline]
    #[must_use]
    pub fn blip(&self) -> &Blip {
        &self.blip
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use blip()")]
    pub fn get_blip(&self) -> &Blip {
        self.blip()
    }

    #[inline]
    pub fn blip_mut(&mut self) -> &mut Blip {
        &mut self.blip
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use blip_mut()")]
    pub fn get_blip_mut(&mut self) -> &mut Blip {
        self.blip_mut()
    }

    #[inline]
    pub fn set_blip(&mut self, value: Blip) -> &mut BlipFill {
        self.blip = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn stretch(&self) -> &Stretch {
        &self.stretch
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use stretch()")]
    pub fn get_stretch(&self) -> &Stretch {
        self.stretch()
    }

    #[inline]
    pub fn stretch_mut(&mut self) -> &mut Stretch {
        self.use_stretch();
        &mut self.stretch
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use stretch_mut()")]
    pub fn get_stretch_mut(&mut self) -> &mut Stretch {
        self.stretch_mut()
    }

    #[inline]
    pub fn set_stretch(&mut self, value: Stretch) -> &mut BlipFill {
        self.use_stretch();
        self.stretch = value;
        self
    }

    /// Stretched: not tiled any more.
    fn use_stretch(&mut self) {
        if self.no_stretch {
            self.no_stretch = false;
            self.unknown.remove_children("a:tile");
        }
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        drawing_relationships: Option<&RawRelationships>,
    ) {
        set_string_from_xml!(self, e, rotate_with_shape, "rotWithShape");
        self.unknown.read_attributes(e, &[b"rotWithShape"]);
        self.no_stretch = true;

        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let empty = matches!(n, Event::Empty(_));
                unknown.seen(e);
                match e.name().into_inner() {
                    b"a:blip" => {
                        self.blip
                            .set_attributes(reader, e, drawing_relationships.unwrap(), empty);
                    }
                    b"a:stretch" => {
                        self.no_stretch = false;
                        if !empty {
                            self.stretch.set_attributes(reader, e);
                        }
                    }
                    b"a:srcRect" => {
                        let mut source_rectangle = SourceRectangle::default();
                        source_rectangle.set_attributes(reader, e);
                        self.set_source_rectangle(source_rectangle);
                        if !empty {
                            reader.read_to_end_into(e.name(), &mut Vec::new()).ok();
                        }
                    }
                    _ => unknown.keep(reader, e, empty),
                }
            },
            Event::End(ref e) => {
                if matches!(e.name().into_inner(), b"xdr:blipFill" | b"blipFill") {
                    unknown.finish_into(&mut self.unknown);
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "blipFill")
        );
    }

    /// The children and attributes the struct does not model, as read.
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // xdr:blipFill
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.rotate_with_shape.has_value() {
            attributes.push(("rotWithShape", self.rotate_with_shape.value_string()).into());
        }
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "xdr:blipFill", attributes, false);
        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // a:blip
        self.blip.write_to(writer, rels);
        unknown.after(writer, "a:blip");

        // a:srcRect
        if let Some(v) = &self.source_rectangle {
            v.write_to(writer);
            unknown.after(writer, "a:srcRect");
        }

        // a:stretch
        if !self.no_stretch {
            self.stretch.write_to(writer);
            unknown.after(writer, "a:stretch");
        }
        unknown.finish(writer);

        write_end_tag(writer, "xdr:blipFill");
    }
}
