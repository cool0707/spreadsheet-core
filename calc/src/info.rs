//! What the workbook has besides its cells, answered from the workbook itself: nothing is
//! converted ahead or kept between the calls, so nothing has to be told when the sheets, the
//! names, the tables, the merged cells or the filters of the workbook change.

use std::borrow::Cow;

use gridcraft_calc::{BookInfo, NameInfo, PhoneticInfo, PhoneticKind, PhoneticSpan, TableInfo};
use gridcraft_core::{CellRef, DateSystem, RangeRef};
use gridcraft_model::{CalcMode, CalcSettings};
use umya_spreadsheet::{
    AutoFilter, CalculateModeValues, DefinedName, PhoneticType, Protection, Range, Style, Table,
    Workbook, Worksheet,
};

use crate::value::coord;

/// The range of the workbook as the engine's. `None`: a whole row or column, or nothing, which
/// the engine's range has no form for.
pub fn range_of(r: &Range) -> Option<RangeRef> {
    let start = CellRef::new(
        r.coordinate_start_row()?.num().checked_sub(1)?,
        r.coordinate_start_col()?.num().checked_sub(1)?,
    );
    let end = match (r.coordinate_end_row(), r.coordinate_end_col()) {
        (Some(row), Some(col)) => {
            CellRef::new(row.num().checked_sub(1)?, col.num().checked_sub(1)?)
        }
        (None, None) => start,
        _ => return None,
    };
    Some(RangeRef::new(start, end))
}

/// The merged cells of a sheet.
pub fn merges(ws: &Worksheet) -> impl Iterator<Item = RangeRef> + '_ {
    ws.merge_cells().iter().filter_map(range_of)
}

/// Whether a filter filters the rows: one of its columns has a criterion (also one the model
/// does not tell: dates grouped, a dynamic filter).
pub fn filters(f: &AutoFilter) -> bool {
    f.filter_columns().iter().any(|c| c.is_filtered())
}

/// The name of a table as formulas use it.
pub fn table_name(t: &Table) -> &str {
    if t.display_name().is_empty() {
        t.name()
    } else {
        t.display_name()
    }
}

/// The whole table, header and totals rows included.
pub fn table_range(t: &Table) -> RangeRef {
    let (a, z) = t.area();
    RangeRef::new(
        CellRef::new(a.row_num().saturating_sub(1), a.col_num().saturating_sub(1)),
        CellRef::new(z.row_num().saturating_sub(1), z.col_num().saturating_sub(1)),
    )
}

/// What the engine reads of the `index`th table of the sheet `sheet`.
pub fn table_info(sheet: usize, index: usize, t: &Table) -> TableInfo {
    TableInfo {
        sheet,
        index,
        range: table_range(t),
        header_row: t.header_row_count() > 0,
        totals_row: t.totals_row_shown() || t.totals_row_count() > 0,
        columns: t.columns().len(),
    }
}

/// The tables of a sheet that formulas can use (one without a name or a range is not), each with
/// its place among all the tables of the sheet ([`TableInfo::index`]).
pub fn tables(ws: &Worksheet) -> impl Iterator<Item = (usize, &Table)> + '_ {
    ws.tables().iter().enumerate().filter(|(_, t)| t.is_ok())
}

/// Whether a hidden row of the sheet is one a filter hides: below the headings of the sheet's
/// filter while it filters, or a data row of a table whose filter does. Other rows were hidden
/// by hand.
pub fn filter_hides(ws: &Worksheet, row: u32) -> bool {
    ws.auto_filter().is_some_and(|f| {
        filters(f) && range_of(f.range()).is_some_and(|r| row > r.start.row && row <= r.end.row)
    }) || tables(ws).any(|(_, t)| {
        filters(t.auto_filter())
            && table_info(0, 0, t)
                .data_range()
                .is_some_and(|r| row >= r.start.row && row <= r.end.row)
    })
}

/// Whether a name of the workbook is one of Excel's own (the print area, the print titles...):
/// those are not names to formulas.
pub fn builtin_name(name: &str) -> bool {
    name.as_bytes()
        .get(..6)
        .is_some_and(|head| head.eq_ignore_ascii_case(b"_xlnm."))
}

/// The names of the workbook that formulas can use, in the order of the workbook, each with the
/// sheet it belongs to (`None`: the workbook's; also a name of a sheet the workbook does not
/// have). Excel's own names and names without a name are left out. Two names of one sheet (or
/// two of the workbook) that are the same are both here: the first is the one formulas see.
pub fn names(book: &Workbook) -> impl Iterator<Item = (Option<usize>, &DefinedName)> + '_ {
    let sheets = book.sheet_count();
    book.defined_names()
        .iter()
        .filter(|d| !d.name().is_empty() && !builtin_name(d.name()))
        .map(move |d| {
            let scope = d
                .has_local_sheet_id()
                .then(|| d.local_sheet_id() as usize)
                .filter(|s| *s < sheets);
            (scope, d)
        })
}

