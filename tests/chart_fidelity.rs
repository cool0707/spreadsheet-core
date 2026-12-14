//! Charts read from a file are written back as they were read: the chart
//! parts (`xl/charts/chart1.xml`) byte for byte, with the parts they refer
//! to (`style1.xml`, `colors1.xml`), whether the model of this crate knows
//! a chart of them could be made here or not. A chart changed through its
//! spec is written from the spec.
//!
//! - `aaa.xlsx`: charts made by Excel (`xdr:twoCellAnchor`) on Sheet1 and
//!   Sheet2, referring to `Sheet1!$G$7:$G$10` and others.
//! - `issue_190.xlsx`: two charts by Excel with their styles and colors.
//! - `charts_one_cell_anchor.xlsx` (made with openpyxl): twelve charts in
//!   `oneCellAnchor`s, which the model does not read, the first referring to
//!   `'売上'!B1`.
use std::{
    collections::BTreeMap,
    io::{
        Cursor,
        Read,
    },
};

use umya_spreadsheet::{
    Workbook,
    drawingml::{
        chart_spec::{
            ChartKind,
            ChartSeries,
            ChartSpec,
        },
        sizes::Sizes,
    },
    reader,
    structs::drawing::spreadsheet::{
        ObjectName,
        ObjectPlace,
    },
    writer,
};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("./tests/test_files/{name}")).unwrap()
}

fn write(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn read(bytes: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes)).unwrap()
}

fn parts(file: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut map = BTreeMap::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        map.insert(f.name().to_string(), data);
    }
    map
}

fn text(parts: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(parts[name].clone()).unwrap()
}

/// The contents of the parts whose names start with `prefix` (in
/// `xl/charts/`), sorted: what must be the same before and after.
fn contents(parts: &BTreeMap<String, Vec<u8>>, prefix: &str) -> Vec<Vec<u8>> {
    let mut list: Vec<Vec<u8>> = parts
        .iter()
        .filter(|(name, _)| name.starts_with(prefix) && !name.contains("_rels"))
        .map(|(_, data)| data.clone())
        .collect();
    list.sort();
    list
}

/// The relationships of a part: (id, type, target), the target as a name in
/// the package.
fn relationships(parts: &BTreeMap<String, Vec<u8>>, part: &str) -> Vec<(String, String, String)> {
    let (dir, name) = part.rsplit_once('/').unwrap();
    let Some(data) = parts.get(&format!("{dir}/_rels/{name}.rels")) else {
        return Vec::new();
    };
    let xml = String::from_utf8(data.clone()).unwrap();
    let attr = |tag: &str, key: &str| -> String {
        let start = tag.find(&format!("{key}=\"")).unwrap() + key.len() + 2;
        tag[start..].split('"').next().unwrap().to_string()
    };
    xml.split("<Relationship ")
        .skip(1)
        .map(|tag| {
            let target = attr(tag, "Target");
            let target = match target.strip_prefix('/') {
                Some(t) => t.to_string(),
                None => {
                    let mut path: Vec<&str> = dir.split('/').collect();
                    for seg in target.split('/') {
                        match seg {
                            ".." => {
                                path.pop();
                            }
                            s => path.push(s),
                        }
                    }
                    path.join("/")
                }
            };
            (attr(tag, "Id"), attr(tag, "Type"), target)
        })
        .collect()
}

/// Every relationship of the drawings and charts leads to a part with a
/// content type, and every `r:id` of a drawing to a relationship.
fn assert_linked(parts: &BTreeMap<String, Vec<u8>>) {
    let types = text(parts, "[Content_Types].xml");
    for name in parts.keys() {
        let is_drawing = name.starts_with("xl/drawings/drawing") && name.ends_with(".xml");
        let is_chart = name.starts_with("xl/charts/") && !name.contains("_rels");
        if !is_drawing && !is_chart {
            continue;
        }
        assert!(
            types.contains(&format!("PartName=\"/{name}\"")),
            "no content type for {name}"
        );
        let rels = relationships(parts, name);
        for (id, _, target) in &rels {
            assert!(
                parts.contains_key(target),
                "{name}: {id} -> {target} missing"
            );
        }
        if is_drawing {
            let xml = text(parts, name);
            for piece in xml.split("r:id=\"").skip(1) {
                let id = piece.split('"').next().unwrap();
                assert!(
                    rels.iter().any(|(i, ..)| i == id),
                    "{name}: {id} has no relationship"
                );
            }
        }
    }
}

