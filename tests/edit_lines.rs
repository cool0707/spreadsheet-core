//! Inserting and removing rows and columns: what is on the sheet moves, and
//! the references to its cells in the formulas of the whole workbook follow.
//!
//! `rename_sheet.xlsx` (made by Excel 2021) has the sheet `元` (A1:G5) and, on
//! the sheet `参照`, formulas (A1:A3), a hyperlink (A6), a data validation
//! (B1), a conditional format (C1:C4), sparklines (D1:D4), a chart, a pivot
//! table (F10:G15) and a form control that refer to it.
use std::io::{
    Cursor,
    Read,
};

use umya_spreadsheet::{
    Workbook,
    helper::rewrite::LineEdit,
    reader,
    writer,
};

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn all_parts(file: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut all = String::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        all.push_str(&String::from_utf8_lossy(&data));
    }
    all
}

fn open() -> Workbook {
    let data = std::fs::read("./tests/test_files/rename_sheet.xlsx").unwrap();
    reader::xlsx::read_reader(Cursor::new(&data)).unwrap()
}

#[test]
fn every_formula_follows_the_rows() {
    let mut book = open();
    book.edit_lines("元", &LineEdit::insert_rows(3, 2)).unwrap();
    let all = all_parts(&write(&book));
    for (want, what) in [
        ("<f>元!B2+1</f>", "cell formula above"),
        ("<f>SUM(元!$B$2:$B$7)</f>", "cell formula"),
        (">元!$B$2:$B$7</definedName>", "name"),
        (">元!$A$1:$B$7</definedName>", "print area"),
        ("<xm:f>元!$A$2:$A$7</xm:f>", "data validation"),
        ("<xm:f>C1&gt;元!$B$2</xm:f>", "conditional format"),
        ("<xm:f>元!D5:G5</xm:f>", "sparkline"),
        ("<c:f>元!$B$2:$B$7</c:f>", "chart"),
        ("fmlaRange=\"元!$A$2:$A$7\"", "form control"),
        ("<worksheetSource ref=\"A1:B7\" sheet=\"元\"", "pivot cache"),
        // Not on the sheet edited: left where they are.
        ("<xm:sqref>D2</xm:sqref>", "sparkline place"),
        ("<location ref=\"F10:G15\"", "pivot table place"),
    ] {
        assert!(all.contains(want), "{what}: {want}");
    }
    let sheet = book.sheet_by_name("元").unwrap();
    assert_eq!(
        sheet.cell("B7").map(|c| c.value().to_string()),
        open()
            .sheet_by_name("元")
            .unwrap()
            .cell("B5")
            .map(|c| c.value().to_string())
    );
}

#[test]
fn what_is_on_the_sheet_moves() {
    let mut book = open();
    book.edit_lines("参照", &LineEdit::remove_rows(1, 1))
        .unwrap();
    let sheet = book.sheet_by_name("参照").unwrap();
    assert_eq!(sheet.cell("A1").unwrap().formula(), "SUM(元!$B$2:$B$5)");
    assert!(sheet.hyperlink("A5").is_some());
    assert!(sheet.hyperlink("A6").is_none());
    assert_eq!(sheet.pivot_table_areas(), vec!["F9:G14".to_string()]);
    let all = all_parts(&write(&book));
    assert!(
        all.contains("<xm:sqref>C1:C3</xm:sqref>"),
        "conditional format"
    );
    assert!(
        !all.contains("<xm:sqref>B1</xm:sqref>"),
        "data validation removed with its cell"
    );
    // The sparkline of the row removed goes; the others move up.
    assert!(!all.contains("<xm:f>元!D2:G2</xm:f>"));
    for row in 1..=3 {
        assert!(
            all.contains(&format!("<xm:sqref>D{row}</xm:sqref>")),
            "sparkline D{row}"
        );
    }
    assert!(all.contains("<location ref=\"F9:G14\""));
}