/// The definition of a name as the engine parses it: without `_xlfn.` and the other prefixes of
/// a file.
pub fn name_formula(d: &DefinedName) -> String {
    gridcraft_formula::file::from_file(d.text())
}

/// Whether a cell of this protection is locked: as `locked` says, else (as Excel takes a
/// protection that does not say) it is.
pub fn locked(p: &Protection) -> bool {
    // (The model reads a `locked` not written as false.)
    let unset = |hidden: Option<bool>| {
        let mut q = Protection::default();
        if let Some(h) = hidden {
            q.set_hidden(h);
        }
        q == *p
    };
    if unset(None) || unset(Some(false)) || unset(Some(true)) {
        return true;
    }
    p.locked()
}

/// The format of a cell: its own, else its row's, else its column's.
pub fn style_at(ws: &Worksheet, c: CellRef) -> Option<&Style> {
    if let Some(cell) = ws.cell_collection().get(coord(c)) {
        return Some(cell.style());
    }
    if let Some(row) = ws.row_dimension(c.row + 1) {
        return Some(row.style());
    }
    ws.column_dimension_by_number(c.col + 1)
        .map(|col| col.style())
}

/// The workbook without its cells: what [`BookInfo`] asks, answered from the workbook. Its own
/// methods give what borrows from the workbook for as long as the workbook is borrowed (the
/// trait's give it for the borrow of the `Info`).
#[derive(Clone, Copy)]
pub struct Info<'a>(pub &'a Workbook);

