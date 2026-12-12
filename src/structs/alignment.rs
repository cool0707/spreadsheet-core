// alignment
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use super::{
    BooleanValue,
    EnumValue,
    HorizontalAlignmentValues,
    UInt32Value,
    VerticalAlignmentValues,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
    },
    writer::driver::write_start_tag,
};

#[derive(Default, Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Alignment {
    horizontal:    EnumValue<HorizontalAlignmentValues>,
    vertical:      EnumValue<VerticalAlignmentValues>,
    wrap_text:     BooleanValue,
    shrink_to_fit: BooleanValue,
    text_rotation: UInt32Value,
    indent:        UInt32Value,
    /// The direction of the text: 0 by the context, 1 left to right, 2 right
    /// to left (`readingOrder`).
    reading_order: UInt32Value,
    /// Justified and distributed text spreads its last line too.
    justify_last_line: BooleanValue,
}

impl Alignment {
    #[inline]
    #[must_use]
    pub fn horizontal(&self) -> &HorizontalAlignmentValues {
        self.horizontal.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use horizontal()")]
    pub fn get_horizontal(&self) -> &HorizontalAlignmentValues {
        self.horizontal()
    }

    #[inline]
    pub fn set_horizontal(&mut self, value: HorizontalAlignmentValues) {
        self.horizontal.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn vertical(&self) -> &VerticalAlignmentValues {
        self.vertical.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use vertical()")]
    pub fn get_vertical(&self) -> &VerticalAlignmentValues {
        self.vertical()
    }

    #[inline]
    pub fn set_vertical(&mut self, value: VerticalAlignmentValues) {
        self.vertical.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn wrap_text(&self) -> bool {
        self.wrap_text.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use wrap_text()")]
    pub fn get_wrap_text(&self) -> bool {
        self.wrap_text()
    }

    #[inline]
    pub fn set_wrap_text(&mut self, value: bool) {
        self.wrap_text.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn shrink_to_fit(&self) -> bool {
        self.shrink_to_fit.value()
    }

    #[inline]
    pub fn set_shrink_to_fit(&mut self, value: bool) {
        self.shrink_to_fit.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn text_rotation(&self) -> u32 {
        self.text_rotation.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use text_rotation()")]
    pub fn get_text_rotation(&self) -> u32 {
        self.text_rotation()
    }

    #[inline]
    pub fn set_text_rotation(&mut self, value: u32) {
        self.text_rotation.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn indent(&self) -> u32 {
        self.indent.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use indent()")]
    pub fn get_indent(&self) -> u32 {
        self.indent()
    }

    #[inline]
    pub fn set_indent(&mut self, value: u32) {
        self.indent.set_value(value);
    }

    /// The direction of the text: 0 by the context, 1 left to right, 2 right
    /// to left.
    #[inline]
    #[must_use]
    pub fn reading_order(&self) -> u32 {
        self.reading_order.value()
    }

    #[inline]
    pub fn set_reading_order(&mut self, value: u32) {
        self.reading_order.set_value(value);
    }

    pub(crate) fn hash_code(&self) -> String {
        crate::helper::utils::md5_hash(format!(
            "{}{}{}{}{}{}{}{}",
            self.horizontal.hash_string(),
            self.vertical.hash_string(),
            self.wrap_text.hash_string(),
            self.shrink_to_fit.hash_string(),
            self.text_rotation.hash_string(),
            self.indent.hash_string(),
            self.reading_order.hash_string(),
            self.justify_last_line.hash_string(),
        ))
    }

    #[inline]
    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        _reader: &mut Reader<R>,
        e: &BytesStart,
    ) {
        set_string_from_xml!(self, e, horizontal, "horizontal");
        set_string_from_xml!(self, e, vertical, "vertical");
        set_string_from_xml!(self, e, wrap_text, "wrapText");
        set_string_from_xml!(self, e, shrink_to_fit, "shrinkToFit");
        set_string_from_xml!(self, e, text_rotation, "textRotation");
        set_string_from_xml!(self, e, indent, "indent");
        set_string_from_xml!(self, e, reading_order, "readingOrder");
        set_string_from_xml!(self, e, justify_last_line, "justifyLastLine");
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // alignment
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.horizontal.has_value() {
            attributes.push(("horizontal", self.horizontal.value_string()).into());
        }
        if self.vertical.has_value() {
            attributes.push(("vertical", self.vertical.value_string()).into());
        }
        if self.wrap_text.has_value() {
            attributes.push(("wrapText", self.wrap_text.value_string()).into());
        }
        if self.shrink_to_fit.has_value() {
            attributes.push(("shrinkToFit", self.shrink_to_fit.value_string()).into());
        }
        let text_rotation = self.text_rotation.value_string();
        if self.text_rotation.has_value() {
            attributes.push(("textRotation", text_rotation).into());
        }
        let indent = self.indent.value_string();
        if self.indent.has_value() {
            attributes.push(("indent", indent).into());
        }
        if self.justify_last_line.has_value() {
            attributes.push(("justifyLastLine", self.justify_last_line.value_string()).into());
        }
        let reading_order = self.reading_order.value_string();
        if self.reading_order.has_value() {
            attributes.push(("readingOrder", reading_order).into());
        }
        write_start_tag(writer, "alignment", attributes, true);
    }
}
