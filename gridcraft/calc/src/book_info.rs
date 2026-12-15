//! xljs: what the engine reads of a workbook apart from its cells.
//!
//! This file is xljs's. With the cells behind [`crate::BookRead`], the engine still read the rest
//! (sheets, names, tables, merged cells, hidden rows, formats, settings) from a
//! [`gridcraft_model::Workbook`], which a host that keeps its workbook elsewhere had to build and
//! keep up to date only for that. [`BookInfo`] is those reads, one method for each question the
//! engine asks; `Workbook` is one implementation of it (at the end of this file), and `BookRead`
//! has it as its supertrait, so whatever holds the cells answers these too.
//!
//! A defined name and a table are answered as [`NameInfo`] and [`TableInfo`]: the few things the
//! engine reads of them, which a host builds for the call from whatever its own workbook holds
//! (the columns of a table are asked by name, [`BookInfo::table_column`]), and the furigana of a
//! cell as [`PhoneticInfo`]. The model's `CalcSettings` is still what one answer is given in, as
//! plain data.

use std::borrow::Cow;
use std::path::Path;

use gridcraft_core::{CellError, CellRef, DateSystem, RangeRef, Value};
use gridcraft_model::{CalcSettings, PhoneticString, Table, Workbook};

/// A defined name, as much as the engine reads of it.
#[derive(Clone, Debug, PartialEq)]
pub struct NameInfo<'a> {
    /// The definition, without a leading `=` (`Sheet1!$A$1:$A$10`, `0.07`, `LAMBDA(x,x*2)`), as
    /// the engine parses formulas (not as a file writes them, with `_xlfn.` prefixes).
    pub formula: Cow<'a, str>,
    /// The sheet the name belongs to; `None` for a name of the workbook. The definition is
    /// evaluated on that sheet, and on the sheet of the formula that uses it when `None`.
    pub scope: Option<usize>,
}

/// A table, as much as the engine reads of it. Its columns are asked of the book
/// ([`BookInfo::table_column`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableInfo {
    /// The number of the sheet the table is on.
    pub sheet: usize,
    /// Which of the sheet's tables it is, as the host counts them: the engine only hands it back
    /// ([`BookInfo::table_column`]).
    pub index: usize,
    /// The whole table, header and totals rows included.
    pub range: RangeRef,
    pub header_row: bool,
    pub totals_row: bool,
    /// How many columns the table has.
    pub columns: usize,
}

/// The characters furigana are shown in (the `type` of `phoneticPr`), which PHONETIC gives them
/// in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PhoneticKind {
    /// Full-width katakana: what a text has when nothing says otherwise.
    #[default]
    FullwidthKatakana,
    HalfwidthKatakana,
    Hiragana,
    /// As the furigana were entered.
    NoConversion,
}

impl PhoneticKind {
    /// As a file has it (`Hiragana`).
    pub fn as_str(self) -> &'static str {
        match self {
            PhoneticKind::FullwidthKatakana => "fullwidthKatakana",
            PhoneticKind::HalfwidthKatakana => "halfwidthKatakana",
            PhoneticKind::Hiragana => "Hiragana",
            PhoneticKind::NoConversion => "noConversion",
        }
    }

    /// From a file (`Hiragana`). `None`: not one of the four.
    pub fn parse(kind: &str) -> Option<PhoneticKind> {
        [
            PhoneticKind::FullwidthKatakana,
            PhoneticKind::HalfwidthKatakana,
            PhoneticKind::Hiragana,
            PhoneticKind::NoConversion,
        ]
        .into_iter()
        .find(|k| k.as_str() == kind)
    }
}

/// The reading of a part of a cell's text (`rPh`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneticSpan<'a> {
    /// The part of the text the reading is of: `start..end`, in UTF-16 code units.
    pub start: u32,
    pub end: u32,
    pub reading: Cow<'a, str>,
}

