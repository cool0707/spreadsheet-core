use std::{
    collections::HashMap,
    io::Cursor,
};

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::{
    BooleanValue,
    ByteValue,
    Cell,
    Cells,
    DoubleValue,
    SharedStringTable,
    Style,
    Stylesheet,
    UInt32Value,
};
use crate::{
    helper::formula::SharedMaster,
    reader::driver::{
        get_attribute_value,
        xml_read_loop,
    },
    writer::driver::write_start_tag,
};

#[derive(Clone, Debug, PartialEq, PartialOrd)]
pub struct Row {
    row_num:       UInt32Value,
    height:        DoubleValue,
    descent:       DoubleValue,
    thick_top:     BooleanValue,
    thick_bot:     BooleanValue,
    custom_height: BooleanValue,
    hidden:        BooleanValue,
    outline_level: ByteValue,
    collapsed:     BooleanValue,
    /// Whether the furigana of its cells are shown (`ph`).
    phonetic:      BooleanValue,
    /// `customFormat` as read: Excel writes it on rows of the default
    /// style too (without `s`), which it counts in the used range.
    custom_format: BooleanValue,
    style:         Box<Style>,
}
impl Default for Row {
    #[inline]
    fn default() -> Self {
        Self {
            row_num:       UInt32Value::default(),
            height:        DoubleValue::default(),
            descent:       DoubleValue::default(),
            thick_top:     BooleanValue::default(),
            thick_bot:     BooleanValue::default(),
            custom_height: BooleanValue::default(),
            hidden:        BooleanValue::default(),
            outline_level: ByteValue::default(),
            collapsed:     BooleanValue::default(),
            phonetic:      BooleanValue::default(),
            custom_format: BooleanValue::default(),
            style:         Box::new(Style::default()),
        }
    }
}
impl Row {
    #[inline]
    #[must_use]
    pub fn row_num(&self) -> u32 {
        self.row_num.value()
    }

