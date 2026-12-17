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
use crate::{Grid, GridRef, Info, Supports, coord, file_formula, load, parsed, save_formulas, set_raw, value_of};

/// A workbook as a host holds it: nothing is kept beside it.
struct Book {
    book: Workbook,
}

impl Book {
    fn of(book: Workbook) -> Book {
        Book { book }
    }

    fn view(&self) -> GridRef<'_> {
        GridRef(&self.book)
    }

    fn grid(&mut self) -> Grid<'_> {
        Grid(&mut self.book)
    }

    fn info(&self) -> Info<'_> {
        Info(&self.book)
    }

    /// Enters a formula (`=`), a number, a text, or nothing (the cell is emptied), as a host
    /// does: a formula is given its parsed formula.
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
        let font = book.font_metrics();
        let ws = book.sheet_mut(0).expect("Sheet1");
        let mut sales = table("Sales", ("O1", "R5"), SALES);
        sales.auto_filter_mut().add_filter_column(filtering(0));
        ws.add_table(sales);
        ws.add_merge_cells("U1:V2");
        ws.row_dimension_mut(3).set_hidden(true);
        ws.row_dimension_mut(8).set_hidden(true);
        ws.column_dimension_by_number_mut(2).set_hidden(true);
        ws.set_column_width(3, 13.57, font);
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

    fn furigana(&mut self, sheet: usize, at: CellRef, reading: &str, hiragana: bool) {
        let Ok(ws) = self.book.sheet_mut(sheet) else { return };
        let value = ws.cell_mut(coord(at)).cell_value_mut();
        let end = value.value().encode_utf16().count() as u32;
        value.set_phonetic_runs(&[(0, end, reading.to_string())], hiragana.then_some("Hiragana"));
    }
}

/// The cell of the story whose answer the adapter does not give from the workbook: the file of
/// the workbook (E17, on the first sheet).
const NOT_ANSWERED: &[&str] = &["E17"];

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
    assert_eq!(cell(0, 0, "N1"), Value::Number(3.3), "the precision the cell shows, as the workbook says");
    assert_eq!(cell(0, 0, "E17"), Value::text(""), "no file");
    assert_eq!(cell(0, 0, "E20"), Value::text("トウキョウひがしきょうpear"), "the furigana of each cell");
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
    assert!(matches!(raw(&b, "B1").map(|v| v.saved().into_owned()), Some(CellRawValue::Numeric(n)) if n == 0.0), "a circular reference is saved as 0");
    assert_eq!(b.shows(0, "B1"), Value::Error(CellError::Circ));
    assert!(calc.circular.contains(&(0, at("B1"))));
    assert!(matches!(raw(&b, "C1").map(|v| v.saved().into_owned()), Some(CellRawValue::Error(e)) if e.to_string() == "#VALUE!"), "#SPILL! is saved as #VALUE!");
    assert_eq!(b.shows(0, "C1"), Value::Error(CellError::Spill));
    assert_eq!(raw(&b, "C1").and_then(|v| v.calc_error()), Some(CellError::Spill), "the cell holds the error itself");
    // What was in the way goes: the error is gone and the array is with its sheet.
    b.enter(0, at("C2"), "", None);
    let mut calc = Calc::new();
    calc.rebuild(&b.view());
    calc.cells_changed(&mut b.grid(), &[(0, at("C2"))]);
    assert_eq!((b.shows(0, "C1"), b.shows(0, "C2")), (Value::Number(1.0), Value::Number(2.0)));
    assert!(raw(&b, "C2").is_none_or(|v| v.is_empty()), "a spilled value is not in the cell");
    assert_eq!(b.book.sheet_collection()[0].spills().anchor_of(at("C2")), Some(at("C1")));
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
    assert_eq!(value_of(cell), Value::text("same"));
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
fn a_host_calculates_the_workbook_it_holds() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).expect("Sheet1");
    ws.cell_mut("A1").set_value_number(20);
    let f = Arc::new(Formula::new("=SEQUENCE(3)*A1"));
    ws.cell_mut("B1").cell_value_mut().set_formula_obj(file_formula(&f));

    let mut calc = Calc::new();
    calc.recalc_all(&mut Grid(&mut book));
    let view = GridRef(&book);
    assert_eq!(view.value(0, CellRef::new(2, 1)), Value::Number(60.0));
    assert_eq!(calc.evaluate(&view, 0, CellRef::new(0, 3), "=SUM(B1#)"), Value::Number(120.0));
    assert_eq!(book.sheet_collection()[0].cell("B1").map(|c| c.value().to_string()).as_deref(), Some("20"));
    assert!(book.sheet_collection()[0].cell("B3").is_none(), "a spilled value is not in a cell");
    assert_eq!(book.sheet_collection()[0].spills().value(CellRef::new(2, 1)), Some(&Value::Number(60.0)));
}

