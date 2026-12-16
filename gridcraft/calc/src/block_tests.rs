//! xljs: formulas that read the same block many times (`recalc/blocks.rs`, and the index and the
//! typed form the functions make of a kept block). This file is xljs's.
//!
//! Each case is calculated twice, with the blocks and with nothing kept (every range read as it
//! was before), and every cell must show the same.

use std::time::Instant;

use gridcraft_core::{CellError, CellRef, RangeRef, Value};
use gridcraft_model::{Cell, Formula, Workbook};

use crate::Calc;
use crate::recalc::blocks;

fn at(row: u32, col: u32) -> CellRef {
    CellRef::new(row, col)
}

fn a1(s: &str) -> CellRef {
    CellRef::parse(s).unwrap()
}

/// A workbook of one sheet from `cells` (an input starting with `=` is a formula).
fn book_of(cells: &[(&str, &str)]) -> Workbook {
    let mut book = Workbook::new();
    for (c, input) in cells {
        put(&mut book, c, input);
    }
    book
}

fn put(book: &mut Workbook, c: &str, input: &str) {
    let cell = if input.starts_with('=') {
        Cell::formula(Formula::new(input))
    } else {
        Cell::value(gridcraft_core::parse::parse_input(input, book.date_system).value)
    };
    book.sheet_mut(0).unwrap().cells.set(a1(c), cell);
}

/// What every cell of `range` shows after everything is calculated.
fn shown(book: &Workbook, range: &str) -> Vec<(String, Value)> {
    let mut book = book.clone();
    let mut calc = Calc::new();
    calc.rebuild(&book);
    calc.recalc_all(&mut book);
    let sheet = book.sheet(0).unwrap();
    RangeRef::parse(range).unwrap().iter().map(|c| (c.to_string(), sheet.value(c))).collect()
}

/// Calculates `book` with the blocks and without, compares what `range` shows, and returns it with
/// the number of blocks the first calculation kept.
fn both(book: &Workbook, range: &str) -> (Vec<(String, Value)>, usize) {
    blocks::kept_since();
    let with = shown(book, range);
    let kept = blocks::kept_since();
    let without = blocks::without(|| shown(book, range));
    assert_eq!(blocks::kept_since(), 0);
    for (w, o) in with.iter().zip(&without) {
        assert_eq!(w, o, "with the blocks, and without");
    }
    (with, kept)
}

fn value(shown: &[(String, Value)], c: &str) -> Value {
    shown.iter().find(|(k, _)| k == c).map(|(_, v)| v.clone()).unwrap_or_else(|| panic!("{c} is not in the range"))
}

/// 40 records in A2:E41: a key (text in mixed case, with numbers, logicals, a blank, an error and
/// repeats among them), a group, a number, a formula on the number, and text that looks like
/// numbers.
fn records() -> Workbook {
    let mut book = book_of(&[("A1", "Key"), ("B1", "Group"), ("C1", "Amount"), ("D1", "Double"), ("E1", "Code")]);
    for r in 2..=41u32 {
        let key = match r {
            5 => "42".to_string(),
            6 => "TRUE".to_string(),
            7 => String::new(),
            8 => "=1/0".to_string(),
            9 => "=0.1+0.2".to_string(),
            10 => "'42".to_string(),
            11 => "a*c".to_string(),
            12 => "abc".to_string(),
            20 => "ITEM03".to_string(),
            21 => "Ｉtem".to_string(),
            22 => "ÄPFEL".to_string(),
            23 => "äpfel".to_string(),
            _ => format!("Item{:02}", r % 17),
        };
        put(&mut book, &format!("A{r}"), &key);
        put(&mut book, &format!("B{r}"), ["North", "south", "EAST", "", "North "][(r % 5) as usize]);
        put(&mut book, &format!("C{r}"), &if r == 30 { "=NA()".to_string() } else { format!("{}", f64::from(r) * 1.25) });
        put(&mut book, &format!("D{r}"), &format!("=IF(ISNUMBER(C{r}),C{r}*2,C{r})"));
        put(&mut book, &format!("E{r}"), &if r % 3 == 0 { format!("'{}", r % 4) } else { format!("{}", r % 4) });
    }
    book
}