/// The furigana of a cell, as much as PHONETIC reads of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneticInfo<'a> {
    /// The readings, in the order of the text. PHONETIC puts each in place of the part of the
    /// text it is of, leaves the rest of the text as it is, and skips a span that starts before
    /// the end of the one before it, is empty, or ends past the text. Empty: the cell has no
    /// furigana, and PHONETIC gives its text.
    pub spans: Vec<PhoneticSpan<'a>>,
    /// The characters PHONETIC gives the kana of the result in.
    pub kind: PhoneticKind,
}

impl<'a> PhoneticInfo<'a> {
    /// What the engine reads of furigana of the model. Readings without a `phoneticPr` of their
    /// own are shown in half-width katakana, as Excel 2021 shows them (not as the sheet says).
    pub fn of(p: &'a PhoneticString) -> PhoneticInfo<'a> {
        let kind = match &p.props {
            Some(props) => props
                .kind
                .as_deref()
                .and_then(PhoneticKind::parse)
                .unwrap_or_default(),
            None if !p.runs.is_empty() => PhoneticKind::HalfwidthKatakana,
            None => PhoneticKind::default(),
        };
        PhoneticInfo {
            spans: p
                .runs
                .iter()
                .map(|r| PhoneticSpan {
                    start: r.start,
                    end: r.end,
                    reading: Cow::Borrowed(r.text.as_str()),
                })
                .collect(),
            kind,
        }
    }

    /// The text as PHONETIC gives it: the readings in place of the parts they are of, and the
    /// kana in the characters of `kind`.
    pub fn apply(&self, text: &str) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut out = String::new();
        let mut at = 0usize;
        for span in &self.spans {
            let (start, end) = (span.start as usize, span.end as usize);
            if start < at || end <= start || end > units.len() {
                continue;
            }
            out.push_str(&String::from_utf16_lossy(&units[at..start]));
            out.push_str(&span.reading);
            at = end;
        }
        out.push_str(&String::from_utf16_lossy(&units[at..]));
        gridcraft_functions::phonetic_form(&out, Some(self.kind.as_str()))
    }
}

impl TableInfo {
    /// What the engine reads of a table of the model, the `index`th of the sheet `sheet`.
    pub fn of(sheet: usize, index: usize, t: &Table) -> TableInfo {
        TableInfo {
            sheet,
            index,
            range: t.range,
            header_row: t.header_row,
            totals_row: t.totals_row,
            columns: t.columns.len(),
        }
    }

    /// The rows between the header row and the totals row. `None`: the table has none.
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
}

/// Everything of a workbook the engine reads that is not a cell.
///
/// Sheets are numbered from 0 in the order of their tabs, and every method that takes a sheet
/// takes that number. A sheet "exists" when its number is below [`BookInfo::sheet_count`]; each
/// method says what it answers for one that does not. Rows and columns are numbered from 0.
///
/// The answers must not change while the engine runs (one calculation, one evaluation). After a
/// change of the sheets, the names or the tables the host rebuilds the graph
/// ([`crate::Calc::rebuild`]), as it did when it changed them in a `Workbook`.
pub trait BookInfo {
    /// How many sheets the workbook has, hidden ones and all.
    fn sheet_count(&self) -> usize;

    /// The number of the sheet called `name`. The name comes as a formula means it: without the
    /// quotes of `'My sheet'!A1` and with `''` already read as `'`. ASCII letters match in either
    /// case and nothing else is folded (the model compares with `eq_ignore_ascii_case`); the
    /// first sheet that matches counts.
    fn sheet_index(&self, name: &str) -> Option<usize>;

    /// The name of a sheet, as its tab shows it (`CELL("filename")`, `CELL("sheetname")`).
    /// `None`: the sheet does not exist.
    fn sheet_name(&self, sheet: usize) -> Option<Cow<'_, str>>;

    /// Whether serial numbers count from 1900 or from 1904. Read for every date a formula
    /// works out: keep it cheap.
    fn date_system(&self) -> DateSystem;

    /// The calculation settings: automatic or manual, iterative calculation with its limits, and
    /// precision as displayed. Read once for each calculation and each evaluation.
    fn calc_settings(&self) -> CalcSettings;

