//! xljs: the blocks kept for one calculation. This file is xljs's.
//!
//! A formula that reads a range as an array (a lookup's table, the ranges of SUMIFS, an array
//! operation over a column) had the array built for it, and the next formula reading the same
//! range had it built again. The values of the cells can't change while a pass runs (a constant
//! stays, a formula keeps the result the pass gave it), so the pass keeps the array of a range
//! from its second read on, as a [`Block`], which the functions hang their indexes on.
//!
//! What is kept is only what the next read would build again, value for value:
//! - nothing during iterative calculation (a read there depends on the round);
//! - not a block that holds a spilled value, and a block is dropped when an array of this pass
//!   spills into it;
//! - not a block whose read met a formula in progress (a circular reference) or was abandoned for
//!   a formula calculated first: the values of such a read are not the cells' final ones.
//!
//! A range read once is not kept (a formula per row that reads its own row's cells would keep as
//! many arrays as there are rows), nor are small ones.
//!
//! A range that moves or grows with the row of its formula (`VLOOKUP(A2,D2:F5000,…)` filled down
//! without `$`, `COUNTIF($B$2:B2,B2)`) is a different range in every formula, so none of them is
//! read twice. For the arguments that can take one (`gridcraft_functions::reads_window`), the
//! pass keeps the columns such ranges are in as one block (a cover), from the second range read
//! in those columns on; each range is then a [`Window`] of it and no array is built:
//! - columns that hold constants alone, from the top of the sheet to its last used row. Reading
//!   them calculates nothing, and so nothing that would not have been calculated;
//! - other columns from the first row of the range the cover is made for, through the last row
//!   of the ranges read since: a range that ends below the cover adds the rows it reads to it
//!   (`Block::extend`, which keeps what the functions worked out of the block). A cover then
//!   holds only rows some formula read, calculated as that formula's read calculated them: a
//!   formula is never calculated for a row a formula did not name (it could make a circular
//!   reference no formula has). A range that starts above the cover, or below its end, makes it
//!   again.
//!
//! Not with a spilled value; a cover an array of this pass spills into is dropped for good.
use std::sync::Arc;

use gridcraft_core::{RangeRef, Value};
use gridcraft_functions::{Block, Window};

use super::graph::{HashMap, HashSet};

/// Ranges of fewer cells are read as before.
pub(super) const MIN_CELLS: u64 = 32;
/// Cells the kept blocks may hold together. Past it they are all dropped and keeping starts over.
const MAX_KEPT_CELLS: u64 = 4_000_000;
/// Ranges remembered as read once. Past it the memory starts over.
const MAX_SEEN: usize = 200_000;
/// Cells the covers may hold together.
pub(super) const MAX_COVER_CELLS: u64 = 4_000_000;
/// Times a cover is made again, longer, for a range that ends below it.
const MAX_GROWN: u8 = 8;

/// Columns of a sheet: the sheet, the first and the last column.
type Strip = (usize, u32, u32);

enum Cover {
    /// One range was read in the columns (and whether they hold more than constants).
    Seen { range: RangeRef, formulas: bool },
    /// The rows from `top` that `block` holds; `grows` when the rows below are added as ranges
    /// read them (columns with formulas).
    Kept {
        block: Arc<Block>,
        top: u32,
        grows: bool,
        grown: u8,
    },
    /// Not kept in this pass.
    No,
}

/// What the pass knows of the columns of a range.
pub(super) enum Covered {
    Window(Window),
    /// Worth a cover (or a longer one): of the rows from the top of the sheet when the columns
    /// may hold constants alone, else of the range's rows.
    Build {
        formulas: bool,
    },
    /// The cover ends at row `end` (exclusive), inside the range: the range's rows below it are
    /// to be added.
    Extend {
        end: u32,
    },
    No,
}

#[derive(Default)]
pub(super) struct Blocks {
    kept: HashMap<(usize, RangeRef), Arc<Block>>,
    /// Ranges read once.
    seen: HashSet<(usize, RangeRef)>,
    cells: u64,
    covers: HashMap<Strip, Cover>,
    cover_cells: u64,
}

/// What the pass knows of a range a formula reads.
pub(super) enum Known {
    Kept(Arc<Block>),
    /// Read for the first time: it is read as before.
    First,
    /// Read before: worth keeping.
    Again,
}

