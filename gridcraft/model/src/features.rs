//! What stands on a sheet besides its cells, as much as the engine reads of it: tables, filters,
//! hidden rows, column widths, sheet protection and PivotTable reports.

use gridcraft_core::{CellRef, RangeRef};

use crate::style::Color;

mod pivot;

pub use pivot::{
    PivotDataCell, PivotField, PivotFilter, PivotItemRef, PivotLookup, PivotTable, pivot_key,
};

// ---------------------------------------------------------------- tables

#[derive(Clone, Debug, PartialEq)]
pub struct TableColumn {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    /// Whole table including header and totals rows.
    pub range: RangeRef,
    pub header_row: bool,
    pub totals_row: bool,
    pub columns: Vec<TableColumn>,
    /// Criteria of the table's AutoFilter (column offset within the table → criterion). With
    /// criteria present, hidden data rows are filtered out rather than hidden by hand, which
    /// SUBTOTAL distinguishes.
    pub filter: Vec<(u32, FilterCriterion)>,
}

impl Table {
    pub fn data_range(&self) -> Option<RangeRef> {
        let r0 = self.range.start.row + self.header_row as u32;
        let r1 = self.range.end.row.checked_sub(self.totals_row as u32)?;
        if r1 < r0 {
            return None;
        }
        Some(RangeRef::new(
            CellRef::new(r0, self.range.start.col),
            CellRef::new(r1, self.range.end.col),
        ))
    }
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(name))
    }
}

// ---------------------------------------------------------------- filter

#[derive(Clone, Debug, PartialEq)]
pub enum FilterCriterion {
    /// Show rows whose display text is one of these (case-insensitive); `blanks` includes empty.
    Values {
        values: Vec<String>,
        blanks: bool,
    },
    /// Custom: one or two comparisons (`op` like `>=`, `=*abc*`), joined by and/or.
    Custom {
        a: (String, String),
        b: Option<(String, String)>,
        and: bool,
    },
    Top10 {
        bottom: bool,
        percent: bool,
        count: u32,
    },
    AboveAverage(bool),
    FillColor(Color),
    FontColor(Color),
    /// Rows whose cell shows icon `id` (0-based; `None` = no icon) of conditional-format icon set
    /// `set` (`iconFilter`). Kept from files; re-applying the filter leaves those rows as they are.
    Icon {
        set: String,
        id: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutoFilter {
    pub range: RangeRef,
    /// Column offset within `range` → criterion.
    pub criteria: Vec<(u32, FilterCriterion)>,
}

// ---------------------------------------------------------------- rows, columns, protection

/// What is set for one row or one column.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineInfo {
    /// Size in pixels at 96 dpi; `None` = default.
    pub size: Option<f32>,
    pub hidden: bool,
    pub style: Option<crate::style::StyleId>,
}

/// A protected sheet and what it still allows. The engine reads only that the sheet is protected
/// (CELL("protect") and hidden formulas).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetProtection {
    pub select_locked: bool,
    pub select_unlocked: bool,
    pub format_cells: bool,
    pub format_columns: bool,
    pub format_rows: bool,
    pub insert_columns: bool,
    pub insert_rows: bool,
    pub delete_columns: bool,
    pub delete_rows: bool,
    pub sort: bool,
    pub autofilter: bool,
}
