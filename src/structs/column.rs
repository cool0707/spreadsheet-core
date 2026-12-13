use quick_xml::{
    Reader,
    events::BytesStart,
};

use super::{
    BooleanValue,
    ByteValue,
    DoubleValue,
    Style,
    Stylesheet,
    UInt32Value,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
    },
    structs::Cells,
};

/// # Examples
/// ## set auto width
/// ```rust
/// use umya_spreadsheet::*;
/// let mut book = new_file();
/// let mut worksheet = book.sheet_by_name_mut("Sheet1").unwrap();
/// worksheet.column_dimension_mut("A").set_auto_width(true);
/// ```
/// ## set manual width
/// ```rust
/// use umya_spreadsheet::*;
/// let mut book = new_file();
/// let mut worksheet = book.sheet_by_name_mut("Sheet1").unwrap();
/// worksheet.column_dimension_mut("A").set_width(60f64);
/// ```
#[derive(Clone, Debug)]
pub struct Column {
    col_num:             UInt32Value,
    pub(crate) width:    DoubleValue,
    pub(crate) hidden:   BooleanValue,
    pub(crate) best_fit: BooleanValue,
    pub(crate) outline_level: ByteValue,
    pub(crate) collapsed: BooleanValue,
    /// Whether the furigana of its cells are shown (`phonetic`).
    pub(crate) phonetic: BooleanValue,
    /// Whether the width was set (`customWidth`): read as written, on for a
    /// column whose width is set.
    pub(crate) custom_width: bool,
    style:               Box<Style>,
    auto_width:          BooleanValue,
}

impl Default for Column {
    #[inline]
    fn default() -> Self {
        Self {
            col_num: UInt32Value::default(),
            width: DoubleValue::default(),
            hidden: BooleanValue::default(),
            outline_level: ByteValue::default(),
            collapsed: BooleanValue::default(),
            best_fit: BooleanValue::default(),
            style: Box::new(Style::default()),
            auto_width: BooleanValue::default(),
            phonetic: BooleanValue::default(),
            custom_width: false,
        }
    }
}

impl Column {
    #[inline]
    #[must_use]
    pub fn col_num(&self) -> u32 {
        self.col_num.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use col_num()")]
    pub fn get_col_num(&self) -> u32 {
        self.col_num()
    }

    #[inline]
    pub fn set_col_num(&mut self, value: u32) -> &mut Self {
        self.col_num.set_value(value);
        self
    }

    /// The width as the file has it: digits of the workbook's default font
    /// with the padding of the cell (see [`crate::metrics`]); 0 for a column
    /// without a width of its own, which is as wide as the sheet's default
    /// ([`Worksheet::column_width`](crate::structs::Worksheet::column_width)
    /// gives the width Excel's 列の幅 shows).
    #[inline]
    #[must_use]
    pub fn width(&self) -> f64 {
        self.width.value()
    }

    /// Whether the column has a width of its own (not the sheet's default).
    #[inline]
    #[must_use]
    pub fn has_width(&self) -> bool {
        self.width.has_value()
    }

    /// Takes its own width away: the column is as wide as the sheet's
    /// default.
    #[inline]
    pub fn remove_width(&mut self) -> &mut Self {
        self.width = DoubleValue::default();
        self.custom_width = false;
        self
    }

    /// Whether it gives the column nothing (no width, format, outline, ...):
    /// such a column is not written.
    #[must_use]
    pub(crate) fn is_plain(&self) -> bool {
        !self.width.has_value()
            && !self.hidden.value()
            && !self.best_fit.value()
            && self.outline_level.value() == 0
            && !self.collapsed.value()
            && !self.phonetic.value()
            && !self.has_style()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use width()")]
    pub fn get_width(&self) -> f64 {
        self.width()
    }

    #[inline]
    pub fn set_width(&mut self, value: f64) -> &mut Self {
        self.width.set_value(value);
        self.custom_width = true;
        self
    }

    #[inline]
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.hidden.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use hidden()")]
    pub fn get_hidden(&self) -> bool {
        self.hidden()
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

    /// Whether the furigana of the column are shown (`phonetic`).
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
    pub fn best_fit(&self) -> bool {
        self.best_fit.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use best_fit()")]
    pub fn get_best_fit(&self) -> bool {
        self.best_fit()
    }

    #[inline]
    pub fn set_best_fit(&mut self, value: bool) -> &mut Self {
        self.best_fit.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn style(&self) -> &Style {
        &self.style
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use style()")]
    pub fn get_style(&self) -> &Style {
        self.style()
    }

    #[inline]
    pub fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use style()")]
    pub fn get_style_mut(&mut self) -> &mut Style {
        self.style_mut()
    }

    #[inline]
    pub fn set_style(&mut self, value: Style) -> &mut Self {
        *self.style = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn auto_width(&self) -> bool {
        self.auto_width.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use auto_width()")]
    pub fn get_auto_width(&self) -> bool {
        self.auto_width()
    }

    #[inline]
    pub fn set_auto_width(&mut self, value: bool) -> &mut Self {
        self.auto_width.set_value(value);
        self
    }

    pub(crate) fn calculation_auto_width(&mut self, cells: &Cells) -> &mut Self {
        if !self.auto_width() {
            return self;
        }

        let mut column_width_max = 0f64;

        // default font size len.
        let column_font_size = match self.style().font() {
            Some(font) => font.font_size().val(),
            None => 11f64,
        };

        for (_, _, cell) in cells.iter_cells_by_column(self.col_num()) {
            let column_width = cell.width_point(column_font_size);

            if column_width > column_width_max {
                column_width_max = column_width;
            }
        }

        // set default width if empty column.
        if column_width_max == 0f64 {
            column_width_max = 8.38f64;
        }

        self.set_width(column_width_max);
        self
    }

    #[inline]
    pub(crate) fn has_style(&self) -> bool {
        *self.style != Style::default()
    }

    /// Whether the two columns have what [`Column::hash_code`] hashes the same
    /// (everything but their numbers and styles), without hashing: the writer
    /// asks this of every column next to another, and a sheet whose file gives
    /// the columns as one range to the last has 16,384 of them.
    #[inline]
    pub(crate) fn same_attributes(&self, other: &Column) -> bool {
        self.width.value_string() == other.width.value_string()
            && self.hidden.value_string() == other.hidden.value_string()
            && self.best_fit.value_string() == other.best_fit.value_string()
            && self.outline_level.value_string() == other.outline_level.value_string()
            && self.collapsed.value_string() == other.collapsed.value_string()
            && self.phonetic.value_string() == other.phonetic.value_string()
            && self.custom_width == other.custom_width
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        _reader: &mut Reader<R>,
        e: &BytesStart,
        stylesheet: &Stylesheet,
    ) {
        set_string_from_xml!(self, e, width, "width");
        set_string_from_xml!(self, e, hidden, "hidden");
        set_string_from_xml!(self, e, best_fit, "bestFit");
        set_string_from_xml!(self, e, outline_level, "outlineLevel");
        set_string_from_xml!(self, e, collapsed, "collapsed");
        set_string_from_xml!(self, e, phonetic, "phonetic");
        self.custom_width =
            get_attribute(e, b"customWidth").is_some_and(|v| v == "1" || v == "true");

        if let Some(v) = get_attribute(e, b"style") {
            let style = stylesheet.style(v.parse::<usize>().unwrap());
            self.set_style(style);
        }
    }
}
impl Column {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.col_num.set_value(edit.col(self.col_num.value()));
    }

    /// Whether it goes with the rows or columns removed.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        edit.removes_col(self.col_num.value())
    }
}
