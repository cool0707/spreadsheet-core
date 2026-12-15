//! The pictures of the headers and footers (`legacyDrawingHF`): put,
//! written, read back, changed and taken away.
use std::{
    collections::HashMap,
    io::{
        Cursor,
        Read,
    },
};

use umya_spreadsheet::{
    HeaderFooterPicture,
    Workbook,
    reader,
    writer,
};

/// A picture of 3 × 2 pixels.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 2, 8, 2, 0,
    0, 0, 18, 22, 241, 77, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 65, 12, 48,
    198, 127, 0, 59, 216, 5, 251, 57, 77, 150, 165, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn save(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn parts(file: &[u8]) -> HashMap<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = HashMap::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        out.insert(
            f.name().to_string(),
            String::from_utf8_lossy(&data).into_owned(),
        );
    }
    out
}

fn read(file: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(file)).unwrap()
}

#[test]
fn the_pictures_of_the_headers_and_footers() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).unwrap();
    ws.cell_mut("A1").set_value("x");
    ws.header_footer_mut().odd_header_mut().set_value("&L&G");
    let pictures = vec![
        HeaderFooterPicture {
            at:     "LH".into(),
            title:  "logo".into(),
            width:  45.0,
            height: 30.0,
            data:   PNG.to_vec(),
        },
        HeaderFooterPicture {
            at:     "CFFIRST".into(),
            title:  "a & b".into(),
            width:  2.25,
            height: 1.5,
            data:   PNG.to_vec(),
        },
    ];
    ws.set_header_footer_pictures(&pictures);
    assert_eq!(ws.header_footer_pictures(), pictures);

    let file = save(&book);
    let files = parts(&file);
    let sheet = &files["xl/worksheets/sheet1.xml"];
    let at = sheet.find("<legacyDrawingHF").expect(sheet);
    let id = sheet[at..]
        .split("r:id=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let rels = &files["xl/worksheets/_rels/sheet1.xml.rels"];
    let rel = rels
        .split("<Relationship ")
        .find(|r| r.contains(&format!("Id=\"{id}\"")))
        .expect(rels);
    assert!(rel.contains("/vmlDrawing"), "{rel}");
    let vml = files
        .iter()
        .find(|(k, _)| k.ends_with(".vml"))
        .map(|(_, v)| v)
        .unwrap();
    assert!(
        vml.contains("<v:shape id=\"LH\"") && vml.contains("width:45pt;height:30pt;"),
        "{vml}"
    );
    assert!(vml.contains("o:title=\"a &amp; b\""), "{vml}");
    assert!(files.keys().any(|k| k.starts_with("xl/media/")));
    assert!(files["[Content_Types].xml"].contains("vml"));

    // Read back, kept when saved again, changed.
    let mut book = read(&file);
    assert_eq!(book.sheet(0).unwrap().header_footer_pictures(), pictures);
    let again = read(&save(&book));
    assert_eq!(again.sheet(0).unwrap().header_footer_pictures(), pictures);
    book.sheet_mut(0)
        .unwrap()
        .set_header_footer_pictures(&pictures[1..]);
    let file = save(&book);
    let book = read(&file);
    assert_eq!(
        book.sheet(0).unwrap().header_footer_pictures(),
        &pictures[1..]
    );
    assert_eq!(
        parts(&file)
            .keys()
            .filter(|k| k.starts_with("xl/media/"))
            .count(),
        1
    );

    // Taken away: the drawing goes.
    let mut book = book;
    book.sheet_mut(0).unwrap().set_header_footer_pictures(&[]);
    let files = parts(&save(&book));
    assert!(!files["xl/worksheets/sheet1.xml"].contains("legacyDrawingHF"));
    assert!(
        !files
            .keys()
            .any(|k| k.ends_with(".vml") || k.starts_with("xl/media/"))
    );
}
