//! A pivot table: which fields of its cache it shows where, and how.

use crate::tree::Unknown;

/// The field of the values (`Σ 値`) among the fields of the rows or the
/// columns (`field x="-2"`), where the values go when there are more than
/// one.
pub const DATA_FIELD: i32 = -2;

/// Where a field of a pivot table is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotAxis {
    Row,
    Column,
    /// A filter of the table (`axisPage`).
    Page,
    /// The values (`axisValues`, of OLAP tables).
    Values,
}

impl PivotAxis {
    pub(crate) fn of_xml(v: &str) -> Option<Self> {
        Some(match v {
            "axisRow" => Self::Row,
            "axisCol" => Self::Column,
            "axisPage" => Self::Page,
            "axisValues" => Self::Values,
            _ => return None,
        })
    }

    pub(crate) fn xml(self) -> &'static str {
        match self {
            Self::Row => "axisRow",
            Self::Column => "axisCol",
            Self::Page => "axisPage",
            Self::Values => "axisValues",
        }
    }
}

/// An item of a field of a pivot table: an item of its cache field
/// (`x`), or a subtotal or other line (`t`).
#[derive(Clone, Debug, Default)]
pub struct PivotItem {
    pub(crate) x:       Option<u32>,
    /// `default`, `sum`, `count`... (a subtotal), `data`, `blank`, `grand`.
    pub(crate) kind:    Option<Box<str>>,
    /// Not shown (filtered out: `h`).
    pub(crate) hidden:  bool,
    /// Its other attributes (`n`: its own caption, `sd`: details not shown,
    /// `s`, `f`, `m`, `c`, `d`, `e`), as read.
    pub(crate) unknown: Unknown,
}

