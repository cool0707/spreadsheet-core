//! The drawings of a sheet read from the model (`drawingml::model`,
//! `drawingml::controls::controls_of`) are those of the workbook written:
//! the file is read here, part by part.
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
        model::{
            Relationships,
            Target,
        },
        package::Package,
    },
    reader,
    tree::{
        Element,
        Tree,
    },
    writer,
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

    /// What the relationships of the part `part` go to, as the model tells
    /// those of a tree: by id, the type, and the content of the part (or the
    /// address outside) with what it refers to in turn.
    fn related(&self, part: &str, depth: usize) -> Vec<String> {
        let (dir, file) = part.rsplit_once('/').unwrap();
        let Some(rels) = self.xml(&format!("{dir}/_rels/{file}.rels")) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for r in rels.top().unwrap().children("Relationship") {
            let (id, kind) = (r.attr("Id").unwrap(), r.attr("Type").unwrap());
            let target = r.attr("Target").unwrap();
            if r.attr("TargetMode") == Some("External") {
                out.push(format!("{id} {kind} -> {target}"));
                continue;
            }
            let target = umya_spreadsheet::drawingml::package::resolve(dir, target);
            let Some(data) = self.0.get(&target) else {
                continue;
            };
            let inner = if depth < 4 {
                self.related(&target, depth + 1)
            } else {
                Vec::new()
            };
            out.push(format!("{id} {kind} {} {inner:?}", digest(data)));
        }
        out.sort();
        out
    }
}

/// The length of `data` and a hash of it.
fn digest(data: &[u8]) -> String {
    use std::hash::{
        Hash,
        Hasher,
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    format!("{} {:016x}", data.len(), h.finish())
}

/// The relationships the model tells of a tree, as `Files::related` gives
/// those of a part of the file.
fn told(rels: &Relationships<'_>) -> Vec<String> {
    let mut out: Vec<String> = rels
        .iter()
        .map(|(id, r)| match &r.target {
            Target::External(target) => format!("{id} {} -> {target}", r.rel_type),
            Target::Part(part) => format!(
                "{id} {} {} {:?}",
                r.rel_type,
                digest(&part.data),
                told(&part.relationships)
            ),
        })
        .collect();
    out.sort();
    out
}

impl Package for Files {
    fn xml(&self, part: &str) -> Option<Tree> {
        Tree::read_lenient(self.0.get(part)?)
    }
}

/// An element and all below it, its attributes sorted (with the ids of the
/// relationships: they are those written).
fn element(n: Element<'_>) -> String {
    let mut attrs: Vec<String> = n.attrs().map(|(k, v)| format!("{k}={v}")).collect();
    attrs.sort();
    let children: Vec<String> = n.elements().map(element).collect();
    format!(
        "<{} {attrs:?} {:?}>{}",
        n.name(),
        n.text(),
        children.join("")
    )
}

/// A tree as [`element`] gives its top element.
fn plain(t: &Tree) -> String {
    t.top().map(element).unwrap_or_default()
}

fn read(bytes: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes)).unwrap()
}