const FUNCTIONS: gridcraft_xlsx_formulas::FunctionInfo = gridcraft_xlsx_formulas::FunctionInfo {
    is_builtin: gridcraft_calc::is_known_function,
    is_scalar_arg: |_, _| true,
};

/// Writes the workbook as a host does and reads it again, the engine's once more.
fn saved_and_read(b: &mut Book) -> (Workbook, Book) {
    save_formulas(&mut b.book, FUNCTIONS, &mut gridcraft_xlsx_formulas::Names::default());
    let mut bytes = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&b.book, &mut bytes).expect("written");
    let read = || umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(&bytes[..])).expect("read");
    let mut again = Book::of(read());
    let fresh = load(&mut again.book, &mut gridcraft_model::Shapes::default(), &Supports::ENGINE, FUNCTIONS);
    assert!(fresh.is_empty(), "every formula was saved with its value");
    (read(), again)
}

#[test]
fn a_spill_is_saved_as_cells_and_read_back() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).expect("Sheet1");
    // The row and a cell the array spills into have formats: the written cells have them.
    ws.row_dimension_mut(2).style_mut().numbering_format_mut().set_format_code("0.0");
    ws.style_mut("B3").numbering_format_mut().set_format_code("0.00");
    let mut b = Book::of(book);
    b.enter(0, at("A1"), "10", None);
    b.enter(0, at("B1"), "=SEQUENCE(3,2)*A1", None);
    b.enter(0, at("E1"), "=SEQUENCE(2)", None);
    b.enter(0, at("E2"), "x", None);
    b.enter(0, at("G1"), "=A1:A2+1", Some(range("G1:G2")));
    b.recalc();
    assert!(b.book.sheet_collection()[0].cell("C2").is_none(), "the workbook has no cell for a spilled value");
    assert_eq!(b.book.sheet_collection()[0].calculate_worksheet_dimension(), "A1:G3");

    let (file, again) = saved_and_read(&mut b);
    // The workbook is as it was: writing took nothing out of it and put nothing in.
    assert!(b.book.sheet_collection()[0].cell("C2").is_none());
    assert_eq!(b.shows(0, "C3"), Value::Number(60.0));
    // The file: the first cell is a dynamic array formula with its range, the others are cells.
    let ws = &file.sheet_collection()[0];
    let first = ws.cell("B1").and_then(|c| c.formula_obj()).expect("B1");
    assert_eq!((first.text(), first.reference(), first.dynamic_array()), ("_xlfn.SEQUENCE(3,2)*A1", "B1:C3", true));
    assert_eq!(ws.cell("B1").map(|c| c.value().to_string()).as_deref(), Some("10"));
    assert_eq!(ws.cell("C3").map(|c| (c.value().to_string(), c.is_formula())), Some(("60".to_string(), false)));
    assert_eq!(ws.cell("C2").map(|c| c.style().numbering_format().map(|f| f.format_code().to_string())), Some(Some("0.0".to_string())), "the format of the row");
    assert_eq!(ws.cell("B3").map(|c| (c.value().to_string(), c.style().numbering_format().map(|f| f.format_code().to_string()))), Some(("50".to_string(), Some("0.00".to_string()))));
    assert!(ws.spills().is_empty(), "a file read has its spilled values in the cells");
    // #SPILL! is in the file as #VALUE!, and the array formula entered as one has its range.
    assert_eq!(ws.cell("E1").map(|c| (c.value().to_string(), c.data_type().to_string())), Some(("#VALUE!".to_string(), "e".to_string())));
    assert_eq!(ws.cell("E2").map(|c| c.value().to_string()).as_deref(), Some("x"));
    let array = ws.cell("G1").and_then(|c| c.formula_obj()).expect("G1");
    assert_eq!((array.reference(), array.dynamic_array()), ("G1:G2", false));
    assert_eq!(ws.cell("G2").map(|c| c.value().to_string()).as_deref(), Some("1"));
    // Made the engine's again: the spilled values are with the sheet, and the cells hold nothing.
    let ws = &again.book.sheet_collection()[0];
    assert_eq!(ws.spills().area(at("B1")), Some(range("B1:C3")));
    assert_eq!(ws.spills().area(at("G1")), Some(range("G1:G2")));
    assert_eq!(ws.spills().value(at("C3")), Some(&Value::Number(60.0)));
    assert!(ws.cell("C3").is_none());
    assert!(["B3", "G2"].iter().all(|c| ws.cell(*c).is_some_and(|c| c.raw_value().is_empty())), "a cell with a format stays, empty");
    assert_eq!(again.shows(0, "C3"), Value::Number(60.0));
    assert_eq!(again.shows(0, "E1"), Value::Error(CellError::Value), "what the file had for #SPILL!, until it is calculated");
    let mut again = again;
    again.recalc();
    assert_eq!((again.shows(0, "E1"), again.shows(0, "B3"), again.shows(0, "G2")), (Value::Error(CellError::Spill), Value::Number(50.0), Value::Number(1.0)));
    // And written again, it is the same file.
    let (twice, _) = saved_and_read(&mut again);
    let cells = |book: &Workbook| -> Vec<(String, String, String)> {
        book.sheet_collection()[0].cells().map(|(col, row, c)| (format!("{col},{row}"), c.value().to_string(), c.formula().to_string())).collect()
    };
    assert_eq!(cells(&file), cells(&twice));
}

