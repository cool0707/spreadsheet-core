//! The cells of the workbook as the engine reads and writes them.

use std::sync::Arc;

use gridcraft_calc::{BookInfo, BookRead, BookWrite, CellView, FormulaData};
use gridcraft_core::{Array, CellRef, RangeRef, Value};
use gridcraft_model::Formula;
use umya_spreadsheet::{Cell, Spills, Workbook, Worksheet};

use crate::formula::{file_formula, parsed};
use crate::info::{Info, book_info};
use crate::value::{coord, set_raw, value_of};

/// Every cell of a sheet.
pub const WHOLE: RangeRef = RangeRef {
    start: CellRef { row: 0, col: 0 },
    end: CellRef {
        row: gridcraft_core::MAX_ROWS - 1,
        col: gridcraft_core::MAX_COLS - 1,
    },
};

/// Calls `f` with a cell of the workbook as the engine sees it, when it is a stored cell: one
/// with a value or a formula the engine calculates.
#[inline]
pub fn seen<R>(c: &Cell, f: impl FnOnce(CellView<'_>) -> R) -> Option<R> {
    let formula = parsed(c);
    let value = value_of(c);
    if formula.is_none() && value.is_empty() {
        return None;
    }
    Some(f(CellView {
        value: &value,
        formula: formula.map(|f| f as &dyn FormulaData),
    }))
}

/// The workbook for the engine, to read and to write. What the engine keeps of a workbook is
/// all in the workbook: the results in the cells, the parsed formulas with the formulas, what
/// the arrays spill with each sheet (`Worksheet::spills`).
pub struct Grid<'a>(pub &'a mut Workbook);

/// [`Grid`] to read only: the engine reads through it and writes nothing (a formula evaluated on
/// its own).
#[derive(Clone, Copy)]
pub struct GridRef<'a>(pub &'a Workbook);

impl<'a> GridRef<'a> {
    /// What the workbook has besides its cells.
    #[inline]
    pub fn info(&self) -> Info<'a> {
        Info(self.0)
    }

    #[inline]
    fn view(&self) -> GridRef<'a> {
        *self
    }

    #[inline]
    fn ws(&self, sheet: usize) -> Option<&'a Worksheet> {
        self.0.sheet_collection().get(sheet)
    }

    #[inline]
    fn spills(&self, sheet: usize) -> Option<&'a Spills> {
        Some(self.ws(sheet)?.spills())
    }

    #[inline]
    fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
        if let Some(cell) = self
            .ws(sheet)
            .and_then(|ws| ws.cell_collection().get(coord(c)))
        {
            seen(cell, f);
        }
    }

    #[inline]
    fn walk(
        &self,
        sheet: usize,
        range: RangeRef,
        f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool,
    ) {
        let Some(ws) = self.ws(sheet) else { return };
        ws.cell_collection().visit_block(
            range.start.row + 1,
            range.end.row.saturating_add(1),
            range.start.col + 1,
            range.end.col.saturating_add(1),
            |col, row, cell| {
                let at = CellRef::new(row - 1, col - 1);
                seen(cell, |v| f(at, v)).unwrap_or(true)
            },
        );
    }

    fn used_range(&self, sheet: usize) -> Option<RangeRef> {
        let ws = self.ws(sheet)?;
        match (stored_bounds(ws.cell_collection()), ws.spills().bounds()) {
            (Some(a), Some(b)) => Some(a.union(&b)),
            (a, b) => a.or(b),
        }
    }

    fn spilled(&self, sheet: usize, c: CellRef) -> Option<Value> {
        self.spills(sheet)?.value(c).cloned()
    }

    fn walk_spilled(
        &self,
        sheet: usize,
        range: RangeRef,
        f: &mut dyn FnMut(CellRef, &Value) -> bool,
    ) {
        if let Some(sh) = self.spills(sheet) {
            sh.walk(range, f);
        }
    }

    fn spill_area(&self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        self.spills(sheet)?.area(anchor)
    }

    fn walk_spill_areas(&self, sheet: usize, f: &mut dyn FnMut(CellRef, RangeRef) -> bool) {
        let Some(sh) = self.spills(sheet) else { return };
        for (anchor, area) in sh.areas() {
            if !f(*anchor, *area) {
                break;
            }
        }
    }

    /// What the cell shows: its own value, or what a formula spilled into it.
    fn value(&self, sheet: usize, at: CellRef) -> Value {
        let Some(ws) = self.ws(sheet) else {
            return Value::Empty;
        };
        if let Some(c) = ws.cell_collection().get(coord(at)) {
            let v = value_of(c);
            if !v.is_empty() || parsed(c).is_some() {
                return v;
            }
        }
        ws.spills().value(at).cloned().unwrap_or_default()
    }
}