// For the tests that calculate the same formulas with and without the kept blocks.
#[cfg(test)]
thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static KEPT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COVERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static EXTENDED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The times a cover was extended on this thread since the last call.
#[cfg(test)]
pub(crate) fn extended_since() -> usize {
    EXTENDED.with(|k| k.replace(0))
}

/// The covers made on this thread since the last call.
#[cfg(test)]
pub(crate) fn covers_since() -> usize {
    COVERS.with(|k| k.replace(0))
}

/// Runs `f` with nothing kept: every range is read as it was before there were blocks.
#[cfg(test)]
pub(crate) fn without<R>(f: impl FnOnce() -> R) -> R {
    OFF.with(|o| o.set(true));
    let r = f();
    OFF.with(|o| o.set(false));
    r
}

/// The blocks kept on this thread since the last call.
#[cfg(test)]
pub(crate) fn kept_since() -> usize {
    KEPT.with(|k| k.replace(0))
}

impl Blocks {
    pub(super) fn known(&mut self, sheet: usize, range: RangeRef) -> Known {
        #[cfg(test)]
        if OFF.with(std::cell::Cell::get) {
            return Known::First;
        }
        let key = (sheet, range);
        if let Some(b) = self.kept.get(&key) {
            return Known::Kept(Arc::clone(b));
        }
        if self.seen.len() >= MAX_SEEN {
            self.seen.clear();
        }
        if self.seen.insert(key) {
            Known::First
        } else {
            Known::Again
        }
    }

    pub(super) fn keep(&mut self, sheet: usize, range: RangeRef, block: &Arc<Block>) {
        let cells = range.count();
        if cells > MAX_KEPT_CELLS {
            return;
        }
        if self.cells + cells > MAX_KEPT_CELLS {
            self.kept.clear();
            self.cells = 0;
        }
        if self
            .kept
            .insert((sheet, range), Arc::clone(block))
            .is_none()
        {
            self.cells += cells;
            #[cfg(test)]
            KEPT.with(|k| k.set(k.get() + 1));
        }
    }

    /// The window `range` is of the cover of its columns, or whether one is worth making.
    pub(super) fn cover(&mut self, sheet: usize, range: RangeRef) -> Covered {
        #[cfg(test)]
        if OFF.with(std::cell::Cell::get) {
            return Covered::No;
        }
        let strip = (sheet, range.start.col, range.end.col);
        match self.covers.get(&strip) {
            None => {
                if self.covers.len() < MAX_SEEN {
                    self.covers.insert(
                        strip,
                        Cover::Seen {
                            range,
                            formulas: false,
                        },
                    );
                }
                Covered::No
            }
            // The same range again is a kept block (`known`).
            Some(Cover::Seen { range: r, .. }) if *r == range => Covered::No,
            Some(Cover::Seen { formulas, .. }) => Covered::Build {
                formulas: *formulas,
            },
            Some(Cover::No) => Covered::No,
            Some(Cover::Kept {
                block,
                top,
                grows,
                grown,
            }) => {
                let end = *top as usize + block.array().rows;
                let window = (range.start.row >= *top)
                    .then(|| {
                        Window::of(
                            Arc::clone(block),
                            (range.start.row - top) as usize,
                            range.height() as usize,
                        )
                    })
                    .flatten();
                match window {
                    Some(w) => Covered::Window(w),
                    None if *grows
                        && range.start.row >= *top
                        && range.start.row as usize <= end =>
                    {
                        Covered::Extend { end: end as u32 }
                    }
                    None if *grown < MAX_GROWN => Covered::Build { formulas: *grows },
                    None => Covered::No,
                }
            }
        }
    }

    /// Whether a cover of `cells` cells for the columns of `range` fits with the others.
    pub(super) fn cover_fits(&self, sheet: usize, range: RangeRef, cells: u64) -> bool {
        let held = match self.covers.get(&(sheet, range.start.col, range.end.col)) {
            Some(Cover::Kept { block, .. }) => block.array().data.len() as u64,
            _ => 0,
        };
        self.cover_cells - held + cells <= MAX_COVER_CELLS
    }

