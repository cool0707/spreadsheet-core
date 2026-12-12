//! The cells of the workbook as the engine reads and writes them.

use std::borrow::{Borrow, BorrowMut};
use std::sync::Arc;

use gridcraft_calc::{BookInfo, BookRead, BookWrite, CellView, FormulaData};
use gridcraft_core::{Array, CellError, CellRef, RangeRef, Value};
use gridcraft_model::Formula;
use umya_spreadsheet::{Cell, Workbook};

use crate::formula::{file_formula, parsed};
use crate::info::{Info, book_info};
use crate::spills::Spills;
use crate::value::{Errors, coord, set_raw, value_of};

/// Every cell of a sheet.
pub const WHOLE: RangeRef = RangeRef {
    start: CellRef { row: 0, col: 0 },
    end: CellRef { row: gridcraft_core::MAX_ROWS - 1, col: gridcraft_core::MAX_COLS - 1 },
};

/// Calls `f` with a cell of the workbook as the engine sees it, when it is a stored cell: one
/// with a value or a formula the engine calculates. `special`: the error kept beside the cell.
#[inline]
pub fn seen<R>(c: &Cell, special: Option<CellError>, f: impl FnOnce(CellView<'_>) -> R) -> Option<R> {
    let formula = parsed(c);
    let value = value_of(c, special);
    if formula.is_none() && value.is_empty() {
        return None;
    }
    Some(f(CellView { value: &value, formula: formula.map(|f| f as &dyn FormulaData) }))
}

/// The workbook for the engine, to read and to write: the cells of the workbook, with what is
/// kept beside them. `sheets` has the spills of each sheet, in the order of the workbook's
/// sheets (`S` is [`Spills`], or what a host keeps for a sheet that has them).
pub struct Grid<'a, S = Spills> {
    pub book: &'a mut Workbook,
    pub sheets: &'a mut [S],
    pub errors: &'a mut Errors,
}

/// [`Grid`] to read only: the engine reads through it and writes nothing (a formula evaluated on
/// its own).
pub struct GridRef<'a, S = Spills> {
    pub book: &'a Workbook,
    pub sheets: &'a [S],
    pub errors: &'a Errors,
}

impl<S> Clone for GridRef<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for GridRef<'_, S> {}

impl<'a, S: Borrow<Spills>> GridRef<'a, S> {
    /// What the workbook has besides its cells.
    #[inline]
    pub fn info(&self) -> Info<'a> {
        Info(self.book)
    }

    #[inline]
    fn view(&self) -> GridRef<'a, S> {
        *self
    }

    #[inline]
    fn cells(&self, sheet: usize) -> Option<&'a umya_spreadsheet::structs::Cells> {
        Some(self.book.sheet_collection().get(sheet)?.cell_collection())
    }

    #[inline]
    fn spills(&self, sheet: usize) -> Option<&'a Spills> {
        self.sheets.get(sheet).map(Borrow::borrow)
    }

    #[inline]
    fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
        if let Some(cell) = self.cells(sheet).and_then(|cells| cells.get(coord(c))) {
            seen(cell, self.errors.get(sheet, c), f);
        }
    }

    #[inline]
    fn walk(&self, sheet: usize, range: RangeRef, f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool) {
        let Some(cells) = self.cells(sheet) else { return };
        let plain = self.errors.is_empty();
        cells.visit_block(range.start.row + 1, range.end.row.saturating_add(1), range.start.col + 1, range.end.col.saturating_add(1), |col, row, cell| {
            let at = CellRef::new(row - 1, col - 1);
            let special = if plain { None } else { self.errors.get(sheet, at) };
            seen(cell, special, |v| f(at, v)).unwrap_or(true)
        });
    }

    fn used_range(&self, sheet: usize) -> Option<RangeRef> {
        let mut r = stored_bounds(self.cells(sheet)?);
        for area in self.spills(sheet)?.spill_ranges.values() {
            r = Some(r.map_or(*area, |x| x.union(area)));
        }
        r
    }

    fn spilled(&self, sheet: usize, c: CellRef) -> Option<Value> {
        self.spills(sheet)?.spill.get(&c).cloned()
    }

    fn walk_spilled(&self, sheet: usize, range: RangeRef, f: &mut dyn FnMut(CellRef, &Value) -> bool) {
        if let Some(sh) = self.spills(sheet) {
            sh.walk(range, f);
        }
    }

    fn spill_area(&self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        self.spills(sheet)?.spill_ranges.get(&anchor).copied()
    }

    fn walk_spill_areas(&self, sheet: usize, f: &mut dyn FnMut(CellRef, RangeRef) -> bool) {
        let Some(sh) = self.spills(sheet) else { return };
        for (anchor, area) in &sh.spill_ranges {
            if !f(*anchor, *area) {
                break;
            }
        }
    }

    /// What the cell shows: its own value, or what a formula spilled into it.
    fn value(&self, sheet: usize, at: CellRef) -> Value {
        if let Some(c) = self.cells(sheet).and_then(|cells| cells.get(coord(at))) {
            let v = value_of(c, self.errors.get(sheet, at));
            if !v.is_empty() || parsed(c).is_some() {
                return v;
            }
        }
        self.spilled(sheet, at).unwrap_or_default()
    }
}

