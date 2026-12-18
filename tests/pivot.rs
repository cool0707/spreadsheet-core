//! Pivot tables in the model: read, laid out as Excel lays them out, made,
//! changed, refreshed and removed, with the commands that undo it.
//!
//! `excel_features.xlsx` (made by Japanese Excel) has on the sheet `集計` the
//! pivot table `担当別` (A3:E9) of the sheet `売上`: the sum of `金額` by
//! `担当` (rows) and `商品` (columns).
use std::io::{
    Cursor,
    Read,
};

use umya_spreadsheet::{
    Workbook,
    reader,
    structs::pivot::{
        CacheSource,
        DataFunction,
        NewPivotTable,
        PivotEdit,
        PivotError,
        PivotFieldPlace,
    },
    writer,
};

fn open() -> Workbook {
    reader::xlsx::read("./tests/test_files/excel_features.xlsx").unwrap()
}

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn part(file: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn sheet_index(book: &Workbook, name: &str) -> usize {
    book.sheet_collection()
        .iter()
        .position(|s| s.name() == name)
        .unwrap()
}

/// The values of the cells of `area` on the sheet, row by row.
fn values(
    book: &Workbook,
    sheet: &str,
    cols: std::ops::RangeInclusive<u32>,
    rows: std::ops::RangeInclusive<u32>,
) -> Vec<Vec<String>> {
    let ws = book.sheet_by_name(sheet).unwrap();
    rows.map(|r| {
        cols.clone()
            .map(|c| {
                ws.cell((c, r))
                    .map(|c| c.value().to_string())
                    .unwrap_or_default()
            })
            .collect()
    })
    .collect()
}

#[test]
fn read_into_the_model() {
    let book = open();
    let si = sheet_index(&book, "集計");
    let ws = book.sheet(si).unwrap();
    assert_eq!(ws.pivot_tables().len(), 1);
    let (t, cache) = book.pivot_table(si, "担当別").unwrap();
    assert_eq!(t.location().area(), "A3:E9");
    assert_eq!(cache.source().name(), Some("売上"));
    let names: Vec<&str> = cache.fields().iter().map(|f| f.name()).collect();
    assert_eq!(names, ["日付", "担当", "商品", "数量", "金額"]);
    assert_eq!(t.row_fields(), [1]);
    assert_eq!(t.col_fields(), [2]);
    assert_eq!(t.data_fields().len(), 1);
    assert_eq!(t.data_fields()[0].name(), "合計 / 金額");
    assert_eq!(t.data_fields()[0].function(), DataFunction::Sum);
    assert_eq!(book.pivot_table_at(si, (2, 5)).as_deref(), Some("担当別"));
    assert_eq!(book.pivot_table_at(si, (6, 5)), None);
}

#[test]
fn laid_out_as_excel_did() {
    let book = open();
    let si = sheet_index(&book, "集計");
    let excel = values(&book, "集計", 1..=5, 3..=9);
    let mut again = book.clone();
    let undo = again.lay_out_pivot_table(si, "担当別", true).unwrap();
    assert_eq!(values(&again, "集計", 1..=5, 3..=9), excel);
    let (t, _) = again.pivot_table(si, "担当別").unwrap();
    assert_eq!(t.location().area(), "A3:E9");
    assert_eq!(
        (
            t.location().first_header_row(),
            t.location().first_data_row(),
            t.location().first_data_col()
        ),
        (1, 2, 1)
    );
    // The items of the lines are those Excel wrote.
    let (read, _) = book.pivot_table(si, "担当別").unwrap();
    assert_eq!(t.row_items(), read.row_items());
    assert_eq!(t.col_items(), read.col_items());
    drop(again.run(undo));
}

#[test]
fn written_and_read_back() {
    let book = open();
    let file = write(&book);
    let table = part(&file, "xl/pivotTables/pivotTable1.xml");
    assert!(table.contains("name=\"担当別\""), "{table}");
    assert!(
        table.contains(
            "<location ref=\"A3:E9\" firstHeaderRow=\"1\" firstDataRow=\"2\" firstDataCol=\"1\"/>"
        ),
        "{table}"
    );
    assert!(
        table.contains("<dataField name=\"合計 / 金額\" fld=\"4\""),
        "{table}"
    );
    let rels = part(&file, "xl/pivotTables/_rels/pivotTable1.xml.rels");
    assert!(
        rels.contains("../pivotCache/pivotCacheDefinition1.xml"),
        "{rels}"
    );
    let cache = part(&file, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(
        cache.contains("<worksheetSource name=\"売上\"/>") || cache.contains("sheet=\"売上\""),
        "{cache}"
    );
    let workbook = part(&file, "xl/workbook.xml");
    assert!(
        workbook.contains("<pivotCaches><pivotCache cacheId=\"5\""),
        "{workbook}"
    );
    let types = part(&file, "[Content_Types].xml");
    assert!(
        types.contains("pivotTable+xml")
            && types.contains("pivotCacheDefinition+xml")
            && types.contains("pivotCacheRecords+xml")
    );

    let again = reader::xlsx::read_reader(Cursor::new(&file)).unwrap();
    let si = sheet_index(&again, "集計");
    let (t, cache) = again.pivot_table(si, "担当別").unwrap();
    let (was, was_cache) = book.pivot_table(si, "担当別").unwrap();
    assert_eq!(t.location(), was.location());
    assert_eq!(t.row_items(), was.row_items());
    assert_eq!(
        cache.records().map(<[_]>::len),
        was_cache.records().map(<[_]>::len)
    );
    assert_eq!(write(&again), file, "written the same once read back");
}

/// A sheet of sales on `データ` (A1:C7) and an empty sheet `表`.
fn sales() -> Workbook {
    let mut book = umya_spreadsheet::new_file();
    book.sheet_mut(0).unwrap().set_name("データ");
    let rows: [(&str, &str, f64); 6] = [
        ("東", "りんご", 100.0),
        ("西", "みかん", 50.0),
        ("東", "みかん", 30.0),
        ("西", "りんご", 70.0),
        ("東", "りんご", 20.0),
        ("南", "ぶどう", 10.0),
    ];
    let ws = book.sheet_mut(0).unwrap();
    for (c, h) in ["地域", "商品", "金額"].iter().enumerate() {
        ws.cell_mut((c as u32 + 1, 1)).set_value_string(*h);
    }
    for (r, (a, b, n)) in rows.iter().enumerate() {
        let r = r as u32 + 2;
        ws.cell_mut((1, r)).set_value_string(*a);
        ws.cell_mut((2, r)).set_value_string(*b);
        ws.cell_mut((3, r)).set_value_number(*n);
    }
    book.new_sheet("表").unwrap();
    book
}

fn new_table(book: &mut Workbook) -> (String, umya_spreadsheet::command::Command) {
    book.add_pivot_table(&NewPivotTable {
        source:   CacheSource::range("データ", "A1:C7"),
        sheet:    1,
        at:       (1, 3),
        name:     None,
        japanese: true,
    })
    .unwrap()
}

#[test]
fn made_changed_and_undone() {
    let mut book = sales();
    let (name, undo_add) = new_table(&mut book);
    assert_eq!(name, "ピボットテーブル1");
    assert_eq!(book.pivot_caches().len(), 1);
    let edits = [
        PivotEdit::Place {
            field:    0,
            place:    PivotFieldPlace::Row,
            position: None,
        },
        PivotEdit::Place {
            field:    1,
            place:    PivotFieldPlace::Column,
            position: None,
        },
        PivotEdit::AddData {
            field:         2,
            function:      DataFunction::Sum,
            name:          None,
            position:      None,
            number_format: None,
        },
    ];
    let undo_edit = book.edit_pivot_table(1, &name, &edits, true).unwrap();
    let (t, _) = book.pivot_table(1, &name).unwrap();
    assert_eq!(t.location().area(), "A3:E8");
    // Japanese Excel sorts kanji by their codes (Shift_JIS): 西 (90BC), 東
    // (938C), 南 (93EC).
    assert_eq!(
        values(&book, "表", 1..=5, 3..=8),
        [
            ["合計 / 金額", "列ラベル", "", "", ""],
            ["行ラベル", "ぶどう", "みかん", "りんご", "総計"],
            ["西", "", "50", "70", "120"],
            ["東", "", "30", "120", "150"],
            ["南", "10", "", "", "10"],
            ["総計", "10", "80", "190", "280"],
        ]
        .map(|r| r.map(str::to_string).to_vec())
        .to_vec()
    );

    // Filtered to みかん and りんご, the values counted.
    let show = book
        .pivot_table(1, &name)
        .unwrap()
        .0
        .item_position(book.pivot_caches().first().unwrap(), 1, "ぶどう")
        .unwrap();
    let (t, cache) = book.pivot_table(1, &name).unwrap();
    let all: Vec<u32> = (0..t.fields()[1]
        .items()
        .unwrap()
        .iter()
        .filter(|i| i.kind().is_none())
        .count() as u32)
        .filter(|&i| i != show)
        .collect();
    let _ = cache;
    let undo_filter = book
        .edit_pivot_table(
            1,
            &name,
            &[
                PivotEdit::Show {
                    field:   1,
                    visible: Some(all),
                },
                PivotEdit::SetData {
                    index:         0,
                    function:      Some(DataFunction::Count),
                    name:          None,
                    number_format: None,
                    position:      None,
                },
            ],
            true,
        )
        .unwrap();
    assert_eq!(
        values(&book, "表", 1..=4, 3..=7),
        [
            ["個数 / 金額", "列ラベル", "", ""],
            ["行ラベル", "みかん", "りんご", "総計"],
            ["西", "1", "1", "2"],
            ["東", "1", "2", "3"],
            ["総計", "2", "3", "5"],
        ]
        .map(|r| r.map(str::to_string).to_vec())
        .to_vec()
    );
    // Undone: as it was before.
    drop(book.run(undo_filter));
    assert_eq!(
        book.pivot_table(1, &name).unwrap().0.location().area(),
        "A3:E8"
    );
    assert_eq!(values(&book, "表", 1..=1, 9..=9), [[String::new()]]);
    drop(book.run(undo_edit));
    drop(book.run(undo_add));
    assert!(book.sheet(1).unwrap().pivot_tables().is_empty());
    assert!(book.pivot_caches().is_empty());
    assert_eq!(
        values(&book, "表", 1..=3, 3..=5),
        vec![vec![String::new(); 3]; 3]
    );
}

#[test]
fn refreshed_from_the_cells() {
    let mut book = sales();
    let (name, _) = new_table(&mut book);
    book.edit_pivot_table(
        1,
        &name,
        &[
            PivotEdit::Place {
                field:    1,
                place:    PivotFieldPlace::Row,
                position: None,
            },
            PivotEdit::AddData {
                field:         2,
                function:      DataFunction::Sum,
                name:          None,
                position:      None,
                number_format: None,
            },
        ],
        false,
    )
    .unwrap();
    assert_eq!(values(&book, "表", 1..=2, 3..=7)[4], ["Grand Total", "280"]);
    book.sheet_mut(0)
        .unwrap()
        .cell_mut("C2")
        .set_value_number(1000.0);
    book.sheet_mut(0)
        .unwrap()
        .cell_mut("B7")
        .set_value_string("もも");
    let undo = book.refresh_pivot_table(1, &name, false).unwrap();
    assert_eq!(
        values(&book, "表", 1..=2, 3..=7),
        [
            ["Row Labels", "Sum of 金額"],
            ["みかん", "80"],
            ["りんご", "1090"],
            ["もも", "10"],
            ["Grand Total", "1180"],
        ]
        .map(|r| r.map(str::to_string).to_vec())
        .to_vec()
    );
    drop(book.run(undo));
    assert_eq!(values(&book, "表", 1..=2, 7..=7), [["Grand Total", "280"]]);
}

#[test]
fn removed_with_its_cache() {
    let mut book = sales();
    let (name, _) = new_table(&mut book);
    let undo = book.remove_pivot_table(1, &name).unwrap();
    assert!(book.pivot_caches().is_empty());
    drop(book.run(undo));
    assert_eq!(book.pivot_caches().len(), 1);
    assert_eq!(book.sheet(1).unwrap().pivot_tables().len(), 1);
    // The sheet of the table removed: its cache goes.
    book.remove_sheet(1).unwrap();
    assert!(book.pivot_caches().is_empty());
}

#[test]
fn errors_leave_it_as_it_was() {
    let mut book = sales();
    let (name, _) = new_table(&mut book);
    let before = values(&book, "表", 1..=3, 1..=20);
    let err = book.edit_pivot_table(
        1,
        &name,
        &[PivotEdit::Place {
            field:    9,
            place:    PivotFieldPlace::Row,
            position: None,
        }],
        true,
    );
    assert_eq!(err.unwrap_err(), PivotError::NoField);
    assert_eq!(values(&book, "表", 1..=3, 1..=20), before);
    let err = book.add_pivot_table(&NewPivotTable {
        source:   CacheSource::range("データ", "A1:C7"),
        sheet:    1,
        at:       (2, 4),
        name:     None,
        japanese: true,
    });
    assert_eq!(err.unwrap_err(), PivotError::Overlap);
}

#[test]
fn sources_follow_renamed_sheets_and_lines() {
    let mut book = sales();
    new_table(&mut book);
    book.set_sheet_name(0, "元データ").unwrap();
    assert_eq!(book.pivot_caches()[0].source().sheet(), Some("元データ"));
    book.edit_lines(
        "元データ",
        &umya_spreadsheet::helper::rewrite::LineEdit::insert_rows(3, 2),
    )
    .unwrap();
    assert_eq!(book.pivot_caches()[0].source().area(), Some("A1:C9"));
}

#[test]
fn values_below_a_field_of_columns_have_no_subtotals() {
    let mut book = sales();
    let (name, _) = new_table(&mut book);
    book.edit_pivot_table(
        1,
        &name,
        &[
            PivotEdit::Place {
                field:    1,
                place:    PivotFieldPlace::Row,
                position: None,
            },
            PivotEdit::Place {
                field:    0,
                place:    PivotFieldPlace::Column,
                position: None,
            },
            PivotEdit::AddData {
                field:         2,
                function:      DataFunction::Sum,
                name:          None,
                position:      None,
                number_format: None,
            },
            PivotEdit::AddData {
                field:         2,
                function:      DataFunction::Count,
                name:          None,
                position:      None,
                number_format: None,
            },
        ],
        true,
    )
    .unwrap();
    let (t, _) = book.pivot_table(1, &name).unwrap();
    assert_eq!(t.location().area(), "A3:I9");
    let got = values(&book, "表", 1..=9, 3..=5);
    let want = [
        ["", "列ラベル", "", "", "", "", "", "", ""],
        [
            "",
            "西",
            "",
            "東",
            "",
            "南",
            "",
            "全体の 合計 / 金額",
            "全体の 個数 / 金額",
        ],
        [
            "行ラベル",
            "合計 / 金額",
            "個数 / 金額",
            "合計 / 金額",
            "個数 / 金額",
            "合計 / 金額",
            "個数 / 金額",
            "",
            "",
        ],
    ];
    assert_eq!(got, want.map(|r| r.map(str::to_string).to_vec()).to_vec());
}

/// A table given filters stays where it is, its filters above it, as Excel
/// keeps it; it goes down only when there is no room above it, and stays
/// where it went when its filters are taken away.
#[test]
fn filters_go_above_the_table() {
    let mut book = sales();
    let (name, _) = new_table(&mut book);
    let place = |book: &mut Workbook, name: &str, field: usize, place: PivotFieldPlace| {
        book.edit_pivot_table(
            1,
            name,
            &[PivotEdit::Place {
                field,
                place,
                position: None,
            }],
            true,
        )
        .unwrap();
        book.pivot_table(1, name)
            .unwrap()
            .0
            .location()
            .area()
            .to_string()
    };
    book.edit_pivot_table(
        1,
        &name,
        &[
            PivotEdit::Place {
                field:    0,
                place:    PivotFieldPlace::Row,
                position: None,
            },
            PivotEdit::AddData {
                field:         2,
                function:      DataFunction::Sum,
                name:          None,
                position:      None,
                number_format: None,
            },
        ],
        true,
    )
    .unwrap();
    assert_eq!(
        book.pivot_table(1, &name).unwrap().0.location().area(),
        "A3:B7"
    );
    assert_eq!(place(&mut book, &name, 1, PivotFieldPlace::Page), "A3:B7");
    assert_eq!(
        values(&book, "表", 1..=2, 1..=3),
        [["商品", "(すべて)"], ["", ""], ["行ラベル", "合計 / 金額"]]
            .map(|r| r.map(str::to_string).to_vec())
            .to_vec()
    );
    // Two filters: no room above for them, the table goes down a row.
    let place2 = place(&mut book, &name, 2, PivotFieldPlace::Page);
    assert_eq!(place2, "A4:B8");
    assert_eq!(
        values(&book, "表", 1..=1, 1..=4),
        [["商品"], ["金額"], [""], ["行ラベル"]]
            .map(|r| r.map(str::to_string).to_vec())
            .to_vec()
    );
    // The filters taken away: it stays.
    place(&mut book, &name, 2, PivotFieldPlace::Hidden);
    assert_eq!(place(&mut book, &name, 1, PivotFieldPlace::Hidden), "A4:B8");
    assert_eq!(
        values(&book, "表", 1..=1, 1..=4),
        [[""], [""], [""], ["行ラベル"]]
            .map(|r| r.map(str::to_string).to_vec())
            .to_vec()
    );
}

#[test]
fn refreshed_on_opening_and_when_the_source_changes() {
    // (ピボットテーブル オプション > データ:
    // ファイルを開くときにデータを更新する, and 自動更新.)
    let mut book = sales();
    new_table(&mut book);
    let id = book.pivot_caches()[0].id();
    let cache = book.pivot_cache(id).unwrap();
    assert!(!cache.refresh_on_load());
    assert!(cache.enable_refresh());
    assert_eq!(cache.auto_refresh(), None);
    let cache = book
        .pivot_caches_mut()
        .iter_mut()
        .find(|c| c.id() == id)
        .unwrap();
    cache.set_refresh_on_load(true);
    cache.set_auto_refresh(true);
    let file = write(&book);
    let xml = part(&file, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(xml.contains(r#"refreshOnLoad="1""#), "{xml}");
    // (The extLst last, as the schema has it.)
    assert!(
        xml.find("<cacheFields").unwrap() < xml.find("<extLst").unwrap(),
        "{xml}"
    );
    assert!(xml.ends_with("</extLst></pivotCacheDefinition>"), "{xml}");
    assert!(
        xml.contains(&format!(
            r#"<ext uri="{}" xmlns:xlpar="{}"><xlpar:autoRefresh>1</xlpar:autoRefresh></ext>"#,
            umya_spreadsheet::structs::pivot::AUTO_REFRESH_EXT_URI,
            umya_spreadsheet::structs::pivot::AUTO_REFRESH_NS
        )),
        "{xml}"
    );
    // Read back, and turned off: the element is given the value, not added
    // again.
    let mut again = reader::xlsx::read_reader(Cursor::new(&file)).unwrap();
    let cache = again
        .pivot_caches_mut()
        .iter_mut()
        .find(|c| c.id() == id)
        .unwrap();
    assert!(cache.refresh_on_load());
    assert_eq!(cache.auto_refresh(), Some(true));
    cache.set_refresh_on_load(false);
    cache.set_auto_refresh(false);
    let xml = part(&write(&again), "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(!xml.contains("refreshOnLoad"), "{xml}");
    assert_eq!(xml.matches("autoRefresh>0<").count(), 1, "{xml}");
    // An element Excel wrote (in an ext of another uri, its namespace declared
    // on the root) is read wherever it is.
    let xml = xml
        .replace(umya_spreadsheet::structs::pivot::AUTO_REFRESH_EXT_URI, "{00000000-0000-0000-0000-000000000000}")
        .replace(r#" xmlns:xlpar="http://schemas.microsoft.com/office/spreadsheetml/2024/pivotAutoRefresh""#, "")
        .replace("xlpar:autoRefresh>0<", "xlpar:autoRefresh>1<")
        .replace(
            "<pivotCacheDefinition ",
            r#"<pivotCacheDefinition xmlns:xlpar="http://schemas.microsoft.com/office/spreadsheetml/2024/pivotAutoRefresh" "#,
        );
    let file = replace_part(
        &write(&again),
        "xl/pivotCache/pivotCacheDefinition1.xml",
        &xml,
    );
    let read = reader::xlsx::read_reader(Cursor::new(&file)).unwrap();
    assert_eq!(read.pivot_cache(id).unwrap().auto_refresh(), Some(true));
    // The cells of its source, the names of the fields first.
    let (si, area) = book.pivot_source_area(id).unwrap();
    assert_eq!(book.sheet_collection()[si].name(), "データ");
    assert_eq!(area, [1, 1, 3, 7]);
}

/// The file with the part `name` given `text` instead.
fn replace_part(file: &[u8], name: &str, text: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let entry = f.name().to_string();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        out.start_file(&*entry, zip::write::SimpleFileOptions::default())
            .unwrap();
        let data = if entry == name {
            text.as_bytes().to_vec()
        } else {
            bytes
        };
        std::io::Write::write_all(&mut out, &data).unwrap();
    }
    out.finish().unwrap().into_inner()
}
