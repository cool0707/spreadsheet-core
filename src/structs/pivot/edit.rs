//! Making, changing, refreshing and removing pivot tables, as Excel does:
//! the cache is filled from the cells of its source, the table's cells are
//! laid out again, and each edit gives the command that undoes it
//! ([`crate::command`]).

use std::fmt;

use super::{
    CacheSource,
    DATA_FIELD,
    DataField,
    DataFunction,
    PageField,
    PivotAxis,
    PivotCache,
    PivotCellKind,
    PivotField,
    PivotItem,
    PivotLayout,
    PivotStyle,
    PivotTable,
    PivotValue,
    layout::compare_values,
};
use crate::{
    command::{
        BookPart,
        Command,
        SheetPart,
    },
    structs::{
        CellRawValue,
        Workbook,
    },
};

/// Why a pivot table was not made or changed (nothing of it is then).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PivotError {
    /// The sheet has no pivot table of that name.
    NotFound,
    /// No sheet at that place.
    NoSheet,
    /// The workbook has no cache of the table.
    NoCache,
    /// The cache keeps no records (it is not saved with the file) and its
    /// source is not cells of the workbook.
    NoRecords,
    /// A field on an axis has values the cache keeps as values, not as
    /// items.
    NotShared,
    /// No such field.
    NoField,
    /// No such item of the field.
    NoItem,
    /// No such field of values.
    NoDataField,
    /// The source is not a range of cells of this workbook (another
    /// workbook, a connection, a consolidation).
    External,
    /// The source cannot be found (no such sheet, name or table, or not a
    /// range).
    NoSource,
    /// The source has no row of data below its headers.
    EmptySource,
    /// A header of the source is empty (Excel names a field by its header).
    BadHeader,
    /// Another pivot table of the sheet has the name.
    NameTaken,
    /// The table would cover another pivot table, or a table.
    Overlap,
    /// The table would go past the edge of the sheet.
    OffSheet,
    /// A field whose items are grouped, or a calculated field: the model
    /// does not lay them out.
    Grouped,
    /// A field can not go there (the field of values on the filters, a field
    /// already there...).
    BadPlace,
}

impl fmt::Display for PivotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "no such pivot table",
            Self::NoSheet => "no such sheet",
            Self::NoCache => "the pivot table has no cache",
            Self::NoRecords => "the pivot cache has no records and no source of cells",
            Self::NotShared => {
                "a field of the pivot table has values the cache does not keep as items"
            }
            Self::NoField => "no such field",
            Self::NoItem => "no such item",
            Self::NoDataField => "no such field of values",
            Self::External => "the source is not cells of this workbook",
            Self::NoSource => "the source cannot be found",
            Self::EmptySource => "the source has no data",
            Self::BadHeader => "a header of the source is empty",
            Self::NameTaken => "another pivot table of the sheet has the name",
            Self::Overlap => "a pivot table cannot overlap another pivot table or a table",
            Self::OffSheet => "the pivot table would go past the edge of the sheet",
            Self::Grouped => "grouped and calculated fields are not laid out",
            Self::BadPlace => "the field cannot go there",
        })
    }
}

impl std::error::Error for PivotError {}

/// A pivot table to make ([`Workbook::add_pivot_table`]).
#[derive(Clone, Debug)]
pub struct NewPivotTable {
    /// The cells it sums up.
    pub source:   CacheSource,
    /// The sheet it goes on (its place).
    pub sheet:    usize,
    /// Its cell at the top left (column, row, from 1).
    pub at:       (u32, u32),
    /// Its name; none: `ピボットテーブル1`, `PivotTable1`...
    pub name:     Option<String>,
    /// The words of Japanese Excel.
    pub japanese: bool,
}

/// Where a field of the cache goes ([`PivotEdit::Place`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotFieldPlace {
    /// Off the rows, columns and filters (its fields of values stay).
    Hidden,
    Row,
    Column,
    Page,
}

/// A change of a pivot table ([`Workbook::edit_pivot_table`]). Fields are
/// told by their places in the cache, items by their places among the
/// items of the pivot field ([`PivotTable::item_position`]).
#[derive(Clone, Debug, PartialEq)]
pub enum PivotEdit {
    /// The field goes on the rows, the columns or the filters, at
    /// `position` among the fields there (none: last), or off them.
    Place {
        field:    usize,
        place:    PivotFieldPlace,
        position: Option<usize>,
    },
    /// A field of values of the field `field`, at `position` among them.
    AddData {
        field:         usize,
        function:      DataFunction,
        name:          Option<String>,
        position:      Option<usize>,
        number_format: Option<u32>,
    },
    /// The field of values `index` changed.
    SetData {
        index:         usize,
        function:      Option<DataFunction>,
        name:          Option<String>,
        /// The format of its numbers (`Some(None)`: none).
        number_format: Option<Option<u32>>,
        position:      Option<usize>,
    },
    RemoveData {
        index: usize,
    },
    /// The field of values (`Σ 値`) on the rows or the columns, at
    /// `position` among their fields.
    PlaceValues {
        rows:     bool,
        position: Option<usize>,
    },
    /// The items of the field shown: those at `visible` (none: all).
    Show {
        field:   usize,
        visible: Option<Vec<u32>>,
    },
    /// The item a filter shows (none: all).
    PageItem {
        field: usize,
        item:  Option<u32>,
    },
    Subtotals {
        field: usize,
        on:    bool,
    },
    /// The items of the field sorted: `ascending`, `descending`, or `manual`
    /// (as they are).
    Sort {
        field: usize,
        order: String,
    },
    /// The grand totals of the rows (the column at the right) and of the
    /// columns (the row at the bottom).
    GrandTotals {
        rows:    bool,
        columns: bool,
    },
    /// `compact`, `outline` or `tabular`.
    Layout {
        form: String,
    },
    Style(Option<PivotStyle>),
    Rename(String),
    /// The caption of a field (none: its name).
    Caption {
        field:   usize,
        caption: Option<String>,
    },
}

