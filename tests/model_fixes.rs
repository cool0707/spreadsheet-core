//! What the model read or set differently from Excel, and what it could not
//! do: a rule of conditional formatting without `operator` (which Excel
//! reads as "between"), taking a hyperlink away from a cell, where the
//! summary rows and columns of a sheet's groups are, the width of the column
//! of a cell with a hyperlink.
use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    ConditionalFormattingOperatorValues,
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
    reader::xlsx::read_reader(Cursor::new(bytes)).unwrap()
}

/// The text of the part `name`.
fn part(file: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut f = archive.by_name(name).unwrap();
    let mut text = String::new();
    f.read_to_string(&mut text).unwrap();
    text
}

/// The package with `edit` applied to the text of its parts.
fn edit(file: &[u8], edit: impl Fn(&str, String) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        let data = match String::from_utf8(data) {
            Ok(text) => edit(&name, text).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        out.start_file(name, options).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

const SHEET: &str = "xl/worksheets/sheet1.xml";

#[test]
fn a_rule_without_operator_compares_between() {
    let mut book = umya_spreadsheet::new_file();
    book.sheet_mut(0)
        .unwrap()
        .cell_mut("A1")
        .set_value_number(1);
    let file = edit(&write(&book), |name, text| {
        if name != SHEET {
            return text;
        }
        text.replace(
            "</sheetData>",
            concat!(
                r#"</sheetData><conditionalFormatting sqref="A1:A5">"#,
                r#"<cfRule type="cellIs" priority="1"><formula>1</formula><formula>3</formula>"#,
                r#"</cfRule></conditionalFormatting>"#,
            ),
        )
    });
    let book = read(&file);
    let cf = &book.sheet(0).unwrap().conditional_formatting_collection()[0];
    assert_eq!(
        cf.conditional_collection()[0].operator(),
        &ConditionalFormattingOperatorValues::Between
    );
    // Written as it was read.
    let sheet = part(&write(&book), SHEET);
    assert!(!sheet.contains("operator="), "{sheet}");
}

#[test]
fn a_hyperlink_is_taken_away() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).unwrap();
    ws.cell_mut("B2").set_value("link");
    let mut link = umya_spreadsheet::Hyperlink::default();
    link.set_range(gridcraft_core::RangeRef::parse("B2").unwrap())
        .set_url("https://example.com/");
    ws.set_hyperlink(link);
    let file = write(&book);
    assert!(part(&file, SHEET).contains("<hyperlink "));
    let mut book = read(&file);
    let b2 = gridcraft_core::RangeRef::parse("B2").unwrap();
    assert_eq!(book.sheet_mut(0).unwrap().remove_hyperlinks(b2), 1);
    let file = write(&book);
    let sheet = part(&file, SHEET);
    assert!(!sheet.contains("hyperlink"), "{sheet}");
    let mut archive = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    if let Ok(mut rels) = archive.by_name("xl/worksheets/_rels/sheet1.xml.rels") {
        let mut text = String::new();
        rels.read_to_string(&mut text).unwrap();
        assert!(!text.contains("example.com"), "{text}");
    }
    let book = read(&file);
    let ws = book.sheet(0).unwrap();
    assert!(ws.hyperlink("B2").is_none());
    assert_eq!(ws.cell("B2").unwrap().value(), "link");
}

/// Reading a hyperlink does not give its column a width of its own: a column
/// the file has no `col` for keeps the sheet's default width.
#[test]
fn a_hyperlink_gives_its_column_no_width() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).unwrap();
    ws.cell_mut("C3").set_value("link");
    let mut link = umya_spreadsheet::Hyperlink::default();
    link.set_range(gridcraft_core::RangeRef::parse("C3").unwrap())
        .set_url("https://example.com/");
    ws.set_hyperlink(link);
    // (The cell made above gave its column a width: the file has none.)
    let file = edit(&write(&book), |name, text| {
        if name != SHEET {
            return text;
        }
        match (text.find("<cols>"), text.find("</cols>")) {
            (Some(a), Some(b)) => format!("{}{}", &text[..a], &text[b + "</cols>".len()..]),
            _ => text,
        }
    });
    assert!(!part(&file, SHEET).contains("<col "));
    // A hyperlink on a cell the data has, and one on a cell it has not.
    let file = edit(&file, |name, text| {
        if name != SHEET {
            return text;
        }
        text.replace(
            "</hyperlinks>",
            "<hyperlink ref=\"E5\" location=\"Sheet1!A1\"/></hyperlinks>",
        )
    });
    let book = read(&file);
    let sheet = book.sheet(0).unwrap();
    assert!(
        sheet.column_dimensions().is_empty(),
        "{:?}",
        sheet.column_dimensions()
    );
    assert!(sheet.hyperlink("C3").is_some());
    assert!(sheet.hyperlink("E5").is_some());
    // (A link makes no cell.)
    assert!(sheet.cell("E5").is_none());
    let file = write(&book);
    assert!(
        !part(&file, SHEET).contains("<col "),
        "{}",
        part(&file, SHEET)
    );
}

