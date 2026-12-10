//! `writer::xlsx::write_drawing_parts`: the parts the drawings of some sheets
//! are read from, without the cells, the same as the whole workbook written
//! has them.
use std::{
    collections::HashMap,
    io::{
        Cursor,
        Read,
    },
};

use umya_spreadsheet::{
    Workbook,
    drawingml::{
        controls::controls,
        package::Package,
    },
    reader,
    writer,
    xml_tree::{
        Node,
        parse_lenient,
    },
};

struct Files(HashMap<String, Vec<u8>>);

impl Files {
    fn of(file: &[u8]) -> Self {
        let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
        let mut out = HashMap::new();
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            out.insert(f.name().trim_start_matches('/').to_string(), data);
        }
        Self(out)
    }

    /// The parts the sheet `sheet` reaches by its relationships (and they by
    /// theirs), by the types of the relationships on the way, with their
    /// contents; the sheet's `controls` and `oleObjects`.
    fn reached(&self, sheet: &str) -> Vec<(String, Vec<u8>)> {
        let part = self.sheet_part(sheet).unwrap();
        let mut out = Vec::new();
        let text = String::from_utf8_lossy(&self.0[&part]).into_owned();
        for name in ["controls", "oleObjects", "legacyDrawing"] {
            let found = text.find(&format!("<{name}")).map(|i| {
                let end = text[i..]
                    .find(&format!("</{name}>"))
                    .map_or_else(|| text[i..].find("/>").unwrap() + 2, |e| e + name.len() + 3);
                text[i..i + end].to_string()
            });
            out.push((name.to_string(), found.unwrap_or_default().into_bytes()));
        }
        self.follow(&part, "", &mut out, 0);
        out.sort();
        out
    }

    fn follow(&self, part: &str, path: &str, out: &mut Vec<(String, Vec<u8>)>, depth: usize) {
        if depth > 4 {
            return;
        }
        let mut rels: Vec<(String, String)> = self.rels(part).into_values().collect();
        rels.sort();
        for (n, (kind, target)) in rels.into_iter().enumerate() {
            let kind = kind.rsplit('/').next().unwrap_or("").to_string();
            // (The relationships the drawings use; printer settings and
            // tables are written with the sheet, as before.)
            if kind == "printerSettings" || kind == "table" || kind == "pivotTable" {
                continue;
            }
            let key = format!("{path}/{kind}#{n}");
            if let Some(data) = self.0.get(&target) {
                out.push((key.clone(), data.clone()));
                self.follow(&target, &key, out, depth + 1);
            }
        }
    }
}

impl Package for Files {
    fn xml(&self, part: &str) -> Option<Node> {
        parse_lenient(self.0.get(part)?)
    }

    fn bytes(&self, part: &str) -> Option<Vec<u8>> {
        self.0.get(part).cloned()
    }
}

fn read(bytes: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes), true).unwrap()
}