impl<'a> Info<'a> {
    #[inline]
    fn ws(&self, sheet: usize) -> Option<&'a Worksheet> {
        self.0.sheet_collection().get(sheet)
    }

    /// The number of the sheet called `name` (ASCII letters in either case).
    pub fn sheet_index(&self, name: &str) -> Option<usize> {
        self.0
            .sheet_collection()
            .iter()
            .position(|ws| ws.name().eq_ignore_ascii_case(name))
    }

    pub fn sheet_name(&self, sheet: usize) -> Option<&'a str> {
        Some(self.ws(sheet)?.name())
    }

    /// The name `name` as a formula of the sheet `sheet` sees it: the sheet's own, or else the
    /// workbook's; with the sheet it belongs to.
    pub fn defined_name(
        &self,
        name: &str,
        sheet: usize,
    ) -> Option<(Option<usize>, &'a DefinedName)> {
        let mut of_workbook = None;
        for (scope, d) in names(self.0) {
            if !d.name().eq_ignore_ascii_case(name) {
                continue;
            }
            match scope {
                Some(s) if s == sheet => return Some((scope, d)),
                None if of_workbook.is_none() => of_workbook = Some((scope, d)),
                _ => {}
            }
        }
        of_workbook
    }

    /// The same as the engine reads it.
    pub fn name(&self, name: &str, sheet: usize) -> Option<NameInfo<'a>> {
        let (scope, d) = self.defined_name(name, sheet)?;
        Some(NameInfo {
            formula: Cow::Owned(name_formula(d)),
            scope,
        })
    }

    /// The table called `name` (ASCII letters in either case), the first of the first sheet that
    /// has one.
    pub fn table(&self, name: &str) -> Option<TableInfo> {
        self.0
            .sheet_collection()
            .iter()
            .enumerate()
            .find_map(|(si, ws)| {
                tables(ws)
                    .find(|(_, t)| table_name(t).eq_ignore_ascii_case(name))
                    .map(|(ti, t)| table_info(si, ti, t))
            })
    }

    /// The table that holds the cell.
    pub fn table_at(&self, sheet: usize, c: CellRef) -> Option<TableInfo> {
        tables(self.ws(sheet)?)
            .find(|(_, t)| table_range(t).contains(c))
            .map(|(ti, t)| table_info(sheet, ti, t))
    }

    /// The table of the workbook an answer of [`Info::table`] or [`Info::table_at`] is of.
    pub fn table_of(&self, table: &TableInfo) -> Option<&'a Table> {
        self.ws(table.sheet)?.tables().get(table.index)
    }

    pub fn in_table(&self, sheet: usize, c: CellRef) -> bool {
        self.ws(sheet)
            .is_some_and(|ws| tables(ws).any(|(_, t)| table_range(t).contains(c)))
    }

    pub fn merged_in(&self, sheet: usize, range: RangeRef) -> bool {
        self.ws(sheet)
            .is_some_and(|ws| merges(ws).any(|m| m.intersects(&range)))
    }

    pub fn row_hidden(&self, sheet: usize, row: u32) -> bool {
        self.ws(sheet).is_some_and(|ws| {
            ws.row_dimension(row + 1)
                .is_some_and(umya_spreadsheet::Row::hidden)
        })
    }

    pub fn col_hidden(&self, sheet: usize, col: u32) -> bool {
        self.ws(sheet).is_some_and(|ws| {
            ws.column_dimension_by_number(col + 1)
                .is_some_and(|c| c.hidden())
        })
    }

    /// Whether the row is hidden by a filter ([`filter_hides`]).
    pub fn row_filtered(&self, sheet: usize, row: u32) -> bool {
        self.ws(sheet).is_some_and(|ws| {
            ws.row_dimension(row + 1)
                .is_some_and(umya_spreadsheet::Row::hidden)
                && filter_hides(ws, row)
        })
    }

    /// The number format code of the cell ([`style_at`]); `General` without one, `""` for a sheet
    /// that does not exist.
    pub fn number_format(&self, sheet: usize, c: CellRef) -> &'a str {
        let Some(ws) = self.ws(sheet) else { return "" };
        style_at(ws, c)
            .and_then(|s| s.numbering_format())
            .map_or("General", |f| f.format_code())
    }

    pub fn date_system(&self) -> DateSystem {
        if self.0.date1904() {
            DateSystem::D1904
        } else {
            DateSystem::D1900
        }
    }

    /// How the workbook is calculated, from its calculation properties (`calcPr`): when
    /// (automatically, or when asked), iterative calculation and its limits, and whether with
    /// the precision the cells show.
    pub fn calc_settings(&self) -> CalcSettings {
        let options = self.0.calculation_properties();
        let mode = match options.calc_mode() {
            CalculateModeValues::Auto => CalcMode::Automatic,
            CalculateModeValues::AutoNoTable => CalcMode::AutomaticExceptTables,
            CalculateModeValues::Manual => CalcMode::Manual,
        };
        let mut calc = CalcSettings {
            mode,
            iterative: options.iterate(),
            precision_as_displayed: !options.full_precision(),
            ..Default::default()
        };
        calc.set_max_iterations(options.iterate_count());
        calc.set_max_change(options.iterate_delta());
        calc
    }

    /// The width of the column `col` (0-based) as Excel's 列の幅 shows it
    /// (`ColumnWidth`, what `CELL("width")` rounds): without the padding of
    /// the cell, in digits of the workbook's default font.
    pub fn column_width(&self, sheet: usize, col: u32) -> f64 {
        let font = self.0.font_metrics();
        match self.ws(sheet) {
            Some(ws)
                if ws
                    .column_dimension_by_number(col + 1)
                    .is_some_and(|c| c.hidden()) =>
            {
                0.0
            }
            Some(ws) => ws.column_width(col + 1, font),
            None => font.column_width_of_px(font.default_width_px(0)),
        }
    }

    pub fn sheet_protected(&self, sheet: usize) -> bool {
        self.ws(sheet)
            .is_some_and(|ws| ws.sheet_protection().is_some_and(|p| p.sheet()))
    }

    pub fn cell_locked(&self, sheet: usize, c: CellRef) -> bool {
        self.ws(sheet).is_some_and(|ws| {
            style_at(ws, c)
                .and_then(|s| s.protection())
                .is_none_or(locked)
        })
    }

    pub fn formula_hidden(&self, sheet: usize, c: CellRef) -> bool {
        self.ws(sheet).is_some_and(|ws| {
            style_at(ws, c)
                .and_then(|s| s.protection())
                .cloned()
                .is_some_and(|mut p| p.hidden())
        })
    }

    /// The furigana of the cell, read from the cell: the readings its string has (`rPh`; none
    /// for the result of a formula, and none for a cell an array spills into, which holds
    /// nothing), and the characters they are shown in, as the string says (`phoneticPr`), or
    /// else, for a string without readings, as the sheet says for its cells. Readings without
    /// a `phoneticPr` of their own are shown in half-width katakana, whatever the sheet says, as
    /// Excel 2021 shows them.
    pub fn phonetic(&self, sheet: usize, c: CellRef) -> Option<PhoneticInfo<'static>> {
        let ws = self.ws(sheet)?;
        let text = ws
            .cell_collection()
            .get(coord(c))
            .map(|cell| cell.cell_value())
            .filter(|v| !v.is_formula());
        let spans: Vec<PhoneticSpan<'static>> = text
            .map(|v| v.phonetic_runs())
            .unwrap_or_default()
            .into_iter()
            .map(|(start, end, reading)| PhoneticSpan {
                start,
                end,
                reading: Cow::Owned(reading),
            })
            .collect();
        if spans.is_empty()
            && text.and_then(|v| v.phonetic_properties()).is_none()
            && ws.phonetic_properties().is_none()
        {
            return None;
        }
        let shown = match text {
            Some(v) => v.phonetic_shown(ws.phonetic_properties()),
            None => ws.phonetic_properties().copied().unwrap_or_default(),
        };
        let kind = match shown.phonetic_type() {
            PhoneticType::FullwidthKatakana => PhoneticKind::FullwidthKatakana,
            PhoneticType::HalfwidthKatakana => PhoneticKind::HalfwidthKatakana,
            PhoneticType::Hiragana => PhoneticKind::Hiragana,
            PhoneticType::NoConversion => PhoneticKind::NoConversion,
        };
        Some(PhoneticInfo { spans, kind })
    }

    pub fn table_column(&self, table: &TableInfo, name: &str) -> Option<usize> {
        self.table_of(table)?
            .columns()
            .iter()
            .position(|c| c.name().eq_ignore_ascii_case(name))
    }
}