#[test]
fn the_summaries_of_groups_are_read_and_set() {
    let mut book = umya_spreadsheet::new_file();
    assert!(book.sheet(0).unwrap().outline_properties().is_none());
    book.sheet_mut(0)
        .unwrap()
        .outline_properties_mut()
        .set_summary_below(false);
    let file = write(&book);
    let sheet = part(&file, SHEET);
    assert!(
        sheet.contains(r#"<sheetPr><outlinePr summaryBelow="0"/></sheetPr>"#),
        "{sheet}"
    );
    // Read with what Excel writes besides.
    let file = edit(&file, |name, text| {
        if name == SHEET {
            text.replace(
                r#"<outlinePr summaryBelow="0"/>"#,
                r#"<outlinePr applyStyles="1" summaryBelow="0" summaryRight="0"/>"#,
            )
        } else {
            text
        }
    });
    let mut book = read(&file);
    let pr = book.sheet(0).unwrap().outline_properties().unwrap().clone();
    assert!(!pr.summary_below() && !pr.summary_right() && pr.apply_styles());
    assert!(pr.show_outline_symbols());
    let sheet = part(&write(&book), SHEET);
    assert!(
        sheet.contains(r#"<outlinePr applyStyles="1" summaryBelow="0" summaryRight="0"/>"#),
        "{sheet}"
    );
    book.sheet_mut(0)
        .unwrap()
        .outline_properties_mut()
        .set_summary_below(true)
        .set_summary_right(true);
    let sheet = part(&write(&book), SHEET);
    assert!(
        sheet.contains(r#"summaryBelow="1" summaryRight="1""#),
        "{sheet}"
    );
}

#[test]
fn the_settings_of_printing_are_read_and_set() {
    let mut book = umya_spreadsheet::new_file();
    let ws = book.sheet_mut(0).unwrap();
    ws.page_setup_mut()
        .set_draft(true)
        .set_cell_comments("atEnd")
        .set_errors("NA");
    ws.header_footer_mut()
        .set_different_first(true)
        .set_different_odd_even(true)
        .set_scale_with_doc(false)
        .set_first_header("&C1 & 2")
        .set_even_footer("&R&P");
    ws.header_footer_mut().odd_header_mut().set_value("&Lodd");
    let file = write(&book);
    let sheet = part(&file, SHEET);
    assert!(
        sheet.contains(r#"draft="1""#) && sheet.contains(r#"cellComments="atEnd""#),
        "{sheet}"
    );
    assert!(sheet.contains(r#"errors="NA""#), "{sheet}");
    assert!(
        sheet.contains(concat!(
            r#"<headerFooter differentOddEven="1" differentFirst="1" scaleWithDoc="0">"#,
            r#"<oddHeader>&amp;Lodd</oddHeader><evenFooter>&amp;R&amp;P</evenFooter>"#,
            r#"<firstHeader>&amp;C1 &amp; 2</firstHeader></headerFooter>"#,
        )),
        "{sheet}"
    );
    let book = read(&file);
    let ws = book.sheet(0).unwrap();
    assert!(ws.page_setup().draft());
    assert_eq!(ws.page_setup().cell_comments(), "atEnd");
    assert_eq!(ws.page_setup().errors(), "NA");
    let hf = ws.header_footer();
    assert!(hf.different_first() && hf.different_odd_even());
    assert!(!hf.scale_with_doc() && hf.align_with_margins());
    assert_eq!((hf.first_header(), hf.even_footer()), ("&C1 & 2", "&R&P"));
    assert_eq!((hf.even_header(), hf.first_footer()), ("", ""));
}

#[test]
fn filters_by_a_color_or_an_icon_are_read_and_set() {
    use umya_spreadsheet::{
        FilterColumn,
        FilterCriteria,
        PatternValues,
        Style,
    };
    let mut book = umya_spreadsheet::new_file();
    let mut style = Style::default();
    let fill = style.fill_mut().pattern_fill_mut();
    fill.set_pattern_type(PatternValues::Solid);
    fill.foreground_color_mut().set_argb_str("FFFFFF00");
    fill.background_color_mut().set_argb_str("FFFFFFFF");
    let id = book.add_differential_format(&style);
    assert_eq!(book.add_differential_format(&style), id);
    let ws = book.sheet_mut(0).unwrap();
    ws.set_auto_filter("A1:B5");
    let mut color = FilterColumn::default();
    color.set_column_id(0).set_color(Some(id), true);
    let mut icon = FilterColumn::default();
    icon.set_column_id(1).set_icon("3Arrows", Some(2));
    ws.auto_filter_mut().unwrap().add_filter_column(color);
    ws.auto_filter_mut().unwrap().add_filter_column(icon);
    let file = write(&book);
    let sheet = part(&file, SHEET);
    assert!(
        sheet.contains(&format!(
            r#"<filterColumn colId="0"><colorFilter dxfId="{id}"/></filterColumn>"#
        )),
        "{sheet}"
    );
    assert!(
        sheet.contains(
            r#"<filterColumn colId="1"><iconFilter iconSet="3Arrows" iconId="2"/></filterColumn>"#
        ),
        "{sheet}"
    );
    let styles = part(&file, "xl/styles.xml");
    assert!(styles.contains(r#"<fgColor rgb="FFFFFF00"/>"#), "{styles}");
    let book = read(&file);
    let columns = book
        .sheet(0)
        .unwrap()
        .auto_filter()
        .unwrap()
        .filter_columns();
    assert_eq!(
        columns[0].criteria(),
        Some(&FilterCriteria::Color {
            dxf_id:     Some(id),
            cell_color: true,
        })
    );
    assert_eq!(
        columns[1].criteria(),
        Some(&FilterCriteria::Icon {
            icon_set: "3Arrows".into(),
            icon_id:  Some(2),
        })
    );
    let style = book.differential_format(id).unwrap();
    let fill = style.fill().unwrap().pattern_fill().unwrap();
    assert_eq!(fill.foreground_color().unwrap().argb_str(), "FFFFFF00");
}
