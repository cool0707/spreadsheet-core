//! Drawings read by namespace: the same drawings written with other
//! prefixes than Office's (and the drawing's namespace as the default one)
//! are read into the model as they are with Office's, and written alike.

use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    reader,
    writer,
};

/// The file with each part passed through `edit` (the binary parts as they
/// are).
fn rewrite(bytes: &[u8], edit: impl Fn(&str, String) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let name = file.name().to_string();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        let data = match String::from_utf8(data) {
            Ok(xml) => edit(&name, xml).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        output.start_file(name, options).unwrap();
        output.write_all(&data).unwrap();
    }
    output.finish().unwrap().into_inner()
}

/// The drawings of a file written by the model.
fn drawings_written(bytes: &[u8]) -> Vec<(String, String)> {
    let book = reader::xlsx::read_reader(Cursor::new(bytes), true).unwrap();
    let mut out = Cursor::new(Vec::new());
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(out.into_inner())).unwrap();
    let mut list = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let name = file.name().to_string();
        if !name.starts_with("xl/drawings/") || name.ends_with(".vml") {
            continue;
        }
        let mut xml = String::new();
        file.read_to_string(&mut xml).unwrap();
        list.push((name, xml));
    }
    list.sort();
    list
}

/// A drawing with the namespace of the drawing as the default one, and
/// DrawingML's with the prefix `d`.
fn other_prefixes(xml: &str) -> String {
    xml.replace("<xdr:", "<")
        .replace("</xdr:", "</")
        .replace("xmlns:xdr=", "xmlns=")
        .replace("<a:", "<d:")
        .replace("</a:", "</d:")
        .replace("xmlns:a=", "xmlns:d=")
}

#[test]
fn drawings_read_by_namespace() {
    for file in [
        "drawing_shapes.xlsx",
        "drawing_picture.xlsx",
        "excel_features.xlsx",
        "activex_controls.xlsm",
        "aaa.xlsm",
    ] {
        let bytes = std::fs::read(format!("tests/test_files/{file}")).unwrap();
        let renamed = rewrite(&bytes, |name, xml| {
            if name.starts_with("xl/drawings/drawing") && name.ends_with(".xml") {
                let out = other_prefixes(&xml);
                assert_ne!(out, xml, "{file} {name}");
                out
            } else {
                xml
            }
        });
        let want = drawings_written(&bytes);
        assert!(!want.is_empty(), "{file}");
        assert_eq!(drawings_written(&renamed), want, "{file}");
    }
}