#[test]
fn a_workbook_only_read_and_saved_keeps_its_spilled_cells() {
    let mut b = Book::of(umya_spreadsheet::new_file());
    b.enter(0, at("A1"), "=SEQUENCE(2,2)", None);
    b.recalc();
    let (file, _) = saved_and_read(&mut b);
    // Not made the engine's: the cells are the file's, and are written as they are.
    let mut bytes = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&file, &mut bytes).expect("written");
    let again = umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(&bytes[..])).expect("read");
    let ws = &again.sheet_collection()[0];
    assert_eq!(["A1", "B1", "A2", "B2"].map(|c| ws.value(c)), ["1", "2", "3", "4"]);
    assert_eq!(ws.cell("A1").and_then(|c| c.formula_obj()).map(|f| (f.reference().to_string(), f.dynamic_array())), Some(("A1:B2".to_string(), true)));
}

#[test]
fn how_the_workbook_is_calculated_is_the_workbooks() {
    use umya_spreadsheet::CalculateModeValues;
    let mut b = Book::of(umya_spreadsheet::new_file());
    b.book.sheet_mut(0).expect("Sheet1").style_mut("B1").numbering_format_mut().set_format_code("0.0");
    b.enter(0, at("A1"), "1", None);
    b.enter(0, at("B1"), "=A1/3", None);
    b.enter(0, at("C1"), "=B1*3", None);
    let mut calc = b.recalc();
    assert_eq!(b.shows(0, "C1"), Value::Number(1.0));
    // Manual: a formula is worked out when it is entered, and what reads a changed cell waits.
    b.book.calculation_properties_mut().set_calc_mode(CalculateModeValues::Manual).set_full_precision(false);
    assert_eq!(b.info().calc_settings().mode, gridcraft_model::CalcMode::Manual);
    assert!(b.info().calc_settings().precision_as_displayed);
    b.enter(0, at("A1"), "2", None);
    b.enter(0, at("D1"), "=A1*100", None);
    calc.cells_changed(&mut b.grid(), &[(0, at("A1")), (0, at("D1"))]);
    assert_eq!((b.shows(0, "B1"), b.shows(0, "D1")), (Value::Number(1.0 / 3.0), Value::Number(200.0)));
    // Asked to calculate: the cells changed since, with the precision the cells show.
    calc.calculate_changed(&mut b.grid(), &[(0, at("A1")), (0, at("D1"))]);
    assert_eq!((b.shows(0, "B1"), b.shows(0, "C1")), (Value::Number(0.7), Value::Number(0.7 * 3.0)));
    // Saved and read again, the workbook is calculated the same way.
    let (_, mut again) = saved_and_read(&mut b);
    let settings = again.info().calc_settings();
    assert_eq!((settings.mode, settings.precision_as_displayed), (gridcraft_model::CalcMode::Manual, true));
    let mut calc = Calc::new();
    calc.rebuild(&again.view());
    again.enter(0, at("A1"), "4", None);
    calc.cells_changed(&mut again.grid(), &[(0, at("A1"))]);
    assert_eq!(again.shows(0, "B1"), Value::Number(0.7), "manual");
    calc.recalc_all(&mut again.grid());
    assert_eq!(again.shows(0, "B1"), Value::Number(1.3));
}