    /// The defined name `name` as a formula on sheet `sheet` sees it: the one scoped to that
    /// sheet, or else the one of the workbook. A name scoped to another sheet is not seen. ASCII
    /// letters match in either case (`eq_ignore_ascii_case`). `name` has no sheet prefix: for
    /// `Sheet2!Total` the engine asks for `Total` with the number of `Sheet2`, and for
    /// `[0]!Total` (the workbook's name, whatever the sheet defines) with a number no sheet has
    /// (`usize::MAX`), which must answer the workbook's name.
    ///
    /// Each use of a name in a formula asks again (and parses the definition): a host that
    /// converts the text for the answer should keep that cheap.
    fn name(&self, name: &str, sheet: usize) -> Option<NameInfo<'_>>;

    /// The table called `name`, wherever it is. ASCII letters match in either case; when several
    /// match, the first of the first sheet that has one.
    fn table(&self, name: &str) -> Option<TableInfo>;

    /// The table whose range (header and totals rows included) holds the cell: the one a
    /// structured reference without a table name (`[@Price]`) means. `None`: no table there, or
    /// no such sheet.
    fn table_at(&self, sheet: usize, c: CellRef) -> Option<TableInfo>;

    /// Which column of `table` (an answer of [`BookInfo::table`] or [`BookInfo::table_at`] of
    /// this book) is called `name`, counted from 0. ASCII letters match in either case; the
    /// first that matches counts. `None`: the table has no such column.
    fn table_column(&self, table: &TableInfo, name: &str) -> Option<usize>;

    /// Whether the cell is inside a table ([`BookInfo::table_at`] finds one): an array does not
    /// spill from such a cell. Asked for each array a calculation lays out.
    fn in_table(&self, sheet: usize, c: CellRef) -> bool {
        self.table_at(sheet, c).is_some()
    }

    /// Whether any merged cell of the sheet overlaps `range`: an array does not spill over one.
    /// `false` for a sheet that does not exist. Asked for each array a calculation lays out.
    fn merged_in(&self, sheet: usize, range: RangeRef) -> bool;

    /// Whether the row is hidden, by hand or by a filter (a row of height 0 that is not marked
    /// hidden is not). SUBTOTAL 101 to 111 and AGGREGATE with an option that ignores hidden rows
    /// ask for each row they read: keep it cheap. `false` for a sheet that does not exist.
    fn row_hidden(&self, sheet: usize, row: u32) -> bool;

    /// Whether a filter hides the row: the row is hidden ([`BookInfo::row_hidden`]) and is either
    /// below the header row of the sheet's AutoFilter, down to the last row of its range, while
    /// that filter has a criterion, or a data row (not the header or totals row) of a table whose
    /// filter has a criterion. A row hidden by hand outside those rows is not filtered, and
    /// neither is a hidden row inside the range of a filter without criteria. SUBTOTAL 1 to 11
    /// asks for each row it reads: keep it cheap. `false` for a sheet that does not exist.
    fn row_filtered(&self, sheet: usize, row: u32) -> bool;

    /// The width of the column in characters of the default font, as the Column Width dialog
    /// shows it (two decimals); 0 for a hidden column. `CELL("width")` rounds it. The model
    /// answers 8.43 for a sheet that does not exist.
    fn column_width(&self, sheet: usize, col: u32) -> f64;

    /// Whether the sheet is protected. `false` for a sheet that does not exist.
    fn sheet_protected(&self, sheet: usize) -> bool;

    /// The number format code of the cell as the grid shows it: the cell's own format, or for a
    /// cell the host stores nothing for, that of its row, or else of its column; `General` when
    /// none is set. Precision as displayed asks for each result it rounds, `CELL("format")` for
    /// its cell. `""` for a sheet that does not exist.
    fn number_format(&self, sheet: usize, c: CellRef) -> Cow<'_, str>;

