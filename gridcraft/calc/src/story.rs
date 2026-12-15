//! The story the engine is checked with over cells it does not hold itself: a full calculation
//! and then edits calculated one batch at a time, on a workbook that has everything the engine
//! asks a book for. It runs on any book that implements [`Edit`]; the model's own `Workbook` is
//! the one the others are compared with. The engine's tests run it on a book of their own
//! (`book_tests.rs`), and a crate that implements the book traits for another workbook runs it
//! on that one (feature `story`).

use std::sync::Arc;

use gridcraft_core::{CellRef, RangeRef, Value};
use gridcraft_model::{
    Cell, DefinedName, FilterCriterion, Formula, NumFmt, PhoneticProps, PhoneticRun,
    PhoneticString, Sheet, StyleId, Table, TableColumn, Workbook,
};

use crate::book::{BookRead, BookWrite};
use crate::{Calc, Key};

/// The table of the story, as the model has it. The engine reads its range, its header and
/// totals rows and its columns.
fn sales(
    name: &str,
    range: RangeRef,
    columns: &[&str],
    filter: Vec<(u32, FilterCriterion)>,
) -> Table {
    let column = |name: &&str| TableColumn {
        name: name.to_string(),
    };
    Table {
        name: name.to_string(),
        range,
        header_row: true,
        totals_row: false,
        columns: columns.iter().map(column).collect(),
        filter,
    }
}

/// What the story does to a book.
pub trait Edit: BookWrite + Sized {
    fn new_book() -> Self;
    /// A formula (`=`), a legacy array formula (`{=...}` over `array`), a number, text, or
    /// nothing (the cell is removed).
    fn put(&mut self, sheet: usize, at: CellRef, input: &str, array: Option<RangeRef>);
    /// Gives the text the cell holds furigana: `reading` for all of it, shown in hiragana when
    /// `hiragana`, else in full-width katakana.
    fn furigana(&mut self, sheet: usize, at: CellRef, reading: &str, hiragana: bool);
}

/// The columns of the table `Sales` (O1:R5 of the first sheet).
pub const SALES: &[&str] = &["Item", "Price", "Double", "Note"];
/// The file the workbook says it was opened from.
pub const FILE: &str = "/books/budget.xlsx";

pub fn range(s: &str) -> RangeRef {
    RangeRef::parse(s).unwrap_or(RangeRef::cell(CellRef::new(0, 0)))
}

/// Two sheets, `Sheet1` and `Data`, with what the story asks the book for: names of the
/// workbook and of a sheet, a filtered table, merged cells, a row the filter hides and one
/// hidden by hand, a hidden and a wide column, formats, a protected sheet with a hidden formula,
/// precision as displayed and a file name. A book of another kind sets up the same in its
/// `new_book`.
fn two_sheets() -> Workbook {
    let mut book = Workbook::new();
    book.sheets.push(Arc::new(Sheet::new("Data")));
    let name = |name: &str, scope, formula: &str| DefinedName {
        name: name.into(),
        scope,
        formula: formula.into(),
        comment: String::new(),
        hidden: false,
    };
    book.names = vec![
        name("Rate", None, "0.5"),
        name("First", None, "$A$1"),
        name("Top", Some(1), "$A$2"),
    ];
    book.calc.precision_as_displayed = true;
    book.source_path = Some(FILE.into());
    let format = |book: &mut Workbook, code: &str| {
        book.styles
            .derive(StyleId::DEFAULT, |s| s.num_fmt = NumFmt::new(code))
    };
    let (fixed, date, tenths) = (
        format(&mut book, "0.00"),
        format(&mut book, "yyyy/mm/dd"),
        format(&mut book, "0.0"),
    );
    let unlocked = book
        .styles
        .derive(StyleId::DEFAULT, |s| s.protection.locked = false);
    let concealed = book
        .styles
        .derive(StyleId::DEFAULT, |s| s.protection.hidden = true);
    if let Some(sh) = book.sheet_mut(0) {
        let filter = vec![(
            0,
            FilterCriterion::Values {
                values: vec!["a".into()],
                blanks: false,
            },
        )];
        sh.tables
            .push(sales("Sales", range("O1:R5"), SALES, filter));
        sh.merges.push(range("U1:V2"));
        sh.rows.entry(2).or_default().hidden = true;
        sh.rows.entry(7).or_default().hidden = true;
        sh.cols.entry(1).or_default().hidden = true;
        sh.cols.entry(2).or_default().size = Some(100.0);
        for (c, style) in [
            ("A1", fixed),
            ("B1", date),
            ("N1", tenths),
            ("A2", unlocked),
        ] {
            sh.set_style(at(c), style);
        }
    }
    if let Some(sh) = book.sheet_mut(1) {
        sh.protection = Some(Default::default());
        sh.set_style(at("C1"), concealed);
    }
    book
}

