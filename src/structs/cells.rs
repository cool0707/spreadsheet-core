use std::collections::BTreeMap;

use super::{
    Cell,
    CellValue,
    Style,
};
use crate::{
    helper::{
        coordinate::CellCoordinates,
        range::get_start_and_end_point,
    },
};

/// The cells of one row, in the order of their columns: (column, cell).
type RowCells = Vec<(u32, Box<Cell>)>;

/// The place of a column in a row: `Ok` where its cell is, `Err` where it
/// would go.
#[inline]
fn place(row: &RowCells, col: u32) -> Result<usize, usize> {
    // Cells are mostly read and added in order: the end is looked at first.
    match row.last() {
        None => Err(0),
        Some((last, _)) if *last < col => Err(row.len()),
        _ => row.binary_search_by_key(&col, |(c, _)| *c),
    }
}

/// How many rows a band holds.
const BAND: u32 = 64;

/// The rows of a sheet: bands of [`BAND`] rows in an ordered map, so that
/// a row is found by a short walk of a small map and its place in the
/// band, and the rows are walked in order. A row without cells is an empty
/// vector; a band without cells is dropped when a row of it is removed.
#[derive(Clone, Default, Debug)]
struct Rows {
    bands: BTreeMap<u32, Box<[RowCells; BAND as usize]>>,
}

impl Rows {
    #[inline]
    fn get(&self, row: u32) -> Option<&RowCells> {
        let cells = &self.bands.get(&(row / BAND))?[(row % BAND) as usize];
        (!cells.is_empty()).then_some(cells)
    }

    #[inline]
    fn get_mut(&mut self, row: u32) -> Option<&mut RowCells> {
        let cells = &mut self.bands.get_mut(&(row / BAND))?[(row % BAND) as usize];
        (!cells.is_empty()).then_some(cells)
    }

    #[inline]
    fn contains_key(&self, row: u32) -> bool {
        self.get(row).is_some()
    }

    /// The row, to add cells to: one left empty is as no row.
    #[inline]
    fn row_mut(&mut self, row: u32) -> &mut RowCells {
        &mut self.bands.entry(row / BAND).or_insert_with(|| Box::new(std::array::from_fn(|_| Vec::new())))[(row % BAND) as usize]
    }

    fn insert(&mut self, row: u32, cells: RowCells) {
        *self.row_mut(row) = cells;
    }

    fn remove(&mut self, row: u32) {
        let key = row / BAND;
        if let Some(band) = self.bands.get_mut(&key) {
            band[(row % BAND) as usize] = Vec::new();
            if band.iter().all(Vec::is_empty) {
                self.bands.remove(&key);
            }
        }
    }

    fn last_row(&self) -> Option<u32> {
        self.iter().next_back().map(|(row, _)| row)
    }

    /// The rows that have cells, in order.
    fn iter(&self) -> impl DoubleEndedIterator<Item = (u32, &RowCells)> {
        self.bands.iter().flat_map(|(key, band)| {
            (0..BAND)
                .zip(band.iter())
                .filter(|(_, cells)| !cells.is_empty())
                .map(move |(i, cells)| (key * BAND + i, cells))
        })
    }

    /// The rows of `range` that have cells, in order.
    fn range(&self, range: std::ops::RangeInclusive<u32>) -> impl Iterator<Item = (u32, &RowCells)> {
        let (first, last) = (*range.start(), *range.end());
        self.bands
            .range(first / BAND..=last / BAND)
            .flat_map(move |(key, band)| {
                let base = key * BAND;
                let from = first.saturating_sub(base);
                let to = (last - base).min(BAND - 1);
                (base + from..=base + to)
                    .zip(band[from as usize..=to as usize].iter())
                    .filter(|(_, cells)| !cells.is_empty())
            })
    }

    /// Every row that has cells, in order, taken out.
    fn into_rows(self) -> impl Iterator<Item = (u32, RowCells)> {
        self.bands.into_iter().flat_map(|(key, band)| {
            let band: Box<[RowCells]> = band;
            (0..BAND)
                .zip(Vec::from(band))
                .filter(|(_, cells)| !cells.is_empty())
                .map(move |(i, cells)| (key * BAND + i, cells))
        })
    }
}

