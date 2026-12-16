use std::fmt::Write as _;
use std::{
    borrow::Cow,
    str::FromStr,
};

use super::{
    RichText,
    SharedStringItem,
    Text,
};
use crate::{
    CellErrorType,
    structs::{
        CellFormula,
        CellRawValue,
    },
};

#[derive(Clone, Default, Debug, PartialEq, PartialOrd)]
pub struct CellValue {
    pub(crate) raw_value: CellRawValue,
    pub(crate) formula:   Option<Box<CellFormula>>,
    /// The furigana of the shared string read, with the text they are of:
    /// written back while the cell still has that text.
    pub(crate) phonetic:  Option<(Box<str>, Box<str>)>,
}

/// The furigana of a cell's text (its `rPh` and `phoneticPr`) with the text
/// they are of, as [`CellValue::furigana`] takes them out of a cell and
/// [`CellValue::set_furigana`] gives them to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Furigana {
    text: Box<str>,
    raw:  Box<str>,
}

impl CellValue {
    #[inline]
    #[must_use]
    pub fn data_type(&self) -> &str {
        self.raw_value.data_type()
    }

    #[inline]
    #[must_use]
    pub fn raw_value(&self) -> &CellRawValue {
        &self.raw_value
    }

    #[inline]
    pub(crate) fn type_code(&self) -> &str {
        match &self.formula {
            Some(_) => match &self.raw_value {
                CellRawValue::String(_) | CellRawValue::RichText(_) => "str",
                CellRawValue::Bool(_) => "b",
                CellRawValue::Error(_) => "e",
                CellRawValue::Numeric(_) => "n",
                CellRawValue::CalcError(_) => self.raw_value.data_type(),
                CellRawValue::Empty => "",
            },
            None => self.raw_value.data_type(),
        }
    }

