//! `NumberingFormat::is_built_in`: whether the file names a format by its
//! id alone, or defines it in its `numFmts` (even under a built-in id).
use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    reader,
    writer,
};

fn rewrite_styles(file: &[u8], edit: impl Fn(String) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "xl/styles.xml" {
            data = edit(String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn a_format_the_file_defines_is_not_built_in() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).unwrap();
    ws.cell_mut("A1").set_value_number(1.0);
    ws.style_mut("A1")
        .number_format_mut()
        .set_number_format_id(14);
    ws.cell_mut("A2").set_value_number(1.0);
    ws.style_mut("A2")
        .number_format_mut()
        .set_format_code("0.000");
    let mut file = Vec::new();
    writer::xlsx::write_writer(&book, &mut file).unwrap();

    let format = |file: &[u8], at: &str| {
        let book = reader::xlsx::read_reader(Cursor::new(file)).unwrap();
        let f = book
            .sheet(0)
            .unwrap()
            .style(at)
            .number_format()
            .unwrap()
            .clone();
        (
            f.number_format_id(),
            f.format_code().to_string(),
            f.is_built_in(),
        )
    };
    assert_eq!(format(&file, "A1"), (14, "m/d/yyyy".into(), true));
    assert!(!format(&file, "A2").2);

    // A workbook that defines id 14 itself (as one made elsewhere may).
    let file = rewrite_styles(&file, |xml| {
        let at = xml.find("<numFmts").unwrap();
        let close = at + xml[at..].find('>').unwrap() + 1;
        format!(
            "{}<numFmt numFmtId=\"14\" formatCode=\"d/m/yyyy\"/>{}",
            &xml[..close],
            &xml[close..]
        )
    });
    assert_eq!(format(&file, "A1"), (14, "d/m/yyyy".into(), false));
}