/// The smallest range that holds the stored cells among `cells`.
pub fn stored_bounds(cells: &umya_spreadsheet::structs::Cells) -> Option<RangeRef> {
    cells
        .bounds_where(|c| !c.raw_value().is_empty() || parsed(c).is_some())
        .map(|(c0, r0, c1, r1)| {
            RangeRef::new(CellRef::new(r0 - 1, c0 - 1), CellRef::new(r1 - 1, c1 - 1))
        })
}

impl Grid<'_> {
    /// The same workbook to read only.
    #[inline]
    pub fn view(&self) -> GridRef<'_> {
        GridRef(self.0)
    }

    /// What the workbook has besides its cells.
    #[inline]
    pub fn info(&self) -> Info<'_> {
        Info(self.0)
    }

    #[inline]
    fn spills_mut(&mut self, sheet: usize) -> Option<&mut Spills> {
        Some(self.0.sheet_collection_mut().get_mut(sheet)?.spills_mut())
    }
}

impl BookInfo for GridRef<'_> {
    book_info!();
}

impl BookInfo for Grid<'_> {
    book_info!();
}

macro_rules! book_read {
    () => {
        #[inline]
        fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
            self.view().cell(sheet, c, f);
        }
        #[inline]
        fn walk(
            &self,
            sheet: usize,
            range: RangeRef,
            f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool,
        ) {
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
        fn walk_spilled(
            &self,
            sheet: usize,
            range: RangeRef,
            f: &mut dyn FnMut(CellRef, &Value) -> bool,
        ) {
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

impl BookRead for GridRef<'_> {
    book_read!();
}

impl BookRead for Grid<'_> {
    book_read!();
}

impl BookWrite for Grid<'_> {
    fn set_value(&mut self, sheet: usize, c: CellRef, value: Value) -> Option<bool> {
        let cell = self
            .0
            .sheet_collection_mut()
            .get_mut(sheet)?
            .existing_cell_mut(coord(c))?;
        let value = match value {
            Value::Array(_) => value.scalar(),
            v => v,
        };
        let changed = seen(cell, |v| *v.value != value)?;
        if changed {
            set_raw(cell, &value);
        }
        Some(changed)
    }

    fn set_formula(&mut self, sheet: usize, c: CellRef, formula: Formula) -> bool {
        let Some(cell) = self
            .0
            .sheet_collection_mut()
            .get_mut(sheet)
            .and_then(|ws| ws.existing_cell_mut(coord(c)))
        else {
            return false;
        };
        if parsed(cell).is_none() && cell.raw_value().is_empty() {
            return false;
        }
        cell.cell_value_mut()
            .set_formula_obj(file_formula(&Arc::new(formula)));
        true
    }

    fn set_spill(&mut self, sheet: usize, anchor: CellRef, area: RangeRef, values: &Array) {
        if let Some(sh) = self.spills_mut(sheet) {
            sh.set(anchor, area, values);
        }
    }

    fn remove_spill(&mut self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        self.spills_mut(sheet)?.remove(anchor)
    }

    fn clear_spills(&mut self, sheet: usize) {
        if let Some(sh) = self.spills_mut(sheet) {
            sh.clear();
        }
    }
}