#[test]
fn exact_lookups_answer_as_a_scan_does() {
    let mut book = records();
    let needles = [
        "\"item03\"", "\"ITEM03\"", "\"Item16\"", "\"nothing\"", "42", "\"42\"", "TRUE", "0.3", "0.1+0.2", "0", "\"\"", "\"a*c\"", "\"a~*c\"",
        "\"it?m05\"", "\"äpfel\"", "\"Äpfel\"", "\"ｉtem\"", "A9", "A7", "A8", "G1",
    ];
    for (i, n) in needles.iter().enumerate() {
        let r = i + 1;
        put(&mut book, &format!("H{r}"), &format!("=VLOOKUP({n},$A$2:$E$41,3,FALSE)"));
        put(&mut book, &format!("I{r}"), &format!("=MATCH({n},$A$2:$A$41,0)"));
        put(&mut book, &format!("J{r}"), &format!("=XLOOKUP({n},$A$2:$A$41,$D$2:$D$41,\"none\")"));
        put(&mut book, &format!("K{r}"), &format!("=XLOOKUP({n},$A$2:$A$41,$D$2:$D$41,\"none\",0,-1)"));
        put(&mut book, &format!("L{r}"), &format!("=XMATCH({n},$A$2:$A$41,0,-1)"));
        put(&mut book, &format!("M{r}"), &format!("=XMATCH({n},$A$2:$A$41,2)"));
        put(&mut book, &format!("N{r}"), &format!("=INDEX($C$2:$C$41,MATCH({n},$A$2:$A$41,0))"));
        put(&mut book, &format!("O{r}"), &format!("=VLOOKUP({n},$A$2:$E$41,4,TRUE)"));
        put(&mut book, &format!("P{r}"), &format!("=XLOOKUP({n},$A$2:$A$41,$C$2:$C$41,,1)"));
    }
    // A lookup lifted over an array of needles, and one across a row.
    put(&mut book, "R1", "=SUM(IFERROR(VLOOKUP({\"item01\";\"ITEM02\";\"zzz\"},$A$2:$E$41,3,FALSE),0))");
    for (c, v) in ["S", "T", "U", "V", "W", "X", "Y", "Z", "AA", "AB", "AC", "AD", "AE", "AF", "AG", "AH", "AI", "AJ", "AK", "AL"]
        .iter()
        .zip(["b", "A", "c", "a", "7", "B", "", "x", "y", "z", "p", "q", "r", "s", "t", "u", "v", "w", "A", "b"])
    {
        put(&mut book, &format!("{c}50"), v);
        put(&mut book, &format!("{c}51"), &format!("{c}!"));
    }
    put(&mut book, "R2", "=HLOOKUP(\"a\",$S$50:$AL$51,2,FALSE)");
    put(&mut book, "R3", "=HLOOKUP(\"B\",$S$50:$AL$51,2,FALSE)");
    put(&mut book, "R4", "=MATCH(\"b\",$S$50:$AL$50,0)&\"/\"&XMATCH(\"b\",$S$50:$AL$50,0,-1)");
    put(&mut book, "R5", "=MATCH(7,$S$50:$AL$50,0)");
    let (shown, kept) = both(&book, "H1:R30");
    // The table, its keys and the two rows of R2 and R3 (the single row of R4 is too small).
    assert_eq!(kept, 3);
    assert_eq!(value(&shown, "H1"), Value::Number(3.0 * 1.25));
    assert_eq!(value(&shown, "I2"), Value::Number(2.0));
    assert_eq!(value(&shown, "L2"), Value::Number(36.0));
    assert_eq!(value(&shown, "H4"), Value::Error(CellError::NA));
    assert_eq!(value(&shown, "I5"), Value::Number(4.0));
    assert_eq!(value(&shown, "I6"), Value::Number(9.0));
    // Numbers are not equal at 15 digits in a lookup: 0.3 is not the 0.1+0.2 of A9.
    assert_eq!(value(&shown, "I8"), Value::Error(CellError::NA));
    assert_eq!(value(&shown, "I9"), Value::Number(8.0));
    assert_eq!(value(&shown, "I12"), Value::Number(10.0));
    assert_eq!(value(&shown, "I13"), Value::Number(10.0));
    assert_eq!(value(&shown, "I15"), Value::Number(21.0));
    assert_eq!(value(&shown, "L15"), Value::Number(22.0));
    assert_eq!(value(&shown, "R2"), Value::text("T!"));
    assert_eq!(value(&shown, "R4"), Value::text("1/20"));
    assert_eq!(value(&shown, "R5"), Value::Number(5.0));
}

#[test]
fn criteria_answer_as_a_test_of_each_cell_does() {
    let mut book = records();
    let criteria = [
        "\"north\"", "\"North \"", "\"<>north\"", "\"n*\"", "\"\"", "\"=\"", "\"<>\"", "\"*\"", "\"<>*\"", "\"?????\"", "\">m\"", "\"<=EAST\"", "B3",
        "B5", "\"~*\"",
    ];
    let numeric = ["1", "\"1\"", "\">1\"", "\"<>1\"", "\">=2\"", "\"<>\"", "0", "\"\"", "E3", "E4", "\"=3\"", "TRUE", "\"#N/A\"", "\"<3\"", "\"0*\""];
    for (i, (c, n)) in criteria.iter().zip(numeric).enumerate() {
        let r = i + 1;
        put(&mut book, &format!("H{r}"), &format!("=COUNTIF($B$2:$B$41,{c})"));
        put(&mut book, &format!("I{r}"), &format!("=SUMIF($B$2:$B$41,{c},$D$2:$D$41)"));
        put(&mut book, &format!("J{r}"), &format!("=SUMIFS($E$2:$E$41,$B$2:$B$41,{c},$E$2:$E$41,{n})"));
        put(&mut book, &format!("K{r}"), &format!("=COUNTIFS($B$2:$B$41,{c},$E$2:$E$41,{n})"));
        put(&mut book, &format!("L{r}"), &format!("=COUNTIF($E$2:$E$41,{n})"));
        put(&mut book, &format!("M{r}"), &format!("=AVERAGEIFS($E$2:$E$41,$E$2:$E$41,{n})"));
        put(&mut book, &format!("N{r}"), &format!("=MAXIFS($E$2:$E$41,$B$2:$B$41,{c})-MINIFS($E$2:$E$41,$B$2:$B$41,{c})"));
        put(&mut book, &format!("O{r}"), &format!("=COUNTIF($A$2:$E$41,{n})"));
        put(&mut book, &format!("P{r}"), &format!("=SUMIF($C$2:$C$41,{n})"));
        put(&mut book, &format!("Q{r}"), &format!("=AVERAGEIF($B$2:$B$41,{c},$E$2:$E$41)"));
        put(&mut book, &format!("R{r}"), &format!("=SUMIFS($C$2:$C$41,$B$2:$B$41,{c})"));
        put(&mut book, &format!("S{r}"), &format!("=COUNTIF($A$2:$A$41,{c})+COUNTIF($C$2:$D$41,{n})"));
    }
    let (shown, kept) = both(&book, "H1:S15");
    assert!(kept >= 6, "{kept} blocks kept");
    assert_eq!(value(&shown, "H1"), Value::Number(8.0));
    assert_eq!(value(&shown, "H2"), Value::Number(8.0));
    assert_eq!(value(&shown, "H5"), Value::Number(8.0));
    assert_eq!(value(&shown, "H10"), Value::Number(16.0));
    // The sum range holds the #N/A of row 30, which a criterion that picks the row meets.
    assert_eq!(value(&shown, "R1"), Value::Error(CellError::NA));
    assert_eq!(value(&shown, "R3"), Value::Number(850.0));
    assert_eq!(value(&shown, "L1"), Value::Number(10.0));
}

