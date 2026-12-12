//! The engine over a workbook of umya-spreadsheet: the story the engine's own tests run on the
//! model's workbook (`gridcraft_calc::story`) gives the same through [`Grid`], and what the
//! adapter answers from the workbook follows the workbook without being told.

use std::sync::Arc;

use gridcraft_calc::story::{Edit, SALES, at, range, story};
use gridcraft_calc::{BookInfo, BookRead, BookWrite, Calc, CellView};
use gridcraft_core::{Array, CellError, CellRef, RangeRef, Value};
use gridcraft_model::Formula;
use umya_spreadsheet::{CellRawValue, DefinedName, FilterColumn, Table, TableColumn, Workbook};

use crate::info::book_info;
use crate::{Errors, Grid, GridRef, Info, Spills, coord, file_formula, parsed, set_raw, value_of};

/// A workbook with what a host keeps beside it.
struct Book {
    book: Workbook,
    sheets: Vec<Spills>,
    errors: Errors,
}

impl Book {
    fn of(book: Workbook) -> Book {
        let sheets = vec![Spills::default(); book.sheet_count()];
        Book { book, sheets, errors: Errors::default() }
    }

    fn view(&self) -> GridRef<'_> {
        GridRef { book: &self.book, sheets: &self.sheets, errors: &self.errors }
    }

    fn grid(&mut self) -> Grid<'_> {
        Grid { book: &mut self.book, sheets: &mut self.sheets, errors: &mut self.errors }
    }

    fn info(&self) -> Info<'_> {
        Info(&self.book)
    }

    /// Enters a formula (`=`), a number, a text, or nothing (the cell is emptied), as a host
    /// does: a formula is given its parsed formula, and the error kept for the cell is forgotten.
    fn enter(&mut self, sheet: usize, at: CellRef, input: &str, array: Option<RangeRef>) {
        let Ok(ws) = self.book.sheet_mut(sheet) else { return };
        let cell = ws.cell_mut(coord(at));
        let value = if input.starts_with('=') {
            cell.cell_value_mut().set_formula_obj(file_formula(&Arc::new(Formula { array, ..Formula::new(input) })));
            Value::Empty
        } else {
            cell.cell_value_mut().remove_formula();
            if input.is_empty() { Value::Empty } else { input.parse().map_or_else(|_| Value::text(input), Value::Number) }
        };
        set_raw(cell, &value);
        self.errors.note(sheet, at, &value);
    }

    fn recalc(&mut self) -> Calc {
        let mut calc = Calc::new();
        calc.recalc_all(&mut self.grid());
        calc
    }

    fn shows(&self, sheet: usize, cell: &str) -> Value {
        self.view().value(sheet, at(cell))
    }
}

impl BookInfo for Book {
    book_info!();
}

impl BookRead for Book {
    fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
        BookRead::cell(&self.view(), sheet, c, f);
    }
    fn walk(&self, sheet: usize, range: RangeRef, f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool) {
        BookRead::walk(&self.view(), sheet, range, f);
    }
    fn used_range(&self, sheet: usize) -> Option<RangeRef> {
        BookRead::used_range(&self.view(), sheet)
    }
    fn spilled(&self, sheet: usize, c: CellRef) -> Option<Value> {
        BookRead::spilled(&self.view(), sheet, c)
    }
    fn walk_spilled(&self, sheet: usize, range: RangeRef, f: &mut dyn FnMut(CellRef, &Value) -> bool) {
        BookRead::walk_spilled(&self.view(), sheet, range, f);
    }
    fn spill_area(&self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        BookRead::spill_area(&self.view(), sheet, anchor)
    }
    fn walk_spill_areas(&self, sheet: usize, f: &mut dyn FnMut(CellRef, RangeRef) -> bool) {
        BookRead::walk_spill_areas(&self.view(), sheet, f);
    }
    fn value(&self, sheet: usize, c: CellRef) -> Value {
        BookRead::value(&self.view(), sheet, c)
    }
}

impl BookWrite for Book {
    fn set_value(&mut self, sheet: usize, c: CellRef, value: Value) -> Option<bool> {
        self.grid().set_value(sheet, c, value)
    }
    fn set_formula(&mut self, sheet: usize, c: CellRef, formula: Formula) -> bool {
        self.grid().set_formula(sheet, c, formula)
    }
    fn set_spill(&mut self, sheet: usize, anchor: CellRef, area: RangeRef, values: &Array) {
        self.grid().set_spill(sheet, anchor, area, values);
    }
    fn remove_spill(&mut self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        self.grid().remove_spill(sheet, anchor)
    }
    fn clear_spills(&mut self, sheet: usize) {
        self.grid().clear_spills(sheet);
    }
}

