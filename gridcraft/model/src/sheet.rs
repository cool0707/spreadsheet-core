//! Worksheets.

use std::collections::BTreeMap;

use gridcraft_core::{CellRef, RangeRef, Value};

use crate::cell::Cell;
use crate::features::{AutoFilter, LineInfo, PivotTable, SheetProtection, Table};
use crate::store::CellStore;
use crate::style::StyleId;
use crate::workbook::PhoneticString;

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub cells: CellStore,
    /// Values spilled by dynamic-array formulas, by the cell that shows them (calc state).
    pub spill: BTreeMap<CellRef, Value>,
    /// Spill ranges by anchor cell (calc state).
    pub spill_ranges: BTreeMap<CellRef, RangeRef>,
    pub cols: BTreeMap<u32, LineInfo>,
    pub rows: BTreeMap<u32, LineInfo>,
    /// Pixels at 96 dpi.
    pub default_col_width: f32,
    pub merges: Vec<RangeRef>,
    pub tables: Vec<Table>,
    pub autofilter: Option<AutoFilter>,
    pub pivots: Vec<PivotTable>,
    pub protection: Option<SheetProtection>,
    /// The phonetic (furigana) readings of the sheet's text cells, by cell: what PHONETIC
    /// answers. An entry counts while its cell holds the entry's `text` ([`Sheet::phonetic`]).
    pub phonetics: BTreeMap<CellRef, PhoneticString>,
}

/// Default width of a column (pixels at 96 dpi) for the default font.
pub const DEFAULT_COL_WIDTH: f32 = 64.0;

/// Column width (points) → characters of the default font's digit width (7 px), without the
/// cell padding: the value the Column Width dialog shows.
pub fn points_to_chars(px: f64) -> f64 {
    if px <= 12.0 {
        (px / 12.0 * 100.0).round() / 100.0
    } else {
        ((px - 5.0) / 7.0 * 100.0 + 0.5).trunc() / 100.0
    }
}

impl Sheet {
    pub fn new(name: impl Into<String>) -> Sheet {
        Sheet {
            name: name.into(),
            cells: CellStore::new(),
            spill: BTreeMap::new(),
            spill_ranges: BTreeMap::new(),
            cols: BTreeMap::new(),
            rows: BTreeMap::new(),
            default_col_width: DEFAULT_COL_WIDTH,
            merges: vec![],
            tables: vec![],
            autofilter: None,
            pivots: vec![],
            protection: None,
            phonetics: BTreeMap::new(),
        }
    }

    /// The furigana of the cell: those kept for it, while the cell holds the text they are of
    /// as a constant (the result of a formula has none).
    pub fn phonetic(&self, c: CellRef) -> Option<&PhoneticString> {
        let p = self.phonetics.get(&c)?;
        let cell = self.cells.get(c)?;
        (cell.formula.is_none() && matches!(&cell.value, Value::Text(t) if **t == *p.text))
            .then_some(p)
    }