#[test]
fn what_is_spilled_moves_with_the_rows() {
    use umya_spreadsheet::helper::rewrite::LineEdit;
    let mut b = Book::of(umya_spreadsheet::new_file());
    b.enter(0, at("B2"), "=SEQUENCE(2,2)", None);
    b.enter(0, at("E5"), "=SEQUENCE(3)", None);
    b.enter(0, at("G1"), "=1/0+SEQUENCE(2)", None);
    b.enter(0, at("G2"), "x", None);
    b.recalc();
    assert_eq!(b.shows(0, "G1"), Value::Error(CellError::Spill));
    // A row above the first array, and inside the second.
    assert!(b.book.edit_lines("Sheet1", &LineEdit::insert_rows(6, 1)).is_ok());
    assert!(b.book.edit_lines("Sheet1", &LineEdit::insert_rows(1, 2)).is_ok());
    let ws = &b.book.sheet_collection()[0];
    assert_eq!(ws.spills().area(at("B4")), Some(range("B4:C5")), "moved as one piece");
    assert_eq!(ws.spills().value(at("C5")), Some(&Value::Number(4.0)));
    assert_eq!(ws.spills().areas().len(), 1, "an array the rows cut through is laid out again");
    assert_eq!(ws.spills().values().len(), 3);
    assert_eq!(b.shows(0, "G3"), Value::Error(CellError::Spill), "the error moved with its cell");
    b.recalc();
    assert_eq!((b.shows(0, "C5"), b.shows(0, "E9")), (Value::Number(4.0), Value::Number(3.0)));
    // The rows of an array removed: nothing of it is left.
    assert!(b.book.edit_lines("Sheet1", &LineEdit::remove_rows(4, 2)).is_ok());
    assert!(b.book.sheet_collection()[0].spills().value(at("C4")).is_none());
}

/// Gives the text of a cell of the first sheet furigana.
fn furigana(b: &mut Book, cell: &str, runs: &[(u32, u32, &str)], kind: Option<&str>) {
    let runs: Vec<(u32, u32, String)> = runs.iter().map(|(start, end, reading)| (*start, *end, reading.to_string())).collect();
    b.book.sheet_mut(0).expect("Sheet1").cell_mut(coord(at(cell))).cell_value_mut().set_phonetic_runs(&runs, kind);
}

