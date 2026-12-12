//! The type of the workbook part is that of the file's extension (`.xlsm`,
//! `.xltx`, ...), which Excel checks: it does not open an `.xlsm` whose
//! workbook part is that of an `.xlsx`. A workbook is written with the type it
//! was read with, the macro-enabled form of it when it has a VBA project.
use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    Workbook,
    reader,
    writer,
};

const SHEET: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
const MACRO: &str = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";
const TEMPLATE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";
const TEMPLATE_MACRO: &str = "application/vnd.ms-excel.template.macroEnabled.main+xml";

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn content_types(bytes: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("[Content_Types].xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// The type the workbook part has.
fn workbook_type(bytes: &[u8]) -> String {
    let xml = content_types(bytes);
    let at = xml.find("PartName=\"/xl/workbook.xml\"").unwrap();
    let tag = &xml[xml[..at].rfind('<').unwrap()..];
    let tag = &tag[..tag.find('>').unwrap()];
    let start = tag.find("ContentType=\"").unwrap() + "ContentType=\"".len();
    tag[start..][..tag[start..].find('"').unwrap()].to_string()
}

/// `bytes` with the workbook part's type `to`.
fn with_type(bytes: &[u8], to: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let from = workbook_type(bytes);
    for index in 0..archive.len() {
        let mut part = archive.by_index(index).unwrap();
        let mut data = Vec::new();
        part.read_to_end(&mut data).unwrap();
        if part.name() == "[Content_Types].xml" {
            data = String::from_utf8(data)
                .unwrap()
                .replace(&from, to)
                .into_bytes();
        }
        output
            .start_file(part.name(), zip::write::SimpleFileOptions::default())
            .unwrap();
        output.write_all(&data).unwrap();
    }
    output.finish().unwrap().into_inner()
}

fn read(bytes: Vec<u8>) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes)).unwrap()
}

#[test]
fn the_workbook_keeps_the_type_it_was_read_with() {
    let new = write(&umya_spreadsheet::new_file());
    assert_eq!(workbook_type(&new), SHEET);
    for t in [SHEET, MACRO, TEMPLATE, TEMPLATE_MACRO] {
        let book = read(with_type(&new, t));
        assert!(!book.has_macros());
        assert_eq!(workbook_type(&write(&book)), t, "read as {t}");
    }
}

#[test]
fn a_vba_project_makes_it_macro_enabled() {
    let new = write(&umya_spreadsheet::new_file());
    for (t, with_vba) in [
        (SHEET, MACRO),
        (MACRO, MACRO),
        (TEMPLATE, TEMPLATE_MACRO),
        (TEMPLATE_MACRO, TEMPLATE_MACRO),
    ] {
        let mut book = read(with_type(&new, t));
        // (What the project holds does not matter here.)
        book.set_macros_code(vec![0u8; 512]);
        assert_eq!(workbook_type(&write(&book)), with_vba, "read as {t}");
    }
}

/// The `Default` types of `bytes`: (extension, type).
fn defaults(bytes: &[u8]) -> Vec<(String, String)> {
    let xml = content_types(bytes);
    xml.split("<Default ")
        .skip(1)
        .map(|tag| {
            let value = |name: &str| {
                let start = tag.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
                tag[start..][..tag[start..].find('"').unwrap()].to_string()
            };
            (value("Extension"), value("ContentType"))
        })
        .collect()
}

/// A workbook with the picture `name` (of `sample1.png`) on its sheet.
fn with_picture(name: &str) -> Workbook {
    let mut book = umya_spreadsheet::new_file();
    let mut marker = umya_spreadsheet::drawing::spreadsheet::MarkerType::default();
    marker.set_coordinate("B3");
    let data = std::fs::read("./images/sample1.png").unwrap();
    let image = umya_spreadsheet::drawing::spreadsheet::DrawingAnchor::new_image_with_dimensions(
        10, 10, name, data, marker,
    );
    book.sheet_mut(0).unwrap().add_image(image);
    book
}

#[test]
fn an_extension_in_capitals_has_its_type() {
    // Excel keeps the name of the file of a picture inserted (`image1.JPG`).
    let bytes = write(&with_picture("photo.JPG"));
    assert!(
        defaults(&bytes).contains(&("JPG".to_string(), "image/jpeg".to_string())),
        "{}",
        content_types(&bytes)
    );
    // And so after it is read and written again.
    let again = write(&read(bytes));
    assert!(
        defaults(&again)
            .iter()
            .any(|(e, t)| e == "JPG" && t == "image/jpeg")
    );
}

#[test]
fn an_extension_of_the_file_read_keeps_its_type() {
    // Excel names a picture pasted `image1.tmp`, of the type `image/png`.
    let bytes = write(&with_picture("photo.tmp"));
    let bytes = {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let mut part = archive.by_index(index).unwrap();
            let mut data = Vec::new();
            part.read_to_end(&mut data).unwrap();
            if part.name() == "[Content_Types].xml" {
                data = String::from_utf8(data)
                    .unwrap()
                    .replace(
                        "<Default Extension=\"xml\"",
                        "<Default Extension=\"tmp\" ContentType=\"image/png\"/><Default \
                         Extension=\"xml\"",
                    )
                    .into_bytes();
            }
            output
                .start_file(part.name(), zip::write::SimpleFileOptions::default())
                .unwrap();
            output.write_all(&data).unwrap();
        }
        output.finish().unwrap().into_inner()
    };
    let again = write(&read(bytes));
    assert!(
        defaults(&again).contains(&("tmp".to_string(), "image/png".to_string())),
        "{}",
        content_types(&again)
    );
}