fn name(name: &str, scope: Option<u32>, text: &str) -> DefinedName {
    let mut d = DefinedName::default();
    d.set_name(name);
    d.set_text(text);
    if let Some(sheet) = scope {
        d.set_local_sheet_id(sheet);
    }
    d
}

fn table(name: &str, area: (&str, &str), columns: &[&str]) -> Table {
    let mut t = Table::new(name, area);
    for c in columns {
        t.add_column(TableColumn::new(c));
    }
    t
}

fn filtering(column: u32) -> FilterColumn {
    let mut c = FilterColumn::default();
    c.set_column_id(column);
    c.set_values(vec!["a".to_string()], false);
    c
}

/// `Sheet1` and a second sheet.
fn two_sheets(second: &str) -> Workbook {
    let mut book = umya_spreadsheet::new_file();
    assert!(book.new_sheet(second).is_ok());
    book
}

/// The workbook of the story (`gridcraft_calc::story`), as a workbook of umya-spreadsheet.
impl Edit for Book {
    fn new_book() -> Self {
        let mut book = two_sheets("Data");
        book.set_defined_names(vec![name("Rate", None, "0.5"), name("First", None, "$A$1"), name("Top", Some(1), "$A$2")]);
        book.calculation_properties_mut().set_full_precision(false);
        let ws = book.sheet_mut(0).expect("Sheet1");
        let mut sales = table("Sales", ("O1", "R5"), SALES);
        sales.auto_filter_mut().add_filter_column(filtering(0));
        ws.add_table(sales);
        ws.add_merge_cells("U1:V2");
        ws.row_dimension_mut(3).set_hidden(true);
        ws.row_dimension_mut(8).set_hidden(true);
        ws.column_dimension_by_number_mut(2).set_hidden(true);
        ws.column_dimension_by_number_mut(3).set_width(13.57);
        for (cell, code) in [("A1", "0.00"), ("B1", "yyyy/mm/dd"), ("N1", "0.0")] {
            ws.style_mut(cell).numbering_format_mut().set_format_code(code);
        }
        ws.style_mut("A2").protection_mut().set_locked(false);
        let data = book.sheet_mut(1).expect("Data");
        data.sheet_protection_mut().set_sheet(true);
        data.style_mut("C1").protection_mut().set_hidden(true);
        Book::of(book)
    }

    fn put(&mut self, sheet: usize, at: CellRef, input: &str, array: Option<RangeRef>) {
        self.enter(sheet, at, input, array);
    }
}

/// The cells of the story whose answers the adapter does not give from the workbook: precision
/// as displayed (N1, and N2 that reads it), the file of the workbook (E17) and the readings of
/// texts (E20). All are on the first sheet.
const NOT_ANSWERED: &[&str] = &["N1", "N2", "E17", "E20"];