#[test]
fn columns_inserted_into_a_table_get_names() {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    for (i, h) in ["A", "B", "C"].iter().enumerate() {
        sheet.cell_mut((i as u32 + 1, 1)).set_value(*h);
    }
    let mut table = umya_spreadsheet::Table::new("T", ((1, 1), (3, 4)));
    for h in ["A", "B", "C"] {
        table.add_column(umya_spreadsheet::TableColumn::new(h));
    }
    sheet.add_table(table);
    book.edit_lines(
        "Sheet1",
        &LineEdit::insert_columns(2, 2).with_table_column("列"),
    )
    .unwrap();
    let sheet = book.sheet(0).unwrap();
    let t = &sheet.tables()[0];
    assert_eq!(
        t.columns().iter().map(|c| c.name()).collect::<Vec<_>>(),
        ["A", "列1", "列2", "B", "C"]
    );
    assert_eq!((t.area().1.col_num(), t.area().1.row_num()), (5, 4));
    assert_eq!(sheet.value("C1"), "列2");
    assert_eq!(sheet.value("D1"), "B");
    book.edit_lines("Sheet1", &LineEdit::remove_columns(1, 2))
        .unwrap();
    let t = &book.sheet(0).unwrap().tables()[0];
    assert_eq!(
        t.columns().iter().map(|c| c.name()).collect::<Vec<_>>(),
        ["列2", "B", "C"]
    );
    book.edit_lines("Sheet1", &LineEdit::remove_columns(1, 3))
        .unwrap();
    assert!(book.sheet(0).unwrap().tables().is_empty());
}

#[test]
fn a_copy_refers_to_itself() {
    let mut book = open();
    book.copy_sheet(1, "参照 (2)", 2).unwrap();
    let names: Vec<_> = book
        .sheet_collection()
        .iter()
        .map(|s| s.name().to_string())
        .collect();
    assert_eq!(names, ["元", "参照", "参照 (2)"]);
    let copy = book.sheet_by_name("参照 (2)").unwrap();
    // Formulas keep the sheets they name.
    assert_eq!(copy.cell("A2").unwrap().formula(), "SUM(元!$B$2:$B$5)");
    let out = write(&book);
    let reread = reader::xlsx::read_reader(Cursor::new(&out)).unwrap();
    assert_eq!(reread.sheet_collection().len(), 3);
    let all = all_parts(&out);
    assert_eq!(all.matches("tabSelected=\"1\"").count(), 1);
}

#[test]
fn copies_of_sheets_with_names_and_tables() {
    let mut book = umya_spreadsheet::new_file();
    book.new_sheet("B").unwrap();
    let sheet = book.sheet_mut(0).unwrap();
    sheet.cell_mut("A1").set_value("x");
    let mut table = umya_spreadsheet::Table::new("Sales", ((1, 1), (1, 3)));
    table.add_column(umya_spreadsheet::TableColumn::new("x"));
    sheet.add_table(table);
    let mut name = umya_spreadsheet::DefinedName::default();
    name.set_name("Local");
    name.set_text("Sheet1!$A$1");
    name.set_local_sheet_id(0);
    sheet.cell_mut("C1").set_formula("SUM(Sales[x])+Local");
    book.defined_names_mut().push(name);
    book.add_defined_name("OfB", "B!$A$1", Some("B")).unwrap();
    // A name of the workbook that refers to the sheet copied: the copy has
    // one of its own, as in Excel.
    book.add_defined_name("Total", "SUM(Sheet1!$A:$A)", None)
        .unwrap();
    book.add_defined_name("Rate", "0.1", None).unwrap();
    book.copy_sheet(0, "Sheet1 (2)", 1).unwrap();
    let copy = book.sheet(1).unwrap();
    assert_eq!(copy.tables()[0].name(), "Sales_2");
    // The formulas of the copy refer to its tables.
    assert_eq!(copy.cell("C1").unwrap().formula(), "SUM(Sales_2[x])+Local");
    assert_eq!(
        book.sheet(0).unwrap().cell("C1").unwrap().formula(),
        "SUM(Sales[x])+Local"
    );
    let names: Vec<(Option<&str>, &str, &str)> = book
        .all_defined_names()
        .into_iter()
        .map(|(scope, d)| (scope, d.name(), d.text()))
        .collect();
    assert_eq!(
        names,
        [
            (Some("Sheet1"), "Local", "Sheet1!$A$1"),
            (Some("B"), "OfB", "B!$A$1"),
            (None, "Total", "SUM(Sheet1!$A:$A)"),
            (None, "Rate", "0.1"),
            (Some("Sheet1 (2)"), "Local", "'Sheet1 (2)'!$A$1"),
            (Some("Sheet1 (2)"), "Total", "SUM('Sheet1 (2)'!$A:$A)"),
        ]
    );
}