/// [`BookInfo`] for a type whose `info()` gives the [`Info`] of its workbook.
macro_rules! book_info {
    () => {
        #[inline]
        fn sheet_count(&self) -> usize {
            self.info().0.sheet_count()
        }
        fn sheet_index(&self, name: &str) -> Option<usize> {
            self.info().sheet_index(name)
        }
        fn sheet_name(&self, sheet: usize) -> Option<std::borrow::Cow<'_, str>> {
            self.info()
                .sheet_name(sheet)
                .map(std::borrow::Cow::Borrowed)
        }
        #[inline]
        fn date_system(&self) -> gridcraft_core::DateSystem {
            self.info().date_system()
        }
        fn calc_settings(&self) -> gridcraft_model::CalcSettings {
            self.info().calc_settings()
        }
        fn name(&self, name: &str, sheet: usize) -> Option<gridcraft_calc::NameInfo<'_>> {
            self.info().name(name, sheet)
        }
        fn table(&self, name: &str) -> Option<gridcraft_calc::TableInfo> {
            self.info().table(name)
        }
        fn table_at(
            &self,
            sheet: usize,
            c: gridcraft_core::CellRef,
        ) -> Option<gridcraft_calc::TableInfo> {
            self.info().table_at(sheet, c)
        }
        fn table_column(&self, table: &gridcraft_calc::TableInfo, name: &str) -> Option<usize> {
            self.info().table_column(table, name)
        }
        fn in_table(&self, sheet: usize, c: gridcraft_core::CellRef) -> bool {
            self.info().in_table(sheet, c)
        }
        fn merged_in(&self, sheet: usize, range: gridcraft_core::RangeRef) -> bool {
            self.info().merged_in(sheet, range)
        }
        #[inline]
        fn row_hidden(&self, sheet: usize, row: u32) -> bool {
            self.info().row_hidden(sheet, row)
        }
        #[inline]
        fn row_filtered(&self, sheet: usize, row: u32) -> bool {
            self.info().row_filtered(sheet, row)
        }
        fn column_width(&self, sheet: usize, col: u32) -> f64 {
            self.info().column_width(sheet, col)
        }
        fn sheet_protected(&self, sheet: usize) -> bool {
            self.info().sheet_protected(sheet)
        }
        fn number_format(
            &self,
            sheet: usize,
            c: gridcraft_core::CellRef,
        ) -> std::borrow::Cow<'_, str> {
            std::borrow::Cow::Borrowed(self.info().number_format(sheet, c))
        }
        fn cell_locked(&self, sheet: usize, c: gridcraft_core::CellRef) -> bool {
            self.info().cell_locked(sheet, c)
        }
        fn formula_hidden(&self, sheet: usize, c: gridcraft_core::CellRef) -> bool {
            self.info().formula_hidden(sheet, c)
        }
        fn phonetic(
            &self,
            sheet: usize,
            c: gridcraft_core::CellRef,
        ) -> Option<gridcraft_calc::PhoneticInfo<'_>> {
            self.info().phonetic(sheet, c)
        }
    };
}
pub(crate) use book_info;

impl<'a> Info<'a> {
    #[inline]
    fn info(&self) -> Info<'a> {
        *self
    }
}

impl BookInfo for Info<'_> {
    book_info!();
}