impl PivotTable {
    /// The place among the items of the field `field` of the item whose
    /// value shows as `text` (case ignored; `(空白)`, `(blank)` or an empty
    /// text for the blank).
    #[must_use]
    pub fn item_position(&self, cache: &PivotCache, field: usize, text: &str) -> Option<u32> {
        let items = self.fields.get(field)?.items.as_ref()?;
        let want = text.to_lowercase();
        items.iter().enumerate().find_map(|(i, item)| {
            let x = item.x? as usize;
            let value = &cache.fields.get(field)?.items.get(x)?.value;
            let shown = match value {
                PivotValue::Missing => {
                    return (want.is_empty() || want == "(空白)" || want == "(blank)")
                        .then(|| u32::try_from(i).unwrap_or(0));
                }
                PivotValue::Text(t) | PivotValue::Error(t) => t.to_lowercase(),
                PivotValue::Number(n) => gridcraft_core::number_to_text(*n),
                PivotValue::Bool(b) => if *b { "true" } else { "false" }.to_string(),
                PivotValue::Date(d) => {
                    let date = d.split('T').next().unwrap_or_default();
                    if want == date || want == date.replace('-', "/") {
                        return Some(u32::try_from(i).unwrap_or(0));
                    }
                    value
                        .date_serial()
                        .map(gridcraft_core::number_to_text)
                        .unwrap_or_default()
                }
            };
            (shown == want || item.caption().is_some_and(|c| c.to_lowercase() == want))
                .then(|| u32::try_from(i).unwrap_or(0))
        })
    }

    /// The items of the pivot field `field` as Excel makes them when it goes
    /// on an axis: every item of the cache field, sorted, then the subtotal.
    fn make_items(cache: &PivotCache, field: usize, japanese: bool) -> Vec<PivotItem> {
        let Some(cf) = cache.fields.get(field) else {
            return Vec::new();
        };
        let mut order: Vec<u32> = (0..u32::try_from(cf.items.len()).unwrap_or(0)).collect();
        order.sort_by(|&a, &b| {
            compare_values(
                &cf.items[a as usize].value,
                &cf.items[b as usize].value,
                japanese,
            )
        });
        let mut items: Vec<PivotItem> = order.into_iter().map(PivotItem::of).collect();
        items.push(PivotItem::subtotal("default"));
        items
    }

