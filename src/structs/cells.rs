use std::collections::{BTreeMap, HashMap};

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
    structs::{
        Column,
        Row,
    },
    traits::{
        AdjustmentCoordinate,
        AdjustmentCoordinateWith2Sheet,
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

    fn values(&self) -> impl Iterator<Item = &RowCells> {
        self.iter().map(|(_, cells)| cells)
    }

    fn values_mut(&mut self) -> impl Iterator<Item = &mut RowCells> {
        self.bands
            .values_mut()
            .flat_map(|band| band.iter_mut().filter(|cells| !cells.is_empty()))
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

    /// Keeps the rows `keep` says to, and those it leaves with cells.
    fn retain(&mut self, mut keep: impl FnMut(&mut RowCells) -> bool) {
        self.bands.retain(|_, band| {
            let mut any = false;
            for cells in band.iter_mut().filter(|cells| !cells.is_empty()) {
                if keep(cells) && !cells.is_empty() {
                    any = true;
                } else {
                    *cells = Vec::new();
                }
            }
            any
        });
    }

    /// Every row that has cells, in order, taken out.
    fn into_rows(self) -> impl Iterator<Item = RowCells> {
        self.bands
            .into_values()
            .flat_map(|band| band.into_iter().filter(|cells| !cells.is_empty()))
    }
}

/// The cells of a sheet, by row and then by column: the rows in an ordered
/// map, the cells of a row in a vector in the order of their columns. Rows
/// and blocks are walked in order without looking each cell up, and rows
/// are inserted and removed by moving the rows after them (see `README.md`, 2.9).
/// Each cell also knows its coordinate ([`Cell::coordinate`]), which is
/// kept the same as its place here.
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

    /// Iterates all [`Cell`]s, by row and then by column.
    #[inline]
    pub fn iter_collection(&self) -> impl Iterator<Item = &Cell> {
        self.rows
            .values()
            .flat_map(|row| row.iter().map(|(_, cell)| cell.as_ref()))
    }

    /// Every cell, to change what it holds. Its coordinate is not to be
    /// changed this way, unless [`Self::reindex`] follows.
    #[inline]
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Cell> {
        self.rows
            .values_mut()
            .flat_map(|row| row.iter_mut().map(|(_, cell)| cell.as_mut()))
    }

    #[inline]
    #[must_use]
    pub fn collection(&self) -> Vec<&Cell> {
        self.iter_collection().collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection()")]
    pub fn get_collection(&self) -> Vec<&Cell> {
        self.collection()
    }

    #[inline]
    #[must_use]
    pub fn is_row_empty(&self, row_num: u32) -> bool {
        !self.rows.contains_key(row_num)
    }

    #[inline]
    #[must_use]
    pub fn is_col_empty(&self, col_num: u32) -> bool {
        !self.columns.contains_key(&col_num)
    }

    /// Iterates all cell coordinates, sorted by row then by column.
    /// Coordinate returned is (column, row).
    #[inline]
    pub fn iter_coordinates_sorted_by_row_column(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.rows
            .iter()
            .flat_map(|(row, cells)| cells.iter().map(move |(col, _)| (*col, row)))
    }

    /// Iterates all [`Cell`]s, sorted by row then by column.
    #[inline]
    pub fn iter_cells_sorted_by_row_column(&self) -> impl Iterator<Item = &Cell> {
        self.iter_collection()
    }

    /// Iterates all cell coordinates, sorted by column then by row.
    /// Coordinate returned is (column, row).
    #[inline]
    pub fn iter_coordinates_sorted_by_column_row(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.iter_coordinates_by_range_sorted_by_column(0, u32::MAX, 0, u32::MAX)
    }

    /// Iterates all [`Cell`]s, sorted by column then by row.
    #[inline]
    pub fn iter_cells_sorted_by_column_row(&self) -> impl Iterator<Item = &Cell> {
        self.iter_cells_by_range_sorted_by_column(0, u32::MAX, 0, u32::MAX)
    }

    #[must_use]
    pub fn collection_sorted(&self) -> Vec<&Cell> {
        self.iter_cells_sorted_by_row_column().collect()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_sorted()")]
    pub fn get_collection_sorted(&self) -> Vec<&Cell> {
        self.collection_sorted()
    }

    #[inline]
    pub(crate) fn collection_mut(&mut self) -> Vec<&mut Cell> {
        self.iter_mut().collect()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use collection_mut()")]
    pub(crate) fn get_collection_mut(&mut self) -> Vec<&mut Cell> {
        self.collection_mut()
    }

    /// Iterates all rows cells in a given column, sorted by the row index.
    #[inline]
    pub fn iter_rows_with_cells_by_column(
        &self,
        column_num: u32,
    ) -> impl Iterator<Item = u32> + '_ {
        self.iter_cells_by_column(column_num)
            .map(|cell| cell.coordinate().row_num())
    }

    /// Iterates all [`Cell`]s in a given column, sorted by the row index.
    #[inline]
    pub fn iter_cells_by_column(&self, column_num: u32) -> impl Iterator<Item = &Cell> {
        self.column_cells(column_num, 0, u32::MAX)
    }

    /// The cells of a column in the rows `row_start..=row_end`, in the
    /// order of the rows: none of the rows is walked when the column is
    /// empty.
    fn column_cells(&self, column_num: u32, row_start: u32, row_end: u32) -> impl Iterator<Item = &Cell> {
        let rows = if self.columns.contains_key(&column_num) && row_start <= row_end {
            Some(self.rows.range(row_start..=row_end))
        } else {
            None
        };
        rows.into_iter().flatten().filter_map(move |(_, row)| {
            place(row, column_num).ok().map(|i| row[i].1.as_ref())
        })
    }

    #[inline]
    #[must_use]
    pub fn collection_by_column(&self, column_num: u32) -> Vec<&Cell> {
        self.iter_cells_by_column(column_num).collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_column()")]
    pub fn get_collection_by_column(&self, column_num: &u32) -> Vec<&Cell> {
        self.collection_by_column(*column_num)
    }

    /// Iterates all column cells in a given column, sorted by the column index.
    #[inline]
    pub fn iter_columns_with_cells_by_row(&self, row_num: u32) -> impl Iterator<Item = u32> + '_ {
        self.rows
            .get(row_num)
            .into_iter()
            .flat_map(|row| row.iter().map(|(col, _)| *col))
    }

    /// Iterates all [`Cell`]s in a given column, sorted by the column index.
    #[inline]
    pub fn iter_cells_by_row(&self, row_num: u32) -> impl Iterator<Item = &Cell> {
        self.rows
            .get(row_num)
            .into_iter()
            .flat_map(|row| row.iter().map(|(_, cell)| cell.as_ref()))
    }

    #[inline]
    #[must_use]
    pub fn collection_by_row(&self, row_num: u32) -> Vec<&Cell> {
        self.iter_cells_by_row(row_num).collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_column()")]
    pub fn get_collection_by_row(&self, row_num: &u32) -> Vec<&Cell> {
        self.collection_by_row(*row_num)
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

    /// Iterates all [`Cell`]s in a range, sorted by row then by column.
    #[inline]
    pub fn iter_cells_by_range_sorted_by_row(
        &self,
        row_start: u32,
        row_end: u32,
        col_start: u32,
        col_end: u32,
    ) -> impl Iterator<Item = &Cell> {
        self.iter_block(row_start, row_end, col_start, col_end)
            .map(|(_, _, cell)| cell)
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
            .map(|cell| (cell.coordinate().col_num(), cell.coordinate().row_num()))
    }

    /// Iterates all [`Cell`]s in a range, sorted by column then by row:
    /// each column that has cells is looked up in the rows of the range.
    #[inline]
    pub fn iter_cells_by_range_sorted_by_column(
        &self,
        col_start: u32,
        col_end: u32,
        row_start: u32,
        row_end: u32,
    ) -> impl Iterator<Item = &Cell> {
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

    #[inline]
    #[must_use]
    pub fn collection_by_column_to_hashmap(&self, column_num: u32) -> HashMap<u32, &Cell> {
        self.iter_cells_by_column(column_num)
            .map(|cell| (cell.coordinate().row_num(), cell))
            .collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_column_to_hashmap()")]
    pub fn get_collection_by_column_to_hashmap(&self, column_num: &u32) -> HashMap<u32, &Cell> {
        self.collection_by_column_to_hashmap(*column_num)
    }

    #[inline]
    #[must_use]
    pub fn collection_by_row_to_hashmap(&self, row_num: u32) -> HashMap<u32, &Cell> {
        self.iter_cells_by_row(row_num)
            .map(|cell| (cell.coordinate().col_num(), cell))
            .collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_row_to_hashmap()")]
    pub fn get_collection_by_row_to_hashmap(&self, row_num: &u32) -> HashMap<u32, &Cell> {
        self.collection_by_row_to_hashmap(*row_num)
    }

    #[must_use]
    pub fn highest_column_and_row(&self) -> (u32, u32) {
        (
            self.columns.last_key_value().map_or(0, |(col, _)| *col),
            self.rows.last_row().unwrap_or(0),
        )
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use highest_column_and_row()")]
    pub fn get_highest_column_and_row(&self) -> (u32, u32) {
        self.highest_column_and_row()
    }

    /// Has Hyperlink
    #[inline]
    #[must_use]
    pub fn has_hyperlink(&self) -> bool {
        self.iter_collection().find_map(|c| c.hyperlink()).is_some()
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

    /// The cell of a place, when there is one, to change what it holds.
    #[inline]
    pub(crate) fn get_existing_mut(&mut self, col: u32, row: u32) -> Option<&mut Cell> {
        let cells = self.rows.get_mut(row)?;
        place(cells, col).ok().map(|i| cells[i].1.as_mut())
    }

    pub(crate) fn get_mut<T>(
        &mut self,
        coordinate: T,
        row_dimension: &Row,
        col_dimension: &Column,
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
                c.coordinate_mut().set_col_num(col);
                c.coordinate_mut().set_row_num(row);
                if col_dimension.has_style() {
                    c.set_style(col_dimension.style().clone());
                }
                if row_dimension.has_style() {
                    c.set_style(row_dimension.style().clone());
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
    #[deprecated(since = "3.0.0", note = "Use cell_value()")]
    pub fn get_cell_value<T>(&self, coordinate: T) -> &CellValue
    where
        T: Into<CellCoordinates>,
    {
        self.cell_value(coordinate)
    }

    #[inline]
    pub fn style<T>(&self, coordinate: T) -> &Style
    where
        T: Into<CellCoordinates>,
    {
        self.get(coordinate)
            .map_or(&self.default_style, |c| c.style())
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use style()")]
    pub fn get_style<T>(&self, coordinate: T) -> &Style
    where
        T: Into<CellCoordinates>,
    {
        self.style(coordinate)
    }

    #[inline]
    pub(crate) fn set(
        &mut self,
        cell: Cell,
        row_dimension: &Row,
        col_dimension: &Column,
    ) -> &mut Self {
        let col_num = cell.coordinate().col_num();
        let row_num = cell.coordinate().row_num();
        let target_cell = self.get_mut((col_num, row_num), row_dimension, col_dimension);
        target_cell.set_obj(cell);
        self
    }

    #[inline]
    pub(crate) fn set_fast(&mut self, cell: Cell) -> &mut Self {
        self.add(cell);
        self
    }

    /// Puts a cell at the place its coordinate says, in place of the cell
    /// there.
    #[inline]
    pub(crate) fn add(&mut self, cell: Cell) {
        self.add_boxed(Box::new(cell));
    }

    fn add_boxed(&mut self, cell: Box<Cell>) {
        let col = cell.coordinate().col_num();
        let row = cell.coordinate().row_num();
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

    /// Keeps the cells `keep` says to.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&Cell) -> bool) {
        let mut gone: Vec<u32> = Vec::new();
        self.rows.retain(|cells| {
            cells.retain(|(col, cell)| {
                let stays = keep(cell);
                if !stays {
                    gone.push(*col);
                }
                stays
            });
            !cells.is_empty()
        });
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

    pub fn iter_all_coordinates_by_range_sorted_by_column(
        &self,
        range: &str,
    ) -> impl Iterator<Item = Option<(u32, u32)>> + '_ {
        let (row_start, row_end, col_start, col_end) = get_start_and_end_point(range);

        let mut iter =
            self.iter_coordinates_by_range_sorted_by_column(col_start, col_end, row_start, row_end);

        let mut current = iter.next();

        (col_start..=col_end)
            .flat_map(move |col| (row_start..=row_end).map(move |row| (col, row)))
            .map(move |coordinate| {
                if let Some(cur) = current {
                    if coordinate < cur {
                        None
                    } else {
                        current = iter.next();
                        Some(coordinate)
                    }
                } else {
                    None
                }
            })
    }

    pub fn iter_all_cells_by_range_sorted_by_column(
        &self,
        range: &str,
    ) -> impl Iterator<Item = Option<&Cell>> + '_ {
        self.iter_all_coordinates_by_range_sorted_by_column(range)
            .map(move |coordinate| {
                coordinate.map(move |(col, row)| self.get((col, row)).unwrap())
            })
    }

    #[inline]
    pub fn iter_all_cell_values_by_range_sorted_by_column(
        &self,
        range: &str,
    ) -> impl Iterator<Item = &CellValue> + '_ {
        self.iter_all_coordinates_by_range_sorted_by_column(range)
            .map(|coordinate| {
                coordinate.map_or(&self.default_cell_value, |c| self.cell_value(c))
            })
    }

    #[must_use]
    pub fn cell_by_range(&self, range: &str) -> Vec<Option<&Cell>> {
        self.iter_all_cells_by_range_sorted_by_row(range).collect()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use style()")]
    pub fn get_cell_by_range(&self, range: &str) -> Vec<Option<&Cell>> {
        self.cell_by_range(range)
    }

    #[must_use]
    pub fn cell_value_by_range(&self, range: &str) -> Vec<&CellValue> {
        self.iter_all_cell_values_by_range_sorted_by_row(range)
            .collect::<Vec<_>>()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cell_value_by_range()")]
    pub fn get_cell_value_by_range(&self, range: &str) -> Vec<&CellValue> {
        self.cell_value_by_range(range)
    }

    #[inline]
    #[must_use]
    pub fn formatted_value_by_column_and_row(&self, col_num: u32, row_num: u32) -> String {
        match self.get((col_num, row_num)) {
            Some(v) => v.formatted_value(),
            None => String::new(),
        }
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use formatted_value_by_column_and_row()")]
    pub fn get_formatted_value_by_column_and_row(&self, col_num: &u32, row_num: &u32) -> String {
        self.formatted_value_by_column_and_row(*col_num, *row_num)
    }

    /// Moves the cells of the band of a [`crate::helper::rewrite::LineEdit`]
    /// limited to one: those of the rows (columns) removed go, and so do
    /// those pushed off the sheet.
    pub(crate) fn shift_within(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        use crate::helper::rewrite::LineAxis;
        self.retain_mut(|cell| {
            let (col, row) = (cell.coordinate().col_num(), cell.coordinate().row_num());
            let (line, other) = match edit.axis {
                LineAxis::Rows => (row, col),
                LineAxis::Columns => (col, row),
            };
            if !edit.reaches(other) {
                return true;
            }
            let Some(new) = edit.index(line) else { return false };
            match edit.axis {
                LineAxis::Rows => cell.coordinate_mut().set_row_num(new),
                LineAxis::Columns => cell.coordinate_mut().set_col_num(new),
            };
            true
        });
        self.reindex();
    }

    /// [`Self::retain`] with cells that may be given other coordinates:
    /// [`Self::reindex`] is to follow.
    fn retain_mut(&mut self, mut keep: impl FnMut(&mut Cell) -> bool) {
        self.rows.retain(|cells| {
            cells.retain_mut(|(_, cell)| keep(cell));
            !cells.is_empty()
        });
    }

    /// Puts every cell at the place its coordinate says, after the
    /// coordinates were changed (rows or columns inserted or removed). A
    /// row whose cells are still together and in order, as after any such
    /// edit of whole rows or columns, is moved as a whole.
    pub(crate) fn reindex(&mut self) {
        let old = std::mem::take(&mut self.rows);
        self.columns.clear();
        self.len = 0;
        let mut apart: Vec<Box<Cell>> = Vec::new();
        for mut cells in old.into_rows() {
            let Some(row) = cells.first().map(|(_, c)| c.coordinate().row_num()) else {
                continue;
            };
            let mut together = !self.rows.contains_key(row);
            let mut previous = None;
            for (col, cell) in &mut cells {
                *col = cell.coordinate().col_num();
                together &= cell.coordinate().row_num() == row && previous < Some(*col);
                previous = Some(*col);
            }
            if together {
                self.len += cells.len();
                for (col, _) in &cells {
                    *self.columns.entry(*col).or_insert(0) += 1;
                }
                self.rows.insert(row, cells);
            } else {
                apart.extend(cells.into_iter().map(|(_, cell)| cell));
            }
        }
        for cell in apart {
            self.add_boxed(cell);
        }
    }
}
impl AdjustmentCoordinate for Cells {
    #[inline]
    fn adjustment_insert_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        // update cell
        for cell in self.iter_mut() {
            cell.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        self.reindex();
    }

    #[inline]
    fn adjustment_remove_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        // update cell
        self.retain(|x| {
            !(x.coordinate().is_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            ))
        });
        for cell in self.iter_mut() {
            cell.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        self.reindex();
    }
}
impl AdjustmentCoordinateWith2Sheet for Cells {
    #[inline]
    fn adjustment_insert_coordinate_with_2sheet(
        &mut self,
        self_sheet_name: &str,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        for cell in self.iter_mut() {
            cell.adjustment_insert_coordinate_with_2sheet(
                self_sheet_name,
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }

    #[inline]
    fn adjustment_remove_coordinate_with_2sheet(
        &mut self,
        self_sheet_name: &str,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        for cell in self.iter_mut() {
            cell.adjustment_remove_coordinate_with_2sheet(
                self_sheet_name,
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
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

    fn cell(col: u32, row: u32, text: &str) -> Cell {
        let mut c = Cell::default();
        c.coordinate_mut().set_col_num(col).set_row_num(row);
        c.set_value_string(text);
        c
    }

    /// The cells are where their coordinates say, in order, and counted.
    fn same(cells: &Cells, plain: &Plain, what: &str) {
        let held: Vec<((u32, u32), String)> = cells
            .rows
            .iter()
            .flat_map(|(row, row_cells)| {
                row_cells.iter().map(move |(col, c)| {
                    assert_eq!((c.coordinate().col_num(), c.coordinate().row_num()), (*col, row));
                    ((row, *col), c.value().to_string())
                })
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
        let by_column: Vec<(u32, u32)> = cells.iter_coordinates_sorted_by_column_row().collect();
        let mut expected: Vec<(u32, u32)> = plain.keys().map(|(r, c)| (*c, *r)).collect();
        expected.sort_unstable();
        assert_eq!(by_column, expected, "{what}");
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
        let (row_dim, col_dim) = (Row::default(), Column::default());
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
                        cells.add(cell(col, row, &text));
                        plain.insert((row, col), text);
                    }
                    6 => {
                        let text = format!("m{step}");
                        cells.get_mut((col, row), &row_dim, &col_dim).set_value_string(text.as_str());
                        plain.insert((row, col), text);
                    }
                    7..=8 => {
                        assert_eq!(cells.remove(col, row), plain.remove(&(row, col)).is_some(), "{what}");
                    }
                    9 => {
                        let n = rng.below(3) + 1;
                        cells.adjustment_insert_coordinate(0, 0, row, n);
                        plain = moved(&plain, |r, c| Some((if r >= row { r + n } else { r }, c)));
                    }
                    10 => {
                        let n = rng.below(3) + 1;
                        cells.adjustment_remove_coordinate(0, 0, row, n);
                        plain = moved(&plain, |r, c| if r >= row + n { Some((r - n, c)) } else if r >= row { None } else { Some((r, c)) });
                    }
                    11 => {
                        let n = rng.below(3) + 1;
                        cells.adjustment_insert_coordinate(col, n, 0, 0);
                        plain = moved(&plain, |r, c| Some((r, if c >= col { c + n } else { c })));
                    }
                    12 => {
                        let n = rng.below(3) + 1;
                        cells.adjustment_remove_coordinate(col, n, 0, 0);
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
                assert_eq!(cells.is_col_empty(col), !plain.keys().any(|(_, c)| *c == col), "{what}");
                let highest = (plain.keys().map(|k| k.1).max().unwrap_or(0), plain.keys().map(|k| k.0).max().unwrap_or(0));
                assert_eq!(cells.highest_column_and_row(), highest, "{what}");
            }
        }
    }
}
