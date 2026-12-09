//! What the model of a drawing leaves out: the anchors of shapes and
//! pictures, written from the model (not as they were read), compared with
//! what was read, element by element. The test workbooks, and a drawing
//! written by hand in the form Excel 2021 writes (`drawings/rich_shapes.xml`,
//! with what a shape can have: text with its fonts and fields, lines with
//! their ends, effects, groups, connectors, a picture with its effects).
//! Nothing is left out: every anchor of the test workbooks is written as it
//! was read (`GAPS_SHOW=1 cargo test --test drawing_model_gaps --
//! --nocapture` tells what is when one is not).

use std::{
    collections::BTreeMap,
    io::{
        Cursor,
        Read,
        Write,
    },
};

use umya_spreadsheet::{
    reader,
    tree::{
        Node,
        Tree,
    },
    writer,
};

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

/// Each element of the anchor as a line: its path and attributes (ids of
/// relationships and `cNvPr` ids left out); text as a line of its own.
const XDR: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";

fn lines(tree: &Tree, node: Node, path: &str, out: &mut Vec<String>) {
    for c in tree.children(node) {
        if let Some(qname) = tree.node_qname(c) {
            // (One namespace, whatever its prefix.)
            let name = match tree.node_namespace(c) {
                Some(XDR) => format!("xdr:{}", tree.local_name(c).unwrap_or_default()),
                _ => qname.to_string(),
            };
            let mut attrs: Vec<String> = tree
                .attributes(c)
                .filter(|(k, _)| {
                    !matches!(tree.qname(*k), "r:id" | "r:embed" | "r:link" | "r:pict")
                })
                .map(|(k, v)| format!("{}={v}", tree.qname(k)))
                .collect();
            attrs.sort();
            let here = format!("{path}/{name}");
            out.push(format!("{here} {}", attrs.join(" ")));
            lines(tree, c, &here, out);
        } else if let Some(t) = tree.content(c) {
            if !t.trim().is_empty() {
                out.push(format!("{path} '{t}'"));
            }
        }
    }
}

fn shapes(xml: &[u8]) -> Vec<Vec<String>> {
    let Ok(tree) = Tree::parse(xml) else {
        return Vec::new();
    };
    let Some(root) = tree.document_element() else {
        return Vec::new();
    };
    tree.child_elements(root)
        .filter(|&a| {
            matches!(
                tree.local_name(a),
                Some("twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor")
            ) && tree.find(a, "a14:compatExt").is_none()
                && tree.find_local(a, "graphicFrame").is_none()
                && tree.find_local(a, "contentPart").is_none()
        })
        .map(|a| {
            let mut out = Vec::new();
            lines(&tree, a, tree.local_name(a).unwrap(), &mut out);
            out
        })
        .collect()
}

#[derive(Default)]
struct Gaps {
    anchors: usize,
    same:    usize,
    /// The lines read that were not written, and those written that were
    /// not read, by their paths.
    missing: BTreeMap<String, usize>,
    added:   BTreeMap<String, usize>,
    /// Some of them in full.
    shown:   Vec<String>,
}