/// The drawing, the VML drawing and the controls of a sheet read from the
/// model (`Worksheet::drawing_tree`, `vml_tree`, `controls_of`) are those
/// of the workbook written.
#[test]
fn the_drawings_read_from_the_model_are_those_of_the_workbook_written() {
    use umya_spreadsheet::drawingml::controls::{
        Control,
        controls_of,
    };
    let mut seen = 0;
    let mut related = 0;
    let mut pictures = 0;
    for name in [
        "activex_controls.xlsm",
        "excel_features.xlsx",
        "drawing_shapes.xlsx",
        "drawing_picture.xlsx",
        "charts_one_cell_anchor.xlsx",
        "aaa.xlsm",
        "smartart_object.xlsx",
    ] {
        let book = read(&std::fs::read(format!("./tests/test_files/{name}")).unwrap());
        let mut whole = Vec::new();
        writer::xlsx::write_writer(&book, &mut whole).unwrap();
        let again = read(&whole);
        let whole = Files::of(&whole);
        for ws in book.sheet_collection() {
            let sheet = ws.name();
            let part = whole.sheet_part(sheet).unwrap();
            let part_of = |kind: &str| {
                whole
                    .rels(&part)
                    .into_values()
                    .find(|(k, _)| k.ends_with(kind))
                    .map(|(_, target)| target)
            };
            let written = |kind: &str| part_of(kind).and_then(|target| whole.xml(&target));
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
            let drawing = ws.drawing_parts();
            same(
                drawing.as_ref().map(|d| plain(&d.tree)),
                written("/drawing").as_ref().map(plain),
                "drawing",
            );
            assert_eq!(
                ws.drawing_tree().as_ref().map(plain),
                drawing.as_ref().map(|d| plain(&d.tree))
            );
            // What the ids refer to: the parts of the file, with theirs.
            assert_eq!(
                drawing.as_ref().map(|d| told(&d.relationships)),
                part_of("/drawing").map(|p| whole.related(&p, 0)),
                "{name} {sheet} drawing"
            );
            let vml = ws.vml_parts();
            same(
                vml.as_ref().map(|d| plain(&d.tree)),
                written("/vmlDrawing").as_ref().map(plain),
                "vml",
            );
            assert_eq!(
                ws.vml_tree().as_ref().map(plain),
                vml.as_ref().map(|d| plain(&d.tree))
            );
            assert_eq!(
                vml.as_ref().map(|d| told(&d.relationships)),
                part_of("/vmlDrawing").map(|p| whole.related(&p, 0)),
                "{name} {sheet} vml"
            );
            related += drawing.map_or(0, |d| d.relationships.len())
                + vml.map_or(0, |d| d.relationships.len());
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
                            "{} {} {} {:?} {client:?} {props:?} {:?} {:?} {} {:?}",
                            c.shape_id,
                            c.name,
                            c.kind,
                            c.anchor,
                            c.text,
                            c.activex,
                            c.hidden,
                            c.image
                        )
                    })
                    .collect::<Vec<_>>()
            };
            // The controls: those of the workbook written, read again.
            let list = controls_of(ws);
            let read = shapes(list.clone());
            let again = again.sheet_by_name(sheet).unwrap();
            assert_eq!(read, shapes(controls_of(again)), "{name} {sheet}");
            // The pictures shown in their place are parts of the file.
            for c in &list {
                if let Some(image) = &c.image {
                    let data = ws
                        .picture(image)
                        .unwrap_or_else(|| panic!("{name} {image}"));
                    assert!(
                        whole.0.get(&format!("xl/media/{image}")).map(Vec::as_slice)
                            == Some(&*data),
                        "{name} {sheet} {image}"
                    );
                    pictures += 1;
                }
            }
            seen += usize::from(ws.drawing_tree().is_some())
                + usize::from(ws.vml_tree().is_some())
                + read.len();
        }
    }
    assert!(seen > 10, "{seen}");
    assert!(related > 10, "{related}");
    assert!(pictures > 0, "{pictures}");
}

/// `SheetDrawing` holds the drawing of a sheet as the model has it, with
/// the content of every part an id of the drawing refers to: that of the
/// part the workbook written has under the same id.
#[test]
fn a_sheet_drawing_holds_the_parts_of_the_workbook_written() {
    use umya_spreadsheet::drawingml::model::SheetDrawing;
    let mut parts = 0;
    for name in [
        "excel_features.xlsx",
        "drawing_picture.xlsx",
        "charts_one_cell_anchor.xlsx",
        "smartart_object.xlsx",
    ] {
        let book = read(&std::fs::read(format!("./tests/test_files/{name}")).unwrap());
        let mut whole = Vec::new();
        writer::xlsx::write_writer(&book, &mut whole).unwrap();
        let whole = Files::of(&whole);
        let theme = book.theme_colors();
        for ws in book.sheet_collection() {
            let sd = SheetDrawing::of(ws, &theme);
            assert_eq!(sd.theme_colors(), theme);
            let Some(drawing) = ws.drawing_tree() else {
                assert!(sd.drawing().is_none());
                continue;
            };
            assert_eq!(sd.drawing().map(element), Some(plain(&drawing)), "{name}");
            let part = whole.sheet_part(ws.name()).unwrap();
            let written = whole
                .rels(&part)
                .into_values()
                .find(|(k, _)| k.ends_with("/drawing"))
                .map(|(_, target)| whole.rels(&target))
                .unwrap();
            for (id, (kind, part)) in sd.drawing_rels() {
                if let Some((k, target)) = written.get(&id) {
                    assert_eq!(&kind, k, "{name} {id}");
                    if let Some(data) = whole.0.get(target) {
                        assert_eq!(sd.bytes(&part), Some(data.as_slice()), "{name} {id}");
                        parts += 1;
                    }
                }
            }
        }
    }
    assert!(parts > 3, "{parts}");
    let mut sd = SheetDrawing::default();
    sd.add_part("a.png", vec![1]);
    sd.add_part("a.png", vec![2]);
    assert_eq!(sd.bytes("a.png"), Some(&[1u8][..]));
}