#[test]
fn the_story_of_the_engine_is_the_same_over_a_workbook() {
    let (model, umya) = (story::<gridcraft_model::Workbook>(), story::<Book>());
    assert_eq!(model.len(), umya.len());
    let answered = |cells: &[(usize, String, Value)]| -> Vec<(usize, String, Value)> {
        cells.iter().filter(|(sheet, cell, _)| *sheet != 0 || !NOT_ANSWERED.contains(&cell.as_str())).cloned().collect()
    };
    for (a, b) in model.iter().zip(&umya) {
        assert_eq!(answered(&a.1), answered(&b.1), "{}: what the cells show", a.0);
        assert_eq!(a.2, b.2, "{}: what the engine reports", a.0);
    }
    let cell = |step: usize, sheet: usize, name: &str| {
        let found = umya.get(step).and_then(|s| s.1.iter().find(|(si, c, _)| *si == sheet && c == name));
        found.map_or(Value::Empty, |(_, _, v)| v.clone())
    };
    // The story is the one it is meant to be: values, spills, the errors a workbook cannot hold.
    assert_eq!(cell(0, 0, "D1"), Value::Number(110.0));
    assert_eq!(cell(0, 0, "G4"), Value::Number(8.0), "a spilled value");
    assert_eq!(cell(0, 0, "J1"), Value::Error(CellError::Spill));
    assert_eq!(cell(0, 0, "L1"), Value::Error(CellError::Circ));
    assert_eq!(cell(4, 0, "L1"), Value::Number(6.0), "the loop is broken");
    // What the workbook was asked for.
    assert_eq!(cell(0, 0, "A17"), Value::Number(5.0), "a name of the workbook");
    assert_eq!(cell(0, 0, "A19"), Value::Number(100.0), "a name of another sheet, with the sheet");
    assert_eq!(cell(0, 0, "A20"), Value::Error(CellError::Name), "and without it");
    assert_eq!(cell(0, 0, "B18"), Value::text("4x4"), "the table by its name, in either case");
    assert_eq!(cell(0, 0, "B20"), Value::Number(300.0), "columns of the table");
    assert_eq!(cell(0, 0, "Q4"), Value::Number(60.0), "this row of the table the formula is in");
    assert_eq!(cell(0, 0, "C17"), Value::Number(80.0), "SUBTOTAL leaves out the row the filter hides");
    assert_eq!(cell(0, 0, "C18"), Value::Number(44.0), "109 leaves out the row hidden by hand too");
    assert_eq!(cell(0, 0, "D17"), Value::text("F2"), "CELL(\"format\")");
    assert_eq!(cell(0, 0, "D19"), Value::text("01"), "an unlocked cell and a locked one");
    assert_eq!(cell(0, 0, "D20"), Value::text("0/14/8"), "a hidden column, a wide one, one as it comes");
    assert_eq!(cell(0, 0, "E18"), Value::text("hidden=SUM(A1:B10)"), "a hidden formula on a protected sheet");
    assert_eq!(cell(0, 0, "R2"), Value::Error(CellError::Spill), "no array spills from a table");
    assert_eq!(cell(0, 0, "T1"), Value::Error(CellError::Spill), "nor over merged cells");
    // What is not answered from the workbook.
    assert_eq!(cell(0, 0, "N1"), Value::Number(10.0 / 3.0), "full precision, whatever the workbook says");
    assert_eq!(cell(0, 0, "E17"), Value::text(""), "no file");
    assert_eq!(cell(0, 0, "E20"), Value::text("東京pear"), "no readings");
}

#[test]
fn names_are_read_from_the_workbook_as_they_are_now() {
    let mut book = two_sheets("Data");
    book.set_defined_names(vec![
        name("_xlnm.Print_Area", Some(0), "Sheet1!$A$1:$B$2"),
        name("Tax", None, "0.1"),
        name("Tax", Some(1), "0.2"),
        name("Tax", None, "0.3"),
        name("Gone", Some(7), "7"),
        name("Joined", None, "_xlfn.CONCAT(\"a\",\"b\")"),
    ]);
    let mut b = Book::of(book);
    let info = b.info();
    assert_eq!(info.name("tax", 0).map(|n| (n.formula.into_owned(), n.scope)), Some(("0.1".to_string(), None)), "the first of the workbook's");
    assert_eq!(info.name("TAX", 1).map(|n| (n.formula.into_owned(), n.scope)), Some(("0.2".to_string(), Some(1))), "the sheet's own");
    assert_eq!(info.name("Tax", usize::MAX).and_then(|n| n.scope), None, "the workbook's, whatever the sheet");
    assert!(info.name("_xlnm.Print_Area", 0).is_none(), "Excel's own names are not names to formulas");
    assert_eq!(info.name("Gone", 0).and_then(|n| n.scope), None, "a name of a sheet the workbook does not have is the workbook's");
    assert_eq!(info.name("Joined", 0).map(|n| n.formula.into_owned()).as_deref(), Some("CONCAT(\"a\",\"b\")"), "as the engine parses it");
    assert_eq!(crate::names(&b.book).count(), 5);

    b.enter(0, at("A1"), "=Tax*100", None);
    b.enter(1, at("A1"), "=Tax*100&Joined", None);
    b.recalc();
    assert_eq!((b.shows(0, "A1"), b.shows(1, "A1")), (Value::Number(10.0), Value::text("20ab")));
    // The names change in the workbook: the next calculation reads the new ones.
    b.book.defined_names_mut()[1].set_text("0.5");
    b.book.defined_names_mut().remove(2);
    b.recalc();
    assert_eq!((b.shows(0, "A1"), b.shows(1, "A1")), (Value::Number(50.0), Value::text("50ab")));
}