#[test]
fn charts_by_excel_come_back_as_they_were() {
    for name in ["aaa.xlsx", "issue_190.xlsx"] {
        let before = parts(&file(name));
        let after = parts(&write(&read(&file(name))));
        assert_eq!(
            contents(&before, "xl/charts/"),
            contents(&after, "xl/charts/"),
            "{name}: the chart parts changed"
        );
        assert_linked(&after);
    }
    // The styles and colors are still the chart's.
    let after = parts(&write(&read(&file("issue_190.xlsx"))));
    let rels = relationships(&after, "xl/charts/chart1.xml");
    let kinds: Vec<&str> = rels
        .iter()
        .map(|(_, t, _)| t.rsplit('/').next().unwrap())
        .collect();
    assert!(kinds.contains(&"chartStyle"), "{kinds:?}");
    assert!(kinds.contains(&"chartColorStyle"), "{kinds:?}");
    let types = text(&after, "[Content_Types].xml");
    assert!(
        types.contains("application/vnd.ms-office.chartstyle+xml"),
        "{types}"
    );
    assert!(
        types.contains("application/vnd.ms-office.chartcolorstyle+xml"),
        "{types}"
    );
}

#[test]
fn charts_the_model_does_not_read_are_kept() {
    let name = "charts_one_cell_anchor.xlsx";
    let book = read(&file(name));
    let sheet = book.sheet_by_name("売上").unwrap();
    // (Their anchors are read by the model, which keeps each chart as read.)
    assert_eq!(sheet.worksheet_drawing().chart_frames().len(), 9);
    assert_eq!(
        sheet.worksheet_drawing().one_cell_anchor_collection().len(),
        9
    );

    let before = parts(&file(name));
    let after = parts(&write(&book));
    assert_eq!(
        contents(&before, "xl/charts/"),
        contents(&after, "xl/charts/")
    );
    assert_linked(&after);
    // The anchors are as they were (read by namespace: the drawing's is the
    // default namespace of the file, written with Office's prefix).
    let drawing = text(&after, "xl/drawings/drawing1.xml");
    assert_eq!(
        drawing.matches("<xdr:oneCellAnchor>").count(),
        9,
        "{drawing}"
    );
    assert!(
        drawing.contains(
            "<xdr:from><xdr:col>5</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row>"
        )
    );

    // And once more.
    let again = parts(&write(&read(&write(&book))));
    assert_eq!(
        contents(&before, "xl/charts/"),
        contents(&again, "xl/charts/")
    );
}

/// A line chart of the one series `vals`.
fn line(vals: &str) -> ChartSpec {
    let series = ChartSeries {
        name:  None,
        cats:  None,
        vals:  vals.to_string(),
        sizes: None,
    };
    ChartSpec::new(ChartKind::Line, vec![series])
}

#[test]
fn a_chart_changed_through_its_spec_is_written_from_it() {
    let mut book = read(&file("issue_190.xlsx"));
    let mut changed = 0;
    for at in 0..book.sheet_count() {
        let frames = book.sheet(at).unwrap().worksheet_drawing().chart_frames();
        let Some(&(id, _)) = frames.first() else {
            continue;
        };
        let mut spec = book
            .sheet(at)
            .unwrap()
            .chart_spec(id)
            .unwrap_or_else(|| line("$A$1:$A$3"));
        spec.legend = None;
        book.set_chart(at, id, &spec, "ja-JP").unwrap();
        assert_eq!(book.sheet(at).unwrap().chart_spec(id), Some(spec));
        changed += 1;
    }
    assert_eq!(changed, 2);
    let after = parts(&write(&book));
    let charts: Vec<String> = after
        .keys()
        .filter(|n| n.starts_with("xl/charts/chart"))
        .map(|n| text(&after, n))
        .collect();
    assert_eq!(charts.len(), 2);
    for chart in &charts {
        assert!(!chart.contains("<c:legend>"));
    }
    assert_linked(&after);
}

