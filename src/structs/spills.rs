use std::collections::BTreeMap;

use gridcraft_core::{
    Array,
    CellRef,
    RangeRef,
    Value,
};

/// What the array formulas of a sheet spill while the workbook is
/// calculated ([`crate::Worksheet::spills`]): the range each array fills, by
/// its first cell, and the value of each cell it fills but the first, which
/// has its own. Places are the calculation's (`gridcraft_core`'s: rows and
/// columns counted from 0).
///
/// A file has no such thing: there the cells an array fills hold its values
/// as cells of their own, and the first cell says the range (`ref` of its
/// array formula). Reading a file leaves the values in the cells and this
/// empty. The program that calculates the workbook takes them out of the
/// cells of the formulas it calculates (the cells an array spills into hold
/// nothing then, so that what is typed into one is told from what was
/// spilled into it), and writing the workbook writes them as the cells a
/// file has for them: a cell of the sheet that holds a value or a formula of
/// its own is written as it is, one that holds nothing (only a format) is
/// written with the spilled value, and where the sheet has no cell one is
/// written with the format of its row or column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spills {
    values: BTreeMap<CellRef, Value>,
    areas:  BTreeMap<CellRef, RangeRef>,
}

impl Spills {
    /// Whether no array spills on the sheet.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.areas.is_empty()
    }

    /// The spilled values by cell, row by row.
    #[inline]
    #[must_use]
    pub fn values(&self) -> &BTreeMap<CellRef, Value> {
        &self.values
    }

    /// The range each array fills, by its first cell.
    #[inline]
    #[must_use]
    pub fn areas(&self) -> &BTreeMap<CellRef, RangeRef> {
        &self.areas
    }

    /// The value spilled into the cell.
    #[inline]
    #[must_use]
    pub fn value(&self, at: CellRef) -> Option<&Value> {
        self.values.get(&at)
    }

    /// The range the array of the first cell `anchor` fills.
    #[inline]
    #[must_use]
    pub fn area(&self, anchor: CellRef) -> Option<RangeRef> {
        self.areas.get(&anchor).copied()
    }

    /// The first cell of the array that spills into `at`.
    #[must_use]
    pub fn anchor_of(&self, at: CellRef) -> Option<CellRef> {
        self.areas.iter().find(|(anchor, area)| **anchor != at && area.contains(at)).map(|(anchor, _)| *anchor)
    }

    /// The smallest range that holds every range an array fills.
    #[must_use]
    pub fn bounds(&self) -> Option<RangeRef> {
        self.areas.values().copied().reduce(|a, b| a.union(&b))
    }

    /// Calls `f` with each spilled value inside `range`, until it returns
    /// `false`. Values outside the range are not walked: with fewer rows in
    /// the range than spilled values, each row is looked up on its own.
    pub fn walk(&self, range: RangeRef, f: &mut dyn FnMut(CellRef, &Value) -> bool) {
        if self.values.is_empty() {
            return;
        }
        if (range.height() as usize) < self.values.len() {
            if range.height() == 1 || self.values.range(range.start..=range.end).next().is_some() {
                'rows: for row in range.start.row..=range.end.row {
                    let cols = CellRef::new(row, range.start.col)..=CellRef::new(row, range.end.col);
                    for (c, v) in self.values.range(cols) {
                        if !f(*c, v) {
                            break 'rows;
                        }
                    }
                }
            }
        } else {
            for (c, v) in self.values.range(range.start..=range.end) {
                if range.contains(*c) && !f(*c, v) {
                    break;
                }
            }
        }
    }

    /// Lays out the array the formula at `anchor` spills over `area`: every
    /// value but the first, which is the anchor's own.
    pub fn set(&mut self, anchor: CellRef, area: RangeRef, values: &Array) {
        for (index, cell) in area.iter().enumerate() {
            if cell != anchor {
                self.values.insert(cell, values.data.get(index).cloned().unwrap_or_default());
            }
        }
        self.areas.insert(anchor, area);
    }

    /// Notes the range the array of `anchor` fills, without its values.
    pub fn set_area(&mut self, anchor: CellRef, area: RangeRef) {
        self.areas.insert(anchor, area);
    }

    /// Notes one spilled value.
    pub fn set_value(&mut self, at: CellRef, value: Value) {
        self.values.insert(at, value);
    }

    /// Forgets the range of `anchor` and the values spilled inside it, and
    /// returns the range.
    pub fn remove(&mut self, anchor: CellRef) -> Option<RangeRef> {
        let area = self.areas.remove(&anchor)?;
        self.clear_values(area);
        Some(area)
    }

    /// Forgets the values spilled inside `area`.
    pub fn clear_values(&mut self, area: RangeRef) {
        if area.count() <= self.values.len() as u64 {
            for at in area.iter() {
                self.values.remove(&at);
            }
        } else {
            self.values.retain(|at, _| !area.contains(*at));
        }
    }

    /// Forgets every range and every value.
    pub fn clear(&mut self) {
        self.values.clear();
        self.areas.clear();
    }

    /// Moves what is spilled with the cells of the sheet (rows or columns
    /// inserted or removed): `place` gives the new place of a cell, `None`
    /// when it is removed. An array whose range does not move as one piece
    /// (lines inserted or removed inside it, its first cell removed) is
    /// forgotten with what it spilled: the calculation lays it out again.
    pub(crate) fn shift(&mut self, place: impl Fn(CellRef) -> Option<CellRef>) {
        if self.is_empty() {
            return;
        }
        let mut areas = BTreeMap::new();
        for (anchor, area) in std::mem::take(&mut self.areas) {
            let moved = |from: CellRef| -> Option<(i64, i64)> {
                let to = place(from)?;
                Some((i64::from(to.row) - i64::from(from.row), i64::from(to.col) - i64::from(from.col)))
            };
            let by = moved(anchor);
            let corners = [area.start, area.end, CellRef::new(area.start.row, area.end.col), CellRef::new(area.end.row, area.start.col)];
            match (by, place(anchor), place(area.start), place(area.end)) {
                (Some(_), Some(anchor), Some(start), Some(end)) if corners.iter().all(|c| moved(*c) == by) => {
                    areas.insert(anchor, RangeRef::new(start, end));
                }
                _ => self.clear_values(area),
            }
        }
        self.areas = areas;
        self.values = std::mem::take(&mut self.values).into_iter().filter_map(|(at, v)| Some((place(at)?, v))).collect();
    }
}