impl Edit for Workbook {
    fn new_book() -> Self {
        two_sheets()
    }
    fn put(&mut self, sheet: usize, at: CellRef, input: &str, array: Option<RangeRef>) {
        let Some(sh) = self.sheet_mut(sheet) else {
            return;
        };
        // A cell keeps its format when its content is replaced.
        let style = sh.style_id(at);
        if input.is_empty() {
            sh.cells.remove(at);
        } else if input.starts_with('=') {
            sh.cells.set(
                at,
                Cell {
                    style,
                    ..Cell::formula(Formula {
                        array,
                        ..Formula::new(input)
                    })
                },
            );
        } else {
            sh.cells.set(
                at,
                Cell {
                    style,
                    ..Cell::value(
                        input
                            .parse()
                            .map_or_else(|_| Value::text(input), Value::Number),
                    )
                },
            );
        }
    }
    fn furigana(&mut self, sheet: usize, at: CellRef, reading: &str, hiragana: bool) {
        let Some(sh) = self.sheet_mut(sheet) else {
            return;
        };
        let Some(Value::Text(text)) = sh.cell(at).map(|c| c.value.clone()) else {
            return;
        };
        let runs = vec![PhoneticRun {
            start: 0,
            end: text.encode_utf16().count() as u32,
            text: reading.into(),
        }];
        // (With its phoneticPr, as Excel writes furigana.)
        let props = Some(PhoneticProps {
            kind: hiragana.then(|| "Hiragana".into()),
            ..PhoneticProps::default()
        });
        sh.phonetics.insert(
            at,
            PhoneticString {
                text: text.to_string(),
                runs,
                props,
            },
        );
    }
}

pub fn at(s: &str) -> CellRef {
    CellRef::parse(s).unwrap_or_default()
}

/// What every cell of both sheets' first rows and columns shows.
fn shown<B: BookRead>(book: &B) -> Vec<(usize, String, Value)> {
    let mut out = Vec::new();
    for sheet in 0..2 {
        for c in RangeRef::new(CellRef::new(0, 0), CellRef::new(24, 20)).iter() {
            let v = book.value(sheet, c);
            if !v.is_empty() {
                out.push((sheet, c.to_string(), v));
            }
        }
    }
    out
}

