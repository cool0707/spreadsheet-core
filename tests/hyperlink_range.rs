//! A hyperlink's `ref` can be a range: Excel gives a range one link ("リンクの
//! 挿入" on cells selected), and a merged cell's link has the merged area. The
//! sheet keeps each link with its range, so every cell of it keeps the link
//! when the file is saved again.

use std::io::{
    Cursor,
    Read,
    Write,
};

use gridcraft_core::RangeRef;
use umya_spreadsheet::{
    Hyperlink,
    Workbook,
    reader,
    writer,
};
use zip::{
    ZipArchive,
    ZipWriter,
    write::SimpleFileOptions,
};

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

/// Rewrite the first worksheet with `edit`.
fn patch_sheet(bytes: &[u8], edit: impl Fn(String) -> String) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().to_string();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if name == "xl/worksheets/sheet1.xml" {
            let before = String::from_utf8(data).unwrap();
            let after = edit(before.clone());
            assert_ne!(before, after, "the patch changed nothing");
            data = after.into_bytes();
        }
        out.start_file(name, SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn read(bytes: Vec<u8>) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes)).unwrap()
}

fn range(a1: &str) -> RangeRef {
    RangeRef::parse(a1).unwrap()
}

fn link(a1: &str, url: &str) -> Hyperlink {
    let mut h = Hyperlink::default();
    h.set_range(range(a1)).set_url(url);
    h
}

fn book_with_link_on_merged_cell() -> Workbook {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    sheet.add_merge_cells("A1:A2");
    sheet.cell_mut("A1").set_value("link");
    let mut hyperlink = link("A1", "Sheet1!C3");
    hyperlink.set_location(true);
    sheet.set_hyperlink(hyperlink);
    book
}

#[test]
fn hyperlink_on_a_range_is_kept_with_its_range() {
    let bytes = patch_sheet(&write(&book_with_link_on_merged_cell()), |xml| {
        xml.replace(r#"<hyperlink ref="A1""#, r#"<hyperlink ref="A1:A2""#)
    });

    let book = read(bytes);
    let sheet = book.sheet(0).unwrap();
    let hyperlink = sheet.hyperlink("A1").unwrap();
    assert_eq!(hyperlink.url(), "Sheet1!C3");
    assert!(hyperlink.location());
    assert_eq!(hyperlink.range(), range("A1:A2"));
    assert_eq!(sheet.hyperlink("A2"), Some(hyperlink));
    assert!(sheet.hyperlink("A3").is_none());
    // Saved again as it was read: one link for the range.
    let xml = sheet_xml(&write(&book));
    assert!(
        xml.contains(r#"<hyperlink ref="A1:A2" location="Sheet1!C3"/>"#),
        "{xml}"
    );
}

#[test]
fn hyperlink_without_a_cell_reference_is_dropped() {
    let bytes = patch_sheet(&write(&book_with_link_on_merged_cell()), |xml| {
        xml.replace(r#"<hyperlink ref="A1""#, "<hyperlink")
    });

    let book = read(bytes);
    let sheet = book.sheet(0).unwrap();
    assert!(sheet.hyperlinks().is_empty());
    assert_eq!(sheet.cell("A1").unwrap().value(), "link");
}

#[test]
fn a_link_given_to_a_range_takes_the_place_of_one_of_the_same_range() {
    // (As Excel 2021's Ctrl+K and Hyperlinks.Add.)
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    sheet.set_hyperlink(link("A1:B2", "https://a.example/"));
    sheet.set_hyperlink(link("D1", "https://d.example/"));
    // B2:C3 meets A1:B2: both stay. A1:B2 again: in place of it.
    sheet.set_hyperlink(link("B2:C3", "https://b.example/"));
    sheet.set_hyperlink(link("A1:B2", "https://a2.example/"));
    let urls: Vec<(String, &str)> = sheet
        .hyperlinks()
        .iter()
        .map(|h| (h.range().a1(), h.url()))
        .collect();
    assert_eq!(
        urls,
        [
            ("D1".to_string(), "https://d.example/"),
            ("B2:C3".to_string(), "https://b.example/"),
            ("A1:B2".to_string(), "https://a2.example/")
        ]
    );
    // The links of a range: those that hold it or lie in it.
    assert_eq!(sheet.hyperlinks_of(range("B2")).count(), 2);
    assert_eq!(sheet.hyperlinks_of(range("C3:F9")).count(), 0);
    assert_eq!(sheet.remove_hyperlinks(range("C3:F9")), 0);
    assert_eq!(sheet.remove_hyperlinks(range("A1:D3")), 3);
    assert!(sheet.hyperlinks().is_empty());
}

#[test]
fn links_go_with_the_cells_moved_and_copied() {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    sheet.cell_mut("A1").set_value("a");
    sheet.set_hyperlink(link("A1:A2", "https://a.example/"));
    sheet.set_hyperlink(link("E5", "https://e.example/"));
    sheet.copy_range("A1:B2", 4, 4);
    assert_eq!(sheet.hyperlink("E5").unwrap().url(), "https://a.example/");
    assert_eq!(sheet.hyperlink("E6").unwrap().range(), range("E5:E6"));
    assert!(sheet.hyperlink("A1").is_some());
    sheet.move_range("A1:A2", 0, 2);
    assert!(sheet.hyperlink("A1").is_none());
    assert_eq!(sheet.hyperlink("C2").unwrap().range(), range("C1:C2"));
    assert_eq!(sheet.hyperlinks().len(), 2);
}

/// The XML of the first worksheet.
fn sheet_xml(bytes: &[u8]) -> String {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}
