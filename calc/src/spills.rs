//! What the dynamic arrays of a sheet spill, kept beside the workbook.

use std::collections::BTreeMap;

use gridcraft_core::{Array, CellRef, RangeRef, Value};

/// The spills of one sheet. The cells an array spills into hold nothing in the workbook while it
/// is calculated: their values are here, and the host writes them into the cells when it saves.
#[derive(Clone, Default)]
pub struct Spills {
    /// The values dynamic arrays spilled, by cell (their first cells have their own).
    pub spill: BTreeMap<CellRef, Value>,
    /// The range each array spills into, by its first cell.
    pub spill_ranges: BTreeMap<CellRef, RangeRef>,
}

impl Spills {
    /// The first cell of the array that spills into `c`.
    pub fn spill_anchor(&self, c: CellRef) -> Option<CellRef> {
        self.spill_ranges.iter().find(|(anchor, range)| **anchor != c && range.contains(c)).map(|(anchor, _)| *anchor)
    }

    /// Takes away what `area` spilled.
    pub fn clear_spill(&mut self, area: RangeRef) {
        if area.count() <= self.spill.len() as u64 {
            for at in area.iter() {
                self.spill.remove(&at);
            }
        } else {
            self.spill.retain(|at, _| !area.contains(*at));
        }
    }

    /// Takes away every spilled value and every spill area.
    pub fn clear(&mut self) {
        self.spill.clear();
        self.spill_ranges.clear();
    }

    /// Calls `f` with each spilled value inside `range`, until it returns `false`. Values outside
    /// the range are not walked: with fewer rows in the range than spilled values, each row is
    /// looked up on its own.
    pub fn walk(&self, range: RangeRef, f: &mut dyn FnMut(CellRef, &Value) -> bool) {
        if self.spill.is_empty() {
            return;
        }
        if (range.height() as usize) < self.spill.len() {
            if range.height() == 1 || self.spill.range(range.start..=range.end).next().is_some() {
                'rows: for row in range.start.row..=range.end.row {
                    let cols = CellRef::new(row, range.start.col)..=CellRef::new(row, range.end.col);
                    for (c, v) in self.spill.range(cols) {
                        if !f(*c, v) {
                            break 'rows;
                        }
                    }
                }
            }
        } else {
            for (c, v) in self.spill.range(range.start..=range.end) {
                if range.contains(*c) && !f(*c, v) {
                    break;
                }
            }
        }
    }

    /// Lays out the array the formula at `anchor` spills over `area`: every value but the first,
    /// which is the anchor's own.
    pub fn set(&mut self, anchor: CellRef, area: RangeRef, values: &Array) {
        for (index, cell) in area.iter().enumerate() {
            if cell != anchor {
                self.spill.insert(cell, values.data.get(index).cloned().unwrap_or_default());
            }
        }
        self.spill_ranges.insert(anchor, area);
    }

    /// Forgets the spill area of `anchor` and the values spilled inside it, and returns the area.
    pub fn remove(&mut self, anchor: CellRef) -> Option<RangeRef> {
        let area = self.spill_ranges.remove(&anchor)?;
        self.clear_spill(area);
        Some(area)
    }
}