/// The cells of a sheet, by row and then by column: the rows in an ordered
/// map, the cells of a row in a vector in the order of their columns. Rows
/// and blocks are walked in order without looking each cell up, and rows
/// are inserted and removed by moving the rows after them (see `README.md`, 2.9).
/// A cell does not hold its place: the readers give it with the cell, as
/// (column, row, cell).
#[derive(Clone, Default, Debug)]
pub struct Cells {
    rows:               Rows,
    /// How many cells each column has.
    columns:            BTreeMap<u32, u32>,
    len:                usize,
    default_cell_value: CellValue,
    default_style:      Style,
}
impl Cells {
    /// How many cells there are.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Every cell with its place, by row and then by column: (column, row,
    /// cell).
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (u32, u32, &Cell)> {
        self.rows
            .iter()
            .flat_map(|(row_num, row)| row.iter().map(move |(col, cell)| (*col, row_num, cell.as_ref())))
    }

    /// Every cell with its place, to change what it holds.
    #[inline]
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (u32, u32, &mut Cell)> {
        self.rows.bands.iter_mut().flat_map(|(key, band)| {
            let base = key * BAND;
            (base..)
                .zip(band.iter_mut())
                .flat_map(|(row_num, row)| row.iter_mut().map(move |(col, cell)| (*col, row_num, cell.as_mut())))
        })
    }

    #[inline]
    #[must_use]
    pub fn is_row_empty(&self, row_num: u32) -> bool {
        !self.rows.contains_key(row_num)
    }

    /// The cells of a column with their places, in the order of the rows:
    /// (column, row, cell).
    #[inline]
    pub fn iter_cells_by_column(&self, column_num: u32) -> impl Iterator<Item = (u32, u32, &Cell)> {
        self.column_cells(column_num, 0, u32::MAX)
    }

    /// The cells of a column in the rows `row_start..=row_end`, in the
    /// order of the rows: none of the rows is walked when the column is
    /// empty.
    fn column_cells(&self, column_num: u32, row_start: u32, row_end: u32) -> impl Iterator<Item = (u32, u32, &Cell)> {
        let rows = if self.columns.contains_key(&column_num) && row_start <= row_end {
            Some(self.rows.range(row_start..=row_end))
        } else {
            None
        };
        rows.into_iter().flatten().filter_map(move |(row_num, row)| {
            place(row, column_num).ok().map(|i| (column_num, row_num, row[i].1.as_ref()))
        })
    }

    /// The cells of a row with their places, in the order of the columns:
    /// (column, row, cell).
    #[inline]
    pub fn iter_cells_by_row(&self, row_num: u32) -> impl Iterator<Item = (u32, u32, &Cell)> {
        self.rows
            .get(row_num)
            .into_iter()
            .flat_map(move |row| row.iter().map(move |(col, cell)| (*col, row_num, cell.as_ref())))
    }

    /// The cells of a block with their places, sorted by row then by
    /// column: (column, row, cell). Only the rows and the cells of the
    /// block are walked.
    pub fn iter_block(
        &self,
        row_start: u32,
        row_end: u32,
        col_start: u32,
        col_end: u32,
    ) -> impl Iterator<Item = (u32, u32, &Cell)> {
        let rows = if row_start <= row_end && col_start <= col_end {
            Some(self.rows.range(row_start..=row_end))
        } else {
            None
        };
        rows.into_iter().flatten().flat_map(move |(row_num, row)| {
            let from = place(row, col_start).unwrap_or_else(|i| i);
            row[from..]
                .iter()
                .take_while(move |(col, _)| *col <= col_end)
                .map(move |(col, cell)| (*col, row_num, cell.as_ref()))
        })
    }

    /// The smallest block that holds every cell `counts` is true of, as
    /// (first column, first row, last column, last row); `None` when it is
    /// true of none. A row is read from both ends up to the first cell that
    /// counts, so the cost follows the rows when most cells count.
    pub fn bounds_where(&self, mut counts: impl FnMut(&Cell) -> bool) -> Option<(u32, u32, u32, u32)> {
        let mut found: Option<(u32, u32, u32, u32)> = None;
        for (row_num, row) in self.rows.iter() {
            let Some(first) = row.iter().position(|(_, cell)| counts(cell)) else { continue };
            let last = row.iter().rposition(|(_, cell)| counts(cell)).unwrap_or(first);
            let (left, right) = (row[first].0, row[last].0);
            found = Some(match found {
                None => (left, row_num, right, row_num),
                Some((c0, r0, c1, _)) => (c0.min(left), r0, c1.max(right), row_num),
            });
        }
        found
    }