impl PivotItem {
    /// The item `x` of the cache field.
    #[must_use]
    pub fn of(x: u32) -> Self {
        Self {
            x: Some(x),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn subtotal(kind: &str) -> Self {
        Self {
            kind: Some(kind.into()),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn x(&self) -> Option<u32> {
        self.x
    }

    #[must_use]
    pub fn kind(&self) -> Option<&str> {
        self.kind.as_deref()
    }

    #[must_use]
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    /// Its own caption (`n`).
    #[must_use]
    pub fn caption(&self) -> Option<&str> {
        self.unknown.attribute("n")
    }
}

/// A field of a pivot table: one for each field of its cache, in the same
/// order.
#[derive(Clone, Debug, Default)]
pub struct PivotField {
    pub(crate) axis:       Option<PivotAxis>,
    /// It is the field of values (`dataField`).
    pub(crate) data_field: bool,
    /// Its items, and its subtotals (none when it has never been on an axis).
    pub(crate) items:      Option<Vec<PivotItem>>,
    pub(crate) show_all:   Option<bool>,
    /// Its other attributes (`name`, `numFmtId`, `compact`, `outline`,
    /// `subtotalTop`, `defaultSubtotal`, `sortType`,
    /// `multipleItemSelectionAllowed`...) and children (`autoSortScope`,
    /// `extLst`), as read.
    pub(crate) unknown:    Unknown,
}

impl PivotField {
    #[must_use]
    pub fn axis(&self) -> Option<PivotAxis> {
        self.axis
    }

    #[must_use]
    pub fn is_data_field(&self) -> bool {
        self.data_field
    }

    #[must_use]
    pub fn items(&self) -> Option<&[PivotItem]> {
        self.items.as_deref()
    }

    pub fn items_mut(&mut self) -> Option<&mut Vec<PivotItem>> {
        self.items.as_mut()
    }

    /// The caption it shows instead of the name of the cache field (`name`).
    #[must_use]
    pub fn caption(&self) -> Option<&str> {
        self.unknown.attribute("name")
    }

    /// A boolean attribute kept, with its default.
    pub(crate) fn flag(&self, name: &str, default: bool) -> bool {
        self.unknown
            .attribute(name)
            .map_or(default, |v| v == "1" || v == "true")
    }

    pub(crate) fn set_flag(&mut self, name: &str, value: bool, default: bool) {
        let v = if value { "1" } else { "0" };
        self.unknown
            .set_attribute(name, (value != default).then_some(v));
    }

    /// It has subtotals of its items (`defaultSubtotal`, and no other
    /// function chosen).
    #[must_use]
    pub fn subtotals(&self) -> bool {
        self.flag("defaultSubtotal", true)
    }

    /// The items are sorted (`sortType`: `ascending`, `descending`), or as
    /// they are (`manual`).
    #[must_use]
    pub fn sort(&self) -> &str {
        self.unknown.attribute("sortType").unwrap_or("manual")
    }
}

/// A field of a pivot table that filters it (`pageField`).
#[derive(Clone, Debug, Default)]
pub struct PageField {
    pub(crate) field:     i32,
    /// The one item shown (`item`); none: all, or those not hidden.
    pub(crate) item:      Option<u32>,
    pub(crate) hierarchy: Option<i32>,
    /// Its other attributes (`name`, `cap`), as read.
    pub(crate) unknown:   Unknown,
}

impl PageField {
    #[must_use]
    pub fn field(&self) -> i32 {
        self.field
    }

    #[must_use]
    pub fn item(&self) -> Option<u32> {
        self.item
    }
}

/// How the values of a field of values are summed up (`subtotal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DataFunction {
    #[default]
    Sum,
    Count,
    Average,
    Max,
    Min,
    Product,
    CountNums,
    StdDev,
    StdDevp,
    Var,
    Varp,
}

impl DataFunction {
    pub const ALL: [Self; 11] = [
        Self::Sum,
        Self::Count,
        Self::Average,
        Self::Max,
        Self::Min,
        Self::Product,
        Self::CountNums,
        Self::StdDev,
        Self::StdDevp,
        Self::Var,
        Self::Varp,
    ];

    /// As the file writes it (`sum`, `count`...).
    #[must_use]
    pub fn xml(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Count => "count",
            Self::Average => "average",
            Self::Max => "max",
            Self::Min => "min",
            Self::Product => "product",
            Self::CountNums => "countNums",
            Self::StdDev => "stdDev",
            Self::StdDevp => "stdDevp",
            Self::Var => "var",
            Self::Varp => "varp",
        }
    }

    #[must_use]
    pub fn of_xml(v: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.xml().eq_ignore_ascii_case(v))
    }

    /// The function as `XlConsolidationFunction` numbers it (`xlSum` -4157).
    #[must_use]
    pub fn excel(self) -> i32 {
        match self {
            Self::Sum => -4157,
            Self::Count => -4112,
            Self::Average => -4106,
            Self::Max => -4136,
            Self::Min => -4139,
            Self::Product => -4149,
            Self::CountNums => -4113,
            Self::StdDev => -4155,
            Self::StdDevp => -4156,
            Self::Var => -4164,
            Self::Varp => -4165,
        }
    }

    #[must_use]
    pub fn of_excel(v: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.excel() == v)
    }

    /// The words before the name of the field in the name Excel gives a
    /// field of values (`合計 / 金額`, `Sum of 金額`).
    #[must_use]
    pub fn caption(self, japanese: bool) -> &'static str {
        match (self, japanese) {
            (Self::Sum, true) => "合計",
            (Self::Count, true) => "個数",
            (Self::Average, true) => "平均",
            (Self::Max, true) => "最大",
            (Self::Min, true) => "最小",
            (Self::Product, true) => "積",
            (Self::CountNums, true) => "数値の個数",
            (Self::StdDev, true) => "標本標準偏差",
            (Self::StdDevp, true) => "標準偏差",
            (Self::Var, true) => "標本分散",
            (Self::Varp, true) => "分散",
            (Self::Sum, false) => "Sum",
            (Self::Count | Self::CountNums, false) => "Count",
            (Self::Average, false) => "Average",
            (Self::Max, false) => "Max",
            (Self::Min, false) => "Min",
            (Self::Product, false) => "Product",
            (Self::StdDev, false) => "StdDev",
            (Self::StdDevp, false) => "StdDevp",
            (Self::Var, false) => "Var",
            (Self::Varp, false) => "Varp",
        }
    }

    /// The name Excel gives a field of values of the field `field`.
    #[must_use]
    pub fn data_name(self, field: &str, japanese: bool) -> String {
        if japanese {
            format!("{} / {field}", self.caption(true))
        } else {
            format!("{} of {field}", self.caption(false))
        }
    }
}

