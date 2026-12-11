//! Where Excel saved a workbook (`x15ac:absPath` in an `mc:AlternateContent`
//! of `workbook.xml`) is kept: Excel takes the paths of external links
//! relative to the workbook (`../../報告書/List.xlsx`) from there, and without
//! it from where the file is opened, so that its formulas would refer to
//! other files.
use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    reader,
    writer,
};

const SAVED: &str = "<mc:AlternateContent \
                     xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice \
                     Requires=\"x15\"><x15ac:absPath url=\"Z:\\04 技術\\報告書\\\" \
                     xmlns:x15ac=\"http://schemas.microsoft.com/office/spreadsheetml/2010/11/ac\"/></mc:Choice></mc:AlternateContent>";

fn workbook_xml(bytes: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("xl/workbook.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

fn write(book: &umya_spreadsheet::Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

#[test]
fn where_excel_saved_it_is_kept() {
    let bytes = write(&umya_spreadsheet::new_file());
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut part = archive.by_index(index).unwrap();
        let mut data = Vec::new();
        part.read_to_end(&mut data).unwrap();
        if part.name() == "xl/workbook.xml" {
            let xml = String::from_utf8(data).unwrap();
            let at = xml.find("<workbookPr").unwrap();
            let at = at + xml[at..].find("/>").unwrap() + 2;
            data = format!("{}{SAVED}{}", &xml[..at], &xml[at..]).into_bytes();
        }
        output
            .start_file(part.name(), zip::write::SimpleFileOptions::default())
            .unwrap();
        output.write_all(&data).unwrap();
    }
    let bytes = output.finish().unwrap().into_inner();
    let book = reader::xlsx::read_reader(Cursor::new(bytes), true).unwrap();
    let xml = workbook_xml(&write(&book));
    let at = xml
        .find("x15ac:absPath url=\"Z:\\04 技術\\報告書\\\"")
        .unwrap_or_else(|| panic!("{xml}"));
    // Where Excel puts it: after workbookPr, before bookViews.
    assert!(
        xml.find("<workbookPr").unwrap() < at && at < xml.find("<bookViews").unwrap(),
        "{xml}"
    );
}