#[test]
fn cells_inserted_and_removed_in_a_band() {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    for row in 1..=4u32 {
        for col in 1..=3u32 {
            sheet
                .cell_mut((col, row))
                .set_value_number(f64::from(row * 10 + col));
        }
    }
    sheet.style_mut("B2").font_mut().set_bold(true);
    sheet.add_merge_cells("B3:B4");
    sheet.add_merge_cells("A3:B3");
    let mut comment = umya_spreadsheet::Comment::default();
    comment.new_comment("B2");
    sheet.add_comments(comment);
    // Two cells inserted at B2:B3, the cells below them in column B moving
    // down.
    book.edit_lines("Sheet1", &LineEdit::insert_rows(2, 2).within(2, 2))
        .unwrap();
    let sheet = book.sheet(0).unwrap();
    assert_eq!(sheet.value("B1"), "12");
    assert_eq!(sheet.value("B2"), "");
    assert_eq!(sheet.value("B4"), "22");
    assert_eq!(sheet.value("B6"), "42");
    assert!(sheet.style("B4").font().is_some_and(|f| f.bold()));
    // The other columns stay.
    assert_eq!(sheet.value("A2"), "21");
    assert_eq!(sheet.value("C4"), "43");
    assert_eq!(sheet.comments()[0].coordinate().to_string(), "B4");
    // A merged cell within the band moves; one that reaches out of it stays.
    let merged: Vec<String> = sheet.merge_cells().iter().map(|m| m.range()).collect();
    assert_eq!(merged, ["B5:B6", "A3:B3"]);

    // Removed again, the cells moving up; then a cell of row 1 removed, the row
    // moving left.
    book.edit_lines("Sheet1", &LineEdit::remove_rows(2, 2).within(2, 2))
        .unwrap();
    book.edit_lines("Sheet1", &LineEdit::remove_columns(1, 1).within(1, 1))
        .unwrap();
    let sheet = book.sheet(0).unwrap();
    assert_eq!(sheet.value("B2"), "22");
    assert_eq!(sheet.value("B4"), "42");
    assert_eq!(sheet.comments()[0].coordinate().to_string(), "B2");
    assert_eq!(sheet.value("A1"), "12");
    assert_eq!(sheet.value("B1"), "13");
    assert_eq!(sheet.value("C1"), "");
    assert_eq!(sheet.value("A2"), "21");
}

