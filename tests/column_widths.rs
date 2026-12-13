//! The widths of columns as Excel's 列の幅 has them, from the default font of
//! the workbook; a column without a width of its own is written as wide as the
//! sheet's default.

use umya_spreadsheet::metrics::FontMetrics;

fn written(book: &umya_spreadsheet::Workbook) -> umya_spreadsheet::Workbook {
    let mut bytes = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(book, &mut bytes).unwrap();
    umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(&bytes)).unwrap()
}

#[test]
fn widths_are_those_of_the_default_font() {
    let mut book = umya_spreadsheet::new_file();
    book.set_default_font("游ゴシック", 11.0);
    let font = book.font_metrics();
    assert_eq!(font, FontMetrics::YU_GOTHIC_11);
    let ws = book.sheet_mut(0).unwrap();
    ws.set_column_width(2, 20.0, font);
    // A column given only a format, and one given nothing.
    ws.column_dimension_by_number_mut(3).set_hidden(true);
    ws.column_dimension_by_number_mut(3).set_hidden(false);
    ws.column_dimension_by_number_mut(4)
        .style_mut()
        .font_mut()
        .set_bold(true);
    assert_eq!(ws.column_width(1, font), 8.38);
    assert_eq!(ws.column_width(2, font), 20.0);
    assert_eq!(ws.column_width(4, font), 8.38);

    let back = written(&book);
    let ws = back.sheet(0).unwrap();
    assert_eq!(ws.column_dimension_by_number(2).unwrap().width(), 20.625);
    assert!(
        ws.column_dimension_by_number(3).is_none(),
        "a column that gives nothing"
    );
    assert_eq!(
        ws.column_dimension_by_number(4).unwrap().width(),
        9.0,
        "the sheet's default"
    );
    assert_eq!(ws.column_width(4, font), 8.38);
    assert_eq!(ws.default_row_height(font), 18.75);
    assert_eq!(ws.sheet_format_properties().default_row_height(), 18.75);
}

#[test]
fn a_new_workbook_of_calibri_has_its_widths() {
    let mut book = umya_spreadsheet::new_file();
    book.set_default_font("Calibri", 11.0);
    let font = book.font_metrics();
    let ws = book.sheet_mut(0).unwrap();
    ws.column_dimension_by_number_mut(1).set_hidden(true);
    assert_eq!(
        ws.column_width(1, font),
        8.43,
        "a hidden column keeps its width"
    );
    assert_eq!(ws.column_width(2, font), 8.43);
    let back = written(&book);
    assert_eq!(
        back.sheet(0)
            .unwrap()
            .column_dimension_by_number(1)
            .unwrap()
            .width(),
        9.140625
    );
}