#[test]
fn tables_and_filters_are_read_from_the_workbook_as_they_are_now() {
    let mut book = two_sheets("Data");
    let ws = book.sheet_mut(1).expect("Data");
    // With a header row and a totals row.
    let mut stock = table("Stock", ("A1", "B5"), &["Item", "Count"]);
    stock.set_totals_row_count(1);
    ws.add_table(stock);
    // Without a header row: its first row is data.
    let mut bare = table("Bare", ("D1", "D3"), &["Size"]);
    bare.set_header_row_count(0);
    ws.add_table(bare);
    // A table without a range is not one formulas can use.
    ws.add_table(Table::new("Broken", ("A1", "A1")));
    ws.tables_mut()[2].set_area(((0, 0), (0, 0)));
    let mut b = Book::of(book);
    for (cell, input) in [("A1", "Item"), ("B1", "Count"), ("A2", "a"), ("B2", "1"), ("A3", "b"), ("B3", "2"), ("A4", "a"), ("B4", "4"), ("B5", "99")] {
        b.enter(1, at(cell), input, None);
    }
    for (cell, input) in [("D1", "10"), ("D2", "20"), ("D3", "30")] {
        b.enter(1, at(cell), input, None);
    }
    let info = b.info();
    let stock = info.table("stock").expect("the table");
    assert_eq!((stock.sheet, stock.index, stock.range, stock.header_row, stock.totals_row, stock.columns), (1, 0, range("A1:B5"), true, true, 2));
    assert_eq!(stock.data_range(), Some(range("A2:B4")));
    assert_eq!(BookInfo::table_column(&info, &stock, "COUNT"), Some(1));
    assert_eq!(BookInfo::table_column(&info, &stock, "Price"), None);
    assert_eq!(info.table_at(1, at("B5")).map(|t| t.index), Some(0));
    assert_eq!(info.table_at(1, at("D2")).map(|t| (t.index, t.header_row, t.data_range())), Some((1, false, Some(range("D1:D3")))));
    assert!(info.table("Broken").is_none() && info.table_at(0, at("A1")).is_none());
    assert!(info.in_table(1, at("A3")) && !info.in_table(1, at("C3")) && !info.in_table(0, at("A3")));

    b.enter(0, at("A1"), "=SUM(Stock[Count])&\"/\"&SUM(Bare)&\"/\"&Stock[[#Totals],[Count]]", None);
    b.enter(0, at("A2"), "=SUBTOTAL(9,Data!B2:B4)&\"/\"&SUBTOTAL(109,Data!B2:B4)", None);
    b.recalc();
    assert_eq!(b.shows(0, "A1"), Value::text("7/60/99"));
    assert_eq!(b.shows(0, "A2"), Value::text("7/7"));

    // A row hidden by hand, then the table filters: the same hidden row is a filtered one. The
    // table is renamed and gets a column: nobody is told.
    let ws = b.book.sheet_mut(1).expect("Data");
    ws.row_dimension_mut(3).set_hidden(true);
    assert!(!b.info().row_filtered(1, 2) && b.info().row_hidden(1, 2));
    b.recalc();
    assert_eq!(b.shows(0, "A2"), Value::text("7/5"), "109 leaves out a row hidden by hand, 9 does not");
    let ws = b.book.sheet_mut(1).expect("Data");
    ws.tables_mut()[0].auto_filter_mut().add_filter_column(filtering(0));
    ws.tables_mut()[0].set_display_name("Goods");
    assert!(b.info().row_filtered(1, 2));
    assert!(!b.info().row_filtered(1, 4), "the totals row is not a row the table filters");
    b.recalc();
    assert_eq!(b.shows(0, "A2"), Value::text("5/5"), "9 leaves out a filtered row");
    assert_eq!(b.shows(0, "A1"), Value::Error(CellError::Ref), "the table has another name");
    b.enter(0, at("A1"), "=SUM(Goods[Count])", None);
    b.recalc();
    assert_eq!(b.shows(0, "A1"), Value::Number(7.0));
}