/// A field of values (`dataField`).
#[derive(Clone, Debug, Default)]
pub struct DataField {
    pub(crate) name:       Option<Box<str>>,
    pub(crate) field:      u32,
    pub(crate) function:   DataFunction,
    pub(crate) num_fmt_id: Option<u32>,
    /// Its other attributes (`showDataAs`, `baseField`, `baseItem`), and
    /// children (`extLst`), as read.
    pub(crate) unknown:    Unknown,
}

impl DataField {
    #[must_use]
    pub fn new(field: u32, function: DataFunction, name: &str) -> Self {
        let mut d = Self {
            name: Some(name.into()),
            field,
            function,
            ..Self::default()
        };
        d.unknown.set_attribute("baseField", Some("0"));
        d.unknown.set_attribute("baseItem", Some("0"));
        d
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or_default()
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = Some(name.into());
    }

    /// The field of the cache it sums up.
    #[must_use]
    pub fn field(&self) -> u32 {
        self.field
    }

    #[must_use]
    pub fn function(&self) -> DataFunction {
        self.function
    }

    pub fn set_function(&mut self, function: DataFunction) {
        self.function = function;
    }

    /// The format of its numbers (`numFmtId`).
    #[must_use]
    pub fn number_format_id(&self) -> Option<u32> {
        self.num_fmt_id
    }

    pub fn set_number_format_id(&mut self, id: Option<u32>) {
        self.num_fmt_id = id;
    }

    /// How its values are shown (`showDataAs`): `normal` when as they are.
    #[must_use]
    pub fn show_as(&self) -> &str {
        self.unknown.attribute("showDataAs").unwrap_or("normal")
    }
}

/// A line (row or column) of the body of a pivot table (`i` of `rowItems`,
/// `colItems`): the items of its fields, from the field `repeat` on (those
/// before are the line before's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineItem {
    /// `data`, `default`, `sum`..., `grand`, `blank`; none: items.
    pub(crate) kind:   Option<Box<str>>,
    /// How many items of the line before it repeats (`r`).
    pub(crate) repeat: u32,
    /// The field of values of the line (`i`).
    pub(crate) data:   u32,
    /// The places of its items among the items of its fields (`x@v`).
    pub(crate) x:      Vec<u32>,
}

impl LineItem {
    #[must_use]
    pub fn kind(&self) -> Option<&str> {
        self.kind.as_deref()
    }

    #[must_use]
    pub fn repeat(&self) -> u32 {
        self.repeat
    }

    #[must_use]
    pub fn data(&self) -> u32 {
        self.data
    }

    #[must_use]
    pub fn x(&self) -> &[u32] {
        &self.x
    }
}

/// Where a pivot table is (`location`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PivotLocation {
    /// Its cells but the filters (`A3:E9`).
    pub(crate) area:             Box<str>,
    /// The row of the headers of the columns, from the first of `area`
    /// (from 0).
    pub(crate) first_header_row: u32,
    /// The first row of values, from the first of `area`.
    pub(crate) first_data_row:   u32,
    /// The first column of values, from the first of `area`.
    pub(crate) first_data_col:   u32,
    pub(crate) row_page_count:   Option<u32>,
    pub(crate) col_page_count:   Option<u32>,
}

impl PivotLocation {
    #[must_use]
    pub fn area(&self) -> &str {
        &self.area
    }

    #[must_use]
    pub fn first_header_row(&self) -> u32 {
        self.first_header_row
    }

    #[must_use]
    pub fn first_data_row(&self) -> u32 {
        self.first_data_row
    }

    #[must_use]
    pub fn first_data_col(&self) -> u32 {
        self.first_data_col
    }

    /// The rows of the filters above the table.
    #[must_use]
    pub fn page_rows(&self) -> u32 {
        self.row_page_count.unwrap_or(0)
    }

    /// The first and last cells of `area` (column, row, from 1).
    #[must_use]
    pub fn bounds(&self) -> Option<((u32, u32), (u32, u32))> {
        let (a, b) = self
            .area
            .split_once(':')
            .unwrap_or((&self.area, &self.area));
        let a = crate::helper::coordinate::index_from_coordinate(a);
        let b = crate::helper::coordinate::index_from_coordinate(b);
        Some(((a.0?, a.1?), (b.0?, b.1?)))
    }
}