#[test]
fn phonetic_is_answered_from_the_cell() {
    use umya_spreadsheet::{PhoneticProperties, PhoneticType};
    let mut b = Book::of(two_sheets("Data"));
    for (cell, input) in [("A1", "東京"), ("A2", "東京"), ("A3", "東京都に行く"), ("A4", "ひらがなｶﾞ"), ("A5", "12"), ("B1", "=A1"), ("B3", "=SEQUENCE(2)&\"あ\"")] {
        b.enter(0, at(cell), input, None);
    }
    b.enter(1, at("A1"), "かな", None);
    furigana(&mut b, "A1", &[(0, 2, "とうきょう")], None);
    furigana(&mut b, "A2", &[(0, 2, "ヒガシキョウ")], Some("Hiragana"));
    furigana(&mut b, "A3", &[(0, 3, "とうきょうと"), (4, 5, "い")], Some("halfwidthKatakana"));
    for (cell, formula) in [
        ("D1", "=PHONETIC(A1)"),
        ("D2", "=PHONETIC(A2)"),
        ("D3", "=PHONETIC(A3)"),
        ("D4", "=PHONETIC(A4)"),
        ("D5", "=PHONETIC(A5)&PHONETIC(A6)"),
        ("D6", "=PHONETIC(A1:A6)"),
        ("D7", "=PHONETIC(B1)&PHONETIC(B4)"),
        ("D8", "=PHONETIC(Data!A1)"),
    ] {
        b.enter(0, at(cell), formula, None);
    }
    b.recalc();
    let text = |s: &str| Value::text(s);
    assert_eq!(b.shows(0, "D1"), text("トウキョウ"), "the readings of the cell, in full-width katakana");
    assert_eq!(b.shows(0, "D2"), text("ひがしきょう"), "the same text, the cell's own reading and kind");
    assert_eq!(b.shows(0, "D3"), text("ﾄｳｷｮｳﾄﾆｲｸ"), "the text outside the readings stays");
    assert_eq!(b.shows(0, "D4"), text("ヒラガナガ"), "no furigana: the text, its kana as katakana");
    assert_eq!(b.shows(0, "D5"), text(""), "a number and a blank cell have none");
    assert_eq!(b.shows(0, "D6"), text("トウキョウひがしきょうﾄｳｷｮｳﾄﾆｲｸヒラガナガ"), "a block, one cell after the other");
    assert_eq!(b.shows(0, "D7"), text(""), "a formula and a spilled value give nothing, as in Excel 2021");
    assert_eq!(b.shows(0, "D8"), text("カナ"));
    assert_eq!(b.info().phonetic(0, at("A4")), None, "nothing is said about a cell without furigana");
    assert_eq!(b.info().phonetic(0, at("A1")).map(|p| p.spans.len()), Some(1));

    // Written and read again, the cells answer the same.
    let (_, mut again) = saved_and_read(&mut b);
    again.recalc();
    for cell in ["D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8"] {
        assert_eq!(again.shows(0, cell), b.shows(0, cell), "{cell} after saving");
    }

    // A text without settings of its own is shown as its sheet says.
    let mut hiragana = PhoneticProperties::default();
    hiragana.set_phonetic_type(PhoneticType::Hiragana);
    b.book.sheet_mut(1).expect("Data").set_phonetic_properties(Some(hiragana));
    b.enter(1, at("A2"), "カタカナ", None);
    b.enter(0, at("D9"), "=PHONETIC(Data!A2)&PHONETIC(A4)", None);
    b.recalc();
    assert_eq!(b.shows(0, "D9"), text("かたかなヒラガナガ"), "the other sheet says nothing");

    // The furigana are of the text they were given to: another text has none, and no table
    // is kept that could still answer for the old one.
    b.enter(0, at("A1"), "京都", None);
    b.recalc();
    assert_eq!(b.shows(0, "D1"), text("京都"));
    furigana(&mut b, "A1", &[(0, 2, "きょうと")], Some("noConversion"));
    b.recalc();
    assert_eq!(b.shows(0, "D1"), text("きょうと"));
}

/// A workbook Excel 2021 made (`Phonetics.Add`), its strings' `phoneticPr` taken out and its
/// sheet's set to Hiragana: PHONETIC answers as Excel 2021 does once it is calculated again.
#[test]
fn phonetic_is_as_excel_gives_it_for_a_file() {
    let file = umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(&include_bytes!("../../tests/test_files/phonetic_kinds.xlsx")[..])).expect("read");
    let mut b = Book::of(file);
    let _ = load(&mut b.book, &mut gridcraft_model::Shapes::default(), &Supports::ENGINE, FUNCTIONS);
    b.recalc();
    for (cell, excel, why) in [
        ("D1", "ひらがなが", "no readings: the text, its kana as the sheet says"),
        ("D2", "ﾄｳｷｮｳ", "readings without a phoneticPr: half-width katakana, not as the sheet says"),
        ("D3", "なごや", "readings with their own kind"),
        ("D5", "ｵｵｻｶ", "the first cell of merged cells"),
        ("D6", "", "a cell the merged cells cover"),
        ("D7", "ｵｵｻｶ", "the merged cells"),
        ("D8", "かたかな", "no readings, katakana as hiragana"),
        ("E1", "", "=\"ひらがな\""),
        ("E2", "", "=A2"),
        ("E3", "", "the anchor of a spill"),
        ("E4", "", "a value spilled"),
        ("E5", "", "values spilled and a blank cell"),
        ("E6", "ひらがながﾄｳｷｮｳなごやｵｵｻｶかたかな", "a block"),
    ] {
        assert_eq!(b.shows(0, cell), Value::text(excel), "{cell}: {why}");
    }
}