/// The smallest range that holds the stored cells among `cells`.
pub fn stored_bounds(cells: &umya_spreadsheet::structs::Cells) -> Option<RangeRef> {
    cells
        .bounds_where(|c| !c.raw_value().is_empty() || parsed(c).is_some())
        .map(|(c0, r0, c1, r1)| RangeRef::new(CellRef::new(r0 - 1, c0 - 1), CellRef::new(r1 - 1, c1 - 1)))
}

impl<S: Borrow<Spills>> Grid<'_, S> {
    /// The same workbook to read only.
    #[inline]
    pub fn view(&self) -> GridRef<'_, S> {
        GridRef { book: self.book, sheets: self.sheets, errors: self.errors }
    }

    /// What the workbook has besides its cells.
    #[inline]
    pub fn info(&self) -> Info<'_> {
        Info(self.book)
    }
}

impl<S: Borrow<Spills>> BookInfo for GridRef<'_, S> {
    book_info!();
}

impl<S: Borrow<Spills>> BookInfo for Grid<'_, S> {
    book_info!();
}

macro_rules! book_read {
    () => {
        #[inline]
        fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
            self.view().cell(sheet, c, f);
        }
        #[inline]
        fn walk(&self, sheet: usize, range: RangeRef, f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool) {
            self.view().walk(sheet, range, f);
        }
        fn used_range(&self, sheet: usize) -> Option<RangeRef> {
            self.view().used_range(sheet)
        }
        #[inline]
        fn spilled(&self, sheet: usize, c: CellRef) -> Option<Value> {
            self.view().spilled(sheet, c)
        }
        #[inline]
        fn walk_spilled(&self, sheet: usize, range: RangeRef, f: &mut dyn FnMut(CellRef, &Value) -> bool) {
            self.view().walk_spilled(sheet, range, f);
        }
        #[inline]
        fn spill_area(&self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
            self.view().spill_area(sheet, anchor)
        }
        #[inline]
        fn walk_spill_areas(&self, sheet: usize, f: &mut dyn FnMut(CellRef, RangeRef) -> bool) {
            self.view().walk_spill_areas(sheet, f);
        }
        #[inline]
        fn value(&self, sheet: usize, c: CellRef) -> Value {
            self.view().value(sheet, c)
        }
    };
}

impl<S: Borrow<Spills>> BookRead for GridRef<'_, S> {
    book_read!();
}

impl<S: Borrow<Spills>> BookRead for Grid<'_, S> {
    book_read!();
}

impl<S: BorrowMut<Spills>> BookWrite for Grid<'_, S> {
    fn set_value(&mut self, sheet: usize, c: CellRef, value: Value) -> Option<bool> {
        let special = self.errors.get(sheet, c);
        let cell = self.book.sheet_mut(sheet).ok()?.existing_cell_mut(coord(c))?;
        let value = match value {
            Value::Array(_) => value.scalar(),
            v => v,
        };
        let changed = seen(cell, special, |v| *v.value != value)?;
        if changed {
            set_raw(cell, &value);
            self.errors.note(sheet, c, &value);
        }
        Some(changed)
    }

    fn set_formula(&mut self, sheet: usize, c: CellRef, formula: Formula) -> bool {
        let Some(cell) = self.book.sheet_mut(sheet).ok().and_then(|ws| ws.existing_cell_mut(coord(c))) else {
            return false;
        };
        if parsed(cell).is_none() && cell.raw_value().is_empty() {
            return false;
        }
        cell.cell_value_mut().set_formula_obj(file_formula(&Arc::new(formula)));
        true
    }

    fn set_spill(&mut self, sheet: usize, anchor: CellRef, area: RangeRef, values: &Array) {
        if let Some(sh) = self.sheets.get_mut(sheet) {
            sh.borrow_mut().set(anchor, area, values);
        }
    }

    fn remove_spill(&mut self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        self.sheets.get_mut(sheet)?.borrow_mut().remove(anchor)
    }

    fn clear_spills(&mut self, sheet: usize) {
        if let Some(sh) = self.sheets.get_mut(sheet) {
            sh.borrow_mut().clear();
        }
    }
}
