//! The same workbook is written the same, byte for byte: what the writer
//! puts in an order of its own (the authors of the notes...) is in the order
//! of the model, and a workbook read and written once more is as it was.
use std::io::Cursor;

use umya_spreadsheet::{
    reader,
    writer,
};

fn write(book: &umya_spreadsheet::Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

#[test]
fn a_workbook_is_written_the_same_each_time() {
    let mut files: Vec<_> = std::fs::read_dir("./tests/test_files")
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "xlsx" || x == "xlsm"))
        // (Those that are quick to read and write.)
        .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() < 100_000))
        .collect();
    files.sort();
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let Ok(book) = reader::xlsx::read_reader(Cursor::new(&bytes[..])) else {
            continue;
        };
        let first = write(&book);
        assert!(write(&book) == first, "{}", path.display());
        let again = reader::xlsx::read_reader(Cursor::new(&first[..])).unwrap();
        assert!(write(&again) == first, "{} read again", path.display());
    }
}

/// The authors of the notes, in the order the notes name them first.
#[test]
fn the_authors_of_notes_are_written_in_their_order() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).unwrap();
    for (cell, author) in [
        ("A1", "b"),
        ("A2", "a"),
        ("A3", "c"),
        ("A4", "b"),
        ("A5", ""),
    ] {
        let mut note = umya_spreadsheet::Comment::default();
        note.new_comment(cell)
            .set_author(author)
            .set_text_string("x");
        ws.add_comments(note);
    }
    let file = write(&book);
    let mut zip = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("xl/comments1.xml").unwrap(), &mut xml).unwrap();
    assert!(
        xml.contains(
            "<authors><author>b</author><author>a</author><author>c</author><author></author></\
             authors>"
        ),
        "{xml}"
    );
}