/// A value written over a cell with furigana, as Excel 2021 writes one (`Value`, `Formula`):
/// the readings go even for the same text, how they are shown stays from text to text and goes
/// for a number or a formula; a copy of the cell keeps them.
#[test]
fn written_values_drop_the_readings_as_in_excel() {
    let mut b = Book::of(umya_spreadsheet::new_file());
    for cell in ["A1", "A2", "A3", "A4"] {
        b.enter(0, at(cell), "東京", None);
        furigana(&mut b, cell, &[(0, 2, "とうきょう")], Some("Hiragana"));
    }
    let copy = b.book.sheet(0).expect("Sheet1").cell("A4").expect("A4").cell_value().furigana();
    b.enter(0, at("A1"), "東京", None);
    b.enter(0, at("A2"), "京都", None);
    b.enter(0, at("A3"), "5", None);
    b.enter(0, at("A3"), "カナ", None);
    b.enter(0, at("A4"), "=\"東京\"", None);
    b.enter(0, at("A4"), "東京", None);
    b.book.sheet_mut(0).expect("Sheet1").cell_mut("A4").cell_value_mut().set_furigana(copy.as_ref());
    for (cell, formula) in [("D1", "=PHONETIC(A1)"), ("D2", "=PHONETIC(A2)"), ("D3", "=PHONETIC(A3)"), ("D4", "=PHONETIC(A4)")] {
        b.enter(0, at(cell), formula, None);
    }
    b.recalc();
    let value = |c: &str| b.book.sheet(0).expect("Sheet1").cell(c).expect("cell").cell_value().clone();
    assert_eq!(value("A1").phonetic_runs(), vec![], "the same text: no readings");
    assert_eq!(value("A1").phonetic_type().as_deref(), Some("Hiragana"), "the kind stays");
    assert_eq!(b.shows(0, "D1"), Value::text("東京"));
    assert_eq!(value("A2").phonetic_type().as_deref(), Some("Hiragana"), "another text keeps the kind");
    assert_eq!(value("A3").phonetic_type(), None, "a number in between: no kind");
    assert_eq!(b.shows(0, "D3"), Value::text("カナ"));
    assert_eq!(b.shows(0, "D4"), Value::text("とうきょう"), "the furigana copied with the text");
}

#[test]
fn phonetic_reads_merged_cells_as_the_cells_they_are() {
    let mut b = Book::of(umya_spreadsheet::new_file());
    b.enter(0, at("A1"), "大阪", None);
    b.enter(0, at("A3"), "名古屋", None);
    furigana(&mut b, "A1", &[(0, 2, "おおさか")], None);
    furigana(&mut b, "A3", &[(0, 3, "なごや")], None);
    b.book.sheet_mut(0).expect("Sheet1").add_merge_cells("A1:B2");
    b.enter(0, at("D1"), "=PHONETIC(A1:B3)", None);
    b.enter(0, at("D2"), "=PHONETIC(B2)", None);
    b.recalc();
    assert_eq!(b.shows(0, "D1"), Value::text("オオサカナゴヤ"), "the first cell of the merged cells holds the text");
    assert_eq!(b.shows(0, "D2"), Value::text(""), "the cells it covers hold nothing");
}

/// A workbook read from a file holds its loops as the 0 they were saved as: `Calc::find_loops`
/// tells of them from the graph, without calculating, as Excel does of a workbook it opens.
#[test]
fn loops_of_a_workbook_read_are_found_without_calculating() {
    let mut b = Book::of(umya_spreadsheet::new_file());
    b.enter(0, at("C3"), "=D3+1", None);
    b.enter(0, at("D3"), "=C3+1", None);
    b.enter(0, at("A9"), "=A9*2", None);
    b.enter(0, at("E1"), "=SUM(C3:D3)", None);
    b.enter(0, at("F1"), "=E1+1", None);
    for cell in ["C3", "D3", "A9", "E1", "F1"] {
        set_raw(b.book.sheet_mut(0).expect("Sheet1").cell_mut(coord(at(cell))), &Value::Number(0.0));
    }
    let mut calc = Calc::new();
    calc.rebuild(&b.view());
    assert!(calc.circular.is_empty(), "a file holds no #CIRC!");
    // Too much to look at: given up, the list as it was.
    assert!(!calc.find_loops(&b.view(), 1));
    assert!(calc.circular.is_empty());
    assert!(calc.find_loops(&b.view(), 1000));
    // A cell of each loop, not those that only read one (E1, F1).
    assert_eq!(calc.circular, vec![(0, at("C3")), (0, at("A9"))]);
    assert_eq!(b.shows(0, "C3"), Value::Number(0.0), "nothing is calculated");
    // With iterative calculation, none.
    b.book.calculation_properties_mut().set_iterate(true);
    assert!(calc.find_loops(&b.view(), 1000));
    assert!(calc.circular.is_empty());
}