impl Gaps {
    fn of(&mut self, name: &str, file: &[u8]) {
        let Ok(mut book) = reader::xlsx::read_reader(Cursor::new(file), true) else {
            return;
        };
        for sheet in book.sheet_collection_mut() {
            sheet.worksheet_drawing_mut().forget_kept_shapes();
        }
        let mut out = Vec::new();
        writer::xlsx::write_writer(&book, &mut out).unwrap();
        let (before, after) = (parts(file), parts(&out));
        let all = |p: &BTreeMap<String, Vec<u8>>| -> Vec<Vec<String>> {
            p.iter()
                .filter(|(k, _)| k.starts_with("xl/drawings/drawing") && k.ends_with(".xml"))
                .flat_map(|(_, v)| shapes(v))
                .collect()
        };
        let (was, now) = (all(&before), all(&after));
        for a in &was {
            self.anchors += 1;
            // The anchor written most like it.
            let best = now
                .iter()
                .max_by_key(|n| n.iter().filter(|l| a.contains(l)).count());
            let Some(b) = best else { continue };
            if a == b {
                self.same += 1;
                continue;
            }
            let key = |l: &String| {
                l.split_once(' ').map_or(l.clone(), |(p, rest)| {
                    if rest.starts_with('\'') {
                        format!("{p} text")
                    } else {
                        p.to_string()
                    }
                })
            };
            for l in a.iter().filter(|l| !b.contains(l)) {
                let p = l.split_once(' ').map_or(l.as_str(), |x| x.0);
                let now: Vec<&String> = b
                    .iter()
                    .filter(|m| m.starts_with(&format!("{p} ")))
                    .collect();
                if self.shown.len() < 400 {
                    self.shown
                        .push(format!("{name}\n  read:    {l}\n  written: {now:?}"));
                }
                *self.missing.entry(key(l)).or_default() += 1;
            }
            for l in b.iter().filter(|l| !a.contains(l)) {
                *self.added.entry(key(l)).or_default() += 1;
            }
            if a.iter().all(|l| b.contains(l)) && b.iter().all(|l| a.contains(l)) {
                // The same, in another order.
                let at = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(0);
                *self.missing.entry("(order)".into()).or_default() += 1;
                if self.shown.len() < 400 {
                    self.shown.push(format!(
                        "{name}: in another order\n  read:    {:?}\n  written: {:?}",
                        &a[at..(at + 3).min(a.len())],
                        &b[at..(at + 3).min(b.len())]
                    ));
                }
            }
        }
    }

    fn report(&self) -> String {
        let mut out = format!(
            "{} of {} anchors written the same\n",
            self.same, self.anchors
        );
        let mut by: Vec<_> = self.missing.iter().collect();
        by.sort_by(|a, b| b.1.cmp(a.1));
        out.push_str("--- read and not written as read:\n");
        for (k, n) in by.iter().take(80) {
            out.push_str(&format!("{n:5} {k}\n"));
        }
        let mut by: Vec<_> = self.added.iter().collect();
        by.sort_by(|a, b| b.1.cmp(a.1));
        out.push_str("--- written and not read so:\n");
        for (k, n) in by.iter().take(40) {
            out.push_str(&format!("{n:5} {k}\n"));
        }
        out
    }
}

/// The package with the part `name` replaced.
fn replaced(file: &[u8], name: &str, data: &[u8]) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let part = f.name().to_string();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        out.start_file(part.as_str(), options).unwrap();
        out.write_all(if part == name { data } else { &bytes })
            .unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// The drawing written by hand, in a workbook whose drawing has a picture
/// (`rId2`).
fn rich() -> Vec<u8> {
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let drawing = std::fs::read("./tests/test_files/drawings/rich_shapes.xml").unwrap();
    replaced(&file, "xl/drawings/drawing1.xml", &drawing)
}

#[test]
fn shapes_written_from_the_model_are_as_read() {
    let mut gaps = Gaps::default();
    gaps.of("rich_shapes.xml", &rich());
    assert_eq!(gaps.anchors, 5);
    assert!(
        gaps.same == gaps.anchors,
        "{}\n{}",
        gaps.report(),
        gaps.shown.join("\n")
    );
}

#[test]
fn the_shapes_of_the_test_workbooks_are_written_from_the_model_as_read() {
    let mut gaps = Gaps::default();
    let mut names: Vec<_> = std::fs::read_dir("./tests/test_files")
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("xlsx" | "xlsm")
            )
        })
        .collect();
    names.sort();
    for path in names {
        let file = std::fs::read(&path).unwrap();
        if zip::ZipArchive::new(Cursor::new(&file))
            .is_ok_and(|a| a.file_names().any(|n| n.starts_with("xl/drawings/drawing")))
        {
            gaps.of(&path.display().to_string(), &file);
        }
    }
    println!("{}", gaps.report());
    if std::env::var("GAPS_SHOW").is_ok() {
        println!("{}", gaps.shown.join("\n"));
    }
    assert!(gaps.anchors > 600);
    assert_eq!(gaps.same, gaps.anchors, "{}", gaps.report());
}