    /// Keeps `block`, the rows from `top`, as the cover of the columns of `range`; the rows below
    /// are added to it as ranges read them when `grows`.
    pub(super) fn keep_cover(
        &mut self,
        sheet: usize,
        range: RangeRef,
        block: &Arc<Block>,
        top: u32,
        grows: bool,
    ) {
        let cells = block.array().data.len() as u64;
        let old = self.covers.insert(
            (sheet, range.start.col, range.end.col),
            Cover::Kept {
                block: Arc::clone(block),
                top,
                grows,
                grown: 0,
            },
        );
        if let Some(Cover::Kept {
            block: before,
            grown,
            ..
        }) = old
        {
            self.cover_cells = self
                .cover_cells
                .saturating_sub(before.array().data.len() as u64);
            if let Some(Cover::Kept { grown: g, .. }) =
                self.covers
                    .get_mut(&(sheet, range.start.col, range.end.col))
            {
                *g = grown + 1;
            }
        }
        self.cover_cells += cells;
        #[cfg(test)]
        COVERS.with(|k| k.set(k.get() + 1));
    }

    /// Adds the rows `from..` (`data`, row by row) to the cover of the columns of `range`, which
    /// grows, and gives the window of `range`. `None`: the cover is gone or doesn't reach `from`
    /// (the rows read on the way may have done something to it).
    pub(super) fn extend_cover(
        &mut self,
        sheet: usize,
        range: RangeRef,
        from: u32,
        data: Vec<Value>,
    ) -> Option<Window> {
        let Some(Cover::Kept {
            block,
            top,
            grows: true,
            ..
        }) = self
            .covers
            .get_mut(&(sheet, range.start.col, range.end.col))
        else {
            return None;
        };
        let (top, cols) = (*top, block.array().cols.max(1));
        let end = top as usize + block.array().rows;
        // Rows a read on the way added already.
        let skip = end.checked_sub(from as usize)?.saturating_mul(cols);
        let added = data.len().saturating_sub(skip);
        if added > 0 {
            if self.cover_cells + added as u64 > MAX_COVER_CELLS {
                return None;
            }
            let data: Vec<Value> = data.into_iter().skip(skip).collect();
            match Arc::get_mut(block) {
                Some(b) => b.extend(data),
                // Held by something else: the rows are added to a copy.
                None => {
                    let mut b = Block::new(Arc::clone(block.array()));
                    b.extend(data);
                    *block = Arc::new(b);
                }
            }
            self.cover_cells += added as u64;
            #[cfg(test)]
            EXTENDED.with(|k| k.set(k.get() + 1));
        }
        Window::of(
            Arc::clone(block),
            range.start.row.checked_sub(top)? as usize,
            range.height() as usize,
        )
    }

    /// The columns of `range` hold formulas: a cover of them is of the rows ranges read.
    pub(super) fn has_formulas(&mut self, sheet: usize, range: RangeRef) {
        if let Some(Cover::Seen { formulas, .. }) =
            self.covers
                .get_mut(&(sheet, range.start.col, range.end.col))
        {
            *formulas = true;
        }
    }

    /// The columns of `range` can't be covered (again): a cover they have stays.
    pub(super) fn no_cover(&mut self, sheet: usize, range: RangeRef) {
        let strip = (sheet, range.start.col, range.end.col);
        match self.covers.get_mut(&strip) {
            Some(Cover::Kept { grown, .. }) => *grown = MAX_GROWN,
            _ => {
                self.covers.insert(strip, Cover::No);
            }
        }
    }

    /// An array of this pass spilled over `area`: the blocks it reaches are not the cells' values
    /// any more.
    pub(super) fn spilled(&mut self, sheet: usize, area: RangeRef) {
        let cover_cells = &mut self.cover_cells;
        for ((s, c0, c1), cover) in &mut self.covers {
            if *s == sheet
                && *c0 <= area.end.col
                && area.start.col <= *c1
                && let Cover::Kept { block, .. } = cover
            {
                *cover_cells = cover_cells.saturating_sub(block.array().data.len() as u64);
                *cover = Cover::No;
            }
        }
        if self.kept.is_empty() {
            return;
        }
        let cells = &mut self.cells;
        self.kept.retain(|(s, r), _| {
            let stays = *s != sheet || !r.intersects(&area);
            if !stays {
                *cells = cells.saturating_sub(r.count());
            }
            stays
        });
    }
}