/// The legacy reading of a column of formulas filled down: those of one shape that stay as they
/// were read are not analysed again, yet each formula is read as it is where it is.
#[test]
fn legacy_formulas_of_one_shape_are_read_each_where_it_is() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).expect("Sheet1");
    // The header row of the table a formula is in: one cell in a table of one column.
    ws.add_table(table("Costs", ("E1", "E2"), &["Heading"]));
    ws.add_table(table("Sales", ("F6", "G9"), &["Amount", "Heading"]));
    for (cell, text) in [("E1", "Heading"), ("F6", "Amount"), ("G6", "Heading")] {
        ws.cell_mut(cell).set_value_string(text);
    }
    for cell in ["E2", "G7", "G8", "G9"] {
        ws.cell_mut(cell).set_formula("[#Headers]");
    }
    for row in 1..=6 {
        ws.cell_mut(format!("A{row}")).set_value_number(row);
        // A range where one value is wanted: `@` each time.
        ws.cell_mut(format!("B{row}")).set_formula(format!("A{row}:A{}*2", row + 2));
        // Summed: stays.
        ws.cell_mut(format!("C{row}")).set_formula(format!("SUM(A{row}:A{})", row + 2));
    }
    let mut b = Book::of(book);
    let mut shapes = gridcraft_model::Shapes::default();
    load(&mut b.book, &mut shapes, &Supports::ENGINE, FUNCTIONS);
    let text = |cell: &str| parsed(b.book.sheet_collection()[0].cell(cell).expect("a cell")).map(|f| f.text.clone()).expect("parsed");
    for row in 1..=6 {
        assert_eq!(text(&format!("B{row}")), format!("@A{row}:A{}*2", row + 2));
        assert_eq!(text(&format!("C{row}")), format!("SUM(A{row}:A{})", row + 2));
    }
    // One tree for the four, but a reading for each table.
    assert_eq!(text("E2"), "[#Headers]");
    for cell in ["G7", "G8", "G9"] {
        assert_eq!(text(cell), "@[#Headers]", "{cell}");
    }

    // One tree for the sheets, but a name of each sheet's own.
    let mut book = two_sheets("Data");
    book.set_defined_names(vec![name("Area", Some(0), "Sheet1!$A$1"), name("Area", Some(1), "Data!$A$1:$A$3")]);
    for si in 0..2 {
        book.sheet_mut(si).expect("a sheet").cell_mut("D1").set_formula("Area*2");
    }
    let mut b = Book::of(book);
    load(&mut b.book, &mut shapes, &Supports::ENGINE, FUNCTIONS);
    let text = |si: usize| parsed(b.book.sheet_collection()[si].cell("D1").expect("a cell")).map(|f| f.text.clone()).expect("parsed");
    assert_eq!((text(0), text(1)), ("Area*2".to_string(), "@Area*2".to_string()));
}

