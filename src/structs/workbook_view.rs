use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use super::Int32Value;
use super::UInt32Value;
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
    },
    writer::driver::write_start_tag,
};

#[derive(Clone, Debug)]
pub struct WorkbookView {
    active_tab: UInt32Value,
    /// The first sheet whose tab is shown (`firstSheet`).
    first_sheet: UInt32Value,
    x_window: Int32Value,
    y_window: Int32Value,
    window_width: Int32Value,
    window_height: Int32Value,
    tab_ratio: Int32Value,
    /// What the window shows, as read (`showSheetTabs`, `showHorizontalScroll`,
    /// `showVerticalScroll`, `visibility`, `minimized`,
    /// `autoFilterDateGrouping`).
    other_attributes: Vec<(Box<str>, Box<str>)>,
}
impl Default for WorkbookView {
    #[inline]
    fn default() -> Self {
        let mut x_window = Int32Value::default();
        x_window.set_value(240);
        let mut y_window = Int32Value::default();
        y_window.set_value(105);
        let mut window_width = Int32Value::default();
        window_width.set_value(14805);
        let mut window_height = Int32Value::default();
        window_height.set_value(8010);
        Self {
            active_tab: UInt32Value::default(),
            first_sheet: UInt32Value::default(),
            x_window,
            y_window,
            window_width,
            window_height,
            tab_ratio: Int32Value::default(),
            other_attributes: Vec::new(),
        }
    }
}
impl WorkbookView {
    /// The first sheet whose tab is shown (scrolled to), by its position.
    #[inline]
    #[must_use]
    pub fn first_sheet(&self) -> u32 {
        self.first_sheet.value()
    }

    #[inline]
    pub fn set_first_sheet(&mut self, value: u32) -> &mut Self {
        self.first_sheet.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn active_tab(&self) -> u32 {
        self.active_tab.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use active_tab()")]
    pub fn get_active_tab(&self) -> u32 {
        self.active_tab()
    }

    #[inline]
    pub fn set_active_tab(&mut self, value: u32) -> &mut Self {
        // (The default is not written, as Excel writes it: one read from a file is kept.)
        if value == 0 {
            self.active_tab.remove_value();
            return self;
        }
        self.active_tab.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn x_window(&self) -> i32 {
        self.x_window.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use x_window()")]
    pub fn get_x_window(&self) -> i32 {
        self.x_window()
    }

    #[inline]
    pub fn set_x_window(&mut self, value: i32) -> &mut Self {
        self.x_window.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn y_window(&self) -> i32 {
        self.y_window.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use y_window()")]
    pub fn get_y_window(&self) -> i32 {
        self.y_window()
    }

    #[inline]
    pub fn set_y_window(&mut self, value: i32) -> &mut Self {
        self.y_window.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn window_width(&self) -> i32 {
        self.window_width.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use window_width()")]
    pub fn get_window_width(&self) -> i32 {
        self.window_width()
    }

    #[inline]
    pub fn set_window_width(&mut self, value: i32) -> &mut Self {
        self.window_width.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn window_height(&self) -> i32 {
        self.window_height.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use window_height()")]
    pub fn get_window_height(&self) -> i32 {
        self.window_height()
    }

    #[inline]
    pub fn set_window_height(&mut self, value: i32) -> &mut Self {
        self.window_height.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn tab_ratio(&self) -> i32 {
        self.tab_ratio.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use tab_ratio()")]
    pub fn get_tab_ratio(&self) -> i32 {
        self.tab_ratio()
    }

    #[inline]
    pub fn set_tab_ratio(&mut self, value: i32) -> &mut Self {
        self.tab_ratio.set_value(value);
        self
    }

    #[inline]
    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        _reader: &mut Reader<R>,
        e: &BytesStart,
    ) {
        set_string_from_xml!(self, e, active_tab, "activeTab");
        set_string_from_xml!(self, e, first_sheet, "firstSheet");
        set_string_from_xml!(self, e, x_window, "xWindow");
        set_string_from_xml!(self, e, y_window, "yWindow");
        set_string_from_xml!(self, e, window_width, "windowWidth");
        set_string_from_xml!(self, e, window_height, "windowHeight");
        set_string_from_xml!(self, e, tab_ratio, "tabRatio");
        for name in [
            "showSheetTabs",
            "showHorizontalScroll",
            "showVerticalScroll",
            "visibility",
            "minimized",
            "autoFilterDateGrouping",
        ] {
            if let Some(v) = get_attribute(e, name.as_bytes()) {
                self.other_attributes.push((name.into(), v.into()));
            }
        }
    }

    /// Whether the window shows the tabs of the sheets (`showSheetTabs`).
    #[inline]
    #[must_use]
    pub fn show_sheet_tabs(&self) -> bool {
        !self
            .other_attributes
            .iter()
            .any(|(k, v)| &**k == "showSheetTabs" && matches!(&**v, "0" | "false"))
    }

    #[inline]
    pub fn set_show_sheet_tabs(&mut self, value: bool) -> &mut Self {
        self.other_attributes.retain(|(k, _)| &**k != "showSheetTabs");
        if !value {
            self.other_attributes.push(("showSheetTabs".into(), "0".into()));
        }
        self
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>, sheets: usize) {
        // selection
        let mut attributes: crate::structs::AttrCollection = Vec::new();

        // (Not past the last sheet, as after sheets are removed.)
        let first_sheet = self.first_sheet.value();
        let first_sheet_str = first_sheet.to_string();
        if first_sheet > 0 && (first_sheet as usize) < sheets {
            attributes.push(("firstSheet", &first_sheet_str).into());
        }

        let active_tab = self.active_tab.value_string();
        if self.active_tab.has_value() {
            attributes.push(("activeTab", &active_tab).into());
        }

        let x_window = self.x_window.value_string();
        if self.x_window.has_value() {
            attributes.push(("xWindow", &x_window).into());
        }

        let y_window = self.y_window.value_string();
        if self.y_window.has_value() {
            attributes.push(("yWindow", &y_window).into());
        }

        let window_width = self.window_width.value_string();
        if self.window_width.has_value() {
            attributes.push(("windowWidth", &window_width).into());
        }

        let window_height = self.window_height.value_string();
        if self.window_height.has_value() {
            attributes.push(("windowHeight", &window_height).into());
        }

        let tab_ratio = self.tab_ratio.value_string();
        if self.tab_ratio.has_value() {
            attributes.push(("tabRatio", &tab_ratio).into());
        }

        for (k, v) in &self.other_attributes {
            attributes.push((&**k, &**v).into());
        }

        // workbookView
        write_start_tag(writer, "workbookView", attributes, true);
    }
}