#[test]
fn the_parts_of_the_drawings_are_those_of_the_workbook_written() {
    let mut seen = 0;
    for name in [
        "activex_controls.xlsm",
        "excel_features.xlsx",
        "drawing_shapes.xlsx",
        "drawing_picture.xlsx",
        "charts_one_cell_anchor.xlsx",
    ] {
        let book = read(&std::fs::read(format!("./tests/test_files/{name}")).unwrap());
        let mut whole = Vec::new();
        writer::xlsx::write_writer(&book, &mut whole).unwrap();
        let whole = Files::of(&whole);
        for (i, ws) in book.sheet_collection_no_check().iter().enumerate() {
            let parts = Files::of(&writer::xlsx::write_drawing_parts(&book, &[i]).unwrap());
            let sheet = ws.name();
            let got = parts.reached(sheet);
            assert_eq!(
                got.iter().map(|(k, _)| k).collect::<Vec<_>>(),
                whole
                    .reached(sheet)
                    .iter()
                    .map(|(k, _)| k)
                    .collect::<Vec<_>>(),
                "{name} {sheet}"
            );
            for ((key, a), (_, b)) in got.iter().zip(whole.reached(sheet)) {
                assert!(*a == b, "{name} {sheet} {key}");
            }
            let part = parts.sheet_part(sheet).unwrap();
            let shapes = |list: Vec<umya_spreadsheet::drawingml::controls::Control>| {
                list.iter()
                    .map(|c| {
                        let mut client: Vec<_> = c.client.iter().collect();
                        client.sort();
                        let mut props: Vec<_> = c.props.iter().collect();
                        props.sort();
                        format!(
                            "{} {} {:?} {client:?} {props:?} {:?}",
                            c.shape_id, c.name, c.anchor, c.text
                        )
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                shapes(controls(&parts, &part)),
                shapes(controls(&whole, &whole.sheet_part(sheet).unwrap())),
            );
            // No cells.
            assert!(!String::from_utf8_lossy(&parts.0[&part]).contains("<c "));
            seen += got.len();
        }
    }
    assert!(seen > 20, "{seen}");
}

/// The drawing, the VML drawing and the controls of a sheet read from the
/// model (`Worksheet::drawing_tree`, `vml_tree`, `sheet_controls`) are those
/// of the workbook written.
#[test]
fn the_drawings_read_from_the_model_are_those_of_the_workbook_written() {
    use umya_spreadsheet::drawingml::controls::{
        Control,
        sheet_controls,
    };
    let mut seen = 0;
    for name in [
        "activex_controls.xlsm",
        "excel_features.xlsx",
        "drawing_shapes.xlsx",
        "drawing_picture.xlsx",
        "charts_one_cell_anchor.xlsx",
    ] {
        let book = read(&std::fs::read(format!("./tests/test_files/{name}")).unwrap());
        let mut whole = Vec::new();
        writer::xlsx::write_writer(&book, &mut whole).unwrap();
        let whole = Files::of(&whole);
        for ws in book.sheet_collection_no_check() {
            let sheet = ws.name();
            let part = whole.sheet_part(sheet).unwrap();
            let written = |kind: &str| {
                whole
                    .rels(&part)
                    .into_values()
                    .find(|(k, _)| k.ends_with(kind))
                    .and_then(|(_, target)| whole.xml(&target))
            };
            // (The ids of the relationships are not those of a file.)
            fn plain(n: &Node) -> String {
                let mut attrs: Vec<String> = n
                    .attrs
                    .iter()
                    .map(|(k, v)| {
                        let rel = v.starts_with("rId") && v[3..].parse::<u32>().is_ok();
                        format!("{k}={}", if rel { "rId" } else { v })
                    })
                    .collect();
                attrs.sort();
                let children: Vec<String> = n.children.iter().map(plain).collect();
                format!("<{} {attrs:?} {:?}>{}", n.name, n.text, children.join(""))
            }
            let same = |a: Option<String>, b: Option<String>, what: &str| {
                let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
                let at = a
                    .char_indices()
                    .zip(b.chars())
                    .find(|((_, x), y)| x != y)
                    .map_or(a.len().min(b.len()), |((i, _), _)| i);
                let from = (0..=at.saturating_sub(200))
                    .rev()
                    .find(|&i| a.is_char_boundary(i))
                    .unwrap_or(0);
                let cut = |t: &str| t[from..].chars().take(500).collect::<String>();
                assert!(a == b, "{name} {sheet} {what}:\n{}\n{}", cut(&a), cut(&b));
            };
            let drawing = ws.drawing_tree();
            same(
                drawing.as_ref().map(plain),
                written("/drawing").as_ref().map(plain),
                "drawing",
            );
            let vml = ws.vml_tree();
            same(
                vml.as_ref().map(plain),
                written("/vmlDrawing").as_ref().map(plain),
                "vml",
            );
            let shapes = |list: Vec<Control>| {
                list.iter()
                    .map(|c| {
                        let mut client: Vec<_> = c.client.iter().collect();
                        client.sort();
                        // (Read from the part, the declaration of its namespace
                        // is among them.)
                        let mut props: Vec<_> =
                            c.props.iter().filter(|(k, _)| *k != "xmlns").collect();
                        props.sort();
                        format!(
                            "{} {} {} {:?} {client:?} {props:?} {:?} {:?} {}",
                            c.shape_id, c.name, c.kind, c.anchor, c.text, c.activex, c.hidden
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let read = shapes(sheet_controls(ws));
            assert_eq!(read, shapes(controls(&whole, &part)), "{name} {sheet}");
            seen += usize::from(drawing.is_some()) + usize::from(vml.is_some()) + read.len();
        }
    }
    assert!(seen > 10, "{seen}");
}
