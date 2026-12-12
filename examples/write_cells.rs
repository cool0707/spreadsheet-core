//! Times building and writing a sheet of 600,000 cells (60,000 rows of 10
//! columns: numbers, text of 1,000 kinds, a few formats), and reading it
//! back. `cargo run --release --example write_cells`
use std::time::Instant;

fn main() {
    let rows: u32 = std::env::args()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(60_000);
    let start = Instant::now();
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    for row in 1..=rows {
        for col in 1..=10u32 {
            let cell = sheet.cell_mut((col, row));
            match col % 3 {
                0 => {
                    cell.set_value_string(format!("text {}", (row * col) % 1000));
                }
                1 => {
                    cell.set_value_number(f64::from(row) * 1.5 + f64::from(col));
                }
                _ => {
                    cell.set_formula(format!("A{row}+{col}"));
                }
            }
            if col == 4 {
                cell.style_mut().number_format_mut().set_format_code("0.00");
            }
            if col == 7 {
                cell.style_mut().font_mut().set_bold(true);
            }
        }
    }
    println!("build: {:?}", start.elapsed());
    for round in 0..3 {
        let start = Instant::now();
        let mut out = std::io::Cursor::new(Vec::new());
        umya_spreadsheet::writer::xlsx::write_writer(&book, &mut out).unwrap();
        println!(
            "write {round}: {:?} ({} bytes)",
            start.elapsed(),
            out.get_ref().len()
        );
        if round == 2 {
            let start = Instant::now();
            let again =
                umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(out.into_inner()))
                    .unwrap();
            println!(
                "read: {:?} ({} cells)",
                start.elapsed(),
                again
                    .sheet(0)
                    .unwrap()
                    .cell_collection()
                    .iter_collection()
                    .count()
            );
        }
    }
}