    #[inline]
    pub(crate) fn set_row_num(&mut self, value: u32) -> &mut Self {
        self.row_num.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn height(&self) -> f64 {
        self.height.value()
    }

    #[inline]
    pub fn set_height(&mut self, value: f64) -> &mut Self {
        self.height.set_value(value);
        self.custom_height.set_value(true);
        self
    }

    #[inline]
    #[must_use]
    pub fn descent(&self) -> f64 {
        self.descent.value()
    }

    /// Whether it has a descent (`x14ac:dyDescent`): Excel writes one on
    /// every row, and shows the height of a row with one as the file gives
    /// it (see [`Sizes::of`](crate::drawingml::sizes::Sizes::of)).
    #[inline]
    #[must_use]
    pub fn has_descent(&self) -> bool {
        self.descent.has_value()
    }

    /// Whether Excel shows the row as high as the file says, rather than
    /// working its height out of its fonts when it opens the file: a row
    /// hidden, given its height by hand (`customHeight`), or given a height by
    /// Excel (with a descent). See
    /// [`Sizes::of`](crate::drawingml::sizes::Sizes::of).
    #[must_use]
    pub fn height_given(&self) -> bool {
        self.hidden()
            || (self.custom_height() && self.height() <= 0.0)
            || (self.height() > 0.0 && (self.custom_height() || self.has_descent()))
    }

    #[inline]
    pub fn set_descent(&mut self, value: f64) -> &mut Self {
        self.descent.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn thick_top(&self) -> bool {
        self.thick_top.value()
    }

    #[inline]
    pub fn set_thick_top(&mut self, value: bool) -> &mut Self {
        self.thick_top.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn thick_bot(&self) -> bool {
        self.thick_bot.value()
    }

    #[inline]
    pub fn set_thick_bot(&mut self, value: bool) -> &mut Self {
        self.thick_bot.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn custom_height(&self) -> bool {
        self.custom_height.value()
    }

    #[inline]
    pub fn set_custom_height(&mut self, value: bool) -> &mut Self {
        self.custom_height.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.hidden.value()
    }

    #[inline]
    pub fn set_hidden(&mut self, value: bool) -> &mut Self {
        self.hidden.set_value(value);
        self
    }

    /// The level of the group (outline) it is in: 0 for none, up to 7.
    #[inline]
    #[must_use]
    pub fn outline_level(&self) -> u8 {
        self.outline_level.value()
    }

    #[inline]
    pub fn set_outline_level(&mut self, value: u8) -> &mut Self {
        self.outline_level.set_value(value);
        self
    }

    /// Whether the group it ends is collapsed.
    #[inline]
    #[must_use]
    pub fn collapsed(&self) -> bool {
        self.collapsed.value()
    }

    #[inline]
    pub fn set_collapsed(&mut self, value: bool) -> &mut Self {
        self.collapsed.set_value(value);
        self
    }

    /// Whether the furigana of the row are shown (Excel's "show phonetic
    /// field" for the whole row: `ph`).
    #[inline]
    #[must_use]
    pub fn show_phonetic(&self) -> bool {
        self.phonetic.value()
    }

    #[inline]
    pub fn set_show_phonetic(&mut self, value: bool) -> &mut Self {
        self.phonetic.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn style(&self) -> &Style {
        &self.style
    }

    #[inline]
    pub fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    #[inline]
    pub fn set_style(&mut self, value: Style) -> &mut Self {
        *self.style = value;
        self
    }

    #[inline]
    pub(crate) fn has_style(&self) -> bool {
        *self.style != Style::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        cells: &mut Cells,
        shared_string_table: &SharedStringTable,
        stylesheet: &Stylesheet,
        formula_shared_list: &mut HashMap<u32, SharedMaster>,
        empty_flag: bool,
        previous_row: &mut u32,
    ) {
        // (The attributes read in one pass, the first of each name: a sheet
        // has as many of these elements as rows.)
        const NAMES: [&[u8]; 12] = [
            b"r",
            b"ht",
            b"thickTop",
            b"thickBot",
            b"customHeight",
            b"hidden",
            b"outlineLevel",
            b"collapsed",
            b"ph",
            b"customFormat",
            b"x14ac:dyDescent",
            b"s",
        ];
        let mut found: [Option<String>; 12] = Default::default();
        // `dyDescent` of another prefix, when there is no `x14ac:dyDescent`.
        let mut descent = None;
        for attr in e.attributes().with_checks(false).flatten() {
            let key = attr.key.into_inner();
            if let Some(i) = NAMES.iter().position(|name| *name == key) {
                if found[i].is_none() {
                    found[i] = Some(get_attribute_value(&attr).unwrap());
                }
            } else if descent.is_none()
                && key.rsplit(|&b| b == b':').next() == Some(b"dyDescent".as_slice())
            {
                descent = Some(get_attribute_value(&attr).unwrap());
            }
        }
        let [r, ht, thick_top, thick_bot, custom_height, hidden, outline_level, collapsed, ph, custom_format, dy_descent, s] =
            found;

        // (A row without `r` is the one after the row before it.)
        self.row_num.set_value(*previous_row + 1);
        if let Some(v) = r {
            self.row_num.set_value_string(v);
        }
        *previous_row = self.row_num.value();
        if let Some(v) = ht {
            self.height.set_value_string(v);
        }
        if let Some(v) = thick_top {
            self.thick_top.set_value_string(v);
        }
        if let Some(v) = thick_bot {
            self.thick_bot.set_value_string(v);
        }
        if let Some(v) = custom_height {
            self.custom_height.set_value_string(v);
        }
        if let Some(v) = hidden {
            self.hidden.set_value_string(v);
        }
        if let Some(v) = outline_level {
            self.outline_level.set_value_string(v);
        }
        if let Some(v) = collapsed {
            self.collapsed.set_value_string(v);
        }
        if let Some(v) = ph {
            self.phonetic.set_value_string(v);
        }
        if let Some(v) = custom_format {
            self.custom_format.set_value_string(v);
        }

        if let Some(v) = dy_descent.or(descent) {
            if !v.is_empty() {
                self.descent.set_value_string(v);
            }
        }

        if let Some(v) = s {
            let style = stylesheet.style(v.parse::<usize>().unwrap());
            self.set_style(style);
        }

        if empty_flag {
            return;
        }

        let row = self.row_num.value();
        let mut previous_col = 0;
        let mut bufs = Default::default();
        xml_read_loop!(
            reader,
            Event::Empty(ref e) => {
                if e.name().into_inner() == b"c" {
                    let mut obj = Cell::default();
                    let mut at = (previous_col + 1, row);
                    obj.set_attributes(
                        reader,
                        e,
                        shared_string_table,
                        stylesheet,
                        true,
                        formula_shared_list,
                        &mut at,
                        &mut bufs
                    );
                    obj.read_empty = obj.cell_value().is_empty() && obj.style().is_empty();
                    previous_col = at.0;
                    cells.add(at.0, at.1, obj);
                }
            },
            Event::Start(ref e) => {
                if e.name().into_inner() == b"c" {
                    let mut obj = Cell::default();
                    let mut at = (previous_col + 1, row);
                    obj.set_attributes(
                        reader,
                        e,
                        shared_string_table,
                        stylesheet,
                        false,
                        formula_shared_list,
                        &mut at,
                        &mut bufs
                    );
                    obj.read_empty = obj.cell_value().is_empty() && obj.style().is_empty();
                    previous_col = at.0;
                    cells.add(at.0, at.1, obj);
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"row" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "row")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        stylesheet: &mut Stylesheet,
        spans: &str,
        empty_flag: bool,
    ) {
        let xf_index_str: String;
        let xf_index = stylesheet.set_style(self.style());

        // row
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        let row_num = self.row_num.value_string();
        attributes.push(("r", &row_num).into());
        if !empty_flag {
            attributes.push(("spans", spans).into());
        }
        let height = self.height.value_string();
        if self.height.value() != 0f64 {
            attributes.push(("ht", &height).into());
        }
        if self.thick_top.value() {
            attributes.push(("thickTop", self.thick_top.value_string()).into());
        }
        if self.thick_bot.value() {
            attributes.push(("thickBot", self.thick_bot.value_string()).into());
        }
        if self.custom_height.value() {
            attributes.push(("customHeight", self.custom_height.value_string()).into());
        }
        if xf_index > 0 || self.custom_format.value() {
            attributes.push(("customFormat", "1").into());
        }
        if self.hidden.value() {
            attributes.push(("hidden", self.hidden.value_string()).into());
        }
        let outline_level = self.outline_level.value_string();
        if self.outline_level.value() > 0 {
            attributes.push(("outlineLevel", &outline_level).into());
        }
        if self.collapsed.value() {
            attributes.push(("collapsed", "1").into());
        }
        if self.phonetic.value() {
            attributes.push(("ph", "1").into());
        }
        let descent = self.descent.value_string();
        if self.descent.has_value() {
            attributes.push(("x14ac:dyDescent", &descent).into());
        }

        if xf_index > 0 {
            xf_index_str = xf_index.to_string();
            attributes.push(("s", &xf_index_str).into());
        }

        write_start_tag(writer, "row", attributes, empty_flag);
    }
}
impl Row {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.row_num.set_value(edit.row(self.row_num.value()));
    }

    /// Whether it goes with the rows or columns removed.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        edit.removes_row(self.row_num.value())
    }
}