    /// The items of the field made again for the items of its cache field
    /// (`old`: the values of the cache's items before), keeping what was
    /// set of those that stay (hidden, captions), in the order they had;
    /// the new ones after them, sorted. Its filter's item follows.
    fn match_items(
        &mut self,
        cache: &PivotCache,
        field: usize,
        old: &[PivotValue],
        japanese: bool,
    ) {
        let Some(cf) = cache.fields.get(field) else {
            return;
        };
        let key = |v: &PivotValue| super::cache::value_key(v);
        let new_keys: std::collections::HashMap<String, u32> = cf
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| (key(&it.value), u32::try_from(i).unwrap_or(0)))
            .collect();
        let pf = &mut self.fields[field];
        let Some(items) = pf.items.take() else { return };
        let mut kept: Vec<PivotItem> = Vec::new();
        let mut subtotals: Vec<PivotItem> = Vec::new();
        let mut moved: Vec<(u32, Option<u32>)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (p, mut item) in items.into_iter().enumerate() {
            let Some(x) = item.x else {
                subtotals.push(item);
                continue;
            };
            let Some(v) = old.get(x as usize) else {
                continue;
            };
            if let Some(&nx) = new_keys.get(&key(v)) {
                if seen.insert(nx) {
                    item.x = Some(nx);
                    moved.push((
                        u32::try_from(p).unwrap_or(0),
                        Some(u32::try_from(kept.len()).unwrap_or(0)),
                    ));
                    kept.push(item);
                    continue;
                }
            }
            moved.push((u32::try_from(p).unwrap_or(0), None));
        }
        let mut fresh: Vec<u32> = (0..u32::try_from(cf.items.len()).unwrap_or(0))
            .filter(|x| !seen.contains(x))
            .collect();
        fresh.sort_by(|&a, &b| {
            compare_values(
                &cf.items[a as usize].value,
                &cf.items[b as usize].value,
                japanese,
            )
        });
        kept.extend(fresh.into_iter().map(PivotItem::of));
        kept.extend(subtotals);
        pf.items = Some(kept);
        for page in &mut self.page_fields {
            if page.field == i32::try_from(field).unwrap_or(-1) {
                page.item = page
                    .item
                    .and_then(|i| moved.iter().find(|(p, _)| *p == i).and_then(|(_, n)| *n));
            }
        }
    }

    /// Gives the field its items when it has none.
    fn ensure_items(&mut self, cache: &PivotCache, field: usize, japanese: bool) {
        if let Some(pf) = self.fields.get_mut(field) {
            if pf.items.is_none() {
                pf.items = Some(Self::make_items(cache, field, japanese));
            }
            if pf.show_all.is_none() {
                pf.show_all = Some(false);
            }
        }
    }

    /// The table with no fields on its axes, of the cache `cache`, at the
    /// cell `at`, as Excel makes it.
    fn new_of(cache: &PivotCache, name: &str, at: (u32, u32), japanese: bool) -> Self {
        let mut t = PivotTable {
            name: name.into(),
            cache_id: cache.id,
            data_caption: if japanese { "値" } else { "Values" }.into(),
            row_grand_totals: true,
            col_grand_totals: true,
            style: Some(PivotStyle::default()),
            ..PivotTable::default()
        };
        for (k, v) in [
            ("applyNumberFormats", "0"),
            ("applyBorderFormats", "0"),
            ("applyFontFormats", "0"),
            ("applyPatternFormats", "0"),
            ("applyAlignmentFormats", "0"),
            ("applyWidthHeightFormats", "1"),
            ("updatedVersion", "8"),
            ("minRefreshableVersion", "3"),
            ("useAutoFormatting", "1"),
            ("itemPrintTitles", "1"),
            ("createdVersion", "8"),
            ("indent", "0"),
            ("outline", "1"),
            ("outlineData", "1"),
            ("multipleFieldFilters", "0"),
        ] {
            t.unknown.set_attribute(k, Some(v));
        }
        t.fields = cache
            .fields
            .iter()
            .map(|_| PivotField {
                show_all: Some(false),
                ..PivotField::default()
            })
            .collect();
        let layout = t.layout(cache, at, japanese).unwrap_or_default();
        t.location = layout.location;
        t
    }

    /// Applies an edit to the table (its cells are laid out after).
    fn apply(
        &mut self,
        cache: &mut PivotCache,
        edit: &PivotEdit,
        japanese: bool,
    ) -> Result<(), PivotError> {
        let n = cache.fields.len();
        let check = |f: usize| {
            if f < n {
                Ok(())
            } else {
                Err(PivotError::NoField)
            }
        };
        let field_id = |f: usize| i32::try_from(f).unwrap_or(-1);
        match edit {
            PivotEdit::Place {
                field,
                place,
                position,
            } => {
                check(*field)?;
                if (cache.fields[*field].is_grouped() || cache.fields[*field].formula().is_some())
                    && *place != PivotFieldPlace::Hidden
                {
                    return Err(PivotError::Grouped);
                }
                let id = field_id(*field);
                self.row_fields.retain(|&f| f != id);
                self.col_fields.retain(|&f| f != id);
                self.page_fields.retain(|p| p.field != id);
                let at = |list: &Vec<i32>| position.map_or(list.len(), |p| p.min(list.len()));
                if *place != PivotFieldPlace::Hidden {
                    cache.share_field(*field);
                    self.ensure_items(cache, *field, japanese);
                }
                let pf = &mut self.fields[*field];
                match place {
                    PivotFieldPlace::Hidden => {
                        pf.axis = None;
                        // (Its items stay, as Excel keeps them; filtered no
                        // more.)
                        if let Some(items) = pf.items.as_mut() {
                            for i in items {
                                i.hidden = false;
                            }
                        }
                    }
                    PivotFieldPlace::Row => {
                        pf.axis = Some(PivotAxis::Row);
                        let i = at(&self.row_fields);
                        self.row_fields.insert(i, id);
                    }
                    PivotFieldPlace::Column => {
                        pf.axis = Some(PivotAxis::Column);
                        let i = at(&self.col_fields);
                        self.col_fields.insert(i, id);
                    }
                    PivotFieldPlace::Page => {
                        pf.axis = Some(PivotAxis::Page);
                        let i = position
                            .map_or(self.page_fields.len(), |p| p.min(self.page_fields.len()));
                        let mut page = PageField {
                            field: id,
                            hierarchy: Some(-1),
                            ..PageField::default()
                        };
                        page.item = None;
                        self.page_fields.insert(i, page);
                        pf.set_flag(
                            "multipleItemSelectionAllowed",
                            pf.items.iter().flatten().any(|i| i.hidden),
                            false,
                        );
                    }
                }
            }
            PivotEdit::AddData {
                field,
                function,
                name,
                position,
                number_format,
            } => {
                check(*field)?;
                if cache.fields[*field].is_grouped() {
                    return Err(PivotError::Grouped);
                }
                let base = name
                    .clone()
                    .unwrap_or_else(|| function.data_name(cache.fields[*field].name(), japanese));
                let name = self.free_data_name(&base);
                let mut d = DataField::new(u32::try_from(*field).unwrap_or(0), *function, &name);
                d.num_fmt_id = *number_format;
                let i = position.map_or(self.data_fields.len(), |p| p.min(self.data_fields.len()));
                self.data_fields.insert(i, d);
                self.fields[*field].data_field = true;
                self.place_values();
            }
            PivotEdit::SetData {
                index,
                function,
                name,
                number_format,
                position,
            } => {
                let field = {
                    let d = self
                        .data_fields
                        .get(*index)
                        .ok_or(PivotError::NoDataField)?;
                    d.field as usize
                };
                if let Some(f) = function {
                    let old_default = self.data_fields[*index]
                        .function
                        .data_name(cache.fields.get(field).map_or("", |c| c.name()), japanese);
                    let named_by_default = self.data_fields[*index]
                        .name
                        .as_deref()
                        .is_none_or(|n| n == old_default);
                    self.data_fields[*index].function = *f;
                    if named_by_default && name.is_none() {
                        let new =
                            f.data_name(cache.fields.get(field).map_or("", |c| c.name()), japanese);
                        let new = self.free_data_name(&new);
                        self.data_fields[*index].name = Some(new.into());
                    }
                }
                if let Some(name) = name {
                    if self
                        .data_fields
                        .iter()
                        .enumerate()
                        .any(|(i, d)| i != *index && d.name().eq_ignore_ascii_case(name))
                    {
                        return Err(PivotError::NameTaken);
                    }
                    self.data_fields[*index].name = Some(name.as_str().into());
                }
                if let Some(fmt) = number_format {
                    self.data_fields[*index].num_fmt_id = *fmt;
                }
                if let Some(p) = position {
                    let d = self.data_fields.remove(*index);
                    let p = (*p).min(self.data_fields.len());
                    self.data_fields.insert(p, d);
                }
            }
            PivotEdit::RemoveData { index } => {
                if *index >= self.data_fields.len() {
                    return Err(PivotError::NoDataField);
                }
                let d = self.data_fields.remove(*index);
                let f = d.field as usize;
                if !self.data_fields.iter().any(|x| x.field as usize == f) {
                    if let Some(pf) = self.fields.get_mut(f) {
                        pf.data_field = false;
                    }
                }
                self.place_values();
            }
            PivotEdit::PlaceValues { rows, position } => {
                self.row_fields.retain(|&f| f != DATA_FIELD);
                self.col_fields.retain(|&f| f != DATA_FIELD);
                self.data_on_rows = *rows;
                if self.data_fields.len() > 1 {
                    let list = if *rows {
                        &mut self.row_fields
                    } else {
                        &mut self.col_fields
                    };
                    let i = position.map_or(list.len(), |p| p.min(list.len()));
                    list.insert(i, DATA_FIELD);
                }
            }
            PivotEdit::Show { field, visible } => {
                check(*field)?;
                cache.share_field(*field);
                self.ensure_items(cache, *field, japanese);
                let items = self.fields[*field]
                    .items
                    .as_mut()
                    .ok_or(PivotError::NoItem)?;
                if let Some(list) = visible {
                    if list
                        .iter()
                        .any(|&p| items.get(p as usize).is_none_or(|i| i.x.is_none()))
                    {
                        return Err(PivotError::NoItem);
                    }
                }
                for (p, item) in items.iter_mut().enumerate() {
                    if item.x.is_some() {
                        item.hidden = visible
                            .as_ref()
                            .is_some_and(|v| !v.contains(&u32::try_from(p).unwrap_or(0)));
                    }
                }
                let any_hidden = items.iter().any(|i| i.hidden);
                let id = field_id(*field);
                if let Some(page) = self.page_fields.iter_mut().find(|p| p.field == id) {
                    page.item = None;
                    self.fields[*field].set_flag("multipleItemSelectionAllowed", any_hidden, false);
                }
            }
            PivotEdit::PageItem { field, item } => {
                check(*field)?;
                let id = field_id(*field);
                let items = self.fields[*field]
                    .items
                    .as_mut()
                    .ok_or(PivotError::NoItem)?;
                if let Some(p) = item {
                    if items.get(*p as usize).is_none_or(|i| i.x.is_none()) {
                        return Err(PivotError::NoItem);
                    }
                }
                for i in items.iter_mut() {
                    i.hidden = false;
                }
                self.fields[*field].set_flag("multipleItemSelectionAllowed", false, false);
                let page = self
                    .page_fields
                    .iter_mut()
                    .find(|p| p.field == id)
                    .ok_or(PivotError::BadPlace)?;
                page.item = *item;
            }
            PivotEdit::Subtotals { field, on } => {
                check(*field)?;
                let pf = &mut self.fields[*field];
                pf.set_flag("defaultSubtotal", *on, true);
                if let Some(items) = pf.items.as_mut() {
                    items.retain(|i| i.x.is_some());
                    if *on {
                        items.push(PivotItem::subtotal("default"));
                    }
                }
            }
            PivotEdit::Sort { field, order } => {
                check(*field)?;
                let pf = &mut self.fields[*field];
                match order.as_str() {
                    "ascending" | "descending" => pf.unknown.set_attribute("sortType", Some(order)),
                    _ => pf.unknown.set_attribute("sortType", None),
                }
            }
            PivotEdit::GrandTotals { rows, columns } => {
                self.row_grand_totals = *rows;
                self.col_grand_totals = *columns;
            }
            PivotEdit::Layout { form } => self.set_layout_form(form),
            PivotEdit::Style(style) => self.style.clone_from(style),
            PivotEdit::Rename(name) => self.name = name.as_str().into(),
            PivotEdit::Caption { field, caption } => {
                check(*field)?;
                self.fields[*field]
                    .unknown
                    .set_attribute("name", caption.as_deref());
            }
        }
        Ok(())
    }

    /// The field of values among the fields of the rows or columns when
    /// there are more than one, and not when there is one.
    fn place_values(&mut self) {
        let placed = self.row_fields.contains(&DATA_FIELD) || self.col_fields.contains(&DATA_FIELD);
        if self.data_fields.len() > 1 && !placed {
            if self.data_on_rows {
                self.row_fields.push(DATA_FIELD);
            } else {
                self.col_fields.push(DATA_FIELD);
            }
        } else if self.data_fields.len() <= 1 && placed {
            self.row_fields.retain(|&f| f != DATA_FIELD);
            self.col_fields.retain(|&f| f != DATA_FIELD);
        }
    }

    /// `base`, or `base2`, `base3`... when a field of values has it (as
    /// Excel names a field of values twice of the same field).
    fn free_data_name(&self, base: &str) -> String {
        let taken = |n: &str| {
            self.data_fields
                .iter()
                .any(|d| d.name().eq_ignore_ascii_case(n))
        };
        if !taken(base) {
            return base.to_string();
        }
        (2..=u32::MAX)
            .map(|i| format!("{base}{i}"))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }
}