#[test]
fn the_filter_and_the_merged_cells_of_a_sheet() {
    let mut book = two_sheets("Data");
    let ws = book.sheet_mut(0).expect("Sheet1");
    ws.set_auto_filter("A1:B4");
    ws.row_dimension_mut(3).set_hidden(true);
    ws.row_dimension_mut(9).set_hidden(true);
    ws.add_merge_cells("D1:E2");
    ws.add_merge_cells("$G$5");
    let mut b = Book::of(book);
    let info = b.info();
    assert!(!info.row_filtered(0, 2), "a filter that filters by nothing hides no row");
    assert_eq!(crate::merges(&b.book.sheet_collection()[0]).collect::<Vec<_>>(), [range("D1:E2"), range("G5:G5")]);
    assert!(info.merged_in(0, range("E2:F3")) && !info.merged_in(0, range("F1:F9")) && !info.merged_in(1, range("D1:E2")));
    if let Some(f) = b.book.sheet_mut(0).expect("Sheet1").auto_filter_mut() {
        f.add_filter_column(filtering(1));
    }
    let info = b.info();
    assert!(info.row_filtered(0, 2), "a hidden row below the headings of a filter that filters");
    assert!(!info.row_filtered(0, 8), "a hidden row outside the filter was hidden by hand");
    assert!(!info.row_filtered(0, 1), "a row that is not hidden is not filtered");
    assert!(!info.row_filtered(0, 0), "the headings");
    // An array spills beside the merged cells and not over them.
    b.enter(0, at("C1"), "=SEQUENCE(1,2)", None);
    b.enter(0, at("C4"), "=SEQUENCE(1,2)", None);
    b.recalc();
    assert_eq!((b.shows(0, "C1"), b.shows(0, "D4")), (Value::Error(CellError::Spill), Value::Number(2.0)));
}

#[test]
fn values_go_into_the_cells_and_come_back() {
    let mut b = Book::of(umya_spreadsheet::new_file());
    // The results of a calculation are in the cells of the workbook.
    b.enter(0, at("A1"), "2", None);
    b.enter(0, at("A2"), "=A1*2", None);
    b.enter(0, at("A3"), "=A1&\"\"", None);
    b.enter(0, at("A4"), "=A1>1", None);
    b.enter(0, at("A5"), "=1/0", None);
    b.enter(0, at("A6"), "=\"\"", None);
    // Errors a workbook cannot hold: the cell has what they are saved as.
    b.enter(0, at("B1"), "=B2", None);
    b.enter(0, at("B2"), "=B1", None);
    b.enter(0, at("C1"), "=SEQUENCE(2)", None);
    b.enter(0, at("C2"), "x", None);
    let calc = b.recalc();
    let raw = |b: &Book, cell: &str| b.book.sheet_collection()[0].cell(coord(at(cell))).map(|c| c.raw_value().clone());
    assert!(matches!(raw(&b, "A2"), Some(CellRawValue::Numeric(n)) if n == 4.0));
    assert!(matches!(raw(&b, "A3"), Some(CellRawValue::String(s)) if &*s == "2"));
    assert!(matches!(raw(&b, "A4"), Some(CellRawValue::Bool(true))));
    assert!(matches!(raw(&b, "A5"), Some(CellRawValue::Error(e)) if e.to_string() == "#DIV/0!"));
    assert_eq!(b.shows(0, "A6"), Value::text(""), "the empty text of a formula is a result");
    assert!(matches!(raw(&b, "B1"), Some(CellRawValue::Numeric(n)) if n == 0.0), "a circular reference is saved as 0");
    assert_eq!(b.shows(0, "B1"), Value::Error(CellError::Circ));
    assert!(calc.circular.contains(&(0, at("B1"))));
    assert!(matches!(raw(&b, "C1"), Some(CellRawValue::Error(e)) if e.to_string() == "#VALUE!"), "#SPILL! is saved as #VALUE!");
    assert_eq!(b.shows(0, "C1"), Value::Error(CellError::Spill));
    assert_eq!(b.errors.get(0, at("C1")), Some(CellError::Spill));
    // What was in the way goes: the error is forgotten and the array is beside the workbook.
    b.enter(0, at("C2"), "", None);
    let mut calc = Calc::new();
    calc.rebuild(&b.view());
    calc.cells_changed(&mut b.grid(), &[(0, at("C2"))]);
    assert_eq!((b.shows(0, "C1"), b.shows(0, "C2")), (Value::Number(1.0), Value::Number(2.0)));
    assert_eq!(b.errors.get(0, at("C1")), None);
    assert!(raw(&b, "C2").is_none_or(|v| v.is_empty()), "a spilled value is not in the cell");
    assert_eq!(b.sheets[0].spill_anchor(at("C2")), Some(at("C1")));
    assert_eq!(BookRead::used_range(&b.view(), 0), Some(range("A1:C6")));

    // A cell with only a format is not a stored cell; a formula without a parsed formula is a
    // constant, its saved value.
    let ws = b.book.sheet_mut(0).expect("Sheet1");
    ws.style_mut("H9").numbering_format_mut().set_format_code("0.00");
    ws.cell_mut("E1").set_formula("A1*100").set_formula_result_number(7.0);
    let mut seen = Vec::new();
    BookRead::walk(&b.view(), 0, range("D1:H9"), &mut |c, v| {
        seen.push((c, v.value.clone(), v.formula.is_some()));
        true
    });
    assert_eq!(seen, [(at("E1"), Value::Number(7.0), false)]);
    assert_eq!(BookRead::used_range(&b.view(), 0), Some(range("A1:E6")));
    b.recalc();
    assert_eq!(b.shows(0, "E1"), Value::Number(7.0));

    // Rich text of the same text stays rich text.
    let ws = b.book.sheet_mut(0).expect("Sheet1");
    let mut rich = umya_spreadsheet::RichText::default();
    rich.set_text("same");
    ws.cell_mut("F1").set_rich_text(rich);
    let cell = ws.cell_mut("F1");
    assert_eq!(value_of(cell, None), Value::text("same"));
    set_raw(cell, &Value::text("same"));
    assert!(matches!(cell.raw_value(), CellRawValue::RichText(_)));
    set_raw(cell, &Value::text("other"));
    assert!(matches!(cell.raw_value(), CellRawValue::String(s) if &**s == "other"));
}

