// a:pPr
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
    super::EnumValue,
    LineSpacing,
    RunProperties,
    TextAlignmentTypeValues,
};
use crate::{
    StringValue,
    reader::driver::{
        get_attribute,
        set_string_from_xml,
        xml_read_loop,
    },
    tree::{
        Unknown,
        UnknownReader,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct ParagraphProperties {
    right_to_left:          StringValue,
    alignment:              EnumValue<TextAlignmentTypeValues>,
    default_run_properties: Option<Box<RunProperties>>,
    line_spacing:           Option<LineSpacing>,
    /// What it has that is not read: the other attributes (`marL`,
    /// `indent`...) and children (spacing before and after, bullets, tabs).
    unknown:                Unknown,
}

/// The children of `a:pPr`, in the order of the schema.
const ORDER: [&str; 17] = [
    "a:lnSpc",
    "a:spcBef",
    "a:spcAft",
    "a:buClrTx",
    "a:buClr",
    "a:buSzTx",
    "a:buSzPct",
    "a:buSzPts",
    "a:buFontTx",
    "a:buFont",
    "a:buNone",
    "a:buAutoNum",
    "a:buChar",
    "a:buBlip",
    "a:tabLst",
    "a:defRPr",
    "a:extLst",
];

impl ParagraphProperties {
    #[inline]
    #[must_use]
    pub fn right_to_left(&self) -> Option<&str> {
        self.right_to_left.value()
    }

    #[inline]
    pub fn set_right_to_left<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.right_to_left.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn alignment(&self) -> &TextAlignmentTypeValues {
        self.alignment.value()
    }

    #[inline]
    pub fn set_alignment(&mut self, value: TextAlignmentTypeValues) -> &mut Self {
        self.alignment.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn default_run_properties(&self) -> Option<&RunProperties> {
        self.default_run_properties.as_deref()
    }

    #[inline]
    pub fn default_run_properties_mut(&mut self) -> Option<&mut RunProperties> {
        self.default_run_properties.as_deref_mut()
    }

    #[inline]
    pub fn set_default_run_properties(&mut self, value: RunProperties) -> &mut Self {
        self.default_run_properties = Some(Box::new(value));
        self
    }

    #[inline]
    #[must_use]
    pub fn line_spacing(&self) -> Option<&LineSpacing> {
        self.line_spacing.as_ref()
    }

    #[inline]
    pub fn line_spacing_mut(&mut self) -> Option<&mut LineSpacing> {
        self.line_spacing.as_mut()
    }

    #[inline]
    pub fn set_line_spacing(&mut self, value: LineSpacing) -> &mut Self {
        self.line_spacing = Some(value);
        self
    }

    /// What it has that is not read.
    #[must_use]
    pub fn unknown(&self) -> &Unknown {
        &self.unknown
    }

    pub fn unknown_mut(&mut self) -> &mut Unknown {
        &mut self.unknown
    }

    /// Whether it has nothing to write.
    pub(crate) fn is_empty(&self) -> bool {
        self.right_to_left.value().is_none()
            && !self.alignment.has_value()
            && self.default_run_properties.is_none()
            && self.line_spacing.is_none()
            && self.unknown.is_empty()
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flag: bool,
    ) {
        if let Some(v) = get_attribute(e, b"rtl") {
            self.set_right_to_left(v);
        }
        set_string_from_xml!(self, e, alignment, "algn");
        self.unknown.read_attributes(e, &[b"rtl", b"algn"]);

        if empty_flag {
            return;
        }

        let mut unknown = UnknownReader::default();
        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let is_empty = matches!(n, Event::Empty(_));
                unknown.seen(e);
                match e.name().into_inner() {
                b"a:defRPr" => {
                    let mut obj = RunProperties::default();
                    obj.set_attributes(reader, e, is_empty);
                    self.set_default_run_properties(obj);
                }
                b"a:lnSpc" => {
                    let mut obj = LineSpacing::default();
                    obj.set_attributes(reader, e);
                    self.set_line_spacing(obj);
                }
                _ => unknown.keep(reader, e, is_empty),
                }
            },
            Event::End(ref e) => {
                if  e.name().into_inner() == b"a:pPr" {
                    unknown.finish_into(&mut self.unknown);
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:pPr")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // a:pPr
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if let Some(v) = self.right_to_left.value() {
            attributes.push(("rtl", v).into());
        }
        if self.alignment.has_value() {
            attributes.push(("algn", self.alignment.value_string()).into());
        }
        self.unknown.write_attributes(&mut attributes);

        let empty_flag = self.default_run_properties.is_none()
            && self.line_spacing.is_none()
            && self.unknown.children().next().is_none();
        write_start_tag(writer, "a:pPr", attributes, empty_flag);

        if !empty_flag {
            let mut unknown = self.unknown.ordered(&ORDER);
            // a:lnSpc
            if let Some(v) = &self.line_spacing {
                unknown.before(writer, "a:lnSpc");
                v.write_to(writer);
            }

            // a:defRPr
            if let Some(v) = &self.default_run_properties {
                unknown.before(writer, "a:defRPr");
                v.write_to_def_rpr(writer);
            }
            unknown.finish(writer);

            write_end_tag(writer, "a:pPr");
        }
    }
}