    /// Whether the cell's format has Locked set, which is so unless it was cleared, whether or
    /// not the sheet is protected (`CELL("protect")`). The format is found as for
    /// [`BookInfo::number_format`]. `false` for a sheet that does not exist.
    fn cell_locked(&self, sheet: usize, c: CellRef) -> bool;

    /// Whether the cell's format has Hidden set (Format BookRead, Protection), whether or not the
    /// sheet is protected: FORMULATEXT does not show the formula of such a cell on a sheet that
    /// is ([`BookInfo::sheet_protected`]). `false` for a sheet that does not exist.
    fn formula_hidden(&self, sheet: usize, c: CellRef) -> bool;

    /// The file the workbook was opened from or saved to, for `CELL("filename")`. `None`: it has
    /// none yet, and the function gives an empty text.
    fn source_path(&self) -> Option<&Path> {
        None
    }

    /// The furigana of the text the cell holds, for PHONETIC, which asks for each cell of its
    /// reference that shows a text: the readings the cell's own string has, and the characters
    /// they are shown in (those of the string, or else those the sheet has for its cells). A
    /// cell whose text is the result of a formula or spilled has no readings. `None`: no
    /// readings and nothing said about the characters, and PHONETIC gives the text with its kana
    /// as full-width katakana (what a host without furigana answers).
    fn phonetic(&self, _sheet: usize, _c: CellRef) -> Option<PhoneticInfo<'_>> {
        None
    }

    /// The area of the PivotTable report that `range` of the sheet reaches into: a formula with
    /// `GETPIVOTDATA(…, range, …)` depends on all of it. `None`: no report there (a host without
    /// PivotTable reports answers so), and the formula is calculated on every change.
    fn pivot_report(&self, _sheet: usize, _range: RangeRef) -> Option<RangeRef> {
        None
    }

    /// GETPIVOTDATA: the cell of the PivotTable report `range` of the sheet reaches into that
    /// shows the value of the value field `data_field` (its caption or its source column) for
    /// the items of `pairs` (field, item); the function gives what that cell shows. The error is
    /// the function's result: `#REF!` when there is no report there, no such field or item, or
    /// the report does not show the value (which is what a host without PivotTable reports
    /// answers, as Excel does for a reference that is not in a report).
    fn pivot_data(
        &self,
        _sheet: usize,
        _range: RangeRef,
        _data_field: &str,
        _pairs: &[(String, Value)],
    ) -> Result<CellRef, CellError> {
        Err(CellError::Ref)
    }
}

/// The defined name the spelling of a parsed name (`Expr::Name`) means in a formula on `sheet`:
/// the bare name and its definition, if there is one. `[0]!Name` is the workbook's name, whatever
/// the sheet defines; `Sheet2!Name` is the name as `Sheet2` sees it (the parser has unquoted the
/// sheet, so it is used as is and split at the last `!`). `None`: the sheet named does not exist.
pub fn name_reference<'n, 'o, O: BookInfo + ?Sized>(
    book: &'o O,
    sheet: usize,
    name: &'n str,
) -> Option<(&'n str, Option<NameInfo<'o>>)> {
    if let Some(bare) = name.strip_prefix(gridcraft_formula::WORKBOOK_NAME_PREFIX) {
        // A sheet that does not exist sees the workbook's names only.
        return Some((
            bare,
            book.name(bare, usize::MAX)
                .filter(|def| def.scope.is_none()),
        ));
    }
    match name.rsplit_once('!') {
        Some((qualifier, bare)) => {
            let at = book.sheet_index(qualifier)?;
            Some((bare, book.name(bare, at)))
        }
        None => Some((name, book.name(name, sheet))),
    }
}

/// The model's own workbook: its sheets, names, tables and styles.
impl BookInfo for Workbook {
    #[inline]
    fn sheet_count(&self) -> usize {
        self.sheets.len()
    }

    fn sheet_index(&self, name: &str) -> Option<usize> {
        Workbook::sheet_index(self, name)
    }