#[test]
fn a_formula_on_the_side_reads_the_workbook_and_writes_nothing() {
    let mut b = Book::of(two_sheets("Data"));
    b.enter(0, at("A1"), "=SEQUENCE(3)", None);
    b.enter(1, at("B2"), "5", None);
    b.recalc();
    let calc = Calc::new();
    let view = b.view();
    assert_eq!(calc.evaluate(&view, 1, at("C1"), "=SUM(Sheet1!A1#)+B2+ROWS(Sheet1!A1#)"), Value::Number(14.0));
    assert_eq!(calc.evaluate(&view, 0, at("C1"), "=SHEETS()&CELL(\"format\",A1)"), Value::text("2G"));
    assert_eq!(b.book.sheet_collection()[0].cell("C1").map(|c| c.raw_value().is_empty()), None, "nothing was stored");
}

#[test]
fn a_formula_the_workbook_rewrites_keeps_its_area() {
    let mut b = Book::of(umya_spreadsheet::new_file());
    b.enter(0, at("A1"), "1", None);
    b.enter(0, at("B1"), "=A1:A2*2", Some(range("B1:B2")));
    // A sheet is renamed: the workbook rewrites the text and the parsed formula together.
    b.book.rewrite_formulas(&mut |_, e| Some(e.clone()));
    let cell = b.book.sheet_collection()[0].cell("B1").expect("B1");
    let f = parsed(cell).expect("the parsed formula");
    assert_eq!((f.text.as_str(), f.array), ("A1:A2*2", Some(range("B1:B2"))));
    b.recalc();
    assert_eq!((b.shows(0, "B1"), b.shows(0, "B2")), (Value::Number(2.0), Value::Number(0.0)));
}

/// The example of the README (1.3).
#[test]
fn a_host_keeps_the_spills_and_the_errors_beside_the_workbook() {
    let mut book = umya_spreadsheet::new_file();
    let mut sheets = vec![Spills::default(); book.sheet_count()];
    let mut errors = Errors::default();
    let ws = book.sheet_mut(0).expect("Sheet1");
    ws.cell_mut("A1").set_value_number(20);
    let f = Arc::new(Formula::new("=SEQUENCE(3)*A1"));
    ws.cell_mut("B1").cell_value_mut().set_formula_obj(file_formula(&f));

    let mut calc = Calc::new();
    calc.recalc_all(&mut Grid { book: &mut book, sheets: &mut sheets[..], errors: &mut errors });
    let view = GridRef { book: &book, sheets: &sheets[..], errors: &errors };
    assert_eq!(view.value(0, CellRef::new(2, 1)), Value::Number(60.0));
    assert_eq!(calc.evaluate(&view, 0, CellRef::new(0, 3), "=SUM(B1#)"), Value::Number(120.0));
    assert_eq!(book.sheet_collection()[0].cell("B1").map(|c| c.value().to_string()).as_deref(), Some("20"));
    assert!(book.sheet_collection()[0].cell("B3").is_none(), "a spilled value is not in the workbook");
}
