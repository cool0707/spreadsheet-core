//! How the outline of a sheet's groups is laid out (`sheetPr/outlinePr`):
//! where the summary rows and columns are (データ > アウトライン > 設定),
//! whether the outline symbols are shown and its styles applied.

/// The attributes of `outlinePr`. One the file leaves out is None (read as
/// its default: summaries below and right, symbols shown, styles not
/// applied).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutlineProperties {
    apply_styles:         Option<bool>,
    summary_below:        Option<bool>,
    summary_right:        Option<bool>,
    show_outline_symbols: Option<bool>,
}

fn flag(value: &str) -> Option<bool> {
    match value {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

impl OutlineProperties {
    /// The summary rows are below their details (Excel's default).
    #[must_use]
    pub fn summary_below(&self) -> bool {
        self.summary_below.unwrap_or(true)
    }

    pub fn set_summary_below(&mut self, value: bool) -> &mut Self {
        self.summary_below = Some(value);
        self
    }

    /// The summary columns are right of their details (Excel's default).
    #[must_use]
    pub fn summary_right(&self) -> bool {
        self.summary_right.unwrap_or(true)
    }

    pub fn set_summary_right(&mut self, value: bool) -> &mut Self {
        self.summary_right = Some(value);
        self
    }

    /// The outline symbols are shown (also `SheetView::show_outline_symbols`).
    #[must_use]
    pub fn show_outline_symbols(&self) -> bool {
        self.show_outline_symbols.unwrap_or(true)
    }

    pub fn set_show_outline_symbols(&mut self, value: bool) -> &mut Self {
        self.show_outline_symbols = Some(value);
        self
    }

    /// The styles of the outline are applied (自動設定のスタイル).
    #[must_use]
    pub fn apply_styles(&self) -> bool {
        self.apply_styles.unwrap_or(false)
    }

    pub fn set_apply_styles(&mut self, value: bool) -> &mut Self {
        self.apply_styles = Some(value);
        self
    }

    /// Whether it says nothing other than the defaults (it need not be
    /// written).
    #[must_use]
    pub fn is_default(&self) -> bool {
        !self.apply_styles()
            && self.summary_below()
            && self.summary_right()
            && self.show_outline_symbols()
    }

    pub(crate) fn set_attributes(&mut self, e: &quick_xml::events::BytesStart<'_>) {
        for attr in e.attributes().with_checks(false).flatten() {
            let value = crate::reader::driver::unescaped_attribute_value(&attr);
            let value = flag(&value);
            match attr.key.into_inner() {
                b"applyStyles" => self.apply_styles = value,
                b"summaryBelow" => self.summary_below = value,
                b"summaryRight" => self.summary_right = value,
                b"showOutlineSymbols" => self.show_outline_symbols = value,
                _ => {}
            }
        }
    }

    /// The attributes as Excel writes them: those the file said, and those
    /// set.
    pub(crate) fn attributes(&self) -> crate::structs::AttrCollection<'static> {
        let mut out: crate::structs::AttrCollection = Vec::new();
        let mut add = |name: &'static str, value: Option<bool>| {
            if let Some(v) = value {
                out.push((name, if v { "1" } else { "0" }).into());
            }
        };
        add("applyStyles", self.apply_styles);
        add("summaryBelow", self.summary_below);
        add("summaryRight", self.summary_right);
        add("showOutlineSymbols", self.show_outline_symbols);
        out
    }
}
