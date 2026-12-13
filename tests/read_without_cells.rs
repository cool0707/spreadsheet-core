//! A workbook read without the cells of its sheets.

use umya_spreadsheet::{XlsxError, reader::xlsx, writer};

#[test]
fn a_workbook_read_without_its_cells_has_the_rest() {
    let bytes = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let whole = xlsx::read_reader(std::io::Cursor::new(&bytes)).unwrap();
    let light = xlsx::read_reader_without_cells(std::io::Cursor::new(&bytes)).unwrap();
    assert!(!whole.cells_left_out());
    assert!(light.cells_left_out());
    assert_eq!(light.sheet_count(), whole.sheet_count());
    let mut had_cells = false;
    for (a, b) in whole
        .sheet_collection()
        .iter()
        .zip(light.sheet_collection())
    {
        assert_eq!(a.name(), b.name());
        had_cells |= !a.cell_collection().is_empty();
        // (Cells the model makes for what is put on them, a hyperlink, have no value.)
        assert!(
            b.cell_collection()
                .iter_collection()
                .all(|c| c.value().is_empty())
        );
        assert_eq!(a.has_drawing_object(), b.has_drawing_object());
        assert_eq!(a.merge_cells().len(), b.merge_cells().len());
    }
    assert!(had_cells);
    // (Written, it would lose them.)
    let written = writer::xlsx::write_writer(&light, &mut Vec::new());
    assert!(matches!(written, Err(XlsxError::CellsLeftOut)));
}

#[test]
fn a_protection_forbids_what_the_file_does_not_allow() {
    // (ECMA-376's defaults: what the element does not give.)
    let p = umya_spreadsheet::SheetProtection::default();
    assert!(p.format_cells() && p.insert_rows() && p.delete_columns() && p.sort());
    assert!(!p.objects() && !p.scenarios());
    assert!(!p.select_locked_cells() && !p.select_unlocked_cells());
}
