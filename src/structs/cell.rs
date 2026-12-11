use std::{
    borrow::Cow,
    collections::HashMap,
    io::Cursor,
    sync::RwLock,
};

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use crate::{
    helper::{
        coordinate::CellCoordinates,
        formula::{
            FormulaToken,
            adjustment_formula_coordinate,
            parse_to_tokens,
            render,
        },
        number_format::to_formatted_string,
    },
    reader::driver::get_attribute_value,
    structs::{
        CellFormula,
        CellMetadata,
        CellMetadataBlock,
        CellFormulaValues,
        CellRawValue,
        CellValue,
        Coordinate,
        Hyperlink,
        NumberingFormat,
        RichText,
        SharedStringItem,
        SharedStringTable,
        Style,
        Stylesheet,
        UInt32Value,
    },
    traits::{
        AdjustmentCoordinate,
        AdjustmentCoordinateWith2Sheet,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
        write_text_node,
        write_text_node_conversion,
    },
};

#[derive(Clone, Default, Debug, PartialEq, PartialOrd)]
pub struct Cell {
    coordinate:            Coordinate,
    pub(crate) cell_value: Box<CellValue>,
    style:                 Box<Style>,
    hyperlink:             Option<Box<Hyperlink>>,
    cell_meta_index:       UInt32Value,
    value_meta_index:      UInt32Value,
    /// Whether its furigana are shown (`ph`).
    show_phonetic:         crate::BooleanValue,
    /// Read without a value or a style (`<c r="F47"/>`): written so, as
    /// Excel counts it in the used range of the sheet.
    pub(crate) read_empty: bool,
}
impl Cell {
    #[inline]
    #[must_use]
    pub fn cell_value(&self) -> &CellValue {
        &self.cell_value
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cell_value()")]
    pub fn get_cell_value(&self) -> &CellValue {
        self.cell_value()
    }

    #[inline]
    pub fn cell_value_mut(&mut self) -> &mut CellValue {
        &mut self.cell_value
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use cell_value_mut()")]
    pub fn get_cell_value_mut(&mut self) -> &mut CellValue {
        self.cell_value_mut()
    }

    #[inline]
    pub fn set_cell_value(&mut self, value: CellValue) -> &mut Self {
        *self.cell_value = value;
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
    #[deprecated(since = "3.0.0", note = "Use style_mut()")]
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
    pub fn coordinate(&self) -> &Coordinate {
        &self.coordinate
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use coordinate()")]
    pub fn get_coordinate(&self) -> &Coordinate {
        self.coordinate()
    }

    #[inline]
    pub fn coordinate_mut(&mut self) -> &mut Coordinate {
        &mut self.coordinate
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use coordinate_mut()")]
    pub fn get_coordinate_mut(&mut self) -> &mut Coordinate {
        self.coordinate_mut()
    }

    /// Change the coordinate.
    /// Change the formula address as well.
    pub fn set_coordinate<T>(&mut self, coordinate: T) -> &mut Self
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();

        let formula = self.cell_value.formula();
        if !formula.is_empty() {
            let org_col_num = self.coordinate.col_num();
            let org_row_num = self.coordinate.row_num();
            let offset_col_num: i32 = num_traits::cast::<_, i32>(col).unwrap()
                - num_traits::cast::<_, i32>(org_col_num).unwrap();
            let offset_row_num: i32 = num_traits::cast::<_, i32>(row).unwrap()
                - num_traits::cast::<_, i32>(org_row_num).unwrap();
            let mut tokens = parse_to_tokens(format!("={formula}"));
            adjustment_formula_coordinate(&mut tokens, offset_col_num, offset_row_num);
            let result_formula = render(tokens.as_ref());
            self.cell_value.set_formula(result_formula);
        }
        self.coordinate.set_col_num(col);
        self.coordinate.set_row_num(row);
        self
    }

    #[inline]
    #[must_use]
    pub fn hyperlink(&self) -> Option<&Hyperlink> {
        self.hyperlink.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use hyperlink()")]
    pub fn get_hyperlink(&self) -> Option<&Hyperlink> {
        self.hyperlink()
    }

    #[inline]
    #[allow(clippy::unnecessary_unwrap)]
    pub fn hyperlink_mut(&mut self) -> &mut Hyperlink {
        if self.hyperlink.is_some() {
            return self.hyperlink.as_mut().unwrap();
        }
        self.set_hyperlink(Hyperlink::default());
        self.hyperlink.as_mut().unwrap()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use hyperlink_mut()")]
    pub fn get_hyperlink_mut(&mut self) -> &mut Hyperlink {
        self.hyperlink_mut()
    }

    #[inline]
    pub fn set_hyperlink(&mut self, value: Hyperlink) -> &mut Self {
        self.hyperlink = Some(Box::new(value));
        self
    }

    /// Takes the hyperlink of the cell away (its value and format stay).
    #[inline]
    pub fn remove_hyperlink(&mut self) -> &mut Self {
        self.hyperlink = None;
        self
    }

    /// The index of the cell's metadata in the file the cell was read from
    /// (`cm`, 0 without one). It is not written: what the metadata says
    /// about the cell is kept with its formula
    /// ([`CellFormula::dynamic_array`]).
    #[inline]
    #[must_use]
    pub fn cell_meta_index(&self) -> u32 {
        self.cell_meta_index.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cell_meta_index()")]
    pub fn get_cell_meta_index(&self) -> u32 {
        self.cell_meta_index()
    }

    #[inline]
    pub fn set_cell_meta_index(&mut self, value: u32) -> &mut Self {
        self.cell_meta_index.set_value(value);
        self
    }

    /// The value metadata of the cell (`vm`, 0 without one): the 1-based
    /// index of a block of the value metadata of the workbook the cell was
    /// read from, which stands for the rich value in the cell — a picture
    /// placed in it, a linked data type, the result of `IMAGE`. The value
    /// of such a cell is an error (`#VALUE!`), what applications that do
    /// not know rich values show.
    ///
    /// It is written while the value of the cell is an error; the rich
    /// values themselves are kept as they were read. It means nothing in
    /// another workbook.
    #[inline]
    #[must_use]
    pub fn value_meta_index(&self) -> u32 {
        self.value_meta_index.value()
    }

    /// Whether the furigana of the text are shown (Excel's "show phonetic field").
    #[inline]
    #[must_use]
    pub fn show_phonetic(&self) -> bool {
        self.show_phonetic.value()
    }

    #[inline]
    pub fn set_show_phonetic(&mut self, value: bool) -> &mut Self {
        self.show_phonetic.set_value(value);
        self
    }

    /// Sets the value metadata of the cell (see [`Cell::value_meta_index`]);
    /// 0 removes it.
    #[inline]
    pub fn set_value_meta_index(&mut self, value: u32) -> &mut Self {
        if value == 0 {
            self.value_meta_index = UInt32Value::default();
        } else {
            self.value_meta_index.set_value(value);
        }
        self
    }

    #[inline]
    #[must_use]
    pub fn value(&self) -> Cow<'static, str> {
        self.cell_value.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use value()")]
    pub fn get_value(&self) -> Cow<'static, str> {
        self.value()
    }

    #[inline]
    #[must_use]
    pub fn value_number(&self) -> Option<f64> {
        self.cell_value.value_number()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use value_number()")]
    pub fn get_value_number(&self) -> Option<f64> {
        self.value_number()
    }

    #[inline]
    pub fn value_lazy(&mut self) -> Cow<'static, str> {
        self.cell_value.value_lazy()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use value_lazy()")]
    pub fn get_value_lazy(&mut self) -> Cow<'static, str> {
        self.value_lazy()
    }

    /// Set the cell's value after trying to convert `value` into one of the
    /// supported data types. <br />
    /// Types that `value` may be converted to:
    /// - `Empty` - if the string was `""`
    /// - `Numeric` - if the string can be parsed to an `f64`
    /// - `Bool` - if the string was either `"TRUE"` or `"FALSE"`
    /// - `Error` - if the string was either
    ///   `"#VALUE!"`,`"#REF!"`,`"#NUM!"`,`"#NULL!"`,`"#NAME?"`,`"#N/A"`,`"#
    ///   DATA!"` or `"#DIV/0!"`
    /// - `String` - if the string does not fulfill any of the other conditions
    #[inline]
    pub fn set_value<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_value(value);
        self
    }

    #[inline]
    pub(crate) fn set_value_crate<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_value_crate(value);
        self
    }

    #[inline]
    pub fn set_value_lazy<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_value_lazy(value);
        self
    }

    #[inline]
    pub fn set_value_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_value_string(value);
        self
    }

    #[inline]
    pub(crate) fn set_value_string_crate<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_value_string_crate(value);
        self
    }

    #[inline]
    pub fn set_value_bool(&mut self, value: bool) -> &mut Self {
        self.cell_value.set_value_bool(value);
        self
    }

    #[inline]
    pub(crate) fn set_value_bool_crate(&mut self, value: bool) -> &mut Self {
        self.cell_value.set_value_bool_crate(value);
        self
    }

    /// Set the cell's value as a number. NaN and infinity can't be stored in
    /// xlsx, so they are written as the `#NUM!` error instead.
    #[inline]
    pub fn set_value_number<T>(&mut self, value: T) -> &mut Self
    where
        T: Into<f64>,
    {
        self.cell_value.set_value_number(value);
        self
    }

    #[inline]
    pub fn set_rich_text(&mut self, value: RichText) -> &mut Self {
        self.cell_value.set_rich_text(value);
        self
    }

    #[inline]
    pub fn set_error<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_error(value);
        self
    }

