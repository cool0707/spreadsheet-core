//! What the model read or set differently from Excel, and what it could not
//! do: a rule of conditional formatting without `operator` (which Excel
//! reads as "between"), taking a hyperlink away from a cell, where the
//! summary rows and columns of a sheet's groups are.
use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    ConditionalFormattingOperatorValues,
    Workbook,
    reader,
    writer,
};

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn read(bytes: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes), true).unwrap()
}

/// The text of the part `name`.
fn part(file: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut f = archive.by_name(name).unwrap();
    let mut text = String::new();
    f.read_to_string(&mut text).unwrap();
    text
}

/// The package with `edit` applied to the text of its parts.
fn edit(file: &[u8], edit: impl Fn(&str, String) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        let data = match String::from_utf8(data) {
            Ok(text) => edit(&name, text).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        out.start_file(name, options).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

const SHEET: &str = "xl/worksheets/sheet1.xml";

#[test]
fn a_rule_without_operator_compares_between() {
    let mut book = umya_spreadsheet::new_file();
    book.sheet_mut(0).unwrap().cell_mut("A1").set_value_number(1);
    let file = edit(&write(&book), |name, text| {
        if name != SHEET {
            return text;
        }
        text.replace(
            "</sheetData>",
            concat!(
                r#"</sheetData><conditionalFormatting sqref="A1:A5">"#,
                r#"<cfRule type="cellIs" priority="1"><formula>1</formula><formula>3</formula>"#,
                r#"</cfRule></conditionalFormatting>"#,
            ),
        )
    });
    let book = read(&file);
    let cf = &book.sheet(0).unwrap().conditional_formatting_collection()[0];
    assert_eq!(
        cf.conditional_collection()[0].operator(),
        &ConditionalFormattingOperatorValues::Between
    );
    // Written as it was read.
    let sheet = part(&write(&book), SHEET);
    assert!(!sheet.contains("operator="), "{sheet}");
}

#[test]
fn a_hyperlink_is_taken_away() {
    let mut book = umya_spreadsheet::new_file();
    let cell = book.sheet_mut(0).unwrap().cell_mut("B2");
    cell.set_value("link");
    cell.hyperlink_mut().set_url("https://example.com/");
    let file = write(&book);
    assert!(part(&file, SHEET).contains("<hyperlink "));
    let mut book = read(&file);
    book.sheet_mut(0).unwrap().cell_mut("B2").remove_hyperlink();
    let file = write(&book);
    let sheet = part(&file, SHEET);
    assert!(!sheet.contains("hyperlink"), "{sheet}");
    let mut archive = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    if let Ok(mut rels) = archive.by_name("xl/worksheets/_rels/sheet1.xml.rels") {
        let mut text = String::new();
        rels.read_to_string(&mut text).unwrap();
        assert!(!text.contains("example.com"), "{text}");
    }
    let book = read(&file);
    let cell = book.sheet(0).unwrap().cell("B2").unwrap();
    assert!(cell.hyperlink().is_none());
    assert_eq!(cell.value(), "link");
}

#[test]
fn the_summaries_of_groups_are_read_and_set() {
    let mut book = umya_spreadsheet::new_file();
    assert!(book.sheet(0).unwrap().outline_properties().is_none());
    book.sheet_mut(0)
        .unwrap()
        .outline_properties_mut()
        .set_summary_below(false);
    let file = write(&book);
    let sheet = part(&file, SHEET);
    assert!(sheet.contains(r#"<sheetPr><outlinePr summaryBelow="0"/></sheetPr>"#), "{sheet}");
    // Read with what Excel writes besides.
    let file = edit(&file, |name, text| {
        if name == SHEET {
            text.replace(
                r#"<outlinePr summaryBelow="0"/>"#,
                r#"<outlinePr applyStyles="1" summaryBelow="0" summaryRight="0"/>"#,
            )
        } else {
            text
        }
    });
    let mut book = read(&file);
    let pr = book.sheet(0).unwrap().outline_properties().unwrap().clone();
    assert!(!pr.summary_below() && !pr.summary_right() && pr.apply_styles());
    assert!(pr.show_outline_symbols());
    let sheet = part(&write(&book), SHEET);
    assert!(
        sheet.contains(r#"<outlinePr applyStyles="1" summaryBelow="0" summaryRight="0"/>"#),
        "{sheet}"
    );
    book.sheet_mut(0)
        .unwrap()
        .outline_properties_mut()
        .set_summary_below(true)
        .set_summary_right(true);
    let sheet = part(&write(&book), SHEET);
    assert!(sheet.contains(r#"summaryBelow="1" summaryRight="1""#), "{sheet}");
}
