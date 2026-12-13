use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
    },
    structs::{
        BooleanValue,
        EnumValue,
        OrientationValues,
        UInt32Value,
        Relationships,
    },
    writer::driver::write_start_tag,
};

#[derive(Clone, Default, Debug)]
pub struct PageSetup {
    paper_size:     UInt32Value,
    orientation:    EnumValue<OrientationValues>,
    scale:          UInt32Value,
    fit_to_height:  UInt32Value,
    fit_to_width:   UInt32Value,
    fit_to_page:    BooleanValue,
    horizontal_dpi: UInt32Value,
    vertical_dpi:   UInt32Value,
    /// The settings of the printer (`xl/printerSettings/printerSettings1.bin`),
    /// kept as read.
    object_data:    Option<crate::structs::KeptPart>,
    /// The attributes not modelled above (`blackAndWhite`, `firstPageNumber`,
    /// `useFirstPageNumber`, `pageOrder`, `cellComments`, `errors`...), as read.
    other_attributes: Vec<(Box<str>, Box<str>)>,
}

impl PageSetup {
    #[inline]
    #[must_use]
    pub fn paper_size(&self) -> u32 {
        self.paper_size.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use paper_size()")]
    pub fn get_paper_size(&self) -> u32 {
        self.paper_size()
    }

    #[inline]
    pub fn set_paper_size(&mut self, value: u32) -> &mut Self {
        self.paper_size.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn orientation(&self) -> &OrientationValues {
        self.orientation.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use orientation()")]
    pub fn get_orientation(&self) -> &OrientationValues {
        self.orientation()
    }

    #[inline]
    pub fn set_orientation(&mut self, value: OrientationValues) -> &mut Self {
        self.orientation.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn scale(&self) -> u32 {
        self.scale.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use scale()")]
    pub fn get_scale(&self) -> u32 {
        self.scale()
    }

    #[inline]
    pub fn set_scale(&mut self, value: u32) -> &mut Self {
        self.scale.set_value(value);
        self
    }

    /// Takes the attribute away: Excel's default (100%), which Excel does not write.
    #[inline]
    pub fn remove_scale(&mut self) -> &mut Self {
        self.scale.remove_value();
        self
    }

    #[inline]
    #[must_use]
    pub fn fit_to_height(&self) -> u32 {
        self.fit_to_height.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use fit_to_height()")]
    pub fn get_fit_to_height(&self) -> u32 {
        self.fit_to_height()
    }

    #[inline]
    pub fn set_fit_to_height(&mut self, value: u32) -> &mut Self {
        self.fit_to_height.set_value(value);
        self
    }

    /// Takes the attribute away: Excel's default (1 page), which Excel does not write.
    #[inline]
    pub fn remove_fit_to_height(&mut self) -> &mut Self {
        self.fit_to_height.remove_value();
        self
    }

    #[inline]
    #[must_use]
    pub fn fit_to_width(&self) -> u32 {
        self.fit_to_width.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use fit_to_width()")]
    pub fn get_fit_to_width(&self) -> u32 {
        self.fit_to_width()
    }

    #[inline]
    pub fn set_fit_to_width(&mut self, value: u32) -> &mut Self {
        self.fit_to_width.set_value(value);
        self
    }

    /// Takes the attribute away: Excel's default (1 page), which Excel does not write.
    #[inline]
    pub fn remove_fit_to_width(&mut self) -> &mut Self {
        self.fit_to_width.remove_value();
        self
    }

    /// Whether the sheet is scaled to `fit_to_width` x `fit_to_height` pages
    /// instead of using `scale`. Stored as `<pageSetUpPr fitToPage="1"/>`
    /// in the sheet properties.
    #[inline]
    #[must_use]
    pub fn fit_to_page(&self) -> bool {
        self.fit_to_page.value()
    }

    #[inline]
    pub fn set_fit_to_page(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it: one read from a file is kept.)
        if !value {
            self.fit_to_page.remove_value();
            return self;
        }
        self.fit_to_page.set_value(value);
        self
    }

    #[inline]
    pub(crate) fn has_fit_to_page(&self) -> bool {
        self.fit_to_page.has_value()
    }

    #[inline]
    pub(crate) fn fit_to_page_str(&self) -> &str {
        self.fit_to_page.value_string()
    }

    #[inline]
    pub(crate) fn set_fit_to_page_str(&mut self, value: &str) -> &mut Self {
        self.fit_to_page.set_value_string(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn horizontal_dpi(&self) -> u32 {
        self.horizontal_dpi.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use horizontal_dpi()")]
    pub fn get_horizontal_dpi(&self) -> u32 {
        self.horizontal_dpi()
    }

    #[inline]
    pub fn set_horizontal_dpi(&mut self, value: u32) -> &mut Self {
        self.horizontal_dpi.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn vertical_dpi(&self) -> u32 {
        self.vertical_dpi.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use vertical_dpi()")]
    pub fn get_vertical_dpi(&self) -> u32 {
        self.vertical_dpi()
    }

    #[inline]
    pub fn set_vertical_dpi(&mut self, value: u32) -> &mut Self {
        self.vertical_dpi.set_value(value);
        self
    }

    /// The part of the settings of the printer, to write.
    pub(crate) fn object_part(&self) -> Option<&crate::structs::KeptPart> {
        self.object_data.as_ref()
    }

    #[inline]
    #[must_use]
    pub fn object_data(&self) -> Option<&[u8]> {
        self.object_data.as_ref().and_then(crate::structs::KeptPart::bytes)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use object_data()")]
    pub fn get_object_data(&self) -> Option<&[u8]> {
        self.object_data()
    }

    #[inline]
    pub fn object_data_mut(&mut self) -> Option<&mut Vec<u8>> {
        self.object_data.as_mut().and_then(crate::structs::KeptPart::bytes_mut)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use object_data_mut()")]
    pub fn get_object_data_mut(&mut self) -> Option<&mut Vec<u8>> {
        self.object_data_mut()
    }

    #[inline]
    pub fn set_object_data(&mut self, value: impl Into<Vec<u8>>) -> &mut Self {
        let path = self.object_data.as_ref().map_or_else(
            || format!("{}/printerSettings1.bin", crate::helper::const_str::PKG_PRNTR_SETTINGS),
            |part| part.path().to_string(),
        );
        self.object_data = Some(crate::structs::KeptPart::binary(
            &path,
            crate::helper::const_str::PRNTR_SETTINGS_TYPE,
            value.into(),
        ));
        self
    }

    /// Whether `fitToWidth` is in the file: when it is not, Excel fits the
    /// sheet to 1 page wide (`fit_to_width()` says 0 then, which in the file
    /// means as many pages as needed).
    #[inline]
    #[must_use]
    pub fn has_fit_to_width(&self) -> bool {
        self.fit_to_width.has_value()
    }

    /// Whether `fitToHeight` is in the file (see `has_fit_to_width`).
    #[inline]
    #[must_use]
    pub fn has_fit_to_height(&self) -> bool {
        self.fit_to_height.has_value()
    }

    fn other(&self, name: &str) -> Option<&str> {
        self.other_attributes.iter().find(|(k, _)| &**k == name).map(|(_, v)| &**v)
    }

    fn set_other(&mut self, name: &str, value: Option<String>) {
        self.other_attributes.retain(|(k, _)| &**k != name);
        if let Some(value) = value {
            self.other_attributes.push((name.into(), value.into()));
        }
    }

    /// Whether the sheet is printed in black and white (`blackAndWhite`).
    #[inline]
    #[must_use]
    pub fn black_and_white(&self) -> bool {
        matches!(self.other("blackAndWhite"), Some("1" | "true"))
    }

    #[inline]
    pub fn set_black_and_white(&mut self, value: bool) -> &mut Self {
        self.set_other("blackAndWhite", value.then(|| "1".to_string()));
        self
    }

    /// The order the pages are printed in: `downThenOver` (the default) or
    /// `overThenDown`.
    #[inline]
    #[must_use]
    pub fn page_order(&self) -> &str {
        self.other("pageOrder").unwrap_or("downThenOver")
    }

    #[inline]
    pub fn set_page_order(&mut self, value: &str) -> &mut Self {
        self.set_other(
            "pageOrder",
            (value != "downThenOver").then(|| value.to_string()),
        );
        self
    }

    /// The number of the first page, when the sheet sets one
    /// (`useFirstPageNumber` with `firstPageNumber`); None for automatic.
    #[inline]
    #[must_use]
    pub fn first_page_number(&self) -> Option<u32> {
        if !matches!(self.other("useFirstPageNumber"), Some("1" | "true")) {
            return None;
        }
        Some(self.other("firstPageNumber").and_then(|v| v.parse().ok()).unwrap_or(1))
    }

    #[inline]
    pub fn set_first_page_number(&mut self, value: Option<u32>) -> &mut Self {
        self.set_other("firstPageNumber", value.map(|v| v.to_string()));
        self.set_other("useFirstPageNumber", value.map(|_| "1".to_string()));
        self
    }

    /// 簡易印刷 (`draft`).
    #[inline]
    #[must_use]
    pub fn draft(&self) -> bool {
        matches!(self.other("draft"), Some("1" | "true"))
    }

    #[inline]
    pub fn set_draft(&mut self, value: bool) -> &mut Self {
        self.set_other("draft", value.then(|| "1".to_string()));
        self
    }

    /// How the comments are printed (`cellComments`): `none` (the default),
    /// `atEnd` or `asDisplayed`.
    #[inline]
    #[must_use]
    pub fn cell_comments(&self) -> &str {
        self.other("cellComments").unwrap_or("none")
    }

    #[inline]
    pub fn set_cell_comments(&mut self, value: &str) -> &mut Self {
        self.set_other("cellComments", (value != "none").then(|| value.to_string()));
        self
    }

    /// How the errors of cells are printed (`errors`): `displayed` (the
    /// default), `blank`, `dash` or `NA`.
    #[inline]
    #[must_use]
    pub fn errors(&self) -> &str {
        self.other("errors").unwrap_or("displayed")
    }

    #[inline]
    pub fn set_errors(&mut self, value: &str) -> &mut Self {
        self.set_other("errors", (value != "displayed").then(|| value.to_string()));
        self
    }

    #[inline]
    pub(crate) fn has_param(&self) -> bool {
        self.paper_size.has_value()
            || self.orientation.has_value()
            || self.scale.has_value()
            || self.fit_to_height.has_value()
            || self.fit_to_width.has_value()
            || self.horizontal_dpi.has_value()
            || self.vertical_dpi.has_value()
            || self.object_data.is_some()
            || !self.other_attributes.is_empty()
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        _reader: &mut Reader<R>,
        e: &BytesStart,
        relationships: Option<&Relationships<'_>>,
    ) {
        set_string_from_xml!(self, e, paper_size, "paperSize");
        set_string_from_xml!(self, e, orientation, "orientation");
        set_string_from_xml!(self, e, scale, "scale");
        set_string_from_xml!(self, e, fit_to_height, "fitToHeight");
        set_string_from_xml!(self, e, fit_to_width, "fitToWidth");
        set_string_from_xml!(self, e, horizontal_dpi, "horizontalDpi");
        set_string_from_xml!(self, e, vertical_dpi, "verticalDpi");
        for attr in e.attributes().with_checks(false).flatten() {
            let key = attr.key.into_inner();
            if !matches!(
                key,
                b"paperSize" | b"orientation" | b"scale" | b"fitToHeight" | b"fitToWidth" | b"horizontalDpi" | b"verticalDpi" | b"r:id"
            ) {
                let value = crate::reader::driver::get_attribute_value(&attr).unwrap();
                self.other_attributes.push((String::from_utf8_lossy(key).into(), value.into()));
            }
        }

        if let Some(r_id) = get_attribute(e, b"r:id") {
            self.object_data = relationships.and_then(|rels| rels.binary(&r_id));
        }
    }

    /// Writes it; `printer_settings`: the id of the relationship to the
    /// printer's settings.
    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>, printer_settings: Option<&str>) {
        if self.has_param() {
            // pageSetup
            let mut attributes: crate::structs::AttrCollection = Vec::new();
            let paper_size = self.paper_size.value_string();
            if self.paper_size.has_value() {
                attributes.push(("paperSize", &paper_size).into());
            }
            let scale = self.scale.value_string();
            if self.scale.has_value() {
                attributes.push(("scale", &scale).into());
            }
            let orientation = self.orientation.value_string();
            if self.orientation.has_value() {
                attributes.push(("orientation", orientation).into());
            }
            let fit_to_height = self.fit_to_height.value_string();
            if self.fit_to_height.has_value() {
                attributes.push(("fitToHeight", &fit_to_height).into());
            }
            let fit_to_width = self.fit_to_width.value_string();
            if self.fit_to_width.has_value() {
                attributes.push(("fitToWidth", &fit_to_width).into());
            }
            let horizontal_dpi = self.horizontal_dpi.value_string();
            if self.horizontal_dpi.has_value() {
                attributes.push(("horizontalDpi", &horizontal_dpi).into());
            }
            let vertical_dpi = self.vertical_dpi.value_string();
            if self.vertical_dpi.has_value() {
                attributes.push(("verticalDpi", &vertical_dpi).into());
            }
            for (k, v) in &self.other_attributes {
                attributes.push((&**k, &**v).into());
            }
            if let Some(r_id) = printer_settings.filter(|_| self.object_data.is_some()) {
                attributes.push(("r:id", r_id).into());
            }
            write_start_tag(writer, "pageSetup", attributes, true);
        }
    }
}