/// A column filled down is parsed once: the other rows are given the tree of the first, and
/// each is the formula that parsing its own text gives.
#[test]
fn formulas_filled_are_parsed_once_and_are_what_their_texts_say() {
    let mut book = two_sheets("Data");
    book.set_defined_names(vec![name("Rate", None, "Data!$A$1")]);
    let ws = book.sheet_mut(0).expect("Sheet1");
    let columns: [(&str, fn(u32) -> String); 9] = [
        ("B", |r| format!("A{r}*2")),
        ("C", |r| format!("SUM(A$1:A{r})")),
        // Not as the printer writes it: each is printed.
        ("D", |r| format!("IF( A{r} > 3 , B{r}, \"A1\" )")),
        ("E", |r| format!("_xlfn.XLOOKUP(A{r},Data!$A:$A,Data!$B:$B)")),
        ("F", |r| format!("A{}+$B{r}+Rate", r + 1)),
        // Not filled: another text in each row.
        ("G", |r| format!("A{r}+{r}")),
        // Read as written, a tree for each (no key): rows, a table, a `LET`.
        ("H", |r| format!("SUM({}:{})", r + 20, r + 20)),
        ("I", |r| format!("SUM(Costs[Heading])+A{r}")),
        ("J", |r| format!("_xlfn.LET(_xlpm.x,A{r},_xlpm.x*2)")),
    ];
    ws.add_table(table("Costs", ("L1", "L2"), &["Heading"]));
    for row in 1..=8u32 {
        ws.cell_mut(format!("A{row}")).set_value_number(row);
        for (col, text) in columns {
            ws.cell_mut(format!("{col}{row}")).set_formula(text(row));
        }
    }
    // The same texts on another sheet, and one filled across.
    let data = book.sheet_mut(1).expect("Data");
    for row in 3..=6u32 {
        data.cell_mut(format!("C{row}")).set_formula(format!("B{row}*2"));
    }
    for col in ["B", "C", "D"] {
        data.cell_mut(format!("{col}9")).set_formula(format!("SUM({col}3:{col}6)"));
    }

    // What reading each cell alone gives.
    let alone = |book: &Workbook| -> Vec<Option<Formula>> {
        let mut read = Vec::new();
        for ws in book.sheet_collection() {
            for (col, row, c) in ws.cells() {
                let at = CellRef::new(row - 1, col - 1);
                read.push(crate::read_formula(c, at).map(|(f, _)| f));
            }
        }
        read
    };
    let before = alone(&book);
    let mut b = Book::of(book);
    let mut shapes = gridcraft_model::Shapes::default();
    load(&mut b.book, &mut shapes, &Supports::ENGINE, FUNCTIONS);
    let after: Vec<Option<Formula>> = b.book.sheet_collection().iter().flat_map(|ws| ws.cells()).map(|(_, _, c)| parsed(c).cloned()).collect();
    assert_eq!(before.len(), after.len());
    assert!(before.iter().flatten().count() >= 8 * 9 + 7);
    for (alone, loaded) in before.iter().zip(&after) {
        assert_eq!(alone, loaded);
        assert_eq!(alone.as_ref().map(|f| &f.text), loaded.as_ref().map(|f| &f.text));
    }

    // One tree for a column filled, on both sheets.
    let tree = |si: usize, cell: &str| parsed(b.book.sheet_collection()[si].cell(cell).expect("a cell")).and_then(Formula::shared).expect("a tree").0;
    for col in ["B", "C", "D", "E", "F"] {
        for row in 2..=8 {
            assert!(Arc::ptr_eq(&tree(0, &format!("{col}1")), &tree(0, &format!("{col}{row}"))), "{col}{row}");
        }
    }
    assert!(Arc::ptr_eq(&tree(0, "B3"), &tree(1, "C3")));
    assert!(Arc::ptr_eq(&tree(1, "B9"), &tree(1, "D9")));
    assert!(!Arc::ptr_eq(&tree(0, "G1"), &tree(0, "G2")));
}

/// A formula with a name the workbook does not have is left to the file when the file has a
/// value for it, and calculated when it has none (Excel gives #NAME?, ISERR of it TRUE); one
/// calling a function the engine does not know stays the file's either way.
#[test]
fn a_formula_with_a_missing_name_and_no_value_is_calculated() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).expect("Sheet1");
    ws.cell_mut("A1").set_formula("ISERR(undefinedname)");
    ws.cell_mut("A2").set_formula("undefinedname");
    ws.cell_mut("A3").set_formula("ISERR(undefinedname)");
    ws.cell_mut("A3").set_formula_result_default("FALSE");
    ws.cell_mut("A4").set_formula("NOSUCHFUNCTION(1)");
    let mut b = Book::of(book);
    let fresh = load(&mut b.book, &mut gridcraft_model::Shapes::default(), &Supports::ENGINE, FUNCTIONS);
    let cell = |c: &str| parsed(b.book.sheet_collection()[0].cell(c).expect("a cell")).is_some();
    assert!(cell("A1") && cell("A2"));
    assert!(!cell("A3"), "the file has a value for it");
    assert!(!cell("A4"), "a function the engine does not know");
    assert_eq!(fresh.len(), 2);
}