/// The style of a pivot table (`pivotTableStyleInfo`).
#[allow(
    clippy::struct_excessive_bools,
    reason = "each says whether a part of the style is shown"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotStyle {
    pub(crate) name:             Box<str>,
    pub(crate) show_row_headers: bool,
    pub(crate) show_col_headers: bool,
    pub(crate) show_row_stripes: bool,
    pub(crate) show_col_stripes: bool,
    pub(crate) show_last_column: bool,
}

impl Default for PivotStyle {
    /// The style Excel gives a new pivot table.
    fn default() -> Self {
        Self {
            name:             "PivotStyleLight16".into(),
            show_row_headers: true,
            show_col_headers: true,
            show_row_stripes: false,
            show_col_stripes: false,
            show_last_column: true,
        }
    }
}

impl PivotStyle {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.into();
    }

    #[must_use]
    pub fn show_row_headers(&self) -> bool {
        self.show_row_headers
    }

    #[must_use]
    pub fn show_col_headers(&self) -> bool {
        self.show_col_headers
    }

    #[must_use]
    pub fn show_row_stripes(&self) -> bool {
        self.show_row_stripes
    }

    #[must_use]
    pub fn show_col_stripes(&self) -> bool {
        self.show_col_stripes
    }

    #[must_use]
    pub fn show_last_column(&self) -> bool {
        self.show_last_column
    }

    pub fn set_show_row_headers(&mut self, v: bool) {
        self.show_row_headers = v;
    }

    pub fn set_show_col_headers(&mut self, v: bool) {
        self.show_col_headers = v;
    }

    pub fn set_show_row_stripes(&mut self, v: bool) {
        self.show_row_stripes = v;
    }

    pub fn set_show_col_stripes(&mut self, v: bool) {
        self.show_col_stripes = v;
    }
}

/// A pivot table of a sheet.
#[derive(Clone, Debug, Default)]
pub struct PivotTable {
    pub(crate) name:             Box<str>,
    /// The `cacheId` of its cache ([`super::PivotCache::id`]).
    pub(crate) cache_id:         u32,
    /// The caption of the field of values (`dataCaption`: `値`, `Values`).
    pub(crate) data_caption:     Box<str>,
    pub(crate) location:         PivotLocation,
    pub(crate) fields:           Vec<PivotField>,
    /// The fields of the rows, in order ([`DATA_FIELD`] for the values).
    pub(crate) row_fields:       Vec<i32>,
    pub(crate) col_fields:       Vec<i32>,
    pub(crate) row_items:        Vec<LineItem>,
    pub(crate) col_items:        Vec<LineItem>,
    pub(crate) page_fields:      Vec<PageField>,
    pub(crate) data_fields:      Vec<DataField>,
    pub(crate) style:            Option<PivotStyle>,
    /// The grand totals of the rows (the column at the right:
    /// `rowGrandTotals`).
    pub(crate) row_grand_totals: bool,
    /// The grand totals of the columns (the row at the bottom).
    pub(crate) col_grand_totals: bool,
    /// The values are on the rows (`dataOnRows`).
    pub(crate) data_on_rows:     bool,
    /// The other attributes (`outline`, `compact`, `indent`,
    /// `applyNumberFormats`, `updatedVersion`, captions...), and children
    /// (`formats`, `conditionalFormats`, `chartFormats`, `filters`,
    /// `extLst`...), as read.
    pub(crate) unknown:          Unknown,
}

