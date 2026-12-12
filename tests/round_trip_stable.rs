//! Writing is stable: a test workbook read and written, then read and written
//! again, gives the same package both times (the same parts, each with the
//! same bytes). What the first writing changes of a file
//! (`round_trip_drops.rs`) is not counted here; what is checked is that the
//! model reads all of what it writes, so that a second pass changes nothing
//! more.
//!
//! The first writing can also be compared with one made earlier, to see what a
//! change of the reader or the writer does to the files written:
//! `ROUND_TRIP_SNAPSHOT_WRITE=<dir>` saves what each workbook is written as,
//! `ROUND_TRIP_SNAPSHOT=<dir>` compares with what was saved there.

use std::{
    collections::BTreeMap,
    io::{
        Cursor,
        Read,
    },
    path::Path,
};

use umya_spreadsheet::{
    reader,
    writer,
};

/// The workbooks of `tests/test_files`, by name.
fn workbooks() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir("./tests/test_files").unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.ends_with(".xlsx") || name.ends_with(".xlsm") {
            out.push((name, std::fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

fn round_trip(bytes: &[u8]) -> Option<Vec<u8>> {
    let book = reader::xlsx::read_reader(Cursor::new(bytes)).ok()?;
    let mut out = Vec::new();
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    Some(out)
}

/// The parts of a package, by name.
fn parts(file: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        out.insert(f.name().to_string(), data);
    }
    out
}

/// Where two packages differ: the parts only one has, and those whose bytes
/// differ (with the place of the first difference).
fn differences(name: &str, a: &[u8], b: &[u8], out: &mut Vec<String>) {
    let (a, b) = (parts(a), parts(b));
    for part in a.keys().filter(|p| !b.contains_key(*p)) {
        out.push(format!("{name}: {part} is only in the first"));
    }
    for part in b.keys().filter(|p| !a.contains_key(*p)) {
        out.push(format!("{name}: {part} is only in the second"));
    }
    for (part, data) in &a {
        let Some(other) = b.get(part) else { continue };
        if data != other {
            let at = data
                .iter()
                .zip(other)
                .position(|(x, y)| x != y)
                .unwrap_or(data.len().min(other.len()));
            let from = at.saturating_sub(60);
            let show =
                |d: &[u8]| String::from_utf8_lossy(&d[from..d.len().min(at + 60)]).into_owned();
            out.push(format!(
                "{name}: {part} differs at {at}:\n    {:?}\n    {:?}",
                show(data),
                show(other)
            ));
        }
    }
}

/// The workbooks whose second writing still differs from the first (with the
/// same meaning), and only the third is the same as the second.
/// `drawing_picture.xlsx`: its drawing declares the namespace of DrawingML on
/// each element that uses it. The first writing keeps such an anchor as it
/// was read (with the declarations, now beside the one of the root); read
/// again, the declarations are redundant and the anchor is written from the
/// model. (To go when the drawing is read by namespace: `ROADMAP.md` M2.)
const SETTLES_LATER: &[&str] = &["drawing_picture.xlsx"];

#[test]
fn a_second_round_trip_changes_nothing() {
    let saved = std::env::var("ROUND_TRIP_SNAPSHOT").ok();
    let save = std::env::var("ROUND_TRIP_SNAPSHOT_WRITE").ok();
    let mut found = Vec::new();
    let mut read = 0;
    for (name, bytes) in workbooks() {
        // (A file the reader refuses, as one with a password, is not a round
        // trip.)
        let Some(first) = round_trip(&bytes) else {
            continue;
        };
        read += 1;
        let second =
            round_trip(&first).unwrap_or_else(|| panic!("{name}: what was written is not read"));
        if SETTLES_LATER.contains(&name.as_str()) {
            let third = round_trip(&second).unwrap();
            differences(&name, &second, &third, &mut found);
        } else {
            differences(&name, &first, &second, &mut found);
        }
        if let Some(dir) = &save {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(Path::new(dir).join(&name), &first).unwrap();
        }
        if let Some(dir) = &saved {
            let before = std::fs::read(Path::new(dir).join(&name)).unwrap();
            let mut changed = Vec::new();
            differences(&name, &before, &first, &mut changed);
            found.extend(
                changed
                    .into_iter()
                    .map(|c| format!("(against the snapshot) {c}")),
            );
        }
    }
    assert!(read > 50, "only {read} workbooks were read");
    assert!(
        found.is_empty(),
        "{} differences:\n{}",
        found.len(),
        found.join("\n")
    );
}
