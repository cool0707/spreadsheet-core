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

/// The ids (`cNvPr`) of the anchors of the drawings of a package, in the
/// order of each drawing (the order they are drawn in).
fn drawing_order(file: &[u8]) -> Vec<Vec<String>> {
    parts(file)
        .iter()
        .filter(|(k, _)| k.starts_with("xl/drawings/drawing") && k.ends_with(".xml"))
        .map(|(_, v)| {
            let Ok(tree) = Tree::parse(v) else {
                return Vec::new();
            };
            let Some(root) = tree.document_element() else {
                return Vec::new();
            };
            tree.child_elements(root)
                .filter_map(|a| {
                    let pr = tree.find_local(a, "cNvPr")?;
                    Some(tree.attribute(pr, "id")?.to_string())
                })
                .collect()
        })
        .collect()
}

#[test]
fn the_objects_of_a_drawing_are_written_in_the_order_read() {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir("./tests/test_files")
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("xlsx" | "xlsm")
            )
        })
        .map(|p| (p.display().to_string(), std::fs::read(&p).unwrap()))
        .collect();
    files.sort();
    files.push(("rich_shapes.xml".into(), rich()));
    let mut checked = 0;
    for (name, file) in &files {
        let before = drawing_order(file);
        if before.iter().all(|d| d.len() < 2) {
            continue;
        }
        for model in [false, true] {
            let Ok(mut book) = reader::xlsx::read_reader(Cursor::new(file), true) else {
                continue;
            };
            if model {
                for sheet in book.sheet_collection_mut() {
                    let drawing = sheet.worksheet_drawing_mut();
                    drawing.forget_kept_shapes();
                    // The charts changed: written from the model too.
                    for chart in drawing.chart_collection_mut() {
                        let from = chart.two_cell_anchor_mut().from_marker_mut();
                        let off = from.row_off();
                        from.set_row_off(off + 1);
                    }
                }
            }
            let mut out = Vec::new();
            writer::xlsx::write_writer(&book, &mut out).unwrap();
            charts_refer_to_charts(&out, name);
            let mut now = drawing_order(&out);
            // (Those the model drops — a SmartArt diagram whose parts the
            // file does not have — aside.)
            let all: Vec<&String> = now.iter().flatten().collect();
            let mut was: Vec<Vec<String>> = before
                .iter()
                .map(|d| d.iter().filter(|id| all.contains(id)).cloned().collect())
                .collect();
            // (The drawings may be numbered otherwise.)
            was.sort();
            now.sort();
            assert_eq!(was, now, "{name} (from the model: {model})");
        }
        checked += 1;
    }
    assert!(checked > 5, "{checked}");
}

/// Each chart of the drawings of a package refers to a relationship to a
/// chart.
fn charts_refer_to_charts(file: &[u8], name: &str) {
    let parts = parts(file);
    for (path, data) in &parts {
        if !(path.starts_with("xl/drawings/drawing") && path.ends_with(".xml")) {
            continue;
        }
        let tree = Tree::parse(data).unwrap();
        let rels_path = path.replace("xl/drawings/", "xl/drawings/_rels/") + ".rels";
        let rels = parts.get(&rels_path).map(|r| Tree::parse(r).unwrap());
        for chart in tree.descendants(tree.root()) {
            if tree
                .node_qname(chart)
                .is_none_or(|q| !q.ends_with(":chart"))
                || tree.local_name(chart) != Some("chart")
            {
                continue;
            }
            let id = tree.attribute(chart, "r:id").unwrap();
            let rels = rels.as_ref().expect("relationships");
            let root = rels.document_element().unwrap();
            let rel = rels
                .child_elements(root)
                .find(|r| rels.attribute(*r, "Id") == Some(id))
                .unwrap_or_else(|| panic!("{name}: {path} {id}"));
            let kind = rels.attribute(rel, "Type").unwrap();
            assert!(kind.ends_with("/chart"), "{name}: {path} {id} {kind}");
            let target = rels.attribute(rel, "Target").unwrap();
            assert!(
                target.contains("charts/chart"),
                "{name}: {path} {id} {target}"
            );
        }
    }
}

/// The relationship (type, target) the drawing of the first sheet of a
/// package gives the id `id`.
fn relationship(file: &[u8], id: &str) -> Option<(String, String)> {
    let parts = parts(file);
    let rels = Tree::parse(parts.get("xl/drawings/_rels/drawing1.xml.rels")?).ok()?;
    let root = rels.document_element()?;
    let rel = rels
        .child_elements(root)
        .find(|r| rels.attribute(*r, "Id") == Some(id))?;
    Some((
        rels.attribute(rel, "Type")?.to_string(),
        rels.attribute(rel, "Target")?.to_string(),
    ))
}

/// The value of the attribute `attr` of the first element named `name` of
/// the first drawing.
fn first_attribute(file: &[u8], name: &str, attr: &str) -> Option<String> {
    let parts = parts(file);
    let tree = Tree::parse(parts.get("xl/drawings/drawing1.xml")?).ok()?;
    let node = tree.find(tree.root(), name)?;
    tree.attribute(node, attr).map(str::to_string)
}

#[test]
fn a_shape_written_from_the_model_keeps_its_links() {
    const LINK: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
    let drawing = std::fs::read_to_string("./tests/test_files/drawings/rich_shapes.xml")
        .unwrap()
        .replacen(r#"r:id="""#, r#"r:id="rId3""#, 1);
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/><Relationship Id="rId3" Type="{LINK}" Target="https://example.com/" TargetMode="External"/></Relationships>"#
    );
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    let file = replaced(
        &file,
        "xl/drawings/_rels/drawing1.xml.rels",
        rels.as_bytes(),
    );
    for model in [false, true] {
        let mut book = reader::xlsx::read_reader(Cursor::new(&file), true).unwrap();
        if model {
            // Moved: written from the model.
            let sheet = book.sheet_mut(0).unwrap();
            let anchor = &mut sheet
                .worksheet_drawing_mut()
                .two_cell_anchor_collection_mut()[0];
            let col = anchor.from_marker().col();
            anchor.from_marker_mut().set_col(col + 1);
        }
        let mut out = Vec::new();
        writer::xlsx::write_writer(&book, &mut out).unwrap();
        let id = first_attribute(&out, "a:hlinkClick", "r:id").expect("a link");
        assert_eq!(
            relationship(&out, &id),
            Some((LINK.to_string(), "https://example.com/".to_string())),
            "from the model: {model}"
        );
    }
}
