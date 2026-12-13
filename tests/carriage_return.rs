//! A CR in the text of a cell is written as Excel writes it (`_x000D_`): read
//! back, it is there.

#[test]
fn a_cr_in_a_cell_is_read_back() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).unwrap();
    ws.cell_mut("A1").set_value_string(" a\r\nb\n c ");
    ws.cell_mut("A2").set_value_string("x_x000D_y");
    let mut bytes = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&book, &mut bytes).unwrap();
    let back = umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(&bytes)).unwrap();
    let ws = back.sheet(0).unwrap();
    assert_eq!(ws.value("A1"), " a\r\nb\n c ");
    assert_eq!(ws.value("A2"), "x_x000D_y");
}