/// What a program keeps with a formula (the formula as it parsed it) is
/// rewritten with the text: the two stay one formula.
#[test]
fn what_is_kept_with_a_formula_follows_it() {
    use std::sync::Arc;

    use umya_spreadsheet::helper::formula::{
        Expr,
        ParsedFormula,
    };
    struct Kept(Option<Arc<Expr>>, u32);
    impl ParsedFormula for Kept {
        fn expr(&self) -> Option<Arc<Expr>> {
            self.0.clone()
        }

        fn rewritten(&self, expr: Arc<Expr>) -> Arc<dyn ParsedFormula> {
            Arc::new(Kept(Some(expr), self.1 + 1))
        }
    }
    struct Other;
    impl ParsedFormula for Other {
        fn expr(&self) -> Option<Arc<Expr>> {
            None
        }

        fn rewritten(&self, _: Arc<Expr>) -> Arc<dyn ParsedFormula> {
            Arc::new(Other)
        }
    }
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    sheet.cell_mut("A3").set_formula("A1+1");
    // The text of the file is not what is kept: the tree is the formula.
    sheet.cell_mut("B3").set_formula("0");
    sheet.cell_mut("C3").set_formula("A1+1");
    let tree = umya_spreadsheet::helper::formula::parse("A1+2").map(Arc::new);
    let mut formula = sheet.cell("B3").unwrap().formula_obj().unwrap().clone();
    formula.set_parsed(Some(Arc::new(Kept(tree, 7))));
    sheet
        .cell_mut("B3")
        .cell_value_mut()
        .set_formula_obj(formula);
    // What did not parse is left as it is.
    let mut formula = sheet.cell("C3").unwrap().formula_obj().unwrap().clone();
    formula.set_parsed(Some(Arc::new(Kept(None, 1))));
    sheet
        .cell_mut("C3")
        .cell_value_mut()
        .set_formula_obj(formula);
    let name = sheet.name().to_string();
    book.edit_lines(&name, &LineEdit::insert_rows(1, 1))
        .unwrap();
    let sheet = book.sheet(0).unwrap();
    assert_eq!(sheet.cell("A4").unwrap().formula(), "A2+1");
    let kept = sheet.cell("B4").unwrap().formula_obj().unwrap();
    assert_eq!(kept.text(), "A2+2");
    let parsed = kept.parsed::<Kept>().unwrap();
    assert_eq!(parsed.1, 8);
    assert_eq!(
        parsed
            .0
            .as_deref()
            .map(umya_spreadsheet::helper::formula::print)
            .as_deref(),
        Some("A2+2")
    );
    assert!(kept.parsed::<Other>().is_none());
    let kept = sheet.cell("C4").unwrap().formula_obj().unwrap();
    assert_eq!((kept.text(), kept.parsed::<Kept>().unwrap().1), ("A1+1", 1));
}

/// A pivot cache is the workbook's: the pivot tables of the sheets (and of
/// their copies) refer to the one part, which is written once and follows
/// an edit once.
#[test]
fn a_pivot_cache_is_one_part() {
    let mut book = open();
    let _copy = book.copy_sheet(1, "写し", 2).unwrap();
    book.edit_lines("元", &LineEdit::insert_rows(3, 2)).unwrap();
    let file = write(&book);
    let mut archive = zip::ZipArchive::new(Cursor::new(&file)).unwrap();
    let names: Vec<String> = archive.file_names().map(str::to_string).collect();
    let caches: Vec<&String> = names
        .iter()
        .filter(|n| n.starts_with("xl/pivotCache/pivotCacheDefinition") && n.ends_with(".xml"))
        .collect();
    assert_eq!(caches.len(), 1, "{names:?}");
    let tables: Vec<&String> = names
        .iter()
        .filter(|n| n.starts_with("xl/pivotTables/_rels/"))
        .collect();
    assert_eq!(tables.len(), 2, "{names:?}");
    let cache = caches[0].rsplit('/').next().unwrap().to_string();
    for rels in tables {
        let mut text = String::new();
        archive
            .by_name(rels)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(text.contains(&cache), "{rels}: {text}");
    }
    let mut text = String::new();
    archive
        .by_name(caches[0])
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert!(
        text.contains("<worksheetSource ref=\"A1:B7\" sheet=\"元\""),
        "{text}"
    );
    // (And it is read back.)
    let again = reader::xlsx::read_reader(Cursor::new(&file)).unwrap();
    assert_eq!(
        again
            .sheet_by_name("写し")
            .unwrap()
            .pivot_table_areas()
            .len(),
        1
    );
}
