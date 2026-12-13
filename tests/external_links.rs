//! The links to other workbooks (`Workbook::external_links`): read, changed,
//! added, taken away, and written so that they read back the same.
use std::io::{
    Cursor,
    Read,
};

use umya_spreadsheet::{
    ExternalCell,
    ExternalLink,
    ExternalValue,
    Workbook,
    reader,
    writer,
};

fn save(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn read(file: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(file)).unwrap()
}

fn part(file: &[u8], name: &str) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut f = archive.by_name(name).ok()?;
    let mut out = String::new();
    f.read_to_string(&mut out).unwrap();
    Some(out)
}

#[test]
fn the_links_of_a_workbook() {
    let book = reader::xlsx::read("./tests/test_files/excel_features.xlsx").unwrap();
    let links = book.external_links();
    assert_eq!(links.len(), 1);
    let l = &links[0];
    assert_eq!(l.target.as_deref(), Some("features-other.xlsx"));
    assert_eq!(
        l.absolute.as_deref(),
        Some(r"file:///C:\Users\Cool0707\AppData\Local\Temp\xljs-fixture\features-other.xlsx")
    );
    assert!(!l.unsaved && !l.refresh_error);
    assert_eq!(l.sheets, ["Sheet1"]);
    assert_eq!(
        l.values,
        [ExternalCell {
            sheet: 0,
            col:   1,
            row:   1,
            value: ExternalValue::Number(42.0),
        }]
    );
    // Written as read.
    assert_eq!(read(&save(&book)).external_links(), links);
}

#[test]
fn links_are_changed_added_and_taken_away() {
    let mut book = reader::xlsx::read("./tests/test_files/excel_features.xlsx").unwrap();
    let mut links = book.external_links();
    // Changed: to another workbook, with other values.
    links[0].target = Some("other.xlsx".into());
    links[0].absolute = Some("file:///D:/data/other.xlsx".into());
    links[0].values = vec![
        ExternalCell {
            sheet: 0,
            col:   2,
            row:   3,
            value: ExternalValue::Text("a & b".into()),
        },
        ExternalCell {
            sheet: 0,
            col:   1,
            row:   3,
            value: ExternalValue::Bool(true),
        },
        ExternalCell {
            sheet: 0,
            col:   1,
            row:   1,
            value: ExternalValue::Error("#N/A".into()),
        },
    ];
    // Added before it: a workbook never saved.
    let mut fresh = ExternalLink::new("Book2", None, true);
    fresh.sheets = vec!["Sheet1".into(), "表".into()];
    fresh.values = vec![ExternalCell {
        sheet: 1,
        col:   1,
        row:   2,
        value: ExternalValue::Number(1.5),
    }];
    let want = vec![fresh, links[0].clone()];
    book.set_external_links(&want);
    let file = save(&book);
    let got = read(&file).external_links();
    assert_eq!(got.len(), 2);
    for (g, w) in got.iter().zip(&want) {
        let mut values = w.values.clone();
        values.sort_by_key(|c| (c.sheet, c.row, c.col));
        assert_eq!(
            (&g.target, &g.absolute, g.unsaved, &g.sheets, &g.values),
            (&w.target, &w.absolute, w.unsaved, &w.sheets, &values)
        );
    }
    let wb = part(&file, "xl/workbook.xml").unwrap();
    assert_eq!(wb.matches("<externalReference ").count(), 2, "{wb}");

    // Not found when read again.
    let mut book = read(&file);
    let mut links = book.external_links();
    links[1].refresh_error = true;
    book.set_external_links(&links);
    let file = save(&book);
    assert!(read(&file).external_links()[1].refresh_error);

    // Taken away: the parts go.
    let mut book = read(&file);
    book.set_external_links(&[]);
    let file = save(&book);
    assert!(read(&file).external_links().is_empty());
    assert!(
        !part(&file, "xl/workbook.xml")
            .unwrap()
            .contains("externalReference")
    );
    let mut archive = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    assert!(
        (0..archive.len()).all(|i| !archive.by_index(i).unwrap().name().contains("externalLink"))
    );
}