#[test]
fn equal_criteria_answer_as_a_test_of_each_cell_does() {
    // The index of a kept block answers "equal to" criteria: numbers at 15 digits, text that reads
    // as a number, text in any case (and outside ASCII), logicals, errors, over one column, two
    // columns and windows that grow.
    let mut book = records();
    put(&mut book, "A13", "=0.1+0.2");
    put(&mut book, "A14", "0.3");
    put(&mut book, "A15", "'0.3");
    put(&mut book, "A16", "=1/3");
    put(&mut book, "A17", "-0");
    put(&mut book, "A18", "FALSE");
    put(&mut book, "A19", "=NA()");
    let criteria = [
        "\"item03\"", "\"ITEM03\"", "\"=item05\"", "\"Item16\"", "\"nothing\"", "42", "\"42\"", "\"=42\"", "TRUE", "\"true\"", "FALSE", "0.3",
        "0.1+0.2", "\"0.3\"", "1/3", "0.333333333333333", "0.3333333333333", "0", "-0", "\"äpfel\"", "\"ÄPFEL\"", "\"ｉtem\"", "\"abc\"", "\"ABC\"",
        "\"#N/A\"", "#DIV/0!", "A8", "A9", "A12", "A20", "\"a*c\"", "\"a~*c\"", "\"\"", "\"=\"", "G1",
    ];
    for (i, c) in criteria.iter().enumerate() {
        let r = i + 1;
        put(&mut book, &format!("H{r}"), &format!("=COUNTIF($A$2:$A$41,{c})"));
        put(&mut book, &format!("I{r}"), &format!("=SUMIF($A$2:$A$41,{c},$C$2:$C$41)"));
        put(&mut book, &format!("J{r}"), &format!("=AVERAGEIF($A$2:$A$41,{c},$D$2)"));
        put(&mut book, &format!("K{r}"), &format!("=COUNTIF($A$2:$B$41,{c})+SUMIF($A$2:$B$41,{c},$C$2:$D$41)"));
        put(&mut book, &format!("L{r}"), &format!("=COUNTIFS($A$2:$A$41,{c},$E$2:$E$41,\"1\")"));
        put(&mut book, &format!("M{r}"), &format!("=SUMIFS($C$2:$C$41,$A$2:$A$41,{c},$B$2:$B$41,\"north\")"));
        put(&mut book, &format!("N{r}"), &format!("=COUNTIF($E$2:$E$41,{c})+SUMIF($E$2:$E$41,{c})"));
    }
    // Windows: a range that grows and one that moves down with its formula.
    for r in 2..=41u32 {
        put(&mut book, &format!("P{r}"), &format!("=COUNTIF($A$2:A{r},A{r})+COUNTIF(E{r}:E{},E{r})", r + 30));
        put(&mut book, &format!("Q{r}"), &format!("=SUMIF($A$2:A{r},A{r},$C$2:C{r})+SUMIF(B{r}:B{},B{r},C{r}:C{})", r + 30, r + 30));
    }
    let (shown, kept) = both(&book, "H1:N35");
    assert!(kept >= 6, "{kept} blocks kept");
    // Item03 is in rows 3, 20 and 37 (in any case); "42" is the number 42 and the text '42.
    assert_eq!(value(&shown, "H1"), Value::Number(3.0));
    assert_eq!(value(&shown, "H2"), Value::Number(3.0));
    assert_eq!(value(&shown, "H6"), Value::Number(2.0));
    assert_eq!(value(&shown, "H7"), Value::Number(2.0));
    // At 15 digits 0.1+0.2 is 0.3, and the text '0.3 reads as it.
    assert_eq!(value(&shown, "H12"), Value::Number(4.0));
    assert_eq!(value(&shown, "H13"), Value::Number(4.0));
    assert_eq!(value(&shown, "H20"), Value::Number(2.0));
    let (moving, _) = both_covered(&book, "P2:Q41");
    assert!(moving.iter().filter(|(_, v)| matches!(v, Value::Number(_))).count() > 60);
}

