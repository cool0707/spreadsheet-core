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

/// The workbook in `tests/test_files`.
fn test_file(name: &str) -> umya_spreadsheet::Workbook {
    umya_spreadsheet::reader::xlsx::read(format!("./tests/test_files/{name}")).unwrap()
}

#[test]
fn the_font_shown_is_the_themes_for_a_font_of_the_theme() {
    // Saved by Excel: the name of the font shown.
    let book = test_file("charts_all_kinds_excel.xlsx");
    assert_eq!(book.shown_fonts().normal_font(), ("游ゴシック", 11.0));
    // Made with openpyxl: Calibri of the body font of a theme of Office 2007,
    // which Japanese Excel shows in ＭＳ Ｐゴシック (and English Excel in
    // Calibri, the Latin font).
    let book = test_file("charts_one_cell_anchor.xlsx");
    assert_eq!(book.default_font(), Some(("Calibri".to_string(), 11.0)));
    assert_eq!(book.shown_fonts().normal_font(), ("ＭＳ Ｐゴシック", 11.0));
    assert_eq!(
        book.font_metrics(),
        FontMetrics::of("ＭＳ Ｐゴシック", 11.0)
    );
    assert_eq!(
        book.shown_fonts_in("en-US").normal_font(),
        ("Calibri", 11.0)
    );
    // A font set by name is not the theme's.
    let mut book = test_file("charts_one_cell_anchor.xlsx");
    book.set_default_font("メイリオ", 11.0);
    assert_eq!(book.shown_fonts().normal_font(), ("メイリオ", 11.0));
    assert_eq!(
        written(&book)
            .sheet(0)
            .unwrap()
            .default_row_height(book.font_metrics()),
        18.75
    );
}

#[test]
fn rows_are_as_high_as_their_fonts_unless_excel_gave_them_a_height() {
    use umya_spreadsheet::drawingml::sizes::Sizes;
    let mut book = umya_spreadsheet::new_file();
    book.set_default_font("游ゴシック", 11.0);
    let ws = book.sheet_mut(0).unwrap();
    // A value in 20pt; a formatted cell without a value in 26pt; 8pt only
    // (the other cells of the row are of the Normal style's font).
    ws.cell_mut("A1")
        .set_value("x")
        .style_mut()
        .font_mut()
        .set_size(20.0);
    ws.cell_mut("A2")
        .set_value("x")
        .style_mut()
        .font_mut()
        .set_size(20.0);
    ws.cell_mut("B2").style_mut().font_mut().set_size(26.0);
    ws.cell_mut("A3")
        .set_value("x")
        .style_mut()
        .font_mut()
        .set_size(8.0);
    // Three lines wrapped.
    ws.cell_mut("A4")
        .set_value("a\nb\nc")
        .style_mut()
        .alignment_mut()
        .set_wrap_text(true);
    // A row of an 8pt style.
    let mut small = umya_spreadsheet::Style::default();
    small.font_mut().set_size(8.0);
    ws.row_dimension_mut(5).set_style(small);
    // A height without customHeight: Excel works the height out...
    ws.cell_mut("A6").set_value("x");
    ws.row_dimension_mut(6)
        .set_height(40.0)
        .set_custom_height(false);
    // ...unless the row was written by Excel (with a descent).
    ws.cell_mut("A7")
        .set_value("x")
        .style_mut()
        .font_mut()
        .set_size(20.0);
    ws.row_dimension_mut(7)
        .set_height(25.0)
        .set_custom_height(false)
        .set_descent(0.4);
    // By hand.
    ws.row_dimension_mut(8).set_height(30.0);
    let sizes = Sizes::of(book.sheet(0).unwrap(), &book.shown_fonts());
    let pt = |r: u32| sizes.h(r - 1) * 0.75;
    assert_eq!(pt(1), 33.0);
    assert_eq!(pt(2), 42.75);
    assert_eq!(pt(3), 18.75);
    assert_eq!(pt(4), 56.25);
    assert_eq!(pt(5), 12.75);
    assert_eq!(pt(6), 18.75);
    assert_eq!(pt(7), 24.75);
    assert_eq!(pt(8), 30.0);
    assert_eq!(pt(9), 18.75);
}