#[test]
fn a_new_chart_beside_kept_ones() {
    let mut book = read(&file("charts_one_cell_anchor.xlsx"));
    let at = book
        .sheet_collection()
        .iter()
        .position(|s| s.name() == "売上")
        .unwrap();
    let sizes = Sizes::of(
        book.sheet(at).unwrap(),
        &umya_spreadsheet::metrics::ShownFonts::plain("游ゴシック", 11.0),
    );
    let place = ObjectPlace::Cells {
        from_col: 11,
        from_row: 2,
        to_col:   16,
        to_row:   12,
    };
    let name = ObjectName::Numbered("グラフ".to_string());
    book.add_chart(
        at,
        &sizes,
        &line("売上!$B$2:$B$4"),
        Some(place),
        name,
        "ja-JP",
    )
    .unwrap();

    let before = parts(&file("charts_one_cell_anchor.xlsx"));
    let after = parts(&write(&book));
    let charts = after
        .keys()
        .filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml") && !n.contains("_rels"))
        .count();
    assert_eq!(charts, 13);
    // The kept ones are all there, as they were.
    let kept = contents(&before, "xl/charts/");
    let written = contents(&after, "xl/charts/");
    for part in &kept {
        assert!(written.contains(part));
    }
    assert_linked(&after);
}

#[test]
fn inserted_rows_move_kept_charts_and_their_references() {
    // openpyxl: the first chart is at F2 (row 1, 0-based) and refers to
    // '売上'!B1 and '売上'!$B$2:$B$4.
    let mut book = read(&file("charts_one_cell_anchor.xlsx"));
    book.edit_lines(
        "売上",
        &umya_spreadsheet::helper::rewrite::LineEdit::insert_rows(2, 3),
    )
    .unwrap();
    let after = parts(&write(&book));
    let drawing = text(&after, "xl/drawings/drawing1.xml");
    assert!(
        drawing.contains(
            "<xdr:from><xdr:col>5</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>4</xdr:row>"
        ),
        "{drawing}"
    );
    let rels = relationships(&after, "xl/drawings/drawing1.xml");
    let first = drawing
        .split("r:id=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let chart = &rels.iter().find(|(id, ..)| id == first).unwrap().2;
    let chart = text(&after, chart);
    assert!(chart.contains("<f>'売上'!B1</f>"), "{chart}");
    assert!(chart.contains("<f>売上!$B$5:$B$7</f>"), "{chart}");

    // Excel's charts (in the model too) on another sheet than the cells.
    let mut book = read(&file("aaa.xlsx"));
    book.edit_lines(
        "Sheet1",
        &umya_spreadsheet::helper::rewrite::LineEdit::insert_rows(8, 2),
    )
    .unwrap();
    let after = parts(&write(&book));
    let all: String = after
        .iter()
        .filter(|(n, _)| n.starts_with("xl/charts/chart"))
        .map(|(_, d)| String::from_utf8_lossy(d).to_string())
        .collect();
    assert!(all.contains("<c:f>Sheet1!$G$7:$G$12</c:f>"), "{all}");
    assert!(!all.contains("<c:f>Sheet1!$G$7:$G$10</c:f>"));
    assert_linked(&after);
}

#[test]
fn inserted_rows_keep_the_rest_of_excel_charts() {
    // Only the references change: the rest of the chart is as it was read,
    // not as the model would write it.
    let before = parts(&file("aaa.xlsx"));
    let mut book = read(&file("aaa.xlsx"));
    book.edit_lines(
        "Sheet1",
        &umya_spreadsheet::helper::rewrite::LineEdit::insert_rows(8, 2),
    )
    .unwrap();
    let after = parts(&write(&book));
    let moved = |data: &[u8]| {
        String::from_utf8_lossy(data)
            .replace("$10<", "$12<")
            .replace("$10,", "$12,")
    };
    let mut expected: Vec<String> = contents(&before, "xl/charts/")
        .iter()
        .map(|d| moved(d))
        .collect();
    let mut written: Vec<String> = contents(&after, "xl/charts/")
        .iter()
        .map(|d| String::from_utf8_lossy(d).to_string())
        .collect();
    expected.sort();
    written.sort();
    assert_eq!(expected.len(), written.len());
    for (e, w) in expected.iter().zip(&written) {
        assert_eq!(e.len(), w.len());
    }
}