#[test]
fn a_block_of_formulas_is_kept_with_their_results() {
    // D is a formula on C, which reads the lookups' own column back for some rows.
    let mut book = records();
    for r in 1..=20u32 {
        put(&mut book, &format!("H{r}"), &format!("=VLOOKUP(\"item{:02}\",$A$2:$D$41,4,FALSE)", r % 17));
        put(&mut book, &format!("I{r}"), &format!("=SUMIF($B$2:$B$41,\"north\",$D$2:$D$41)+H{r}"));
    }
    let (shown, kept) = both(&book, "H1:I20");
    assert_eq!(kept, 3);
    assert_eq!(value(&shown, "H1"), Value::Number(18.0 * 1.25 * 2.0));
}

#[test]
fn a_block_read_through_a_circular_reference_is_not_kept() {
    // H1:H40 look themselves up: every read of H meets the formula in progress.
    let mut book = records();
    for r in 1..=40u32 {
        put(&mut book, &format!("H{r}"), &format!("=COUNTIF($H$1:$H$40,\">0\")+MATCH(\"item03\",$A$2:$A$41,0)"));
    }
    let (_, kept) = both(&book, "H1:H40");
    // The keys are kept; the block of the formulas themselves never is.
    assert_eq!(kept, 1);
}

#[test]
fn a_block_an_array_spills_into_is_read_again() {
    let mut book = book_of(&[]);
    for r in 1..=40u32 {
        put(&mut book, &format!("A{r}"), &format!("{r}"));
    }
    // B1 spills over B1:B40 only when it is calculated; the readers before and after it in the
    // order of calculation must both see what the sheet shows in the end.
    put(&mut book, "D1", "=SUMIF($B$1:$B$40,\">0\")");
    put(&mut book, "D2", "=COUNTIF($B$1:$B$40,\">0\")");
    put(&mut book, "D3", "=MATCH(40,$B$1:$B$40,0)");
    put(&mut book, "B1", "=SEQUENCE(40)*(A1>0)");
    put(&mut book, "D4", "=SUMIF($B$1:$B$40,\">0\")");
    put(&mut book, "D5", "=MATCH(40,$B$1:$B$40,0)");
    put(&mut book, "D6", "=VLOOKUP(40,$B$1:$C$40,1,FALSE)");
    put(&mut book, "D7", "=VLOOKUP(39,$B$1:$C$40,1,FALSE)");
    let (shown, _) = both(&book, "D1:D7");
    assert_eq!(value(&shown, "D1"), Value::Number(820.0));
    assert_eq!(value(&shown, "D3"), Value::Number(40.0));
    assert_eq!(value(&shown, "D7"), Value::Number(39.0));
    // Calculated again, the spilled values are stored ones.
    let mut book2 = book.clone();
    let mut calc = Calc::new();
    calc.rebuild(&book2);
    calc.recalc_all(&mut book2);
    put(&mut book2, "A1", "0");
    calc.cells_changed(&mut book2, &[(0, a1("A1"))]);
    assert_eq!(book2.sheet(0).unwrap().value(a1("D1")), Value::Number(0.0));
    assert_eq!(book2.sheet(0).unwrap().value(a1("D5")), Value::Error(CellError::NA));
}

#[test]
fn long_chains_through_kept_blocks_calculate() {
    // Each formula reads the block of the formulas above it: deeper than the engine nests, so
    // evaluations are abandoned and started again while blocks are being read.
    let mut book = book_of(&[("A1", "1")]);
    for r in 2..=400u32 {
        put(&mut book, &format!("A{r}"), &format!("=A{}+COUNTIF($C$1:$C$40,\"x\")+0*SUMIF($A$1:$A$400,\"<0\")", r - 1));
    }
    for r in 1..=40u32 {
        put(&mut book, &format!("C{r}"), if r % 4 == 0 { "x" } else { "y" });
    }
    put(&mut book, "E1", "=SUMIFS($A$1:$A$400,$A$1:$A$400,\">0\")");
    put(&mut book, "E2", "=SUMIFS($A$1:$A$400,$A$1:$A$400,\">0\")");
    let with = shown(&book, "A400:A400");
    let without = blocks::without(|| shown(&book, "A400:A400"));
    assert_eq!(with, without);
}

#[test]
fn iterative_calculation_keeps_nothing() {
    let mut book = records();
    book.calc.iterative = true;
    for r in 1..=10u32 {
        put(&mut book, &format!("H{r}"), "=VLOOKUP(\"item03\",$A$2:$E$41,3,FALSE)+COUNTIF($B$2:$B$41,\"north\")");
    }
    let (shown, kept) = both(&book, "H1:H10");
    assert_eq!(kept, 0);
    assert_eq!(value(&shown, "H1"), Value::Number(3.75 + 8.0));
}