/// The value of a cell of a source as a cache keeps it.
fn cell_value(cell: Option<&crate::structs::Cell>) -> PivotValue {
    let Some(cell) = cell else {
        return PivotValue::Missing;
    };
    match cell.raw_value() {
        CellRawValue::String(s) => PivotValue::Text(s.as_ref().into()),
        CellRawValue::RichText(r) => PivotValue::Text(r.text().into()),
        CellRawValue::Numeric(n) => {
            let date = cell.style().number_format().is_some_and(|f| {
                gridcraft_numfmt::NumberFormat::parse_cached(f.format_code()).is_date()
            });
            if date && *n >= 0.0 {
                PivotValue::date_of(*n)
            } else {
                PivotValue::Number(*n)
            }
        }
        CellRawValue::Bool(b) => PivotValue::Bool(*b),
        CellRawValue::Error(e) => PivotValue::Error(e.to_string().into()),
        CellRawValue::CalcError(e) => PivotValue::Error(e.as_str().into()),
        CellRawValue::Empty => PivotValue::Missing,
    }
}

/// The first and last cells (column, row) of `A1:B2`, `$A$1:$B$2`.
fn parse_area(area: &str) -> Option<((u32, u32), (u32, u32))> {
    let area = area.replace('$', "");
    let (a, b) = area.split_once(':').unwrap_or((&area, &area));
    let p = |s: &str| {
        let i = crate::helper::coordinate::index_from_coordinate(s);
        Some((i.0?, i.1?))
    };
    let (a, b) = (p(a)?, p(b)?);
    Some(((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))))
}

/// A reference `Sheet!$A$1:$B$2` taken apart.
fn parse_reference(text: &str) -> Option<(String, String)> {
    let text = text.trim().trim_start_matches('=');
    let (sheet, area) = text.rsplit_once('!')?;
    let sheet = sheet
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .map_or_else(|| sheet.to_string(), |s| s.replace("''", "'"));
    Some((sheet, area.to_string()))
}

/// The bounds of a layout's cells and a table's (with its filters).
type Bounds = ((u32, u32), (u32, u32));

fn bounds_of(table: &PivotTable) -> Option<Bounds> {
    let anchor = table.anchor();
    let (_, (c2, r2)) = table.location.bounds()?;
    let c2 = if table.location.page_rows() > 0 {
        c2.max(anchor.0 + 1)
    } else {
        c2
    };
    Some((anchor, (c2, r2)))
}

fn meet(a: Bounds, b: Bounds) -> bool {
    a.0.0 <= b.1.0 && b.0.0 <= a.1.0 && a.0.1 <= b.1.1 && b.0.1 <= a.1.1
}

impl Workbook {
    /// The pivot caches of the workbook.
    #[must_use]
    pub fn pivot_caches(&self) -> &[PivotCache] {
        &self.pivot_caches
    }

    pub fn pivot_caches_mut(&mut self) -> &mut Vec<PivotCache> {
        &mut self.pivot_caches
    }

    /// The cache whose `cacheId` is `id`.
    #[must_use]
    pub fn pivot_cache(&self, id: u32) -> Option<&PivotCache> {
        self.pivot_caches.iter().find(|c| c.id == id)
    }

