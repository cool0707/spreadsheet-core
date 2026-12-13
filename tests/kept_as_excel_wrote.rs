//! What Excel writes that the model had left out, found in workbooks Excel
//! saved, written again as read: cells without a value or a style and rows
//! of the default style marked `customFormat` (Excel counts them in the used
//! range of the sheet), the numbers of the frames of the notes (Excel names
//! the notes' shapes by them: `Comment 4097`), the revision of the workbook
//! (`xr:revisionPtr`) and the calculation chain (`calcChain.xml`, of the
//! cells that still have formulas).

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

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn read(bytes: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes.to_vec())).unwrap()
}

fn part(bytes: &[u8], name: &str) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut file = archive.by_name(name).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    Some(text)
}

/// `bytes` with its parts passed through `edit` and `added`.
fn changed(bytes: &[u8], edit: impl Fn(&str, String) -> String, added: &[(&str, &str)]) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let name = file.name().to_string();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        let data = match String::from_utf8(data) {
            Ok(text) => edit(&name, text).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        output
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        output.write_all(&data).unwrap();
    }
    for (name, text) in added {
        output
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        output.write_all(text.as_bytes()).unwrap();
    }
    output.finish().unwrap().into_inner()
}

/// A new workbook with `A1` = 1, `A2` = `=A1*2` and `A3` = `=A2*2`.
fn with_formula() -> Vec<u8> {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    sheet.cell_mut("A1").set_value_number(1);
    sheet.cell_mut("A2").set_formula("A1*2");
    sheet.cell_mut("A3").set_formula("A2*2");
    write(&book)
}

#[test]
fn empty_cells_and_rows_of_the_default_style_are_kept() {
    let bytes = changed(
        &with_formula(),
        |name, text| {
            if name == "xl/worksheets/sheet1.xml" {
                text.replace(
                    "</sheetData>",
                    "<row r=\"47\" spans=\"1:24\"><c r=\"F47\"/><c r=\"M47\"/></row><row r=\"49\" \
                     customFormat=\"1\"/></sheetData>",
                )
            } else {
                text
            }
        },
        &[],
    );
    let sheet = part(&write(&read(&bytes)), "xl/worksheets/sheet1.xml").unwrap();
    assert!(sheet.contains("<c r=\"F47\"/><c r=\"M47\"/>"), "{sheet}");
    let row = &sheet[sheet.find("<row r=\"49\"").unwrap()..];
    let row = &row[..row.find('>').unwrap()];
    assert!(row.contains("customFormat=\"1\""), "{row}");
}

#[test]
fn the_frames_of_the_notes_keep_their_numbers() {
    let mut book = umya_spreadsheet::new_file();
    let mut comment = umya_spreadsheet::Comment::default();
    comment.new_comment("B2");
    comment.set_text_string("note");
    book.sheet_mut(0).unwrap().add_comments(comment);
    let bytes = changed(
        &write(&book),
        |name, text| {
            if name.ends_with(".vml") {
                text.replace("_x0000_s1025", "_x0000_s4097")
                    .replace("data=\"1\"", "data=\"4\"")
            } else {
                text
            }
        },
        &[],
    );
    let written = write(&read(&bytes));
    let vml = part(&written, "xl/drawings/vmlDrawing1.vml").unwrap();
    assert!(vml.contains("_x0000_s4097"), "{vml}");
    assert!(vml.contains("data=\"4\""), "{vml}");
    // A note added gets a number of its own, after the others in the block
    // the drawing has.
    let mut book = read(&written);
    let mut comment = umya_spreadsheet::Comment::default();
    comment.new_comment("C3");
    comment.set_text_string("new");
    book.sheet_mut(0).unwrap().add_comments(comment);
    let vml = part(&write(&book), "xl/drawings/vmlDrawing1.vml").unwrap();
    assert!(
        vml.contains("_x0000_s4097") && vml.contains("_x0000_s4098"),
        "{vml}"
    );
    assert!(vml.contains("data=\"4\""), "{vml}");
}

