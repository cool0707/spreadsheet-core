//! Commands that undo one another (`umya_spreadsheet::command`): what an edit
//! is about to change taken as a command, run after the edit, puts the
//! workbook back as it was, written byte for byte the same; the command that
//! gives makes the edit again.
use std::io::Cursor;

use umya_spreadsheet::{
    DefinedName,
    Workbook,
    command::{
        BookPart,
        Command,
        SheetPart,
    },
    reader,
    writer,
};

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

/// Three sheets: the first refers to the second in a formula, a name, a
/// conditional format and a data validation.
fn book() -> Workbook {
    let mut book = umya_spreadsheet::new_file();
    book.new_sheet("Data").unwrap();
    book.new_sheet("Last").unwrap();
    let ws = book.sheet_mut(0).unwrap();
    ws.cell_mut("A1").set_formula("Data!B2*2");
    ws.cell_mut("A2").set_value_number(3);
    ws.cell_mut("A3").set_formula("SUM(A1:A2)");
    let data = book.sheet_mut(1).unwrap();
    data.cell_mut("B2").set_value_number(21);
    let mut name = DefinedName::default();
    name.set_name("Total");
    name.set_text("Data!$B$2");
    book.defined_names_mut().push(name);
    let mut local = DefinedName::default();
    local.set_name("Here");
    local.set_text("Last!$A$1");
    local.set_local_sheet_id(2);
    book.defined_names_mut().push(local);
    // (Written and read: as a file has it.)
    reader::xlsx::read_reader(Cursor::new(write(&book))).unwrap()
}

#[test]
fn a_sheet_removed_is_put_back_with_what_referred_to_it() {
    let mut book = book();
    let before = write(&book);
    let undo = book.remove_sheet_undoable(1).unwrap();
    assert_eq!(book.sheet_count(), 2);
    assert!(
        book.sheet(0)
            .unwrap()
            .cell("A1")
            .unwrap()
            .formula()
            .contains("#REF!")
    );
    // (The name local to the last sheet keeps its sheet.)
    let here = book
        .defined_names()
        .iter()
        .find(|d| d.name() == "Here")
        .unwrap();
    assert_eq!(here.local_sheet_id(), 1);
    let after = write(&book);
    let redo = book.run(undo).unwrap();
    assert_eq!(book.sheet_count(), 3);
    assert!(write(&book) == before, "put back");
    assert_eq!(
        book.sheet(0).unwrap().cell("A1").unwrap().formula(),
        "Data!B2*2"
    );
    // Made again, undone again.
    let undo = book.run(redo).unwrap();
    assert!(write(&book) == after, "made again");
    book.run(undo).unwrap();
    assert!(write(&book) == before, "put back again");
}

#[test]
fn parts_of_a_sheet_and_of_the_workbook_are_put_back() {
    let mut book = book();
    let before = write(&book);
    let undo = Command::Group(vec![
        book.sheet_parts_now(0, &[SheetPart::Merges, SheetPart::Views, SheetPart::Look])
            .unwrap(),
        book.book_parts_now(&[BookPart::Names, BookPart::Protection]),
        book.cells_now(0, &[(2, 2), (1, 2)]).unwrap(),
    ]);
    let ws = book.sheet_mut(0).unwrap();
    ws.add_merge_cells("C3:D4");
    ws.set_tab_color(
        umya_spreadsheet::Color::default()
            .set_argb_str("FFFF0000")
            .to_owned(),
    );
    ws.sheet_views_mut().sheet_view_list_mut()[0].set_zoom_scale(150);
    ws.cell_mut("B2").set_value("new");
    ws.cell_mut("A2").set_value_number(4);
    book.defined_names_mut().clear();
    book.workbook_protection_mut().set_lock_structure(true);
    let after = write(&book);
    assert!(after != before);
    let redo = book.run(undo).unwrap();
    assert!(write(&book) == before, "put back");
    assert!(book.sheet(0).unwrap().cell("B2").is_none());
    let undo = book.run(redo).unwrap();
    assert!(write(&book) == after, "made again");
    book.run(undo).unwrap();
    assert!(write(&book) == before, "put back again");
}

#[test]
fn a_group_that_fails_leaves_the_workbook_as_it_was() {
    let mut book = book();
    let before = write(&book);
    let cmd = Command::Group(vec![
        book.cells_now(0, &[(5, 5)]).unwrap(),
        Command::TakeSheet {
            at:    0,
            names: None,
        },
        Command::TakeSheet {
            at:    9,
            names: None,
        },
    ]);
    book.sheet_mut(0).unwrap().cell_mut("E5").set_value("x");
    let made = write(&book);
    assert!(book.run(cmd).is_err());
    assert!(write(&book) == made);
    assert!(made != before);
}

#[test]
fn a_sheet_added_is_taken_out_with_the_names_as_they_were() {
    // The names put back before the sheet is taken out, or after: the same.
    for names_first in [true, false] {
        let mut book = book();
        let before = write(&book);
        let names = book.book_parts_now(&[BookPart::Names]);
        book.new_sheet("Added").unwrap();
        let at = book.sheet_count() - 1;
        let mut local = DefinedName::default();
        local.set_name("Mine");
        local.set_text("Added!$A$1");
        local.set_local_sheet_id(at as u32);
        book.defined_names_mut().push(local);
        let after = write(&book);
        let take = Command::TakeSheet { at, names: None };
        let undo = Command::Group(if names_first {
            vec![names, take]
        } else {
            vec![take, names]
        });
        let redo = book.run(undo).unwrap();
        assert!(write(&book) == before, "put back");
        let undo = book.run(redo).unwrap();
        assert!(write(&book) == after, "made again");
        book.run(undo).unwrap();
        assert!(write(&book) == before, "put back again");
    }
}