#[test]
fn ranges_read_once_and_small_ones_are_not_kept() {
    let mut book = records();
    for r in 2..=41u32 {
        // A growing range (a different one in every row) and a small one read by every row.
        put(&mut book, &format!("H{r}"), &format!("=COUNTIF($B$2:$B{r},\"north\")+MATCH(E{r},$E$2:$E$5,0)"));
    }
    let (_, kept) = both(&book, "H2:H41");
    assert_eq!(kept, 0);
}

/// A table of `rows` records from row 2 down: A the key (text), B a category (one of 20 texts),
/// C a region (one of 5), D and E numbers.
fn table(rows: u32) -> Workbook {
    let mut book = Workbook::new();
    let cells = &mut book.sheet_mut(0).unwrap().cells;
    for (c, h) in ["Key", "Category", "Region", "Amount", "Count"].iter().enumerate() {
        cells.set(at(0, c as u32), Cell::value(Value::text(*h)));
    }
    for r in 1..=rows {
        cells.set(at(r, 0), Cell::value(Value::text(format!("K{r:06}"))));
        cells.set(at(r, 1), Cell::value(Value::text(format!("Cat{:02}", r % 20))));
        cells.set(at(r, 2), Cell::value(Value::text(format!("Region{}", r % 5))));
        cells.set(at(r, 3), Cell::value(Value::Number(f64::from(r % 997) * 1.5)));
        cells.set(at(r, 4), Cell::value(Value::Number(f64::from(r % 13))));
    }
    book
}

/// 120 records in A2:E121, constants alone but for D: a key (text in mixed case, numbers,
/// logicals, blanks and an error among them, with repeats), a group, a number, a formula on the
/// number, and a number as text.
fn constants() -> Workbook {
    let mut book = book_of(&[("A1", "Key"), ("B1", "Group"), ("C1", "Amount"), ("D1", "Double"), ("E1", "Code")]);
    for r in 2..=121u32 {
        let key = match r % 17 {
            0 => "12".to_string(),
            3 => "TRUE".to_string(),
            5 => String::new(),
            7 => "#N/A".to_string(),
            9 => format!("KEY{}", r % 5),
            _ => format!("key{}", r % 23),
        };
        put(&mut book, &format!("A{r}"), &key);
        put(&mut book, &format!("B{r}"), ["g1", "G1", "g2", "other", ""][(r % 5) as usize]);
        put(&mut book, &format!("C{r}"), &format!("{}", (r * 7) % 31));
        put(&mut book, &format!("D{r}"), &format!("=C{r}*2"));
        put(&mut book, &format!("E{r}"), &format!("'{}", r % 9));
    }
    book
}

/// Calculates `book` with the covers and without and compares what `range` shows; returns it with
/// the number of covers made.
fn both_covered(book: &Workbook, range: &str) -> (Vec<(String, Value)>, usize) {
    blocks::covers_since();
    let with = shown(book, range);
    let covers = blocks::covers_since();
    let without = blocks::without(|| shown(book, range));
    assert_eq!(blocks::covers_since(), 0);
    for (w, o) in with.iter().zip(&without) {
        assert_eq!(w, o, "with the covers, and without");
    }
    (with, covers)
}

#[test]
fn ranges_that_move_with_their_formula_are_windows() {
    let mut book = constants();
    let needles = ["\"KEY3\"", "\"key21\"", "12", "TRUE", "\"zz\"", "\"k*1\"", "\"\"", "\"Key0\"", "\"12\"", "#N/A"];
    for r in 2..=121u32 {
        let n = needles[(r as usize) % needles.len()];
        let f = [
            // A table that moves down with the formula, and one that runs past the last row.
            format!("=VLOOKUP({n},A{r}:C{},3,FALSE)", r + 40),
            format!("=VLOOKUP({n},A{r}:C{},2,FALSE)", r + 1000),
            format!("=VLOOKUP(C{r},C{r}:E{},3,TRUE)", r + 40),
            format!("=HLOOKUP(A{r},A{r}:C{},4,FALSE)", r + 12),
            format!("=MATCH({n},A{r}:A{},0)", r + 60),
            format!("=MATCH(15,C$2:C{},1)+MATCH(15,C{r}:C{},-1)", r + 35, r + 35),
            format!("=XMATCH({n},A{r}:A{},0,-1)", r + 60),
            format!("=XMATCH({n},A{r}:A{},2)", r + 60),
            // Ranges that grow.
            format!("=COUNTIF($B$2:B{},B{r})", r + 31),
            format!("=SUMIF($B$2:B{},B{r},$C$2:C{})", r + 31, r + 31),
            format!("=SUMIF(B{r}:B{},\"g1\",C{r})", r + 40),
            format!("=AVERAGEIF(B$2:B{},\"<>g1\",C$2:C{})", r + 31, r + 31),
            format!("=SUMIFS(C{r}:C{},B{r}:B{},B{r},A{r}:A{},\"<>key1\")", r + 50, r + 50, r + 50),
            format!("=COUNTIFS(B{r}:B{},\"g*\",C{r}:C{},\">\"&C{r},E{r}:E{},\"<5\")", r + 45, r + 45, r + 45),
            format!("=MAXIFS(C{r}:C{},B{r}:B{},\"other\")-MINIFS(C{r}:C{},A{r}:A{},\"key*\")", r + 45, r + 45, r + 45, r + 45),
            format!("=AVERAGEIFS(C{r}:C{},B{r}:B{},\"\")", r + 300, r + 300),
            // Several needles and criteria at once.
            format!("=SUM(COUNTIF(B{r}:B{},{{\"g1\",\"g2\",\"\"}}))", r + 40),
            format!("=SUM(IFERROR(MATCH({{\"key3\",\"zz\",12}},A{r}:A{},0),0))", r + 40),
            // Columns with formulas, and with a spilled array, are read as before.
            format!("=VLOOKUP({n},A{r}:D{},4,FALSE)", r + 40),
            format!("=COUNTIF(D{r}:D{},\">20\")", r + 40),
            format!("=COUNTIF(AA{r}:AA{},\">3\")+COUNTIF(AC{r}:AC{},\">3\")", r + 40, r + 40),
        ];
        for (i, text) in f.iter().enumerate() {
            formula(&mut book, at(r - 1, 6 + i as u32), text);
        }
    }
    // An array that spills from the first row, and one from lower down into a column whose
    // cover was made before it.
    put(&mut book, "AA1", "=SEQUENCE(50)");
    put(&mut book, "AB60", "=SEQUENCE(3,3)");
    let (shown, covers) = both_covered(&book, "G2:AA121");
    assert!(covers >= 5, "{covers} covers");
    assert_eq!(value(&shown, "O2"), Value::Number(7.0));
    assert!(shown.iter().any(|(_, v)| *v == Value::Error(CellError::NA)));
    assert!(shown.iter().filter(|(_, v)| matches!(v, Value::Number(_))).count() > 1500);
}