    /// The pivot table named `name` (case ignored) of the sheet at `sheet`,
    /// with its cache.
    #[must_use]
    pub fn pivot_table(&self, sheet: usize, name: &str) -> Option<(&PivotTable, &PivotCache)> {
        let ws = self.sheet(sheet).ok()?;
        let t = ws
            .pivot_tables()
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))?;
        Some((t, self.pivot_cache(t.cache_id)?))
    }

    /// The cells of the source of the cache `id` in the workbook: the sheet
    /// (its place) and `[first column, first row, last column, last row]`
    /// (from 1), the row of the names of the fields first. None for a source
    /// that is not cells of the workbook, or that is not there.
    #[must_use]
    pub fn pivot_source_area(&self, id: u32) -> Option<(usize, [u32; 4])> {
        let cache = self.pivot_cache(id)?;
        let (si, ((c1, r1), (c2, r2))) = self.source_cells(&cache.source).ok()?;
        Some((si, [c1, r1, c2, r2]))
    }

    /// The name of the pivot table of the sheet at `sheet` that has the cell
    /// (column, row) among its cells or its filters.
    #[must_use]
    pub fn pivot_table_at(&self, sheet: usize, cell: (u32, u32)) -> Option<String> {
        let ws = self.sheet(sheet).ok()?;
        ws.pivot_tables()
            .iter()
            .find(|t| bounds_of(t).is_some_and(|b| meet(b, (cell, cell))))
            .map(|t| t.name.to_string())
    }

    /// The cells (sheet place, first and last cell) and the rows of values
    /// of a source: the headers, then a row of values for each row below them.
    fn source_cells(&self, source: &CacheSource) -> Result<(usize, Bounds), PivotError> {
        if !source.is_cells() {
            return Err(PivotError::External);
        }
        let find_sheet = |name: &str| {
            self.sheet_collection()
                .iter()
                .position(|s| s.name().eq_ignore_ascii_case(name))
                .ok_or(PivotError::NoSource)
        };
        if let Some(name) = &source.name {
            for (i, ws) in self.sheet_collection().iter().enumerate() {
                if let Some(t) = ws.tables().iter().find(|t| {
                    t.name().eq_ignore_ascii_case(name)
                        || t.display_name().eq_ignore_ascii_case(name)
                }) {
                    let (a, b) = t.area();
                    let last = b.row_num() - u32::from(t.totals_row_count() > 0);
                    return Ok((i, ((a.col_num(), a.row_num()), (b.col_num(), last))));
                }
            }
            let defined = self
                .defined_names()
                .iter()
                .find(|d| d.name().eq_ignore_ascii_case(name) && !d.has_local_sheet_id())
                .ok_or(PivotError::NoSource)?;
            let (sheet, area) = parse_reference(defined.text()).ok_or(PivotError::NoSource)?;
            let si = find_sheet(&sheet)?;
            return Ok((
                si,
                self.clip(si, parse_area(&area).ok_or(PivotError::NoSource)?),
            ));
        }
        let sheet = source.sheet.as_deref().ok_or(PivotError::NoSource)?;
        let area = source.area.as_deref().ok_or(PivotError::NoSource)?;
        let si = find_sheet(sheet)?;
        let bounds = if let Some(b) = parse_area(area) {
            b
        } else {
            // (Whole columns: `A:E`.)
            let (a, b) = area
                .replace('$', "")
                .split_once(':')
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .ok_or(PivotError::NoSource)?;
            let col = |s: &str| crate::helper::coordinate::index_from_coordinate(s).0;
            (
                (col(&a).ok_or(PivotError::NoSource)?, 1),
                (col(&b).ok_or(PivotError::NoSource)?, 1_048_576),
            )
        };
        Ok((si, self.clip(si, bounds)))
    }

    /// The bounds within the cells the sheet uses.
    fn clip(&self, sheet: usize, b: Bounds) -> Bounds {
        let (cols, rows) = self
            .sheet(sheet)
            .map_or((1, 1), crate::structs::Worksheet::highest_column_and_row);
        (
            b.0,
            (b.1.0.min(cols.max(b.0.0)), b.1.1.min(rows.max(b.0.1))),
        )
    }

    /// Fills the cache `index` from its source again.
    fn fill_cache(&mut self, index: usize) -> Result<(), PivotError> {
        let source = self.pivot_caches[index].source.clone();
        let (si, ((c1, r1), (c2, r2))) = self.source_cells(&source)?;
        let ws = self.sheet(si).map_err(|_| PivotError::NoSource)?;
        let mut header = Vec::new();
        for c in c1..=c2 {
            let text = match cell_value(ws.cell((c, r1))) {
                PivotValue::Text(t) => t.to_string(),
                PivotValue::Number(n) => gridcraft_core::number_to_text(n),
                PivotValue::Date(_) => ws
                    .cell((c, r1))
                    .map(|x| x.value().to_string())
                    .unwrap_or_default(),
                PivotValue::Bool(b) => if b { "TRUE" } else { "FALSE" }.to_string(),
                PivotValue::Error(e) => e.to_string(),
                PivotValue::Missing => String::new(),
            };
            if text.trim().is_empty() {
                return Err(PivotError::BadHeader);
            }
            header.push(text);
        }
        if r2 <= r1 {
            return Err(PivotError::EmptySource);
        }
        let rows: Vec<Vec<PivotValue>> = (r1 + 1..=r2)
            .map(|r| (c1..=c2).map(|c| cell_value(ws.cell((c, r)))).collect())
            .collect();
        let formats: Vec<Option<u32>> = (c1..=c2)
            .map(|c| {
                ws.cell((c, r1 + 1))
                    .and_then(|x| x.style().number_format())
                    .filter(|f| f.is_build_in())
                    .map(crate::structs::NumberingFormat::number_format_id)
            })
            .collect();
        let cache = &mut self.pivot_caches[index];
        cache.fill(&header, &rows);
        for (f, fmt) in cache.fields.iter_mut().zip(formats) {
            f.num_fmt_id = Some(fmt.unwrap_or(0));
        }
        Ok(())
    }

    /// The commands that put back the pivot tables of the sheets `sheets`,
    /// the caches, and the cells of `cells` (sheet, bounds).
    fn pivot_undo(&self, sheets: &[usize], cells: &[(usize, Bounds)]) -> Command {
        let mut list = vec![self.book_parts_now(&[BookPart::PivotCaches])];
        for &si in sheets {
            if let Ok(c) = self.sheet_parts_now(si, &[SheetPart::Pivots]) {
                list.push(c);
            }
        }
        for (si, ((c1, r1), (c2, r2))) in cells {
            let places: Vec<(u32, u32)> = (*r1..=*r2)
                .flat_map(|r| (*c1..=*c2).map(move |c| (c, r)))
                .collect();
            if let Ok(c) = self.cells_now(*si, &places) {
                list.push(c);
            }
        }
        Command::Group(list)
    }

    /// Lays out the tables `tables` (sheet, name) again, and writes their
    /// cells: those of where they were (`was`) emptied first. Checks they
    /// cover no other table. The command that undoes it all, with `before`
    /// (the models as they were) run first.
    fn lay_out_pivots(
        &mut self,
        tables: &[(usize, String)],
        was: &[(usize, String, Option<Bounds>)],
        before: Command,
        japanese: bool,
    ) -> Result<Command, PivotError> {
        let mut layouts: Vec<(usize, String, PivotLayout, Bounds)> = Vec::new();
        for (si, name) in tables {
            let (t, cache) = self.pivot_table(*si, name).ok_or(PivotError::NotFound)?;
            // (A table laid out again stays where its table was, as Excel
            // keeps it: its filters go above it, as many as there are now,
            // and only when there is no room for them above it does it go
            // down.)
            let laid_out_before = was
                .iter()
                .any(|(s, n, b)| s == si && n.eq_ignore_ascii_case(name) && b.is_some());
            let anchor = if laid_out_before {
                t.staying_anchor()
            } else {
                t.anchor()
            };
            let layout = t.layout(cache, anchor, japanese)?;
            let bounds = layout.bounds(anchor);
            if bounds.1.0 > 16_384 || bounds.1.1 > 1_048_576 {
                return Err(PivotError::OffSheet);
            }
            let ws = self.sheet(*si).map_err(|_| PivotError::NoSheet)?;
            let others = ws
                .pivot_tables()
                .iter()
                .filter(|o| !o.name.eq_ignore_ascii_case(name))
                .filter_map(bounds_of);
            let tables_there = ws.tables().iter().map(|t| {
                let (a, b) = t.area();
                ((a.col_num(), a.row_num()), (b.col_num(), b.row_num()))
            });
            if others.chain(tables_there).any(|o| meet(o, bounds)) {
                return Err(PivotError::Overlap);
            }
            layouts.push((*si, name.clone(), layout, bounds));
        }
        // What the cells were, where the tables were and are.
        let mut cells: Vec<(usize, Bounds)> = was
            .iter()
            .filter_map(|(s, _, b)| b.map(|b| (*s, b)))
            .collect();
        cells.extend(layouts.iter().map(|(s, _, _, b)| (*s, *b)));
        let mut undo = vec![before];
        if let Command::Group(list) = self.pivot_undo(&[], &cells) {
            undo.extend(list.into_iter().skip(1));
        }
        for (si, _, b) in was {
            if let Some(((c1, r1), (c2, r2))) = b {
                let ws = self.sheet_mut(*si).map_err(|_| PivotError::NoSheet)?;
                for r in *r1..=*r2 {
                    for c in *c1..=*c2 {
                        ws.remove_cell((c, r));
                    }
                }
            }
        }
        for (si, name, layout, _) in layouts {
            self.put_pivot_cells(si, &layout);
            let ws = self.sheet_mut(si).map_err(|_| PivotError::NoSheet)?;
            if let Some(t) = ws
                .pivot_tables_mut()
                .iter_mut()
                .find(|t| t.name.eq_ignore_ascii_case(&name))
            {
                t.location = layout.location;
                t.row_items = layout.row_items;
                t.col_items = layout.col_items;
            }
        }
        Ok(Command::Group(undo))
    }

    /// Writes the cells of a layout on the sheet at `sheet`.
    fn put_pivot_cells(&mut self, sheet: usize, layout: &PivotLayout) {
        let date1904 = self.date1904();
        let formats: Vec<(u32, crate::structs::NumberingFormat)> = layout
            .cells
            .iter()
            .filter_map(|c| c.number_format)
            .filter_map(|id| Some((id, self.stylesheet().numbering_format_of(id)?)))
            .collect();
        // (The labels of the rows are aligned left; those of the columns, at
        // the right of the first column of values, are not.)
        let values_from = layout
            .location
            .bounds()
            .map_or(0, |((col, _), _)| col + layout.location.first_data_col);
        let Ok(ws) = self.sheet_mut(sheet) else {
            return;
        };
        for c in &layout.cells {
            ws.remove_cell((c.col, c.row));
            let cell = ws.cell_mut((c.col, c.row));
            match &c.value {
                PivotValue::Missing => {}
                PivotValue::Number(n) => {
                    cell.set_value_number(*n);
                }
                PivotValue::Date(_) => {
                    let serial = c.value.date_serial().unwrap_or(0.0);
                    cell.set_value_number(if date1904 { serial - 1462.0 } else { serial });
                }
                PivotValue::Text(t) => {
                    cell.set_value_string(t.to_string());
                }
                PivotValue::Bool(b) => {
                    cell.set_value_bool(*b);
                }
                PivotValue::Error(e) => {
                    cell.set_error(e.to_string());
                }
            }
            let style = cell.style_mut();
            if let Some(id) = c.number_format {
                if let Some((_, f)) = formats.iter().find(|(i, _)| *i == id) {
                    style.set_number_format(f.clone());
                }
            }
            if c.col < values_from
                && matches!(
                    c.kind,
                    PivotCellKind::RowLabel
                        | PivotCellKind::SubtotalLabel
                        | PivotCellKind::GrandLabel
                )
            {
                style
                    .alignment_mut()
                    .set_horizontal(crate::structs::HorizontalAlignmentValues::Left);
                if c.indent > 0 {
                    style.alignment_mut().set_indent(c.indent);
                }
            }
            if c.button {
                style.set_pivot_button(true);
            }
        }
    }

    /// A name for a new pivot table: `ピボットテーブル1`, `PivotTable1`...
    /// that no table of the workbook has.
    fn free_pivot_name(&self, japanese: bool) -> String {
        let base = if japanese {
            "ピボットテーブル"
        } else {
            "PivotTable"
        };
        let taken = |n: &str| {
            self.sheet_collection().iter().any(|s| {
                s.pivot_tables()
                    .iter()
                    .any(|t| t.name.eq_ignore_ascii_case(n))
            })
        };
        (1..=u32::MAX)
            .map(|i| format!("{base}{i}"))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }

    /// Makes a pivot table of the cells of `new.source` at `new.at` of the
    /// sheet `new.sheet`, with no fields on its axes, as Excel makes it: its
    /// cache is filled from the source (another table of the same source
    /// shares its cache). Its name, and the command that undoes it.
    /// # Errors
    /// [`PivotError`]: the source cannot be read, the name is taken, it would
    /// cover another table.
    pub fn add_pivot_table(
        &mut self,
        new: &NewPivotTable,
    ) -> Result<(String, Command), PivotError> {
        self.sheet(new.sheet).map_err(|_| PivotError::NoSheet)?;
        let name = match &new.name {
            Some(n) => {
                if self.sheet(new.sheet).is_ok_and(|ws| {
                    ws.pivot_tables()
                        .iter()
                        .any(|t| t.name.eq_ignore_ascii_case(n))
                }) {
                    return Err(PivotError::NameTaken);
                }
                n.clone()
            }
            None => self.free_pivot_name(new.japanese),
        };
        let before = self.pivot_undo(&[new.sheet], &[]);
        let same = |c: &PivotCache| {
            c.source.is_cells()
                && c.source.name.as_deref().map(str::to_lowercase)
                    == new.source.name.as_deref().map(str::to_lowercase)
                && c.source.sheet.as_deref().map(str::to_lowercase)
                    == new.source.sheet.as_deref().map(str::to_lowercase)
                && c.source.area.as_deref().map(|a| a.replace('$', ""))
                    == new.source.area.as_deref().map(|a| a.replace('$', ""))
        };
        let index = if let Some(i) = self.pivot_caches.iter().position(same) {
            i
        } else {
            let id = self
                .pivot_caches
                .iter()
                .map(|c| c.id + 1)
                .max()
                .unwrap_or(1);
            let mut cache = PivotCache {
                id,
                source: new.source.clone(),
                ..PivotCache::default()
            };
            if cache.source.kind.is_empty() {
                cache.source.kind = "worksheet".into();
            }
            for (k, v) in [
                ("createdVersion", "8"),
                ("refreshedVersion", "8"),
                ("minRefreshableVersion", "3"),
            ] {
                cache.unknown.set_attribute(k, Some(v));
            }
            self.pivot_caches.push(cache);
            let i = self.pivot_caches.len() - 1;
            if let Err(e) = self.fill_cache(i) {
                self.pivot_caches.pop();
                return Err(e);
            }
            i
        };
        let table = PivotTable::new_of(&self.pivot_caches[index], &name, new.at, new.japanese);
        if let Some(b) = bounds_of(&table) {
            let ws = self.sheet(new.sheet).map_err(|_| PivotError::NoSheet)?;
            if ws
                .pivot_tables()
                .iter()
                .filter_map(bounds_of)
                .any(|o| meet(o, b))
            {
                drop(self.run(before));
                return Err(PivotError::Overlap);
            }
        }
        self.sheet_mut(new.sheet)
            .map_err(|_| PivotError::NoSheet)?
            .pivot_tables_mut()
            .push(table);
        Ok((name, before))
    }

    /// Changes the pivot table `name` of the sheet at `sheet` by `edits`,
    /// in order, and lays out its cells again; the command that undoes it.
    /// Refused, nothing is changed.
    /// # Errors
    /// [`PivotError`].
    pub fn edit_pivot_table(
        &mut self,
        sheet: usize,
        name: &str,
        edits: &[PivotEdit],
        japanese: bool,
    ) -> Result<Command, PivotError> {
        let before = self.pivot_undo(&[sheet], &[]);
        let result = self.edit_pivot_inner(sheet, name, edits, japanese, before.clone());
        if result.is_err() {
            drop(self.run(before));
        }
        result
    }

    fn edit_pivot_inner(
        &mut self,
        sheet: usize,
        name: &str,
        edits: &[PivotEdit],
        japanese: bool,
        before: Command,
    ) -> Result<Command, PivotError> {
        let (t, _) = self.pivot_table(sheet, name).ok_or(PivotError::NotFound)?;
        let was = bounds_of(t);
        let cache_id = t.cache_id;
        let mut new_name = name.to_string();
        for e in edits {
            if let PivotEdit::Rename(n) = e {
                let ws = self.sheet(sheet).map_err(|_| PivotError::NoSheet)?;
                let taken = ws
                    .pivot_tables()
                    .iter()
                    .any(|t| t.name.eq_ignore_ascii_case(n) && !t.name.eq_ignore_ascii_case(name));
                if taken || n.trim().is_empty() {
                    return Err(PivotError::NameTaken);
                }
                new_name.clone_from(n);
            }
        }
        let ci = self
            .pivot_caches
            .iter()
            .position(|c| c.id == cache_id)
            .ok_or(PivotError::NoCache)?;
        let mut cache = std::mem::take(&mut self.pivot_caches[ci]);
        let mut apply = || -> Result<(), PivotError> {
            let ws = self.sheet_mut(sheet).map_err(|_| PivotError::NoSheet)?;
            let table = ws
                .pivot_tables_mut()
                .iter_mut()
                .find(|t| t.name.eq_ignore_ascii_case(name))
                .ok_or(PivotError::NotFound)?;
            for e in edits {
                table.apply(&mut cache, e, japanese)?;
            }
            Ok(())
        };
        let result = apply();
        self.pivot_caches[ci] = cache;
        result?;
        self.lay_out_pivots(
            &[(sheet, new_name.clone())],
            &[(sheet, new_name, was)],
            before,
            japanese,
        )
    }

    /// Refreshes the cache of the pivot table `name` of the sheet at
    /// `sheet` from its source, and lays out every table of that cache
    /// again; the command that undoes it.
    /// # Errors
    /// [`PivotError`]: the source cannot be read, a table would cover another.
    pub fn refresh_pivot_table(
        &mut self,
        sheet: usize,
        name: &str,
        japanese: bool,
    ) -> Result<Command, PivotError> {
        let (t, _) = self.pivot_table(sheet, name).ok_or(PivotError::NotFound)?;
        let id = t.cache_id;
        self.refresh_pivot_cache(id, japanese)
    }

    /// Refreshes the cache `id` from its source, and lays out its tables
    /// again; the command that undoes it.
    /// # Errors
    /// [`PivotError`].
    pub fn refresh_pivot_cache(&mut self, id: u32, japanese: bool) -> Result<Command, PivotError> {
        let ci = self
            .pivot_caches
            .iter()
            .position(|c| c.id == id)
            .ok_or(PivotError::NoCache)?;
        let tables: Vec<(usize, String, Option<Bounds>)> = self
            .sheet_collection()
            .iter()
            .enumerate()
            .flat_map(|(si, ws)| {
                ws.pivot_tables()
                    .iter()
                    .filter(|t| t.cache_id == id)
                    .map(move |t| (si, t.name.to_string(), bounds_of(t)))
            })
            .collect();
        let sheets: Vec<usize> = tables.iter().map(|t| t.0).collect();
        let before = self.pivot_undo(&sheets, &[]);
        let result = self.refresh_inner(ci, &tables, before.clone(), japanese);
        if result.is_err() {
            drop(self.run(before));
        }
        result
    }

    fn refresh_inner(
        &mut self,
        ci: usize,
        tables: &[(usize, String, Option<Bounds>)],
        before: Command,
        japanese: bool,
    ) -> Result<Command, PivotError> {
        let old_names: Vec<String> = self.pivot_caches[ci]
            .fields
            .iter()
            .map(|f| f.name.to_string())
            .collect();
        let old_items: Vec<Vec<PivotValue>> = self.pivot_caches[ci]
            .fields
            .iter()
            .map(|f| f.items.iter().map(|i| i.value.clone()).collect())
            .collect();
        self.fill_cache(ci)?;
        let mut cache = std::mem::take(&mut self.pivot_caches[ci]);
        // The fields of the tables follow the fields of the cache by their
        // names.
        let moved: Vec<Option<usize>> = old_names.iter().map(|n| cache.field_index(n)).collect();
        let new_index = |old: usize| -> Option<usize> { moved.get(old).copied().flatten() };
        for (si, name, _) in tables {
            let ws = self.sheet_mut(*si).map_err(|_| PivotError::NoSheet)?;
            let Some(t) = ws
                .pivot_tables_mut()
                .iter_mut()
                .find(|t| t.name.eq_ignore_ascii_case(name))
            else {
                continue;
            };
            let map = |f: i32| -> Option<i32> {
                if f < 0 {
                    Some(f)
                } else {
                    usize::try_from(f)
                        .ok()
                        .and_then(new_index)
                        .and_then(|n| i32::try_from(n).ok())
                }
            };
            let mut fields: Vec<PivotField> = vec![
                PivotField {
                    show_all: Some(false),
                    ..PivotField::default()
                };
                cache.fields.len()
            ];
            for (old, f) in t.fields.drain(..).enumerate() {
                if let Some(n) = new_index(old) {
                    fields[n] = f;
                }
            }
            t.fields = fields;
            t.row_fields = t.row_fields.iter().filter_map(|&f| map(f)).collect();
            t.col_fields = t.col_fields.iter().filter_map(|&f| map(f)).collect();
            t.page_fields = t
                .page_fields
                .drain(..)
                .filter_map(|mut p| {
                    p.field = map(p.field)?;
                    Some(p)
                })
                .collect();
            t.data_fields = t
                .data_fields
                .drain(..)
                .filter_map(|mut d| {
                    d.field = u32::try_from(new_index(d.field as usize)?).ok()?;
                    Some(d)
                })
                .collect();
            t.place_values();
            let on_axes: Vec<usize> = t
                .row_fields
                .iter()
                .chain(&t.col_fields)
                .copied()
                .chain(t.page_fields.iter().map(|p| p.field))
                .filter_map(|f| usize::try_from(f).ok())
                .collect();
            for f in on_axes {
                cache.share_field(f);
            }
            for (old, values) in old_items.iter().enumerate() {
                let Some(n) = new_index(old) else { continue };
                if t.fields[n].items.is_some() {
                    cache.share_field(n);
                    t.match_items(&cache, n, values, japanese);
                }
            }
        }
        self.pivot_caches[ci] = cache;
        let list: Vec<(usize, String)> = tables.iter().map(|(s, n, _)| (*s, n.clone())).collect();
        self.lay_out_pivots(&list, tables, before, japanese)
    }

    /// Lays out the cells of the pivot table again from its cache, as it is
    /// (after the cache or the table was changed otherwise); the command that
    /// undoes it.
    /// # Errors
    /// [`PivotError`].
    pub fn lay_out_pivot_table(
        &mut self,
        sheet: usize,
        name: &str,
        japanese: bool,
    ) -> Result<Command, PivotError> {
        let (t, _) = self.pivot_table(sheet, name).ok_or(PivotError::NotFound)?;
        let was = bounds_of(t);
        let before = self.pivot_undo(&[sheet], &[]);
        self.lay_out_pivots(
            &[(sheet, name.to_string())],
            &[(sheet, name.to_string(), was)],
            before,
            japanese,
        )
    }

    /// Removes the pivot table `name` of the sheet at `sheet` and empties
    /// its cells; its cache goes with it when no other table has it. The
    /// command that undoes it.
    /// # Errors
    /// `NotFound`.
    pub fn remove_pivot_table(&mut self, sheet: usize, name: &str) -> Result<Command, PivotError> {
        let (t, _) = self.pivot_table(sheet, name).ok_or(PivotError::NotFound)?;
        let id = t.cache_id;
        let cells: Vec<(usize, Bounds)> =
            bounds_of(t).map(|b| vec![(sheet, b)]).unwrap_or_default();
        let undo = self.pivot_undo(&[sheet], &cells);
        let ws = self.sheet_mut(sheet).map_err(|_| PivotError::NoSheet)?;
        ws.pivot_tables_mut()
            .retain(|t| !t.name.eq_ignore_ascii_case(name));
        for (_, ((c1, r1), (c2, r2))) in &cells {
            for r in *r1..=*r2 {
                for c in *c1..=*c2 {
                    ws.remove_cell((c, r));
                }
            }
        }
        self.drop_unused_caches(Some(id));
        Ok(undo)
    }

    /// The id of the number format `code` (built in, or the workbook's own:
    /// added when it has none), for [`PivotEdit::AddData`].
    pub fn number_format_id(&mut self, code: &str) -> u32 {
        self.stylesheet.numbering_format_id(code)
    }

    /// The code of the number format `id` (built in, or the workbook's own),
    /// as [`Self::number_format_id`] takes it: None for an id it has not.
    #[must_use]
    pub fn number_format_code(&self, id: u32) -> Option<String> {
        self.stylesheet
            .numbering_format_of(id)
            .map(|f| f.format_code().to_string())
            .filter(|c| !c.is_empty())
    }

    /// Takes away the cache `id` (every cache with none) when no pivot table
    /// has it.
    pub(crate) fn drop_unused_caches(&mut self, id: Option<u32>) {
        let used: Vec<u32> = self
            .sheet_collection()
            .iter()
            .flat_map(|s| s.pivot_tables().iter().map(|t| t.cache_id))
            .collect();
        self.pivot_caches
            .retain(|c| used.contains(&c.id) || id.is_some_and(|i| i != c.id));
    }

    /// The sources of the caches on the sheet renamed from `old` to `new`.
    pub(crate) fn rename_pivot_sources(&mut self, old: &str, new: &str) {
        for c in &mut self.pivot_caches {
            if c.source
                .sheet
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(old))
            {
                c.source.sheet = Some(new.into());
            }
        }
    }

    /// The sources of the caches on the sheet `sheet` moved for rows or
    /// columns inserted or removed.
    pub(crate) fn shift_pivot_sources(
        &mut self,
        sheet: &str,
        edit: &crate::helper::rewrite::LineEdit,
    ) {
        for c in &mut self.pivot_caches {
            if !c
                .source
                .sheet
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(sheet))
            {
                continue;
            }
            if let Some(area) = &c.source.area {
                match edit.area(area) {
                    Some(new) => c.source.area = Some(new.into()),
                    None => c.source.area = Some("#REF!".into()),
                }
            }
        }
    }
}

impl crate::structs::Worksheet {
    /// The pivot tables moved where rows or columns are inserted or
    /// removed: those after them move, those they cut keep their cells.
    pub(crate) fn shift_pivot_tables(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        for t in self.pivot_tables_mut() {
            if let Some(new) = edit.area(&t.location.area) {
                t.location.area = new.into();
            }
        }
    }
}