/// A full calculation and then edits calculated one batch at a time; what the book shows after
/// each, with the cells the engine says it changed and its other counts.
pub fn story<B: Edit>() -> Vec<(&'static str, Vec<(usize, String, Value)>, String)> {
    let mut book = B::new_book();
    let mut calc = Calc::new();
    calc.fixed_now = Some(46_000.0);
    let mut steps = Vec::new();
    let mut snap = |name: &'static str, book: &B, calc: &mut Calc| {
        let mut changes = calc.changes.replace(Vec::new()).unwrap_or_default();
        changes.sort_by_key(|(s, r)| (*s, r.start, r.end));
        changes.dedup();
        let mut circular = calc.circular.clone();
        circular.sort();
        steps.push((
            name,
            shown(book),
            format!("{changes:?} {circular:?} {}", calc.last_recalc_cells),
        ));
    };
    for r in 0..10u32 {
        book.put(
            0,
            CellRef::new(r, 0),
            &format!("{}", (r * 7) % 10 + 1),
            None,
        );
        book.put(0, CellRef::new(r, 1), &format!("{}", r + 1), None);
        book.put(
            0,
            CellRef::new(r, 2),
            ["pear", "apple", "fig"][r as usize % 3],
            None,
        );
        book.put(1, CellRef::new(r, 0), &format!("{}", r * 100), None);
    }
    let formulas = [
        // Read out of order: the first of a row-major pass needs the ones below and beside it.
        ("E1", "=E2+1"),
        ("E2", "=E3+J9"),
        ("E3", "=D1+Data!C1"),
        // Blocks: summed from the constants, read as arrays, and trimmed to the used range.
        ("D1", "=SUM(A1:B10)"),
        ("D2", "=SUMPRODUCT(A1:A10*B1:B10)"),
        ("D3", "=AVERAGE(A:A)+COUNTA(C:C)"),
        ("D4", "=COUNTIF(A1:B10,\">3\")"),
        ("D5", "=SUM(Data!A:A)+MAX(Data!1:1)"),
        ("D6", "=SUBTOTAL(9,D1:D5)"),
        (
            "D7",
            "=SUBTOTAL(9,D1:D6)&FORMULATEXT(D1)&ISFORMULA(D1)&ISFORMULA(A1)",
        ),
        ("D8", "=VLOOKUP(\"fig\",C1:D10,2,FALSE)+MATCH(10,B1:B10,0)"),
        // Spills, and formulas that read them.
        ("F1", "=SEQUENCE(4,2)"),
        ("H1", "=SUM(F1#)"),
        ("H2", "=G3*2+SUM(F1:G4)"),
        ("I1", "=SORT(A1:A10)"),
        ("H3", "=ROWS(I1#)+INDEX(I1#,3)"),
        ("H4", "=SUM(INDIRECT(\"F2:G3\"))"),
        // A spill with a value in its way, a formula that does not parse, a loop.
        ("J1", "=SEQUENCE(3)"),
        ("J9", "=SUM(J2:J3)"),
        ("K1", "=SUM("),
        ("L1", "=L2+1"),
        ("L2", "=L1+1"),
        // What is asked of the book. Names: of the workbook (its reference is on the sheet
        // that uses it), of another sheet, and one this sheet does not see.
        ("A17", "=Rate*P2"),
        ("A18", "=First"),
        ("A19", "=Data!Top"),
        ("A20", "=Top"),
        // The table: by name, by column, by its header, and from one of its own rows.
        ("B17", "=SUM(Sales[Price])"),
        ("B18", "=ROWS(Sales)&\"x\"&COLUMNS(sales)"),
        ("B19", "=Sales[[#Headers],[Price]]"),
        ("B20", "=SUM(Sales[[Price]:[Double]])"),
        ("Q2", "=[@Price]*2"),
        ("Q3", "=[@Price]*2"),
        ("Q4", "=[@Price]*2"),
        ("Q5", "=[@Price]*2"),
        // Row 3 is hidden by the table's filter, row 8 by hand.
        ("C17", "=SUBTOTAL(9,P2:P5)"),
        ("C18", "=SUBTOTAL(109,B1:B10)"),
        ("C19", "=SUBTOTAL(9,B1:B10)"),
        ("C20", "=AGGREGATE(9,5,B1:B10)"),
        // Formats, protection, widths, the sheets and the file.
        ("D17", "=CELL(\"format\",A1)"),
        ("D18", "=CELL(\"format\",B1)&CELL(\"format\",C1)"),
        ("D19", "=CELL(\"protect\",A2)&CELL(\"protect\",A3)"),
        (
            "D20",
            "=CELL(\"width\",B1)&\"/\"&CELL(\"width\",C1)&\"/\"&CELL(\"width\",D1)",
        ),
        ("E17", "=CELL(\"filename\",Data!A1)"),
        (
            "E18",
            "=IFERROR(FORMULATEXT(Data!C1),\"hidden\")&FORMULATEXT(D1)",
        ),
        ("E19", "=SHEETS()&SHEET(\"data\")&SHEET(Data!A1)"),
        // Two cells with the same text and furigana of their own, and a cell without.
        ("E20", "=PHONETIC(C21:C22)&PHONETIC(C1)"),
        // Precision as displayed: the format of N1 shows one decimal.
        ("N1", "=10/3"),
        ("N2", "=N1*3"),
        // Arrays that may not spill: from a cell of a table, and over merged cells.
        ("R2", "=SEQUENCE(2)"),
        ("T1", "=SEQUENCE(1,3)"),
    ];
    for (r, item) in ["Item", "a", "b", "c", "d"].into_iter().enumerate() {
        book.put(0, CellRef::new(r as u32, 14), item, None);
        book.put(
            0,
            CellRef::new(r as u32, 15),
            &if r == 0 {
                "Price".to_string()
            } else {
                format!("{}", r * 10)
            },
            None,
        );
    }
    book.put(0, at("Q1"), "Double", None);
    book.put(0, at("R1"), "Note", None);
    book.put(0, at("C21"), "東京", None);
    book.furigana(0, at("C21"), "とうきょう", false);
    book.put(0, at("C22"), "東京", None);
    book.furigana(0, at("C22"), "ヒガシキョウ", true);
    book.put(1, at("E1"), "=First", None);
    for (c, f) in formulas {
        book.put(0, at(c), f, None);
    }
    book.put(0, at("J2"), "50", None);
    book.put(
        0,
        at("M1"),
        "=A1:A3*2",
        Some(RangeRef::new(at("M1"), at("M4"))),
    );
    book.put(1, at("C1"), "=SUM(Sheet1!F1#)", None);
    book.put(1, at("C3"), "=TRANSPOSE(Sheet1!F1:G2)", None);
    // An array with blank cells in it (they are spilled too), and one that would spill over it.
    book.put(
        1,
        at("F8"),
        "=PIVOTBY(Sheet1!C1:C10,Sheet1!B1:B10,Sheet1!A1:A10,SUM)",
        None,
    );
    book.put(1, at("E9"), "=SEQUENCE(1,3)", None);
    calc.changes = Some(Vec::new());
    calc.recalc_all(&mut book);
    snap("all", &book, &mut calc);
    // A constant under the blocks and the sort; the formula that does not parse, entered again.
    book.put(0, at("A1"), "40", None);
    calc.cells_changed(&mut book, &[(0, at("A1")), (0, at("K1"))]);
    snap("a value", &book, &mut calc);
    // The spill shrinks; the value in the other's way goes; one that parses replaces the bad one.
    book.put(0, at("F1"), "=SEQUENCE(2,2,10)", None);
    book.put(0, at("J2"), "", None);
    book.put(0, at("K1"), "=H1+H3", None);
    calc.cells_changed(&mut book, &[(0, at("F1")), (0, at("J2")), (0, at("K1"))]);
    snap("spills", &book, &mut calc);
    // A paste of more cells than the spill areas are walked for, one of them into a spill.
    let pasted: Vec<Key> = (0..20u32)
        .map(|i| (0, CellRef::new(12 + i / 10, i % 10)))
        .chain([(0, at("I4"))])
        .collect();
    for k in &pasted {
        book.put(k.0, k.1, "3", None);
    }
    calc.cells_changed(&mut book, &pasted);
    snap("a paste", &book, &mut calc);
    // A spilling formula becomes a constant, the loop is broken, and a value on the other sheet.
    book.put(0, at("I1"), "7", None);
    book.put(0, at("I4"), "", None);
    book.put(0, at("L2"), "5", None);
    book.put(1, at("A3"), "1", None);
    calc.cells_changed(
        &mut book,
        &[(0, at("I1")), (0, at("I4")), (0, at("L2")), (1, at("A3"))],
    );
    snap("constants", &book, &mut calc);
    // A value entered again as it was: the arrays that read it are laid out as before, blanks
    // and all, so nothing is reported as changed.
    book.put(0, at("C1"), "pear", None);
    calc.cells_changed(&mut book, &[(0, at("C1"))]);
    snap("the same value", &book, &mut calc);
    // Everything again, from the spills laid out so far.
    calc.recalc_all(&mut book);
    snap("all again", &book, &mut calc);
    let probe = Calc::new().evaluate(
        &book,
        1,
        at("E5"),
        "=SUM(Sheet1!F1#)+Sheet1!D1+A3+ROWS(C3#)",
    );
    steps.push((
        "evaluate",
        vec![(1, "E5".to_string(), probe)],
        String::new(),
    ));
    steps
}
