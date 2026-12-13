//! Reading the test workbooks and writing them again leaves what is kept
//! as trees as it was: the anchors of the drawings (shapes, pictures,
//! charts, the copies of controls) and the VML shapes of the controls. They
//! are compared element by element, each standing alone (declaring the
//! namespaces it uses), whatever the order of the anchors and the ids of
//! the relationships in the part written.

use std::{
    collections::BTreeMap,
    io::{
        Cursor,
        Read,
    },
};

use umya_spreadsheet::{
    reader,
    tree::{
        Context,
        ReadOptions,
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

/// The children of the root of `xml`, each as XML that stands alone, with
/// the ids of relationships (`r:id="rId3"`, `o:relid`) left out of the
/// comparison; sorted.
/// The elements of a tree by their namespace and local name (whatever
/// their prefix, the default namespace or `xdr:`), with their attributes
/// and text, one a line, indented by depth. (Empty elements in either form.)
fn outline(tree: &Tree) -> String {
    let mut out = String::new();
    for node in tree.descendants(tree.root()) {
        let depth = std::iter::successors(tree.parent(node), |&p| tree.parent(p)).count();
        if let Some(local) = tree.local_name(node) {
            let attributes: Vec<String> = tree
                .attributes(node)
                .filter(|(k, _)| !tree.qname(*k).starts_with("xmlns"))
                .map(|(k, v)| format!(" {}=\"{v}\"", tree.qname(k)))
                .collect();
            out.push_str(&format!(
                "{}<{{{}}}{local}{}>\n",
                " ".repeat(depth),
                tree.node_namespace(node).unwrap_or_default(),
                attributes.concat()
            ));
        } else if let Some(text) = tree.content(node) {
            out.push_str(&format!("{}{text:?}\n", " ".repeat(depth)));
        }
    }
    out
}

fn children(
    xml: &[u8],
    options: ReadOptions,
    keep: impl Fn(&Tree, umya_spreadsheet::tree::Node) -> bool,
) -> Vec<String> {
    let tree = Tree::parse_with(xml, options).unwrap();
    let root = tree.document_element().unwrap();
    let context = Context::new(tree.declarations(root));
    let mut list = Vec::new();
    for child in tree.child_elements(root) {
        if !keep(&tree, child) {
            continue;
        }
        let mut one = Tree::new();
        one.set_context(context.clone());
        let copy = one.import(&tree, child).unwrap();
        let top = one.root();
        one.append(top, copy);
        for node in one.descendants(top).collect::<Vec<_>>() {
            one.rewrite_attributes(node, &mut |name, value| {
                let id = matches!(
                    name,
                    "r:id"
                        | "r:embed"
                        | "r:link"
                        | "r:pict"
                        | "o:relid"
                        | "r:dm"
                        | "r:lo"
                        | "r:qs"
                        | "r:cs"
                ) && value.starts_with("rId");
                id.then(|| "rId".to_string())
            });
            // (Attributes in any order: the model writes them in its own.)
            let mut attributes: Vec<(String, String)> = one
                .attributes(node)
                .map(|(k, v)| (one.qname(k).to_string(), v.to_string()))
                .filter(|(k, _)| !k.starts_with("xmlns"))
                .collect();
            attributes.sort();
            for (k, _) in &attributes {
                one.remove_attribute(node, k);
            }
            for (k, v) in &attributes {
                one.set_attribute(node, k, v);
            }
        }
        list.push(outline(&one));
    }
    list.sort();
    list
}

/// The workbooks of the tests that this crate reads and writes: (name, the
/// drawings and the VML drawings of its sheets, before and after).
type Workbooks = Vec<(String, [BTreeMap<String, Part>; 4])>;

/// A part of a sheet, and the numbers of the shapes of the sheet's embedded
/// objects (`oleObject shapeId`; 0 when the package lacks parts of its
/// `SmartArt` diagrams, as a workbook made for a test does).
type Part = (Vec<u8>, Vec<u32>);

fn workbooks() -> &'static Workbooks {
    static LIST: std::sync::OnceLock<Workbooks> = std::sync::OnceLock::new();
    LIST.get_or_init(read_workbooks)
}

fn read_workbooks() -> Workbooks {
    let mut list = Vec::new();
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
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let before = std::fs::read(&path).unwrap();
        // (Only those with drawings: the large ones without take long.)
        let has_drawings = zip::ZipArchive::new(Cursor::new(&before))
            .is_ok_and(|a| a.file_names().any(|n| n.starts_with("xl/drawings/")));
        if !has_drawings {
            continue;
        }
        let Ok(book) = reader::xlsx::read_reader(Cursor::new(&before)) else {
            continue;
        };
        let mut after = Vec::new();
        writer::xlsx::write_writer(&book, &mut after).unwrap();
        let (before, after) = (parts(&before), parts(&after));
        list.push((
            name,
            [
                by_sheet(&before, "/drawing"),
                by_sheet(&after, "/drawing"),
                by_sheet(&before, "/vmlDrawing"),
                by_sheet(&after, "/vmlDrawing"),
            ],
        ));
    }
    list
}