    #[inline]
    pub fn set_formula<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_formula(value);
        self
    }

    #[inline]
    pub fn set_formula_result_default<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_formula_result_default(value);
        self
    }

    #[inline]
    pub fn set_formula_result_number<T>(&mut self, value: T) -> &mut Self
    where
        T: Into<f64>,
    {
        self.cell_value.set_formula_result_number(value);
        self
    }

    #[inline]
    pub fn set_formula_result_bool(&mut self, value: bool) -> &mut Self {
        self.cell_value.set_formula_result_bool(value);
        self
    }

    #[inline]
    pub fn set_formula_result_error(&mut self, value: crate::CellErrorType) -> &mut Self {
        self.cell_value.set_formula_result_error(value);
        self
    }

    #[inline]
    pub fn set_formula_result_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.cell_value.set_formula_result_string(value);
        self
    }

    #[inline]
    pub fn set_formula_result_blank(&mut self) -> &mut Self {
        self.cell_value.set_formula_result_blank();
        self
    }

    #[inline]
    pub fn set_blank(&mut self) -> &mut Self {
        self.cell_value.set_blank();
        self
    }

    #[inline]
    pub(crate) fn set_shared_string_item(&mut self, value: &SharedStringItem) -> &mut Self {
        self.cell_value.set_shared_string_item(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn data_type(&self) -> &str {
        self.cell_value.data_type()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use data_type()")]
    pub fn get_data_type(&self) -> &str {
        self.data_type()
    }

    #[inline]
    #[must_use]
    pub fn raw_value(&self) -> &CellRawValue {
        self.cell_value.raw_value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use raw_value()")]
    pub fn get_raw_value(&self) -> &CellRawValue {
        self.raw_value()
    }

    #[inline]
    pub(crate) fn data_type_crate(&self) -> &str {
        self.cell_value.data_type_crate()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use data_type_crate()")]
    pub(crate) fn get_data_type_crate(&self) -> &str {
        self.data_type_crate()
    }

    #[inline]
    #[must_use]
    pub fn is_formula(&self) -> bool {
        self.cell_value.is_formula()
    }

    #[inline]
    #[must_use]
    pub fn formula(&self) -> &str {
        self.cell_value.formula()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use formula()")]
    pub fn get_formula(&self) -> &str {
        self.formula()
    }

    #[inline]
    #[must_use]
    pub fn formula_obj(&self) -> Option<&CellFormula> {
        self.cell_value.formula_obj()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use formula_obj()")]
    pub fn get_formula_obj(&self) -> Option<&CellFormula> {
        self.formula_obj()
    }

    #[inline]
    #[must_use]
    pub fn formula_shared_index(&self) -> Option<u32> {
        if let Some(v) = self.formula_obj() {
            if v.formula_type() == &CellFormulaValues::Shared {
                return Some(v.shared_index());
            }
        }
        None
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use formula_shared_index()")]
    pub fn get_formula_shared_index(&self) -> Option<u32> {
        self.formula_shared_index()
    }

    pub(crate) fn width_point(&self, column_font_size: f64) -> f64 {
        // get cell value len.
        let char_cnt = self.width_point_cell();

        // get font size.
        let font_size = match self.style().font() {
            Some(font) => font.font_size().val(),
            None => column_font_size,
        };

        let mut column_width = 1.4 * char_cnt;
        column_width = column_width * font_size / 11f64;

        column_width
    }

    #[deprecated(since = "3.0.0", note = "Use width_point()")]
    pub(crate) fn get_width_point(&self, column_font_size: f64) -> f64 {
        self.width_point(column_font_size)
    }

    pub(crate) fn width_point_cell(&self) -> f64 {
        let value = self.formatted_value();

        value.split('\n').fold(0f64, |mut acc, value| {
            let mut point = 0f64;
            for chr in value.chars() {
                let clen = if chr.len_utf8() > 1 { 1.5 } else { 1.0 };

                point += clen;
            }
            if point > acc {
                acc = point;
            }
            acc
        })
    }

    #[deprecated(since = "3.0.0", note = "Use width_point_cell()")]
    pub(crate) fn get_width_point_cell(&self) -> f64 {
        self.width_point_cell()
    }

    #[must_use]
    pub fn formatted_value(&self) -> String {
        let value = self.value();

        if matches!(
            self.raw_value(),
            CellRawValue::String(_) | CellRawValue::RichText(_)
        ) {
            return value.into_owned();
        }

        // convert value
        let result = match self.style().number_format() {
            Some(number_format) => to_formatted_string(&value, number_format.format_code()),
            None => to_formatted_string(&value, NumberingFormat::FORMAT_GENERAL),
        };
        result
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use formatted_value()")]
    pub fn get_formatted_value(&self) -> String {
        self.formatted_value()
    }

    // When opened in software such as Excel, it is visually blank.
    #[inline]
    pub(crate) fn is_visually_empty(&self) -> bool {
        self.cell_value.is_visually_empty()
            && self.style.is_visually_empty()
            && self.hyperlink.is_none()
    }

    /// Takes what the workbook's cell metadata says about the cell (`cm`)
    /// over to its formula.
    #[inline]
    pub(crate) fn resolve_cell_metadata(&mut self, cell_metadata: &CellMetadata) {
        if !self.cell_meta_index.has_value() {
            return;
        }
        if let (CellMetadataBlock::DynamicArray { collapsed }, Some(formula)) = (
            cell_metadata.block(self.cell_meta_index.value()),
            self.cell_value.formula.as_deref_mut(),
        ) {
            formula
                .set_dynamic_array(true)
                .set_dynamic_array_collapsed(collapsed);
        }
    }

    #[inline]
    pub(crate) fn set_obj(&mut self, cell: Self) -> &mut Self {
        self.cell_value = cell.cell_value;
        self.style = cell.style;
        self.hyperlink = cell.hyperlink;
        self.value_meta_index = cell.value_meta_index;
        self.show_phonetic = cell.show_phonetic;
        self
    }

    #[allow(clippy::many_single_char_names, reason = "the names of the attributes")]
    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        shared_string_table: &SharedStringTable,
        stylesheet: &Stylesheet,
        empty_flag: bool,
        formula_shared_list: &mut HashMap<u32, (String, Vec<FormulaToken>)>,
    ) {
        let mut type_value: String = String::new();
        let mut cell_reference: String = String::new();

        // (The attributes read in one pass, the first of each name: a sheet has
        // as many of these elements as cells.)
        let (mut r, mut s, mut t, mut cm, mut vm, mut ph) =
            (false, false, false, false, false, false);
        for attr in e.attributes().with_checks(false).flatten() {
            let seen = match attr.key.into_inner() {
                b"r" => &mut r,
                b"s" => &mut s,
                b"t" => &mut t,
                b"cm" => &mut cm,
                b"vm" => &mut vm,
                b"ph" => &mut ph,
                _ => continue,
            };
            if std::mem::replace(seen, true) {
                continue;
            }
            let v = get_attribute_value(&attr).unwrap();
            match attr.key.into_inner() {
                b"r" => {
                    cell_reference = v;
                    self.coordinate.set_coordinate(&cell_reference);
                }
                b"s" => {
                    if let Ok(id) = v.parse::<usize>() {
                        let style = stylesheet.style(id);
                        self.set_style(style);
                    }
                }
                b"t" => type_value = v,
                b"cm" => {
                    self.cell_meta_index.set_value_string(v);
                }
                b"vm" => {
                    self.value_meta_index.set_value_string(v);
                }
                _ => {
                    self.show_phonetic.set_value_string(v);
                }
            }
        }

        // (A cell without `r` is the one after the cell before it: the
        // coordinate was set so before reading.)
        if !r {
            cell_reference = self.coordinate.to_string();
        }

        if empty_flag {
            return;
        }

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => match e.name().into_inner() {
                    b"f" => {
                        let mut obj = CellFormula::default();
                        obj.set_attributes(reader, e, false, &cell_reference, formula_shared_list);
                        self.cell_value.set_formula_obj(obj);
                    }
                    // Inline string (`t="inlineStr"`): plain `<t>` or rich text
                    // runs `<r>`, the same content as a shared string item.
                    b"is" => {
                        let mut item = SharedStringItem::default();
                        item.read_until(reader, b"is");
                        if let Some(v) = item.rich_text() {
                            self.cell_value.set_rich_text_crate(v.clone());
                        } else if let Some(v) = item.text() {
                            self.set_value_string_crate(v.value());
                        } else {
                            self.set_value_string_crate("");
                        }
                    }
                    b"t" => {
                        if let Some(Ok(attribute)) = e.attributes().next() {
                            if attribute.key.into_inner() == b"xml:space"
                                && attribute.value.as_ref() == b"preserve"
                            {
                                reader.config_mut().trim_text(false);
                            }
                        }
                        let mut buf = Vec::new();
                        let text = crate::helper::utils::unescape_ooxml_string(crate::helper::utils::unescape_xml_text(&reader.read_text_into(e.name(), &mut buf).unwrap()));
                        self.set_value_string_crate(text);
                        reader.config_mut().trim_text(true);

                    }
                    b"v" => {
                        let mut buf = Vec::new();
                        let text = crate::helper::utils::unescape_ooxml_string(crate::helper::utils::unescape_xml_text(&reader.read_text_into(e.name(), &mut buf).unwrap()));
                        match type_value.as_str() {
                            "str" => {
                                self.set_value_string_crate(text);
                            }
                            "s" => {
                                if let Ok(index) = text.parse::<usize>() {
                                    if let Some(shared_string_item) =
                                        shared_string_table.shared_string_item().get(index)
                                    {
                                        self.set_shared_string_item(shared_string_item);
                                    }
                                }
                            }
                            "b" => {
                                let prm = text == "1";
                                self.set_value_bool_crate(prm);
                            }
                            "e" => {
                                self.set_error(text);
                            }
                            "" | "n" => {
                                self.set_value_crate(text);
                            }
                            _ => {}
                        }
                    }
                    _ => (),
                },
                Ok(Event::Empty(ref e)) => match e.name().into_inner() {
                    b"f" => {
                        let mut obj = CellFormula::default();
                        obj.set_attributes(reader, e, true, &cell_reference, formula_shared_list);
                        self.cell_value.set_formula_obj(obj);
                    }
                    // A self-closing `<v/>` (written by Excel/LibreOffice for an
                    // empty cached value) still carries the cell's declared type, so
                    // an empty-string formula result must keep `t="str"` on write.
                    b"v" => match type_value.as_str() {
                        "str" => {
                            self.set_value_string_crate(String::new());
                        }
                        "b" => {
                            self.set_value_bool_crate(false);
                        }
                        "e" => {
                            self.set_error(String::new());
                        }
                        "" | "n" => {
                            self.set_value_crate(String::new());
                        }
                        _ => {}
                    },
                    _ => (),
                },
                Ok(Event::End(ref e)) => if e.name().into_inner() == b"c" { return },
                Ok(Event::Eof) => panic!("Error: Could not find {} end element", "c"),
                Err(e) => panic!("Error at position {}: {:?}", reader.buffer_position(), e),
                _ => (),
            }
            buf.clear();
        }
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        shared_string_table: &RwLock<SharedStringTable>,
        stylesheet: &mut Stylesheet,
        formula_shared_list: &HashMap<u32, (String, Option<String>)>,
        cell_metadata: &mut CellMetadata,
        keep_empty: bool,
    ) {
        let empty_flag_value = self.cell_value.is_empty();
        let empty_flag_style = self.style.is_empty();
        if empty_flag_value && empty_flag_style && !keep_empty && !self.read_empty {
            return;
        }

        // c
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        let coordinate = self.coordinate.to_string();
        attributes.push(("r", &coordinate).into());
        if self.data_type_crate() == "s"
            || self.data_type_crate() == "b"
            || self.data_type_crate() == "str"
            || self.data_type_crate() == "e"
        {
            attributes.push(("t", self.data_type_crate()).into());
        }
        let xf_index_str: String;
        let xf_index = stylesheet.set_style(self.style());
        if xf_index > 0 {
            xf_index_str = xf_index.to_string();
            attributes.push(("s", &xf_index_str).into());
        }

        // The cell metadata of a dynamic array formula. What `cm` was in the
        // file read (cell_meta_index) says nothing here: the blocks are
        // numbered again as the workbook is written.
        let cell_meta_index_str: String;
        if let Some(v) = self.cell_value.formula.as_deref().filter(|v| v.dynamic_array()) {
            cell_meta_index_str = cell_metadata
                .dynamic_array_index(v.dynamic_array_collapsed())
                .to_string();
            attributes.push(("cm", &cell_meta_index_str).into());
        }

        // The value metadata: the rich value in the cell, while the cell
        // still holds the error that stands for it.
        let value_meta_index_str: String;
        if self.value_meta_index.has_value()
            && self.data_type_crate() == "e"
            && cell_metadata.use_value(self.value_meta_index.value())
        {
            value_meta_index_str = self.value_meta_index.value().to_string();
            attributes.push(("vm", &value_meta_index_str).into());
        }

        if self.show_phonetic.value() {
            attributes.push(("ph", "1").into());
        }

        if empty_flag_value {
            write_start_tag(writer, "c", attributes, true);
            return;
        }

        write_start_tag(writer, "c", attributes, false);
        // f
        if let Some(v) = &self.cell_value.formula {
            v.write_to(writer, &coordinate, formula_shared_list);
        }

        // v
        if self.cell_value.is_value_empty() {
            write_start_tag(writer, "v", vec![], true);
        } else {
            // (A text result that starts or ends with white space keeps it.)
            let value = self.value();
            let preserve = self.data_type_crate() == "str"
                && (value.starts_with(char::is_whitespace) || value.ends_with(char::is_whitespace));
            let attributes: crate::structs::AttrCollection = if preserve {
                vec![("xml:space", "preserve").into()]
            } else {
                vec![]
            };
            write_start_tag(writer, "v", attributes, false);

            // todo use typed value
            match self.data_type_crate() {
                "s" => {
                    let val_index = shared_string_table
                        .write()
                        .unwrap()
                        .set_cell(self.cell_value());
                    write_text_node(writer, val_index.to_string());
                }
                "str" => {
                    write_text_node_conversion(writer, crate::helper::utils::escape_ooxml_string(&self.value()).into_owned());
                }
                "b" => {
                    let upper_value = self.value().to_uppercase();
                    let prm = if upper_value == "TRUE" { "1" } else { "0" };
                    write_text_node(writer, prm);
                }
                "e" => {
                    write_text_node(writer, self.value());
                }
                _ => write_text_node_conversion(writer, self.value()),
            }
            write_end_tag(writer, "v");
        }

        write_end_tag(writer, "c");
    }
}
impl AdjustmentCoordinate for Cell {
    #[inline]
    fn adjustment_insert_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        self.coordinate.adjustment_insert_coordinate(
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );
        // The range an array formula fills moves with its cell.
        if let Some(formula) = self.cell_value.formula.as_deref_mut() {
            formula.adjustment_insert_reference(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }

    #[inline]
    fn adjustment_remove_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        self.coordinate.adjustment_remove_coordinate(
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );
        // The range an array formula fills moves with its cell.
        if let Some(formula) = self.cell_value.formula.as_deref_mut() {
            formula.adjustment_remove_reference(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }
}
impl AdjustmentCoordinateWith2Sheet for Cell {
    #[inline]
    fn adjustment_insert_coordinate_with_2sheet(
        &mut self,
        self_sheet_name: &str,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        self.cell_value.adjustment_insert_coordinate_with_2sheet(
            self_sheet_name,
            sheet_name,
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );
    }

    #[inline]
    fn adjustment_remove_coordinate_with_2sheet(
        &mut self,
        self_sheet_name: &str,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        self.cell_value.adjustment_remove_coordinate_with_2sheet(
            self_sheet_name,
            sheet_name,
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_string_that_looks_numeric_stays_string() {
        let mut reader = Reader::from_str(r#"<c r="A1" t="inlineStr"><is><t>0050</t></is></c>"#);
        let cell_start = match reader.read_event().unwrap() {
            Event::Start(event) => event,
            event => panic!("expected cell start event, got {event:?}"),
        };
        let mut cell = Cell::default();
        let mut formula_shared_list = HashMap::new();

        cell.set_attributes(
            &mut reader,
            &cell_start,
            &SharedStringTable::default(),
            &Stylesheet::default(),
            false,
            &mut formula_shared_list,
        );

        assert_eq!(cell.value(), "0050");
        assert_eq!(cell.formatted_value(), "0050");
        assert_eq!(cell.data_type(), "s");
        assert!(cell.value_number().is_none());
    }

    fn read_cell(xml: &str) -> Cell {
        let mut reader = Reader::from_str(xml);
        let cell_start = match reader.read_event().unwrap() {
            Event::Start(event) => event,
            event => panic!("expected cell start event, got {event:?}"),
        };
        let mut cell = Cell::default();
        let mut formula_shared_list = HashMap::new();
        cell.set_attributes(
            &mut reader,
            &cell_start,
            &SharedStringTable::default(),
            &Stylesheet::default(),
            false,
            &mut formula_shared_list,
        );
        cell
    }

    #[test]
    fn inline_rich_text_keeps_every_run() {
        let cell = read_cell(
            r#"<c r="A1" t="inlineStr"><is><r><t>Hello </t></r><r><rPr><b/><color rgb="FFFF0000"/></rPr><t>World</t></r></is></c>"#,
        );
        assert_eq!(cell.value(), "Hello World");
        let rich = cell.cell_value.rich_text().expect("rich text");
        let runs = rich.rich_text_elements();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].text(), "Hello ");
        assert_eq!(runs[1].text(), "World");
        assert!(runs[1].run_properties().unwrap().bold());
    }

    #[test]
    fn inline_string_ignores_phonetic_text() {
        let cell = read_cell(
            r#"<c r="A1" t="inlineStr"><is><t>漢字</t><rPh sb="0" eb="2"><t>カンジ</t></rPh></is></c>"#,
        );
        assert_eq!(cell.value(), "漢字");
    }

    #[test]
    fn empty_string_formula_result_keeps_str_type() {
        // Excel/LibreOffice write an empty cached result as a self-closing `<v/>`.
        let mut reader = Reader::from_str(r#"<c r="A1" t="str"><f>IF(TRUE,"","x")</f><v/></c>"#);
        let cell_start = match reader.read_event().unwrap() {
            Event::Start(event) => event,
            event => panic!("expected cell start event, got {event:?}"),
        };
        let mut cell = Cell::default();
        let mut formula_shared_list = HashMap::new();

        cell.set_attributes(
            &mut reader,
            &cell_start,
            &SharedStringTable::default(),
            &Stylesheet::default(),
            false,
            &mut formula_shared_list,
        );

        assert_eq!(cell.formula(), "IF(TRUE,\"\",\"x\")");
        assert_eq!(cell.value(), "");
        // The writer emits `t` from `data_type_crate`; it must stay "str" so the
        // empty-string result is not silently downgraded to a blank/untyped cell.
        assert_eq!(cell.data_type_crate(), "str");
    }
}