    fn sheet_name(&self, sheet: usize) -> Option<Cow<'_, str>> {
        self.sheet(sheet).map(|s| Cow::Borrowed(s.name.as_str()))
    }

    #[inline]
    fn date_system(&self) -> DateSystem {
        self.date_system
    }

    #[inline]
    fn calc_settings(&self) -> CalcSettings {
        self.calc.clone()
    }

    fn name(&self, name: &str, sheet: usize) -> Option<NameInfo<'_>> {
        Workbook::name(self, name, sheet).map(|n| NameInfo {
            formula: Cow::Borrowed(n.formula.as_str()),
            scope: n.scope,
        })
    }

    fn table(&self, name: &str) -> Option<TableInfo> {
        let (si, ti) = Workbook::table(self, name)?;
        Some(TableInfo::of(si, ti, self.sheet(si)?.tables.get(ti)?))
    }

    fn table_at(&self, sheet: usize, c: CellRef) -> Option<TableInfo> {
        let tables = &self.sheet(sheet)?.tables;
        let ti = tables.iter().position(|t| t.range.contains(c))?;
        Some(TableInfo::of(sheet, ti, tables.get(ti)?))
    }

    fn table_column(&self, table: &TableInfo, name: &str) -> Option<usize> {
        self.sheet(table.sheet)?
            .tables
            .get(table.index)?
            .column_index(name)
    }

    #[inline]
    fn in_table(&self, sheet: usize, c: CellRef) -> bool {
        self.sheet(sheet)
            .is_some_and(|s| s.tables.iter().any(|t| t.range.contains(c)))
    }

    #[inline]
    fn merged_in(&self, sheet: usize, range: RangeRef) -> bool {
        self.sheet(sheet)
            .is_some_and(|s| s.merges.iter().any(|m| m.intersects(&range)))
    }

    #[inline]
    fn row_hidden(&self, sheet: usize, row: u32) -> bool {
        self.sheet(sheet).is_some_and(|s| s.is_row_hidden(row))
    }

    #[inline]
    fn row_filtered(&self, sheet: usize, row: u32) -> bool {
        self.sheet(sheet).is_some_and(|s| s.is_row_filtered(row))
    }

    fn column_width(&self, sheet: usize, col: u32) -> f64 {
        self.sheet(sheet).map_or(8.43, |s| {
            gridcraft_model::points_to_chars(s.col_width(col) as f64)
        })
    }

    fn sheet_protected(&self, sheet: usize) -> bool {
        self.sheet(sheet).is_some_and(|s| s.is_protected())
    }

    #[inline]
    fn number_format(&self, sheet: usize, c: CellRef) -> Cow<'_, str> {
        Cow::Borrowed(
            self.sheet(sheet)
                .map_or("", |s| self.styles.get(s.style_id(c)).num_fmt.as_str()),
        )
    }

    fn cell_locked(&self, sheet: usize, c: CellRef) -> bool {
        self.sheet(sheet)
            .is_some_and(|s| self.styles.get(s.style_id(c)).protection.locked)
    }

    fn formula_hidden(&self, sheet: usize, c: CellRef) -> bool {
        self.sheet(sheet)
            .is_some_and(|s| self.styles.get(s.style_id(c)).protection.hidden)
    }

    fn source_path(&self) -> Option<&Path> {
        self.source_path.as_deref()
    }

    fn phonetic(&self, sheet: usize, c: CellRef) -> Option<PhoneticInfo<'_>> {
        self.sheet(sheet)?.phonetic(c).map(PhoneticInfo::of)
    }

    fn pivot_report(&self, sheet: usize, range: RangeRef) -> Option<RangeRef> {
        self.sheet(sheet)?
            .pivots
            .iter()
            .find_map(|p| p.last_range.filter(|lr| lr.intersects(&range)))
    }

    fn pivot_data(
        &self,
        sheet: usize,
        range: RangeRef,
        data_field: &str,
        pairs: &[(String, Value)],
    ) -> Result<CellRef, CellError> {
        crate::pivotdata::workbook_pivot_cell(self, sheet, range, data_field, pairs)
    }
}
