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
    ConditionalFormattingRule,
    DifferentialFormats,
    SequenceOfReferences,
};
use crate::{
    reader::driver::{
        get_attribute,
        xml_read_loop,
    },
    helper::const_str::EXCEL_MAIN_NS,
    writer::driver::{
        write_end_tag,
        write_start_tag,
        write_text_node,
    },
};

#[derive(Default, Debug, Clone)]
pub struct ConditionalFormatting {
    sequence_of_references: SequenceOfReferences,
    conditional_collection: Vec<ConditionalFormattingRule>,
}

impl ConditionalFormatting {
    #[inline]
    #[must_use]
    pub fn sequence_of_references(&self) -> &SequenceOfReferences {
        &self.sequence_of_references
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sequence_of_references()")]
    pub fn get_sequence_of_references(&self) -> &SequenceOfReferences {
        self.sequence_of_references()
    }

    #[inline]
    pub fn sequence_of_references_mut(&mut self) -> &mut SequenceOfReferences {
        &mut self.sequence_of_references
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sequence_of_references_mut()")]
    pub fn get_sequence_of_references_mut(&mut self) -> &mut SequenceOfReferences {
        self.sequence_of_references_mut()
    }

    #[inline]
    pub fn set_sequence_of_references(&mut self, value: SequenceOfReferences) -> &mut Self {
        self.sequence_of_references = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn conditional_collection(&self) -> &[ConditionalFormattingRule] {
        &self.conditional_collection
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use conditional_collection()")]
    pub fn get_conditional_collection(&self) -> &[ConditionalFormattingRule] {
        self.conditional_collection()
    }

    #[inline]
    pub fn conditional_collection_mut(&mut self) -> &mut Vec<ConditionalFormattingRule> {
        &mut self.conditional_collection
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use conditional_collection_mut()")]
    pub fn get_conditional_collection_mut(&mut self) -> &mut Vec<ConditionalFormattingRule> {
        self.conditional_collection_mut()
    }

    #[inline]
    pub fn set_conditional_collection(
        &mut self,
        value: impl Into<Vec<ConditionalFormattingRule>>,
    ) -> &mut Self {
        self.conditional_collection = value.into();
        self
    }

    #[inline]
    pub fn add_conditional_collection(&mut self, value: ConditionalFormattingRule) -> &mut Self {
        self.conditional_collection.push(value);
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        differential_formats: &DifferentialFormats,
    ) {
        if let Some(v) = get_attribute(e, b"sqref") {
            self.sequence_of_references.set_sqref(v);
        }

        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let is_empty = matches!(n, Event::Empty(_));
                match e.local_name().into_inner() {
                    b"cfRule" => {
                        let mut obj = ConditionalFormattingRule::default();
                        obj.set_attributes(reader, e, differential_formats, is_empty);
                        self.conditional_collection.push(obj);
                    }
                    // x14: <xm:sqref>A1:A10</xm:sqref>
                    b"sqref" if !is_empty => {
                        let mut buf = Vec::new();
                        if let Ok(text) = reader.read_text_into(e.name(), &mut buf) {
                            self.sequence_of_references
                                .set_sqref(crate::helper::utils::unescape_xml_text(&text).trim());
                        }
                    }
                    _ => (),
                }
            },
            Event::End(ref e) => {
                if e.local_name().into_inner() == b"conditionalFormatting" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "conditionalFormatting")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        differential_formats: &mut DifferentialFormats,
    ) {
        let is_inner = !self.conditional_collection.is_empty();

        // conditionalFormatting
        let mut attributes: crate::structs::AttrCollection = Vec::new();

        let sequence_of_references = &self.sequence_of_references.get_sqref();
        attributes.push(("sqref", sequence_of_references).into());

        write_start_tag(writer, "conditionalFormatting", attributes, !is_inner);

        if is_inner {
            // cfRule
            for v in &self.conditional_collection {
                v.write_to(writer, differential_formats);
            }

            write_end_tag(writer, "conditionalFormatting");
        }
    }
}
impl ConditionalFormatting {

    pub(crate) fn rewrite_formulas(&mut self, host: Option<&str>, f: &mut crate::helper::formula::Rewriter<'_>) {
        for rule in &mut self.conditional_collection {
            rule.rewrite_formulas(host, f);
        }
    }

    /// Writes the formatting as an Excel 2010 one (`x14:conditionalFormatting`).
    pub(crate) fn write_to_x14(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        write_start_tag(
            writer,
            "x14:conditionalFormatting",
            vec![("xmlns:xm", EXCEL_MAIN_NS).into()],
            false,
        );
        for v in &self.conditional_collection {
            v.write_to_x14(writer);
        }
        write_start_tag(writer, "xm:sqref", vec![], false);
        write_text_node(writer, self.sequence_of_references.get_sqref());
        write_end_tag(writer, "xm:sqref");
        write_end_tag(writer, "x14:conditionalFormatting");
    }

    /// Reads `x14:conditionalFormattings` (in the worksheet's extLst).
    pub(crate) fn read_x14_collection<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        differential_formats: &DifferentialFormats,
    ) -> Vec<Self> {
        let mut out = Vec::new();
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                if e.local_name().into_inner() == b"conditionalFormatting" {
                    let mut obj = Self::default();
                    obj.set_attributes(reader, e, differential_formats);
                    out.push(obj);
                }
            },
            Event::End(ref e) => {
                if e.local_name().into_inner() == b"conditionalFormattings" {
                    return out
                }
            },
            Event::Eof => return out
        );
    }
}