    /// Calls `visit` with each cell of a block and its place (column, row),
    /// sorted by row then by column, until it returns `false`. This is
    /// [`Self::iter_block`] as plain loops, for a reader of many cells (a
    /// formula that reads a range).
    pub fn visit_block(
        &self,
        row_start: u32,
        row_end: u32,
        col_start: u32,
        col_end: u32,
        mut visit: impl FnMut(u32, u32, &Cell) -> bool,
    ) {
        if row_start > row_end || col_start > col_end {
            return;
        }
        for (key, band) in self.rows.bands.range(row_start / BAND..=row_end / BAND) {
            let base = key * BAND;
            let from = row_start.saturating_sub(base);
            let to = (row_end - base).min(BAND - 1);
            for (row_num, row) in (base + from..=base + to).zip(band[from as usize..=to as usize].iter()) {
                if row.is_empty() {
                    continue;
                }
                let first = if col_start <= row[0].0 { 0 } else { place(row, col_start).unwrap_or_else(|i| i) };
                for (col, cell) in &row[first..] {
                    if *col > col_end {
                        break;
                    }
                    if !visit(*col, row_num, cell) {
                        return;
                    }
                }
            }
        }
    }

    /// Iterates all coordinates in a range, sorted by row then by column.
    /// Coordinate returned is (column, row).
    #[inline]
    pub fn iter_coordinates_by_range_sorted_by_row(
        &self,
        row_start: u32,
        row_end: u32,
        col_start: u32,
        col_end: u32,
    ) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.iter_block(row_start, row_end, col_start, col_end)
            .map(|(col, row, _)| (col, row))
    }

    /// Iterates all coordinates in a range, sorted by column then by row.
    /// Coordinate returned is (column, row).
    #[inline]
    pub fn iter_coordinates_by_range_sorted_by_column(
        &self,
        col_start: u32,
        col_end: u32,
        row_start: u32,
        row_end: u32,
    ) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.iter_cells_by_range_sorted_by_column(col_start, col_end, row_start, row_end)
            .map(|(col, row, _)| (col, row))
    }

    /// The cells of a range with their places, sorted by column then by
    /// row: (column, row, cell). Each column that has cells is looked up in
    /// the rows of the range.
    #[inline]
    pub fn iter_cells_by_range_sorted_by_column(
        &self,
        col_start: u32,
        col_end: u32,
        row_start: u32,
        row_end: u32,
    ) -> impl Iterator<Item = (u32, u32, &Cell)> {
        let columns = if col_start <= col_end {
            Some(self.columns.range(col_start..=col_end))
        } else {
            None
        };
        columns
            .into_iter()
            .flatten()
            .flat_map(move |(col, _)| self.column_cells(*col, row_start, row_end))
    }

    #[must_use]
    pub fn highest_column_and_row(&self) -> (u32, u32) {
        (
            self.columns.last_key_value().map_or(0, |(col, _)| *col),
            self.rows.last_row().unwrap_or(0),
        )
    }

    #[inline]
    pub fn get<T>(&self, coordinate: T) -> Option<&Cell>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        let cells = self.rows.get(row)?;
        place(cells, col).ok().map(|i| cells[i].1.as_ref())
    }

    /// The rows that have cells, in order, each with its cells in the order
    /// of their columns: (column, cell).
    #[inline]
    pub(crate) fn iter_rows(&self) -> impl Iterator<Item = (u32, impl Iterator<Item = (u32, &Cell)> + Clone)> {
        self.rows
            .iter()
            .map(|(row, cells)| (row, cells.iter().map(|(col, cell)| (*col, cell.as_ref()))))
    }

    /// The cell of a place, when there is one, to change what it holds.
    #[inline]
    pub(crate) fn get_existing_mut(&mut self, col: u32, row: u32) -> Option<&mut Cell> {
        let cells = self.rows.get_mut(row)?;
        place(cells, col).ok().map(|i| cells[i].1.as_mut())
    }

    pub(crate) fn get_mut<T>(
        &mut self,
        coordinate: T,
        style: Option<&Style>,
    ) -> &mut Cell
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        let cells = self.rows.row_mut(row);
        let i = match place(cells, col) {
            Ok(i) => i,
            Err(i) => {
                let mut c = Cell::default();
                if let Some(style) = style {
                    c.set_style(style.clone());
                }
                cells.insert(i, (col, Box::new(c)));
                *self.columns.entry(col).or_insert(0) += 1;
                self.len += 1;
                i
            }
        };
        cells[i].1.as_mut()
    }

    #[inline]
    pub fn cell_value<T>(&self, coordinate: T) -> &CellValue
    where
        T: Into<CellCoordinates>,
    {
        self.get(coordinate)
            .map_or(&self.default_cell_value, |c| c.cell_value())
    }

    #[inline]
    pub fn style<T>(&self, coordinate: T) -> &Style
    where
        T: Into<CellCoordinates>,
    {
        self.get(coordinate)
            .map_or(&self.default_style, |c| c.style())
    }

    /// Puts a cell at a place, in place of the cell there.
    #[inline]
    pub(crate) fn add(&mut self, col: u32, row: u32, cell: Cell) {
        self.add_boxed(col, row, Box::new(cell));
    }

    fn add_boxed(&mut self, col: u32, row: u32, cell: Box<Cell>) {
        let cells = self.rows.row_mut(row);
        match place(cells, col) {
            Ok(i) => cells[i].1 = cell,
            Err(i) => {
                cells.insert(i, (col, cell));
                *self.columns.entry(col).or_insert(0) += 1;
                self.len += 1;
            }
        }
    }

    #[inline]
    pub(crate) fn remove(&mut self, col_num: u32, row_num: u32) -> bool {
        let Some(cells) = self.rows.get_mut(row_num) else {
            return false;
        };
        let Ok(i) = place(cells, col_num) else {
            return false;
        };
        cells.remove(i);
        if cells.is_empty() {
            self.rows.remove(row_num);
        }
        self.column_left(col_num);
        self.len -= 1;
        true
    }

    /// One cell fewer in a column.
    fn column_left(&mut self, col: u32) {
        if let Some(n) = self.columns.get_mut(&col) {
            *n -= 1;
            if *n == 0 {
                self.columns.remove(&col);
            }
        }
    }

    /// Keeps the cells `keep` says to: it is given the column, the row and
    /// the cell.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(u32, u32, &Cell) -> bool) {
        let mut gone: Vec<u32> = Vec::new();
        for (key, band) in &mut self.rows.bands {
            for (row_num, cells) in (key * BAND..).zip(band.iter_mut()) {
                cells.retain(|(col, cell)| {
                    let stays = keep(*col, row_num, cell);
                    if !stays {
                        gone.push(*col);
                    }
                    stays
                });
            }
        }
        self.rows.bands.retain(|_, band| band.iter().any(|cells| !cells.is_empty()));
        self.len -= gone.len();
        for col in gone {
            self.column_left(col);
        }
    }

    pub fn iter_all_coordinates_by_range_sorted_by_row(
        &self,
        range: &str,
    ) -> impl Iterator<Item = Option<(u32, u32)>> + '_ {
        let (row_start, row_end, col_start, col_end) = get_start_and_end_point(range);

        let mut iter =
            self.iter_coordinates_by_range_sorted_by_row(row_start, row_end, col_start, col_end);

        let mut current = iter.next();

        (row_start..=row_end)
            .flat_map(move |row| (col_start..=col_end).map(move |col| (row, col)))
            .map(move |x| {
                if let Some((cur_col, cur_row)) = current {
                    if x < (cur_row, cur_col) {
                        None
                    } else {
                        current = iter.next();
                        Some((x.1, x.0))
                    }
                } else {
                    None
                }
            })
    }

    pub fn iter_all_cells_by_range_sorted_by_row(
        &self,
        range: &str,
    ) -> impl Iterator<Item = Option<&Cell>> + '_ {
        self.iter_all_coordinates_by_range_sorted_by_row(range)
            .map(move |coordinate| {
                coordinate.map(move |(col, row)| self.get((col, row)).unwrap())
            })
    }

    #[inline]
    pub fn iter_all_cell_values_by_range_sorted_by_row(
        &self,
        range: &str,
    ) -> impl Iterator<Item = &CellValue> + '_ {
        self.iter_all_coordinates_by_range_sorted_by_row(range)
            .map(|coordinate| {
                coordinate.map_or(&self.default_cell_value, |c| self.cell_value(c))
            })
    }

    #[inline]
    #[must_use]
    pub fn formatted_value_by_column_and_row(&self, col_num: u32, row_num: u32) -> String {
        match self.get((col_num, row_num)) {
            Some(v) => v.formatted_value(),
            None => String::new(),
        }
    }

    /// Moves the cells of the band of a [`crate::helper::rewrite::LineEdit`]
    /// limited to one: those of the rows (columns) removed go, and so do
    /// those pushed off the sheet.
    pub(crate) fn shift_within(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        use crate::helper::rewrite::LineAxis;
        self.move_cells(|col, row, _| {
            let (line, other) = match edit.axis {
                LineAxis::Rows => (row, col),
                LineAxis::Columns => (col, row),
            };
            if !edit.reaches(other) {
                return Some((col, row));
            }
            let new = edit.index(line)?;
            Some(match edit.axis {
                LineAxis::Rows => (col, new),
                LineAxis::Columns => (new, row),
            })
        });
    }

    /// Moves the cells with the whole rows or columns inserted or removed
    /// (those removed go).
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.move_cells(|col, row, cell| {
            if edit.removes_col(col) || edit.removes_row(row) {
                return None;
            }
            cell.shift_lines(edit);
            Some((edit.col(col), edit.row(row)))
        });
    }

    /// Puts every cell at the place `to` gives it, or drops it (`None`);
    /// `to` may also change what the cell holds. A row whose cells stay
    /// together and in order, as after any edit of whole rows or columns,
    /// is moved as a whole.
    fn move_cells(&mut self, mut to: impl FnMut(u32, u32, &mut Cell) -> Option<(u32, u32)>) {
        let old = std::mem::take(&mut self.rows);
        self.columns.clear();
        self.len = 0;
        let mut apart: Vec<(u32, u32, Box<Cell>)> = Vec::new();
        // The new rows of the cells of a row, in their order.
        let mut rows: Vec<u32> = Vec::new();
        for (row_num, mut cells) in old.into_rows() {
            rows.clear();
            cells.retain_mut(|(col, cell)| match to(*col, row_num, cell) {
                Some((c, r)) => {
                    *col = c;
                    rows.push(r);
                    true
                }
                None => false,
            });
            let Some(&new_row) = rows.first() else { continue };
            let together = rows.iter().all(|r| *r == new_row) && cells.windows(2).all(|w| w[0].0 < w[1].0);
            if together && !self.rows.contains_key(new_row) {
                self.len += cells.len();
                for (col, _) in &cells {
                    *self.columns.entry(*col).or_insert(0) += 1;
                }
                self.rows.insert(new_row, cells);
            } else {
                apart.extend(cells.into_iter().zip(&rows).map(|((col, cell), row)| (col, *row, cell)));
            }
        }
        for (col, row, cell) in apart {
            self.add_boxed(col, row, cell);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::helper::rewrite::LineEdit;

    /// (row, col) -> the text of the cell, as a plain map would hold it.
    type Plain = BTreeMap<(u32, u32), String>;

    fn cell(text: &str) -> Cell {
        let mut c = Cell::default();
        c.set_value_string(text);
        c
    }

    /// The cells are where the plain map has them, in order, and counted.
    fn same(cells: &Cells, plain: &Plain, what: &str) {
        let held: Vec<((u32, u32), String)> = cells
            .rows
            .iter()
            .flat_map(|(row, row_cells)| {
                row_cells.iter().map(move |(col, c)| ((row, *col), c.value().to_string()))
            })
            .collect();
        let expected: Vec<((u32, u32), String)> = plain.iter().map(|(k, v)| (*k, v.clone())).collect();
        assert_eq!(held, expected, "{what}");
        assert_eq!(cells.len(), plain.len(), "{what}");
        assert!(cells.rows.bands.values().all(|b| b.iter().any(|r| !r.is_empty())), "{what}");
        let mut columns: BTreeMap<u32, u32> = BTreeMap::new();
        for (_, col) in plain.keys() {
            *columns.entry(*col).or_insert(0) += 1;
        }
        assert_eq!(cells.columns, columns, "{what}");
    }

    struct Lcg(u64);
    impl Lcg {
        fn below(&mut self, n: u32) -> u32 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) % u64::from(n)) as u32
        }
    }

    fn moved(plain: &Plain, to: impl Fn(u32, u32) -> Option<(u32, u32)>) -> Plain {
        plain.iter().filter_map(|((r, c), v)| to(*r, *c).map(|k| (k, v.clone()))).collect()
    }

    #[test]
    fn cells_stay_where_a_plain_map_has_them() {
        let mut rng = Lcg(7);
        for round in 0..40 {
            let mut cells = Cells::default();
            let mut plain = Plain::new();
            for step in 0..400 {
                let (row, col) = (rng.below(200) + 1, rng.below(12) + 1);
                let what = format!("round {round} step {step}");
                match rng.below(14) {
                    0..=5 => {
                        let text = format!("v{step}");
                        cells.add(col, row, cell(&text));
                        plain.insert((row, col), text);
                    }
                    6 => {
                        let text = format!("m{step}");
                        cells.get_mut((col, row), None).set_value_string(text.as_str());
                        plain.insert((row, col), text);
                    }
                    7..=8 => {
                        assert_eq!(cells.remove(col, row), plain.remove(&(row, col)).is_some(), "{what}");
                    }
                    9 => {
                        let n = rng.below(3) + 1;
                        cells.shift_lines(&LineEdit::insert_rows(row, n));
                        plain = moved(&plain, |r, c| Some((if r >= row { r + n } else { r }, c)));
                    }
                    10 => {
                        let n = rng.below(3) + 1;
                        cells.shift_lines(&LineEdit::remove_rows(row, n));
                        plain = moved(&plain, |r, c| if r >= row + n { Some((r - n, c)) } else if r >= row { None } else { Some((r, c)) });
                    }
                    11 => {
                        let n = rng.below(3) + 1;
                        cells.shift_lines(&LineEdit::insert_columns(col, n));
                        plain = moved(&plain, |r, c| Some((r, if c >= col { c + n } else { c })));
                    }
                    12 => {
                        let n = rng.below(3) + 1;
                        cells.shift_lines(&LineEdit::remove_columns(col, n));
                        plain = moved(&plain, |r, c| if c >= col + n { Some((r, c - n)) } else if c >= col { None } else { Some((r, c)) });
                    }
                    _ => {
                        // Cells inserted in a band of columns: the rows of the band move down.
                        let (lo, hi) = (col, col + rng.below(3));
                        let edit = LineEdit::insert_rows(row, 1).within(lo, hi);
                        cells.shift_within(&edit);
                        plain = moved(&plain, |r, c| Some((if r >= row && (lo..=hi).contains(&c) { r + 1 } else { r }, c)));
                    }
                }
                same(&cells, &plain, &what);
                let all: Vec<((u32, u32), String)> = cells.iter().map(|(c, r, cell)| ((r, c), cell.value().to_string())).collect();
                assert_eq!(all, plain.iter().map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>(), "{what}");
                let in_row: Vec<(u32, u32)> = cells.iter_cells_by_row(row).map(|(c, r, _)| (c, r)).collect();
                assert_eq!(in_row, plain.keys().filter(|(r, _)| *r == row).map(|(r, c)| (*c, *r)).collect::<Vec<_>>(), "{what}");
                let in_column: Vec<(u32, u32)> = cells.iter_cells_by_column(col).map(|(c, r, _)| (c, r)).collect();
                assert_eq!(in_column, plain.keys().filter(|(_, c)| *c == col).map(|(r, c)| (*c, *r)).collect::<Vec<_>>(), "{what}");
                // What the readers give.
                assert_eq!(cells.get((col, row)).map(|c| c.value().to_string()), plain.get(&(row, col)).cloned(), "{what}");
                let (r0, c0) = (rng.below(200) + 1, rng.below(12) + 1);
                let (r1, c1) = (r0 + rng.below(150), c0 + rng.below(5));
                let block: Vec<(u32, u32)> = cells.iter_coordinates_by_range_sorted_by_row(r0, r1, c0, c1).collect();
                let expected: Vec<(u32, u32)> = plain.keys().filter(|(r, c)| (r0..=r1).contains(r) && (c0..=c1).contains(c)).map(|(r, c)| (*c, *r)).collect();
                assert_eq!(block, expected, "{what}");
                let mut visited = Vec::new();
                cells.visit_block(r0, r1, c0, c1, |col, row, _| {
                    visited.push((col, row));
                    true
                });
                assert_eq!(visited, expected, "{what}");
                let mut by_column: Vec<(u32, u32)> = expected.clone();
                by_column.sort_unstable();
                assert_eq!(cells.iter_coordinates_by_range_sorted_by_column(c0, c1, r0, r1).collect::<Vec<_>>(), by_column, "{what}");
                assert_eq!(cells.is_row_empty(row), !plain.keys().any(|(r, _)| *r == row), "{what}");
                let highest = (plain.keys().map(|k| k.1).max().unwrap_or(0), plain.keys().map(|k| k.0).max().unwrap_or(0));
                assert_eq!(cells.highest_column_and_row(), highest, "{what}");
            }
        }
    }
}