#[test]
fn moving_ranges_over_formula_columns_are_windows() {
    let mut book = constants();
    let needles = ["\"KEY3\"", "\"key21\"", "12", "TRUE", "\"zz\"", "\"k*1\"", "\"\"", "\"Key0\"", "\"12\"", "#N/A"];
    // Helper columns of formulas beside the constants: a key made of two columns, a running
    // total, and a column that reads a formula column below its own row.
    for r in 2..=400u32 {
        formula(&mut book, at(r - 1, 30), &format!("=A{r}&\"|\"&B{r}"));
        formula(&mut book, at(r - 1, 31), &format!("=C{r}*2+IF(ISNUMBER(AF{}),1,0)", r + 3));
        formula(&mut book, at(r - 1, 32), &format!("=LEN(AE{r})"));
    }
    for r in 2..=161u32 {
        let n = needles[(r as usize) % needles.len()];
        let f = [
            // A table keyed by a helper column, without `$`, and one that runs past the last row.
            format!("=VLOOKUP(\"key{}|g1\",AE{r}:AG{},2,FALSE)", r % 30, r + 40),
            format!("=VLOOKUP(AE{r},AE{r}:AG{},3,FALSE)", r + 500),
            format!("=MATCH({n}&\"|g2\",AE{r}:AE{},0)", r + 60),
            format!("=XMATCH(AF{},AF{r}:AF{},0,-1)", r + 5, r + 60),
            // A formula column counted from the top.
            format!("=COUNTIF($AE$2:AE{r},AE{r})"),
            format!("=SUMIF($AE$2:AE{r},AE{r},$AF$2:AF{r})"),
            format!("=COUNTIFS(AE{r}:AE{},\"*g1\",AF{r}:AF{},\">\"&AF{r})", r + 45, r + 45),
            // Functions that read their ranges as windows now, over constants and formulas.
            format!("=XLOOKUP({n},A{r}:A{},C{r}:C{},\"none\")", r + 50, r + 50),
            format!("=XLOOKUP(AE{},AE{r}:AE{},AF{r}:AF{})", r + 7, r + 50, r + 50),
            format!("=XLOOKUP(15,C{r}:C{},A{r}:A{},,-1,2)", r + 35, r + 35),
            format!("=LOOKUP(15,C{r}:C{},A{r}:A{})", r + 35, r + 35),
            format!("=LOOKUP(AF{r},AF{r}:AG{})", r + 35),
            format!("=SUMPRODUCT(C{r}:C{},E{r}:E{})", r + 40, r + 40),
            format!("=SUMPRODUCT($AF$2:AF{r},$AG$2:AG{r})"),
            format!("=SUMPRODUCT(AF{r}:AG{},AF{}:AG{})", r + 33, r + 1, r + 34),
            format!("=SUMPRODUCT(A{r}:A{})", r + 40),
            format!("=INDEX(AF{r}:AF{},MATCH(AE{},AE{r}:AE{},0))", r + 50, r + 9, r + 50),
        ];
        for (i, text) in f.iter().enumerate() {
            formula(&mut book, at(r - 1, 6 + i as u32), text);
        }
    }
    blocks::extended_since();
    let (shown, covers) = both_covered(&book, "G2:AG161");
    let extended = blocks::extended_since();
    assert!(covers >= 6 && extended >= 500, "{covers} covers, extended {extended} times");
    assert!(shown.iter().filter(|(_, v)| matches!(v, Value::Number(_))).count() > 1500);
    assert!(!shown.iter().any(|(_, v)| *v == Value::Error(CellError::Circ)));
}