#[test]
fn the_revision_of_the_workbook_is_kept() {
    let revision = "<xr:revisionPtr revIDLastSave=\"0\" \
                    documentId=\"8_{E207D90C-CCFC-46FD-BE53-A17F7468B3D8}\" \
                    xr6:coauthVersionLast=\"47\" xr6:coauthVersionMax=\"47\" \
                    xr10:uidLastSave=\"{00000000-0000-0000-0000-000000000000}\"/>";
    let bytes = changed(
        &with_formula(),
        |name, text| {
            if name == "xl/workbook.xml" {
                text.replacen("<bookViews>", &format!("{revision}<bookViews>"), 1)
            } else {
                text
            }
        },
        &[],
    );
    let xml = part(&write(&read(&bytes)), "xl/workbook.xml").unwrap();
    let at = xml
        .find("documentId=\"8_{E207D90C")
        .unwrap_or_else(|| panic!("{xml}"));
    assert!(at < xml.find("<bookViews").unwrap(), "{xml}");
}

#[test]
fn the_calculation_chain_of_the_cells_with_formulas_is_kept() {
    // A2 has a formula, A1 not (Excel asks to repair a chain naming it).
    let chain = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<calcChain \
                 xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><c r=\"A2\" i=\"1\" \
                 l=\"1\"/><c r=\"A1\"/><c r=\"A3\"/></calcChain>";
    let bytes = changed(
        &with_formula(),
        |name, text| {
            match name {
            "xl/_rels/workbook.xml.rels" => text.replace(
                "</Relationships>",
                "<Relationship Id=\"rId99\" \
                 Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain\" \
                 Target=\"calcChain.xml\"/></Relationships>",
            ),
            _ => text,
        }
        },
        &[("xl/calcChain.xml", chain)],
    );
    let written = write(&read(&bytes));
    let xml = part(&written, "xl/calcChain.xml").expect("the chain kept");
    assert!(xml.contains("<c r=\"A2\" i=\"1\" l=\"1\"/>"), "{xml}");
    assert!(!xml.contains("r=\"A1\""), "{xml}");
    // Each with its sheet (Excel does not open one without).
    assert!(xml.contains("<c r=\"A3\" i=\"1\"/>"), "{xml}");
    assert!(
        part(&written, "xl/_rels/workbook.xml.rels")
            .unwrap()
            .contains("calcChain.xml")
    );
    assert!(
        part(&written, "[Content_Types].xml")
            .unwrap()
            .contains("calcChain+xml")
    );
    // Without the formulas, no chain.
    let mut book = read(&written);
    let sheet = book.sheet_mut(0).unwrap();
    sheet.cell_mut("A2").set_value_number(2);
    sheet.cell_mut("A3").set_value_number(4);
    assert_eq!(part(&write(&book), "xl/calcChain.xml"), None);
}

#[test]
fn an_entry_of_the_chain_marked_an_array_formula_is_left_out_when_the_cell_has_none() {
    // A2 is marked an array formula (`a`), but it is a plain one now.
    let chain = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<calcChain \
                 xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><c r=\"A2\" i=\"1\" \
                 a=\"1\"/><c r=\"A3\" i=\"1\"/></calcChain>";
    let bytes = changed(
        &with_formula(),
        |name, text| {
            match name {
            "xl/_rels/workbook.xml.rels" => text.replace(
                "</Relationships>",
                "<Relationship Id=\"rId99\" \
                 Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain\" \
                 Target=\"calcChain.xml\"/></Relationships>",
            ),
            _ => text,
        }
        },
        &[("xl/calcChain.xml", chain)],
    );
    let xml = part(&write(&read(&bytes)), "xl/calcChain.xml").expect("the chain kept");
    assert!(!xml.contains("r=\"A2\""), "{xml}");
    assert!(xml.contains("<c r=\"A3\" i=\"1\"/>"), "{xml}");
}