/// The parts named `prefix`…, by the sheet that refers to them (the names of
/// the parts change: `drawing3.xml` is written as `drawing1.xml`).
fn by_sheet(parts: &BTreeMap<String, Vec<u8>>, rel_type: &str) -> BTreeMap<String, Part> {
    let mut out = BTreeMap::new();
    // The sheets by their names, which stay.
    let (Some(workbook), Some(workbook_rels)) = (
        parts.get("xl/workbook.xml"),
        parts.get("xl/_rels/workbook.xml.rels"),
    ) else {
        return out;
    };
    let workbook = String::from_utf8_lossy(workbook).to_string();
    let workbook_rels = String::from_utf8_lossy(workbook_rels).to_string();
    let attr = |tag: &str, name: &str| -> Option<String> {
        let key = format!(" {name}=\"");
        let i = tag.find(&key)? + key.len();
        Some(tag[i..i + tag[i..].find('"')?].to_string())
    };
    for sheet in workbook.split("<sheet ").skip(1) {
        let tag = &sheet[..sheet.find('>').unwrap()];
        let tag = format!(" {tag}");
        let (Some(name), Some(id)) = (attr(&tag, "name"), attr(&tag, "r:id")) else {
            continue;
        };
        let Some(target) = workbook_rels
            .split("<Relationship ")
            .skip(1)
            .map(|r| format!(" {}", &r[..r.find('>').unwrap()]))
            .find(|r| attr(r, "Id").as_deref() == Some(id.as_str()))
            .and_then(|r| attr(&r, "Target"))
        else {
            continue;
        };
        let sheet_part = format!("xl/{}", target.trim_start_matches("/xl/"));
        let (dir, file) = sheet_part.rsplit_once('/').unwrap();
        let Some(rels) = parts.get(&format!("{dir}/_rels/{file}.rels")) else {
            continue;
        };
        let rels = String::from_utf8_lossy(rels).to_string();
        let sheet_xml = parts
            .get(&sheet_part)
            .map(|x| String::from_utf8_lossy(x).to_string())
            .unwrap_or_default();
        let objects: Vec<u32> = sheet_xml
            .split("<oleObject ")
            .skip(1)
            .filter_map(|o| {
                attr(&format!(" {}", &o[..o.find('>')?]), "shapeId")?
                    .parse()
                    .ok()
            })
            .chain(
                (parts.keys().any(|k| k.starts_with("xl/diagrams/"))
                    && !parts.keys().any(|k| k.starts_with("xl/diagrams/layout")))
                .then_some(0),
            )
            .collect();
        for r in rels.split("<Relationship ").skip(1) {
            let r = format!(" {}", &r[..r.find('>').unwrap()]);
            if attr(&r, "Type").is_some_and(|t| t.ends_with(rel_type)) {
                let target = attr(&r, "Target").unwrap();
                let path = if let Some(t) = target.strip_prefix('/') {
                    t.to_string()
                } else {
                    format!("xl/{}", target.trim_start_matches("../"))
                };
                if let Some(data) = parts.get(&path) {
                    out.insert(name.clone(), (data.clone(), objects.clone()));
                }
            }
        }
    }
    out
}

