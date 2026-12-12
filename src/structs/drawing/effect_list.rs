// a:effectLst
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::{
    Glow,
    OuterShadow,
    Reflection,
    SoftEdge,
};
use crate::{
    reader::driver::xml_read_loop,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct EffectList {
    glow:         Option<Box<Glow>>,
    outer_shadow: Option<Box<OuterShadow>>,
    reflection:   Option<Box<Reflection>>,
    soft_edge:    Option<Box<SoftEdge>>,
    /// The effects not modelled above (`a:innerShdw`, `a:blur`,
    /// `a:prstShdw`, `a:fillOverlay`), as read.
    unknown:      crate::tree::Unknown,
}

impl EffectList {
    #[inline]
    #[must_use]
    pub fn glow(&self) -> Option<&Glow> {
        self.glow.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use glow()")]
    pub fn get_glow(&self) -> Option<&Glow> {
        self.glow()
    }

    #[inline]
    pub fn glow_mut(&mut self) -> Option<&mut Glow> {
        self.glow.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use glow_mut()")]
    pub fn get_glow_mut(&mut self) -> Option<&mut Glow> {
        self.glow_mut()
    }

    #[inline]
    pub fn set_glow(&mut self, value: Glow) {
        self.glow = Some(Box::new(value));
    }

    #[inline]
    pub fn remove_glow(&mut self) {
        self.glow = None;
    }

    #[inline]
    #[must_use]
    pub fn outer_shadow(&self) -> Option<&OuterShadow> {
        self.outer_shadow.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use outer_shadow()")]
    pub fn get_outer_shadow(&self) -> Option<&OuterShadow> {
        self.outer_shadow()
    }

    #[inline]
    pub fn outer_shadow_mut(&mut self) -> Option<&mut OuterShadow> {
        self.outer_shadow.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use outer_shadow_mut()")]
    pub fn get_outer_shadow_mut(&mut self) -> Option<&mut OuterShadow> {
        self.outer_shadow_mut()
    }

    #[inline]
    pub fn set_outer_shadow(&mut self, value: OuterShadow) {
        self.outer_shadow = Some(Box::new(value));
    }

    #[inline]
    pub fn remove_outer_shadow(&mut self) {
        self.outer_shadow = None;
    }

    #[inline]
    #[must_use]
    pub fn reflection(&self) -> Option<&Reflection> {
        self.reflection.as_deref()
    }

    #[inline]
    pub fn reflection_mut(&mut self) -> Option<&mut Reflection> {
        self.reflection.as_deref_mut()
    }

    #[inline]
    pub fn set_reflection(&mut self, value: Reflection) {
        self.reflection = Some(Box::new(value));
    }

    #[inline]
    pub fn remove_reflection(&mut self) {
        self.reflection = None;
    }

    #[inline]
    #[must_use]
    pub fn soft_edge(&self) -> Option<&SoftEdge> {
        self.soft_edge.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use soft_edge()")]
    pub fn get_soft_edge(&self) -> Option<&SoftEdge> {
        self.soft_edge()
    }

    #[inline]
    pub fn soft_edge_mut(&mut self) -> Option<&mut SoftEdge> {
        self.soft_edge.as_deref_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use soft_edge_mut()")]
    pub fn get_soft_edge_mut(&mut self) -> Option<&mut SoftEdge> {
        self.soft_edge_mut()
    }

    #[inline]
    pub fn set_soft_edge(&mut self, value: SoftEdge) {
        self.soft_edge = Some(Box::new(value));
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
        empty_flag: bool,
    ) {
        if empty_flag {
            return;
        }

        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            Event::Empty(ref e) => {
                unknown.seen(e);
                match e.name().into_inner() {
                    b"a:softEdge" => {
                        let mut obj = SoftEdge::default();
                        obj.set_attributes(reader, e);
                        self.set_soft_edge(obj);
                    }
                    b"a:glow" => {
                        let mut obj = Glow::default();
                        obj.set_attributes(reader, e, true);
                        self.set_glow(obj);
                    }
                    b"a:outerShdw" => {
                        let mut obj = OuterShadow::default();
                        obj.set_attributes(reader, e, true);
                        self.set_outer_shadow(obj);
                    }
                    b"a:reflection" => {
                        let mut obj = Reflection::default();
                        obj.set_attributes(reader, e, true);
                        self.set_reflection(obj);
                    }
                    _ => unknown.keep(reader, e, true),
                }
            },
            Event::Start(ref e) => {
                unknown.seen(e);
                match e.name().into_inner() {
                    b"a:glow" => {
                        let mut obj = Glow::default();
                        obj.set_attributes(reader, e, false);
                        self.set_glow(obj);
                    }
                    b"a:outerShdw" => {
                        let mut obj = OuterShadow::default();
                        obj.set_attributes(reader, e, false);
                        self.set_outer_shadow(obj);
                    }
                    b"a:reflection" => {
                        let mut obj = Reflection::default();
                        obj.set_attributes(reader, e, false);
                        self.set_reflection(obj);
                    }
                    _ => unknown.keep(reader, e, false),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"a:effectLst" {
                    self.unknown = unknown.finish();
                    return;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:effectLst")
        );
    }

    /// The effects the struct does not model, as read.
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        /// The effects, in the order of the schema.
        const ORDER: [&str; 8] = [
            "a:blur",
            "a:fillOverlay",
            "a:glow",
            "a:innerShdw",
            "a:outerShdw",
            "a:prstShdw",
            "a:reflection",
            "a:softEdge",
        ];
        let empty_flag = self.glow.is_none()
            && self.outer_shadow.is_none()
            && self.reflection.is_none()
            && self.soft_edge.is_none()
            && self.unknown.is_empty();

        // a:effectLst
        write_start_tag(writer, "a:effectLst", vec![], empty_flag);

        if !empty_flag {
            let mut unknown = self.unknown.ordered(&ORDER);

            // a:glow
            if let Some(v) = &self.glow {
                unknown.before(writer, "a:glow");
                v.write_to(writer);
            }

            // a:outerShdow
            if let Some(v) = &self.outer_shadow {
                unknown.before(writer, "a:outerShdw");
                v.write_to(writer);
            }

            // a:reflection
            if let Some(v) = &self.reflection {
                unknown.before(writer, "a:reflection");
                v.write_to(writer);
            }

            // a:softEdge
            if let Some(v) = &self.soft_edge {
                unknown.before(writer, "a:softEdge");
                v.write_to(writer);
            }
            unknown.finish(writer);

            write_end_tag(writer, "a:effectLst");
        }
    }
}