#[test]
fn covers_of_formula_columns_hold_only_rows_formulas_read() {
    // D depends on the count beside it in the row above: reading D below the range would be a
    // circular reference no formula has.
    let mut book = book_of(&[("D1", "Key")]);
    for r in 2..=300u32 {
        put(&mut book, &format!("A{r}"), &format!("g{}", r % 7));
        let d = if r == 2 { "=A2".to_string() } else { format!("=IF(E{}>2,\"x\",A{r})", r - 1) };
        put(&mut book, &format!("D{r}"), &d);
        put(&mut book, &format!("E{r}"), &format!("=COUNTIF($D$2:D{r},D{r})"));
        put(&mut book, &format!("F{r}"), &format!("=SUMPRODUCT(--($D$2:D{r}=\"x\"))+MATCH(D{r},D$2:D{r},0)"));
        // An array that spills next to the column half way down drops nothing it should not.
        if r == 150 {
            put(&mut book, "G150", "=SEQUENCE(3)");
        }
        put(&mut book, &format!("H{r}"), &format!("=COUNTIF($G$2:G{r},\">1\")+COUNTIF($D$2:D{r},\"x\")"));
    }
    blocks::extended_since();
    let (shown, covers) = both_covered(&book, "D2:H300");
    let extended = blocks::extended_since();
    assert!(covers >= 2 && extended >= 200, "{covers} covers, extended {extended} times");
    assert!(!shown.iter().any(|(_, v)| *v == Value::Error(CellError::Circ)));
    assert!(shown.iter().any(|(_, v)| *v == Value::text("x")));
}

fn formula(book: &mut Workbook, c: CellRef, text: &str) {
    book.sheet_mut(0).unwrap().cells.set(c, Cell::formula(Formula::new(text)));
}

fn timed(name: &str, book: &mut Workbook) -> f64 {
    let mut calc = Calc::new();
    let t = Instant::now();
    calc.rebuild(book);
    let graph = t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    calc.recalc_all(book);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("{name}: {ms:.1} ms (parsing and the graph before it: {graph:.1} ms)");
    ms
}

/// `cargo test -p gridcraft-calc --release timings -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn timings() {
    const ROWS: u32 = 60_000;
    let last = ROWS + 1;
    let mut book = table(ROWS);
    for i in 0..300u32 {
        formula(&mut book, at(i + 1, 7), &format!("=VLOOKUP(\"K{:06}\",$A$2:$E${last},4,FALSE)", 1 + (i * 199) % ROWS));
    }
    timed("VLOOKUP x300", &mut book);
    let mut book = table(ROWS);
    for i in 0..300u32 {
        formula(&mut book, at(i + 1, 7), &format!("=INDEX($D$2:$D${last},MATCH(\"K{:06}\",$A$2:$A${last},0))", 1 + (i * 199) % ROWS));
    }
    timed("INDEX/MATCH x300", &mut book);
    let mut book = table(ROWS);
    for i in 0..300u32 {
        formula(&mut book, at(i + 1, 7), &format!("=XLOOKUP(\"K{:06}\",$A$2:$A${last},$D$2:$D${last})", 1 + (i * 199) % ROWS));
    }
    timed("XLOOKUP x300", &mut book);
    let mut book = table(ROWS);
    for i in 0..100u32 {
        formula(
            &mut book,
            at(i + 1, 7),
            &format!("=SUMIFS($D$2:$D${last},$B$2:$B${last},\"Cat{:02}\",$C$2:$C${last},\"Region{}\")", i % 20, i % 5),
        );
    }
    timed("SUMIFS x100", &mut book);
    let mut book = table(ROWS);
    for i in 0..100u32 {
        formula(&mut book, at(i + 1, 7), &format!("=COUNTIF($B$2:$B${last},\"Cat{:02}\")+SUMIF($C:$C,\"Region{}\",$D:$D)", i % 20, i % 5));
    }
    timed("COUNTIF+SUMIF x100", &mut book);
    // A count and a sum by the key of each row, over all the rows.
    const PER_ROW: u32 = 20_000;
    let mut book = table(PER_ROW);
    for r in 1..=PER_ROW {
        formula(&mut book, at(r, 5), &format!("=COUNTIF($B$2:$B${0},B{1})", PER_ROW + 1, r + 1));
        formula(&mut book, at(r, 6), &format!("=SUMIF($E$2:$E${0},E{1},$D$2:$D${0})", PER_ROW + 1, r + 1));
    }
    timed("COUNTIF+SUMIF of each row x20000", &mut book);
    edits();
    dynamic_edits();
    let mut book = table(ROWS);
    for r in 1..=ROWS {
        formula(&mut book, at(r, 5), &format!("=D{0}*E{0}", r + 1));
        formula(&mut book, at(r, 6), &format!("=IF(E{0}>6,F{0}+1,F{0}-1)", r + 1));
        formula(&mut book, at(r, 7), &format!("=B{0}&\"-\"&C{0}", r + 1));
    }
    timed("row formulas x180000", &mut book);
    for i in 0..300u32 {
        formula(&mut book, at(i + 1, 9), &format!("=VLOOKUP(\"K{:06}\",$A$2:$H${last},7,FALSE)", 1 + (i * 199) % ROWS));
    }
    timed("row formulas + VLOOKUP x300 of a formula column", &mut book);
}