impl PivotTable {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.into();
    }

    #[must_use]
    pub fn cache_id(&self) -> u32 {
        self.cache_id
    }

    #[must_use]
    pub fn data_caption(&self) -> &str {
        &self.data_caption
    }

    #[must_use]
    pub fn location(&self) -> &PivotLocation {
        &self.location
    }

    #[must_use]
    pub fn fields(&self) -> &[PivotField] {
        &self.fields
    }

    pub fn fields_mut(&mut self) -> &mut [PivotField] {
        &mut self.fields
    }

    #[must_use]
    pub fn row_fields(&self) -> &[i32] {
        &self.row_fields
    }

    #[must_use]
    pub fn col_fields(&self) -> &[i32] {
        &self.col_fields
    }

    #[must_use]
    pub fn row_items(&self) -> &[LineItem] {
        &self.row_items
    }

    #[must_use]
    pub fn col_items(&self) -> &[LineItem] {
        &self.col_items
    }

    #[must_use]
    pub fn page_fields(&self) -> &[PageField] {
        &self.page_fields
    }

    #[must_use]
    pub fn data_fields(&self) -> &[DataField] {
        &self.data_fields
    }

    pub fn data_fields_mut(&mut self) -> &mut Vec<DataField> {
        &mut self.data_fields
    }

    #[must_use]
    pub fn style(&self) -> Option<&PivotStyle> {
        self.style.as_ref()
    }

    pub fn set_style(&mut self, style: Option<PivotStyle>) {
        self.style = style;
    }

    #[must_use]
    pub fn row_grand_totals(&self) -> bool {
        self.row_grand_totals
    }

    #[must_use]
    pub fn col_grand_totals(&self) -> bool {
        self.col_grand_totals
    }

    pub fn set_row_grand_totals(&mut self, v: bool) {
        self.row_grand_totals = v;
    }

    pub fn set_col_grand_totals(&mut self, v: bool) {
        self.col_grand_totals = v;
    }

    #[must_use]
    pub fn data_on_rows(&self) -> bool {
        self.data_on_rows
    }

    /// A boolean attribute kept, with its default.
    pub(crate) fn flag(&self, name: &str, default: bool) -> bool {
        self.unknown
            .attribute(name)
            .map_or(default, |v| v == "1" || v == "true")
    }

    pub(crate) fn set_flag(&mut self, name: &str, value: bool, default: bool) {
        let v = if value { "1" } else { "0" };
        self.unknown
            .set_attribute(name, (value != default).then_some(v));
    }

    /// An attribute kept, as read.
    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.unknown.attribute(name)
    }

    /// The caption of the header of the rows in compact form
    /// (`rowHeaderCaption`).
    #[must_use]
    pub fn row_header_caption(&self) -> Option<&str> {
        self.unknown.attribute("rowHeaderCaption")
    }

    /// The caption of the header of the columns in compact form
    /// (`colHeaderCaption`).
    #[must_use]
    pub fn col_header_caption(&self) -> Option<&str> {
        self.unknown.attribute("colHeaderCaption")
    }

    /// The caption of the grand totals (`grandTotalCaption`).
    #[must_use]
    pub fn grand_total_caption(&self) -> Option<&str> {
        self.unknown.attribute("grandTotalCaption")
    }

    /// The layout of its fields of rows: `compact` (all in one column, each
    /// level indented), `outline` (a column each, the subtotals at the top)
    /// or `tabular` (a column each, the subtotals at the bottom).
    #[must_use]
    pub fn layout_form(&self) -> &'static str {
        let field = self
            .row_fields
            .iter()
            .find_map(|&f| usize::try_from(f).ok().and_then(|f| self.fields.get(f)));
        match field {
            Some(f) => self.field_form(f),
            None if !self.flag("outline", false) && !self.flag("compact", true) => "tabular",
            None if !self.flag("compact", true) => "outline",
            None => "compact",
        }
    }

    pub(crate) fn field_form(&self, field: &PivotField) -> &'static str {
        if !field.flag("outline", true) {
            "tabular"
        } else if self.flag("compact", true) && field.flag("compact", true) {
            "compact"
        } else {
            "outline"
        }
    }

    /// Lays out its fields of rows as `form` ([`Self::layout_form`]).
    pub fn set_layout_form(&mut self, form: &str) {
        let (compact, outline) = match form {
            "tabular" => (false, false),
            "outline" => (false, true),
            _ => (true, true),
        };
        self.set_flag("compact", compact, true);
        self.set_flag("compactData", compact, true);
        self.set_flag("outline", outline, false);
        self.set_flag("outlineData", outline, false);
        for f in &mut self.fields {
            f.set_flag("compact", compact, true);
            f.set_flag("outline", outline, true);
        }
    }

    /// The fields of the cache that are on the axis `axis`, in order (the
    /// fields of the filters for [`PivotAxis::Page`]).
    #[must_use]
    pub fn fields_on(&self, axis: PivotAxis) -> Vec<i32> {
        match axis {
            PivotAxis::Row => self.row_fields.clone(),
            PivotAxis::Column => self.col_fields.clone(),
            PivotAxis::Page => self.page_fields.iter().map(|p| p.field).collect(),
            PivotAxis::Values => self
                .data_fields
                .iter()
                .map(|d| i32::try_from(d.field).unwrap_or(-1))
                .collect(),
        }
    }
}