    #[inline]
    #[must_use]
    pub fn value(&self) -> Cow<'static, str> {
        self.raw_value.to_string().into()
    }

    #[inline]
    #[must_use]
    pub fn value_number(&self) -> Option<f64> {
        self.raw_value.number()
    }

    #[inline]
    pub(crate) fn text(&self) -> Option<Text> {
        self.raw_value.text()
    }

    #[inline]
    pub(crate) fn rich_text(&self) -> Option<RichText> {
        self.raw_value.rich_text()
    }

    /// Set the raw value after trying to convert `value` into one of the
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
        self.raw_value = Self::guess_typed_data(&value.into());
        self.remove_formula();
        self
    }

    #[inline]
    pub(crate) fn set_result<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.raw_value = Self::guess_typed_data(&value.into());
        self
    }

    #[inline]
    pub fn set_value_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.raw_value = CellRawValue::String(value.into().into());
        self.remove_formula();
        self
    }

    #[inline]
    pub(crate) fn set_result_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.raw_value = CellRawValue::String(value.into().into());
        self
    }

    #[inline]
    pub(crate) fn set_result_rich_text(&mut self, value: RichText) -> &mut Self {
        self.raw_value = CellRawValue::RichText(value);
        self
    }

    #[inline]
    pub fn set_value_bool(&mut self, value: bool) -> &mut Self {
        self.raw_value = CellRawValue::Bool(value);
        self.remove_formula();
        self
    }

    #[inline]
    pub(crate) fn set_result_bool(&mut self, value: bool) -> &mut Self {
        self.raw_value = CellRawValue::Bool(value);
        self
    }

    #[inline]
    pub fn set_value_number<T>(&mut self, value: T) -> &mut Self
    where
        T: Into<f64>,
    {
        self.raw_value = Self::numeric_raw_value(value.into());
        self.remove_formula();
        self
    }

    #[inline]
    pub fn set_rich_text(&mut self, value: RichText) -> &mut Self {
        self.raw_value = CellRawValue::RichText(value);
        self.remove_formula();
        self
    }

    #[inline]
    pub fn set_blank(&mut self) -> &mut Self {
        self.raw_value = CellRawValue::Empty;
        self.remove_formula();
        self
    }

    #[inline]
    #[must_use]
    pub fn is_formula(&self) -> bool {
        self.formula.is_some()
    }

    #[inline]
    #[must_use]
    pub fn formula(&self) -> &str {
        match &self.formula {
            Some(v) => v.text(),
            None => "",
        }
    }

    #[inline]
    #[must_use]
    pub fn formula_obj(&self) -> Option<&CellFormula> {
        self.formula.as_deref()
    }

    /// The formula of the cell, to change it where it is.
    #[inline]
    pub fn formula_obj_mut(&mut self) -> Option<&mut CellFormula> {
        self.formula.as_deref_mut()
    }

    #[inline]
    pub fn set_formula<S: Into<String>>(&mut self, value: S) -> &mut Self {
        let mut obj = CellFormula::default();
        obj.set_text(value.into());
        self.formula = Some(Box::new(obj));
        self
    }

    #[inline]
    pub fn set_formula_obj(&mut self, value: CellFormula) -> &mut Self {
        self.formula = Some(Box::new(value));
        self
    }

    #[inline]
    pub fn remove_formula(&mut self) -> &mut Self {
        self.formula = None;
        self
    }

    #[inline]
    pub fn set_formula_result_default<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.set_result(value);
        self
    }

    /// Sets a formula cached result as a numeric value.
    ///
    /// This method only updates the cached value (`<v>`) and does not remove
    /// the formula object (`<f>`).
    #[inline]
    pub fn set_formula_result_number<T>(&mut self, value: T) -> &mut Self
    where
        T: Into<f64>,
    {
        self.raw_value = Self::numeric_raw_value(value.into());
        self
    }

    /// Sets a formula cached result as a boolean value.
    ///
    /// This method only updates the cached value (`<v>`) and does not remove
    /// the formula object (`<f>`).
    #[inline]
    pub fn set_formula_result_bool(&mut self, value: bool) -> &mut Self {
        self.raw_value = CellRawValue::Bool(value);
        self
    }

    /// Sets a formula cached result as an Excel error value.
    ///
    /// This method only updates the cached value (`<v>`) and does not remove
    /// the formula object (`<f>`).
    #[inline]
    pub fn set_formula_result_error(&mut self, value: CellErrorType) -> &mut Self {
        self.raw_value = CellRawValue::Error(value);
        self
    }

    /// Sets a formula cached result as a string value.
    ///
    /// This method only updates the cached value (`<v>`) and does not remove
    /// the formula object (`<f>`).
    #[inline]
    pub fn set_formula_result_string<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.raw_value = CellRawValue::String(value.into().into());
        self
    }

    /// Sets what the cell holds (a constant, or the result of its formula)
    /// as it is; the formula stays. Text that is already shared
    /// (`CellRawValue::String`) is not copied.
    #[inline]
    pub fn set_raw_value(&mut self, value: CellRawValue) -> &mut Self {
        self.raw_value = value;
        self
    }

    /// Sets a formula cached result as blank.
    ///
    /// This method only updates the cached value (`<v>`) and does not remove
    /// the formula object (`<f>`).
    #[inline]
    pub fn set_formula_result_blank(&mut self) -> &mut Self {
        self.raw_value = CellRawValue::Empty;
        self
    }

    #[inline]
    pub fn set_error<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.set_result(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.raw_value.is_error()
    }

    #[inline]
    pub(crate) fn set_shared_string_item(&mut self, value: &SharedStringItem) -> &mut Self {
        if let Some(v) = value.text() {
            // (The cells of one shared string share its text.)
            self.raw_value = CellRawValue::String(value.shared_text(v.value()));
            self.remove_formula();
        }
        if let Some(v) = value.rich_text() {
            self.set_rich_text(v.clone());
        }
        // (An empty item, `<si><t/></si>`, is an empty string: not a blank
        // cell, which COUNTA and ISBLANK tell apart.)
        if value.text().is_none() && value.rich_text().is_none() {
            self.set_value_string("");
        }
        self.phonetic = value.phonetic().map(|p| (value.plain_text().into(), p.into()));
        self
    }

    /// The furigana read for the cell, while it has the text they are of.
    pub(crate) fn phonetic(&self) -> Option<&str> {
        let (text, raw) = self.phonetic.as_ref()?;
        let now = match &self.raw_value {
            CellRawValue::String(s) => s.to_string(),
            CellRawValue::RichText(r) => r.text().to_string(),
            _ => return None,
        };
        (now == **text).then_some(&**raw)
    }

    /// The text of the cell, when it has one (a string or rich text).
    fn current_text(&self) -> Option<String> {
        match &self.raw_value {
            CellRawValue::String(s) => Some(s.to_string()),
            CellRawValue::RichText(r) => Some(r.text().to_string()),
            _ => None,
        }
    }

    /// The furigana of the text (`rPh`): for each run, the range of the
    /// text it is the reading of (`start` and `end`, offsets in UTF-16 code
    /// units) and the reading. Empty when it has none.
    #[must_use]
    pub fn phonetic_runs(&self) -> Vec<(u32, u32, String)> {
        let Some(raw) = self.phonetic() else { return Vec::new() };
        let mut reader = quick_xml::Reader::from_str(raw);
        let mut runs = Vec::new();
        let mut current: Option<(u32, u32, String)> = None;
        let mut in_t = false;
        loop {
            match reader.read_event() {
                Ok(quick_xml::events::Event::Start(e)) => match e.name().as_ref() {
                    b"rPh" => {
                        let num = |key: &[u8]| {
                            crate::reader::driver::get_attribute(&e, key).and_then(|v| v.parse().ok()).unwrap_or(0)
                        };
                        current = Some((num(b"sb"), num(b"eb"), String::new()));
                    }
                    b"t" => in_t = true,
                    _ => {}
                },
                Ok(quick_xml::events::Event::Text(t)) if in_t => {
                    if let Some((_, _, text)) = &mut current {
                        text.push_str(&crate::helper::utils::unescape_ooxml_string(crate::helper::utils::unescape_xml_text(&t)));
                    }
                }
                Ok(quick_xml::events::Event::End(e)) => match e.name().as_ref() {
                    b"t" => in_t = false,
                    b"rPh" => runs.extend(current.take()),
                    _ => {}
                },
                Ok(quick_xml::events::Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
        runs
    }

    /// How the furigana are written (`type` of `phoneticPr`:
    /// `fullwidthKatakana` when none is given, `halfwidthKatakana`,
    /// `Hiragana`, `noConversion`). None when the text has no furigana.
    #[must_use]
    pub fn phonetic_type(&self) -> Option<String> {
        let raw = self.phonetic()?;
        let at = raw.find("<phoneticPr")?;
        let tag = &raw[at..at + raw[at..].find('>')?];
        let key = " type=\"";
        Some(tag.find(key).map_or_else(
            || "fullwidthKatakana".to_string(),
            |i| {
                let rest = &tag[i + key.len()..];
                rest[..rest.find('"').unwrap_or(rest.len())].to_string()
            },
        ))
    }

    /// How the furigana of the text are shown (its Phonetic Settings: the
    /// kind of characters, the alignment, the font). None when the text has
    /// neither furigana nor settings of its own (the sheet's are used).
    #[must_use]
    pub fn phonetic_properties(&self) -> Option<crate::structs::PhoneticProperties> {
        let raw = self.phonetic()?;
        let at = raw.find("<phoneticPr")?;
        let tag = &raw[at..at + raw[at..].find('>')?];
        Some(crate::structs::PhoneticProperties::parse(tag))
    }

    /// How the furigana of the text are shown, as Excel 2021 shows them
    /// (`PHONETIC`, `Range.Phonetic`): as the text says (`phoneticPr`);
    /// readings without a `phoneticPr` in half-width katakana, not aligned
    /// (Excel writes them so when it saves them again); a text without
    /// readings as its sheet says (`sheet`), else the default.
    #[must_use]
    pub fn phonetic_shown(&self, sheet: Option<&crate::structs::PhoneticProperties>) -> crate::structs::PhoneticProperties {
        use crate::structs::{PhoneticAlignment, PhoneticProperties, PhoneticType};
        if let Some(own) = self.phonetic_properties() {
            return own;
        }
        if self.phonetic().is_some_and(|raw| raw.contains("<rPh")) {
            let mut half = PhoneticProperties::default();
            half.set_phonetic_type(PhoneticType::HalfwidthKatakana);
            half.set_alignment(PhoneticAlignment::NoControl);
            return half;
        }
        sheet.copied().unwrap_or_default()
    }

    /// Sets how the furigana of the text are shown, keeping its furigana
    /// (`None`: the default, and no settings of its own when it has no
    /// furigana). A cell without text takes none.
    pub fn set_phonetic_properties(&mut self, value: Option<&crate::structs::PhoneticProperties>) -> &mut Self {
        let Some(text) = self.current_text() else {
            self.phonetic = None;
            return self;
        };
        let runs: String = self.phonetic().map(|raw| raw[..raw.find("<phoneticPr").unwrap_or(raw.len())].to_string()).unwrap_or_default();
        let raw = match value {
            Some(p) => format!("{runs}{}", p.to_xml()),
            None if runs.is_empty() => {
                self.phonetic = None;
                return self;
            }
            None => format!("{runs}{}", crate::structs::PhoneticProperties::default().to_xml()),
        };
        self.phonetic = Some((text.into(), raw.into()));
        self
    }

    /// Gives the text of the cell these furigana: runs of (`start`, `end`
    /// in UTF-16 code units of the text, reading), written as `kind` (see
    /// [`CellValue::phonetic_type`]; None for the default). No runs remove
    /// them. They stay while the cell keeps this text; a cell without text
    /// takes none.
    pub fn set_phonetic_runs(&mut self, runs: &[(u32, u32, String)], kind: Option<&str>) -> &mut Self {
        let text = match self.current_text() {
            Some(text) if !runs.is_empty() => text,
            _ => {
                self.phonetic = None;
                return self;
            }
        };
        let mut raw = String::new();
        for (start, end, reading) in runs {
            let _ = write!(
                raw,
                "<rPh sb=\"{start}\" eb=\"{end}\"><t>{}</t></rPh>",
                quick_xml::escape::escape(crate::helper::utils::escape_ooxml_string(reading).as_ref())
            );
        }
        // The settings the text has (alignment, font) stay; the kind is `kind`.
        let mut props = self.phonetic_properties().unwrap_or_default();
        props.set_phonetic_type(
            kind.and_then(crate::structs::PhoneticType::parse)
                .unwrap_or_default(),
        );
        raw.push_str(&props.to_xml());
        self.phonetic = Some((text.into(), raw.into()));
        self
    }

    /// The furigana of the text and how they are shown, as they are, to give
    /// a cell its text is moved or copied to ([`CellValue::set_furigana`]).
    /// None when the cell has none.
    #[must_use]
    pub fn furigana(&self) -> Option<Furigana> {
        let raw = self.phonetic()?;
        let (text, _) = self.phonetic.as_ref()?;
        Some(Furigana {
            text: text.clone(),
            raw:  raw.into(),
        })
    }

    /// Gives the cell the furigana of another (a copy or a move, which Excel
    /// makes with them): they are kept while the cell has the text they are
    /// of. None removes them.
    pub fn set_furigana(&mut self, value: Option<&Furigana>) -> &mut Self {
        self.phonetic = value.map(|f| (f.text.clone(), f.raw.clone()));
        self
    }

    /// A value written over the cell, as Excel 2021 writes one (`Value`,
    /// `Formula`, typing): the readings of the old text go, even when the
    /// text is the same; how they are shown (`phoneticPr`, `Phonetic.
    /// CharacterType`) stays when the cell held text and gets text again
    /// (`text`), and goes for a number, a formula or nothing.
    pub fn forget_readings(&mut self, text: Option<&str>) -> &mut Self {
        let kept = match text {
            Some(t) if self.formula.is_none() => self.phonetic_properties().map(|p| (Box::<str>::from(t), p.to_xml().into())),
            _ => None,
        };
        self.phonetic = kept;
        self
    }

    /// xlsx can't store NaN or infinity as a number, so they become `#NUM!`
    /// like the result of an invalid calculation in Excel.
    #[inline]
    fn numeric_raw_value(value: f64) -> CellRawValue {
        if value.is_finite() {
            CellRawValue::Numeric(value)
        } else {
            CellRawValue::Error(CellErrorType::Num)
        }
    }

    #[inline]
    pub(crate) fn guess_typed_data(value: &str) -> CellRawValue {
        // A number first (as most are): no text below reads as one.
        if let Some(f) = value.parse::<f64>().ok().filter(|f| f.is_finite()) {
            return CellRawValue::Numeric(f);
        }
        let uppercase_value = value.to_uppercase();

        match uppercase_value.as_str() {
            "" => CellRawValue::Empty,
            "TRUE" => CellRawValue::Bool(true),
            "FALSE" => CellRawValue::Bool(false),
            _ => {
                if let Ok(error_type) = CellErrorType::from_str(&uppercase_value) {
                    CellRawValue::Error(error_type)
                } else {
                    CellRawValue::String(value.into())
                }
            }
        }
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.is_value_empty() && self.is_formula_empty()
    }

    #[inline]
    pub(crate) fn is_value_empty(&self) -> bool {
        self.raw_value.is_empty()
    }

    #[inline]
    pub(crate) fn is_formula_empty(&self) -> bool {
        !self.is_formula()
    }

    // When opened in software such as Excel, it is visually blank.
    #[inline]
    pub(crate) fn is_visually_empty(&self) -> bool {
        self.value() == "" && self.is_formula_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_value() {
        let mut obj = CellValue::default();

        obj.set_value_string(String::from("TEST"));
        assert_eq!(obj.value(), "TEST");
        assert!(obj.value_number().is_none());

        obj.set_value_string("TEST");
        assert_eq!(obj.value(), "TEST");

        obj.set_value_bool(true);
        assert_eq!(obj.value(), "TRUE");

        obj.set_value_number(1);
        assert_eq!(obj.value(), "1");

        obj.set_blank();
        assert_eq!(obj.value(), "");

        obj.set_error("#NUM!");
        assert_eq!(obj.value(), "#NUM!");
    }

    #[test]
    fn error_checking() {
        let path = std::path::Path::new("./tests/test_files/pr_204.xlsx");
        let book = crate::reader::xlsx::read(path).unwrap();
        let sheet = book.sheet(0).unwrap();

        let cell = sheet.cell_value("A1");
        assert!(cell.raw_value.is_error());
        assert_eq!(cell.raw_value, CellRawValue::Error(CellErrorType::Div0));

        let cell = sheet.cell_value("A2");
        assert!(cell.raw_value.is_error());
        assert_eq!(cell.raw_value, CellRawValue::Error(CellErrorType::Name));

        let cell = sheet.cell_value("A3");
        assert!(cell.raw_value.is_error());
        assert_eq!(cell.raw_value, CellRawValue::Error(CellErrorType::Ref));

        let cell = sheet.cell_value("A4");
        assert!(cell.raw_value.is_error());
        assert_eq!(cell.raw_value, CellRawValue::Error(CellErrorType::Value));

        let cell = sheet.cell_value("A5");
        assert!(cell.raw_value.is_error());
        assert_eq!(cell.raw_value, CellRawValue::Error(CellErrorType::NA));

        let cell = sheet.cell_value("A6");
        assert!(cell.raw_value.is_error());
        assert_eq!(cell.raw_value, CellRawValue::Error(CellErrorType::Num));

        let cell = sheet.cell_value("A7");
        assert!(cell.raw_value.is_error());
        assert_eq!(cell.raw_value, CellRawValue::Error(CellErrorType::Null));
    }

    #[test]
    fn formula_cached_value_data_type_tracks_raw_value_kind() {
        let mut obj = CellValue::default();

        obj.set_formula("1+1").set_formula_result_default("2");
        assert_eq!(obj.type_code(), "n");

        obj.set_formula_result_default("TRUE");
        assert_eq!(obj.type_code(), "b");

        obj.set_formula_result_default("#N/A");
        assert_eq!(obj.type_code(), "e");

        obj.set_formula_result_default("OK");
        assert_eq!(obj.type_code(), "str");

        obj.set_formula_result_default("");
        assert_eq!(obj.type_code(), "");

        obj.remove_formula();
        obj.set_value_string("OK");
        assert_eq!(obj.type_code(), "s");
    }

    #[test]
    fn typed_formula_result_helpers_preserve_formula() {
        let mut obj = CellValue::default();
        obj.set_formula("A1+1");

        obj.set_formula_result_number(3.5);
        assert_eq!(obj.formula(), "A1+1");
        assert_eq!(obj.raw_value, CellRawValue::Numeric(3.5));

        obj.set_formula_result_bool(false);
        assert_eq!(obj.formula(), "A1+1");
        assert_eq!(obj.raw_value, CellRawValue::Bool(false));

        obj.set_formula_result_error(CellErrorType::Ref);
        assert_eq!(obj.formula(), "A1+1");
        assert_eq!(obj.raw_value, CellRawValue::Error(CellErrorType::Ref));

        obj.set_formula_result_string("OK");
        assert_eq!(obj.formula(), "A1+1");
        assert!(matches!(
            &obj.raw_value,
            CellRawValue::String(value) if value.as_ref() == "OK"
        ));

        obj.set_formula_result_blank();
        assert_eq!(obj.formula(), "A1+1");
        assert_eq!(obj.raw_value, CellRawValue::Empty);
    }
}