/// Edits of a workbook of 20,000 rows, each with a VLOOKUP into a table of 1,000 prices, an amount,
/// and a COUNTIF and a SUMIF by its own key over all the rows: a price (every VLOOKUP, amount and
/// SUMIF again) and a key (every COUNTIF and SUMIF again).
fn edits() {
    const ROWS: u32 = 20_000;
    let last = ROWS + 1;
    let mut book = Workbook::new();
    if let Some(sheet) = book.sheet_mut(0) {
        let cells = &mut sheet.cells;
        for k in 0..1000u32 {
            cells.set(at(k + 1, 7), Cell::value(Value::Number(f64::from(1001 + k))));
            cells.set(at(k + 1, 9), Cell::value(Value::Number(f64::from(100 + (k * 37) % 900))));
        }
        for r in 2..=last {
            cells.set(at(r - 1, 0), Cell::value(Value::Number(f64::from(1001 + ((r - 2) * 7919) % 1000))));
            cells.set(at(r - 1, 1), Cell::value(Value::Number(f64::from(1 + (r * 13) % 20))));
        }
    }
    for r in 2..=last {
        formula(&mut book, at(r - 1, 2), &format!("=VLOOKUP(A{r},$H$2:$J$1001,3,FALSE)"));
        formula(&mut book, at(r - 1, 3), &format!("=B{r}*C{r}"));
        formula(&mut book, at(r - 1, 4), &format!("=COUNTIF($A$2:$A${last},A{r})"));
        formula(&mut book, at(r - 1, 5), &format!("=SUMIF($A$2:$A${last},A{r},$D$2:$D${last})"));
    }
    let mut calc = Calc::new();
    calc.rebuild(&book);
    calc.recalc_all(&mut book);
    for (c, name) in [("J2", "a price"), ("A2", "a key")] {
        let mut ms = Vec::new();
        for i in 0..5u32 {
            put(&mut book, c, &(1500 + i).to_string());
            let t = Instant::now();
            calc.cells_changed(&mut book, &[(0, a1(c))]);
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        ms.sort_by(f64::total_cmp);
        println!("an edit of {name} under 20,000 rows of COUNTIF and SUMIF: {:.1} ms (the median of 5)", ms[2]);
    }
}

#[test]
#[ignore = "a measurement"]
fn dynamic_timings() {
    dynamic_edits();
}

/// xljs: edits of a workbook of 20,000 rows, each with an INDIRECT, an OFFSET and a TODAY: a cell
/// none of them reads, and a cell one row's formulas read.
fn dynamic_edits() {
    const ROWS: u32 = 20_000;
    let mut book = Workbook::new();
    if let Some(sheet) = book.sheet_mut(0) {
        let cells = &mut sheet.cells;
        for r in 2..=ROWS + 1 {
            cells.set(at(r - 1, 0), Cell::value(Value::Number(f64::from(r))));
            cells.set(at(r - 1, 1), Cell::value(Value::Number(f64::from(40_000 + r))));
        }
    }
    for r in 2..=ROWS + 1 {
        formula(&mut book, at(r - 1, 2), "=INDIRECT(\"A\"&ROW())*2");
        formula(&mut book, at(r - 1, 3), &format!("=SUM(OFFSET(A{r},0,0,1,2))"));
        formula(&mut book, at(r - 1, 4), &format!("=TODAY()-B{r}"));
    }
    let mut calc = Calc::new();
    calc.rebuild(&book);
    let t = Instant::now();
    calc.recalc_all(&mut book);
    println!("20,000 rows of INDIRECT, OFFSET and TODAY: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    // Read again with its values: what they read learnt while idle, 256 at a time, before the
    // first edit; else that edit calculates them all.
    for idle in [false, true] {
        let mut read = Calc::new();
        read.rebuild(&book);
        let t = Instant::now();
        let mut steps = 0;
        while idle && read.learn_pending(&book, 256) > 0 {
            steps += 1;
        }
        let learnt = t.elapsed().as_secs_f64() * 1000.0;
        put(&mut book, "H1", "1");
        let t = Instant::now();
        read.cells_changed(&mut book, &[(0, a1("H1"))]);
        let first = t.elapsed().as_secs_f64() * 1000.0;
        if idle {
            println!("learnt while idle in {steps} steps, {learnt:.1} ms; then the first edit: {first:.2} ms");
        } else {
            println!("the first edit of the workbook read again with its values: {first:.1} ms");
        }
    }
    for (c, name) in [("H1", "a cell none of them reads"), ("A2", "a cell one row reads")] {
        let mut ms = Vec::new();
        for i in 0..5u32 {
            put(&mut book, c, &(1500 + i).to_string());
            let t = Instant::now();
            calc.cells_changed(&mut book, &[(0, a1(c))]);
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        ms.sort_by(f64::total_cmp);
        println!("an edit of {name} beside 20,000 rows of INDIRECT, OFFSET and TODAY: {:.2} ms (the median of 5)", ms[2]);
    }
    let row = book.sheet(0).map(|s| (s.value(a1("C2")), s.value(a1("D2"))));
    assert_eq!(row, Some((Value::Number(3008.0), Value::Number(1504.0 + 40_002.0))));
}
