//! A workbook with a chart of every kind `ChartSpec` makes, for opening in
//! Excel (does it open without a repair, and is each chart of its kind?):
//! `cargo run --example charts_all_kinds` writes
//! `tests/result_files/charts_all_kinds.xlsx`. Each chart is named by its
//! kind and titled with what Excel calls it.

use gridcraft_core::RangeRef;
use umya_spreadsheet::{
    drawingml::{
        chart_spec::{
            ChartKind,
            ChartSpec,
            ChartTitle,
        },
        sizes::Sizes,
    },
    structs::drawing::spreadsheet::{
        ObjectName,
        ObjectPlace,
    },
};

fn main() {
    let mut book = umya_spreadsheet::new_file();
    {
        let sheet = book.sheet_mut(0).unwrap();
        for (col, name) in ["", "東京", "大阪", "福岡", "札幌"].iter().enumerate() {
            if col > 0 {
                sheet.cell_mut((col as u32 + 1, 1)).set_value_string(*name);
            }
        }
        for row in 2..=6u32 {
            sheet
                .cell_mut((1, row))
                .set_value_string(format!("{}月", row - 1));
            for col in 2..=5u32 {
                sheet
                    .cell_mut((col, row))
                    .set_value_number(f64::from(row * 7 % 11 + col * 3));
            }
        }
    }
    let sizes = Sizes::of(
        book.sheet(0).unwrap(),
        &umya_spreadsheet::metrics::ShownFonts::plain("游ゴシック", 11.0),
    );
    for (n, kind) in ChartKind::all().enumerate() {
        // (The x values of a scatter or bubble chart: the numbers of column B.)
        let source = if kind.xy() { "B2:E6" } else { "A1:E6" };
        let mut spec =
            ChartSpec::from_source(&book, 0, RangeRef::parse(source).unwrap(), None, kind);
        spec.title = ChartTitle::Text(format!("{} ({})", kind.label(true), kind.name()));
        if !kind.pie() {
            spec.category_title = Some("月".to_string());
            spec.value_title = Some("売上".to_string());
        }
        let (col, row) = (8 + (n as u32 % 4) * 8, 1 + (n as u32 / 4) * 16);
        let place = ObjectPlace::Cells {
            from_col: col,
            from_row: row,
            to_col:   col + 7,
            to_row:   row + 15,
        };
        let name = ObjectName::Given(kind.name().to_string());
        book.add_chart(0, &sizes, &spec, Some(place), name, "ja-JP")
            .unwrap();
    }
    let path = std::path::Path::new("./tests/result_files/charts_all_kinds.xlsx");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    umya_spreadsheet::writer::xlsx::write(&book, path).unwrap();
    println!("{}: {} charts", path.display(), ChartKind::all().count());
}