#[test]
fn the_anchors_of_drawings_stay_as_they_were() {
    let mut compared = 0;
    for (name, [before, after, ..]) in workbooks() {
        for (sheet, (was, objects)) in before {
            // The anchors kept as read: those of shapes, pictures and
            // connectors, of charts and of the copies of controls. (Frames of
            // other kinds and the shapes of embedded objects are written by
            // the model.)
            let kept = |tree: &Tree, node| {
                let name = tree.local_name(node).unwrap_or("");
                let object = tree
                    .find(node, "a14:compatExt")
                    .and_then(|e| tree.attribute(e, "spid"))
                    .and_then(|id| id.strip_prefix("_x0000_s")?.parse::<u32>().ok())
                    .is_some_and(|id| objects.contains(&id));
                matches!(name, "twoCellAnchor" | "oneCellAnchor" | "AlternateContent")
                    && tree.find_local(node, "contentPart").is_none()
                    && !object
                    // (An anchor that refers to parts the package does not
                    // have is not kept.)
                    && !(objects.contains(&0) && tree.find(node, "dgm:relIds").is_some())
            };
            let Ok(was_tree) = Tree::parse(was) else {
                continue;
            };
            if was_tree.document_element().is_none() {
                continue;
            }
            let was = children(was, ReadOptions::default(), kept);
            let Some((now, _)) = after.get(sheet) else {
                assert!(was.is_empty(), "{name} {sheet}: the drawing is gone");
                continue;
            };
            let now = children(now, ReadOptions::default(), kept);
            for anchor in &was {
                if !now.contains(anchor) {
                    let near = now
                        .iter()
                        .max_by_key(|n| {
                            n.bytes()
                                .zip(anchor.bytes())
                                .take_while(|(a, b)| a == b)
                                .count()
                        })
                        .cloned()
                        .unwrap_or_default();
                    let at = near
                        .bytes()
                        .zip(anchor.bytes())
                        .take_while(|(a, b)| a == b)
                        .count();
                    let from = at.saturating_sub(200);
                    panic!(
                        "{name} {sheet}: an anchor changed at {at}:\nwas …{}\nnow …{}",
                        &anchor[anchor.floor_char_boundary(from)
                            ..anchor.floor_char_boundary((at + 300).min(anchor.len()))],
                        &near[near.floor_char_boundary(from.min(near.len()))
                            ..near.floor_char_boundary((at + 300).min(near.len()))],
                    );
                }
                compared += 1;
            }
        }
    }
    assert!(compared > 100, "{compared} anchors compared");
}

#[test]
fn the_vml_shapes_of_controls_stay_as_they_were() {
    let options = ReadOptions {
        lenient_br: true,
        ..Default::default()
    };
    let mut compared = 0;
    for (name, [_, _, before, after]) in workbooks() {
        for (sheet, (was, _)) in before {
            // The shapes of controls: not the frames of notes (written by the
            // model) nor those of embedded objects.
            let control = |tree: &Tree, node| {
                tree.is(node, "v:shape")
                    && tree
                        .find(node, "x:ClientData")
                        .and_then(|d| tree.attribute(d, "ObjectType"))
                        .is_some_and(|t| {
                            !matches!(t, "Note" | "Pict") || tree.find(node, "x:FmlaLink").is_some()
                        })
                    && tree
                        .attribute(node, "o:spid")
                        .or(tree.attribute(node, "id"))
                        .is_some_and(|id| id.starts_with("_x0000_s"))
            };
            if Tree::parse_with(was, options).is_err() {
                continue;
            }
            let was = children(was, options, control);
            if was.is_empty() {
                continue;
            }
            let now = after
                .get(sheet)
                .map(|(now, _)| children(now, options, control))
                .unwrap_or_default();
            for shape in &was {
                assert!(
                    now.contains(shape),
                    "{name} {sheet}: a shape changed:\nwas {shape}\nnow {now:#?}"
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 10, "{compared} shapes compared");
}