    pub fn cell(&self, c: CellRef) -> Option<&Cell> {
        self.cells.get(c)
    }
    /// Removes the spilled values inside `r`. The work is bounded by the values stored, not by
    /// the size of `r`, so a range from a file that claims the whole sheet costs no more than the
    /// values it holds.
    pub fn clear_spill(&mut self, r: RangeRef) {
        if r.count() <= self.spill.len() as u64 {
            for c in r.iter() {
                self.spill.remove(&c);
            }
        } else {
            self.spill.retain(|c, _| !r.contains(*c));
        }
    }
    /// Displayed value of a cell: its own value, or a spilled value.
    pub fn value(&self, c: CellRef) -> Value {
        match self.cells.get(c) {
            Some(cell) if !cell.value.is_empty() || cell.formula.is_some() => cell.value.clone(),
            _ => self.spill.get(&c).cloned().unwrap_or(Value::Empty),
        }
    }
    pub fn style_id(&self, c: CellRef) -> StyleId {
        if let Some(cell) = self.cells.get(c) {
            return cell.style;
        }
        if let Some(s) = self.rows.get(&c.row).and_then(|r| r.style) {
            return s;
        }
        self.cols
            .get(&c.col)
            .and_then(|r| r.style)
            .unwrap_or_default()
    }
    pub fn set_value(&mut self, c: CellRef, v: Value) {
        let style = self.style_id(c);
        self.set_cell(
            c,
            Cell {
                value: v,
                formula: None,
                style,
            },
        );
    }
    pub fn set_cell(&mut self, c: CellRef, cell: Cell) {
        self.cells.set(c, cell);
    }
    pub fn set_style(&mut self, c: CellRef, style: StyleId) {
        let mut cell = self.cells.get(c).cloned().unwrap_or_default();
        cell.style = style;
        self.cells.set(c, cell);
    }
    pub fn col_width(&self, col: u32) -> f32 {
        match self.cols.get(&col) {
            Some(i) if i.hidden => 0.0,
            Some(LineInfo { size: Some(w), .. }) => *w,
            _ => self.default_col_width,
        }
    }
    pub fn is_row_hidden(&self, row: u32) -> bool {
        self.rows.get(&row).is_some_and(|r| r.hidden)
    }
    /// Whether `row` is hidden by an applied filter: a hidden row below the header of the
    /// sheet AutoFilter while it has criteria, or a hidden data row of a filtered table.
    /// Other hidden rows were hidden by hand.
    pub fn is_row_filtered(&self, row: u32) -> bool {
        self.is_row_hidden(row)
            && self
                .filter_row_spans()
                .iter()
                .any(|&(first, last)| row >= first && row <= last)
    }
    /// The row spans (first, last) an applied filter can hide: the data rows of the sheet
    /// AutoFilter while it has criteria, and of each filtered table.
    pub fn filter_row_spans(&self) -> Vec<(u32, u32)> {
        let sheet = self
            .autofilter
            .as_ref()
            .filter(|af| !af.criteria.is_empty())
            .map(|af| (af.range.start.row.saturating_add(1), af.range.end.row));
        let tables = self
            .tables
            .iter()
            .filter(|t| !t.filter.is_empty())
            .filter_map(|t| t.data_range())
            .map(|r| (r.start.row, r.end.row));
        sheet.into_iter().chain(tables).collect()
    }
    pub fn table_at(&self, c: CellRef) -> Option<&Table> {
        self.tables.iter().find(|t| t.range.contains(c))
    }
    pub fn used_range(&self) -> Option<RangeRef> {
        let mut r = self.cells.used_range();
        for sr in self.spill_ranges.values() {
            r = Some(r.map_or(*sr, |x| x.union(sr)));
        }
        r
    }
    pub fn is_protected(&self) -> bool {
        self.protection.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_shows_its_own_value_or_a_spilled_one() {
        let mut s = Sheet::new("S");
        let (a1, a2) = (CellRef::new(0, 0), CellRef::new(1, 0));
        s.set_value(a1, Value::Number(1.0));
        s.spill.insert(a1, Value::Number(9.0));
        s.spill.insert(a2, Value::Number(2.0));
        assert_eq!(s.value(a1), Value::Number(1.0));
        assert_eq!(s.value(a2), Value::Number(2.0));
        s.clear_spill(RangeRef::new(a1, a2));
        assert_eq!(s.value(a2), Value::Empty);
    }

    #[test]
    fn a_cell_without_a_style_takes_its_rows_then_its_columns() {
        let mut s = Sheet::new("S");
        s.cols.insert(
            0,
            LineInfo {
                style: Some(StyleId(2)),
                ..Default::default()
            },
        );
        assert_eq!(s.style_id(CellRef::new(3, 0)), StyleId(2));
        s.rows.insert(
            3,
            LineInfo {
                style: Some(StyleId(5)),
                ..Default::default()
            },
        );
        assert_eq!(s.style_id(CellRef::new(3, 0)), StyleId(5));
        s.set_style(CellRef::new(3, 0), StyleId(7));
        assert_eq!(s.style_id(CellRef::new(3, 0)), StyleId(7));
        s.set_value(CellRef::new(3, 0), Value::Number(1.0));
        assert_eq!(
            s.style_id(CellRef::new(3, 0)),
            StyleId(7),
            "a value keeps the cell's style"
        );
    }

    #[test]
    fn hidden_rows_and_columns() {
        let mut s = Sheet::new("S");
        s.cols.insert(
            1,
            LineInfo {
                size: Some(40.0),
                ..Default::default()
            },
        );
        s.cols.insert(
            2,
            LineInfo {
                hidden: true,
                ..Default::default()
            },
        );
        assert_eq!(
            (s.col_width(0), s.col_width(1), s.col_width(2)),
            (DEFAULT_COL_WIDTH, 40.0, 0.0)
        );
        s.rows.insert(
            2,
            LineInfo {
                hidden: true,
                ..Default::default()
            },
        );
        assert!(
            s.is_row_hidden(2) && !s.is_row_filtered(2),
            "hidden by hand"
        );
        s.autofilter = Some(AutoFilter {
            range: RangeRef::new(CellRef::new(0, 0), CellRef::new(5, 0)),
            criteria: vec![(0, crate::FilterCriterion::AboveAverage(true))],
        });
        assert!(
            s.is_row_filtered(2),
            "hidden below the header of a filter with criteria"
        );
    }
}
