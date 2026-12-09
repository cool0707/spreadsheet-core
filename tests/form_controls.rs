//! The form controls and ActiveX controls of a sheet are kept as read: the
//! sheet's `controls` and the parts of their properties, their shapes in the
//! VML drawing (which saving dropped, keeping the frames of the notes only)
//! and their hidden copies in the drawing (which saving wrote as plain
//! shapes, without the `a14:compatExt` that ties them to their controls).
//! They move with rows and columns inserted and removed.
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
        controls::{
            Control,
            controls,
        },
        package::Package,
    },
    helper::rewrite::LineEdit,
    reader,
    writer,
    xml_tree::{
        Node,
        parse_lenient,
    },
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
    reader::xlsx::read_reader(Cursor::new(bytes), true).unwrap()
}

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

    fn text(&self, name: &str) -> String {
        String::from_utf8_lossy(&self.0[name]).into_owned()
    }

    /// The text of the parts whose names start with `prefix`.
    fn texts(&self, prefix: &str) -> String {
        let mut names: Vec<&String> = self.0.keys().filter(|n| n.starts_with(prefix)).collect();
        names.sort();
        names.iter().map(|n| self.text(n)).collect()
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

/// The controls of the sheet `sheet` (`sheet3.xml`...) as a reader of the
/// file sees them, by their numbers.
fn controls_of(file: &[u8], sheet: &str) -> Vec<Control> {
    let mut list = controls(&Files::of(file), &format!("xl/worksheets/{sheet}"));
    list.sort_by_key(|c| c.shape_id);
    list
}

/// What the VML drawing and the drawing say of the controls: their numbers,
/// kinds, anchors, VML values and texts.
fn shapes_of(list: &[Control]) -> Vec<String> {
    list.iter()
        .map(|c| {
            let mut client: Vec<_> = c.client.iter().collect();
            client.sort();
            format!(
                "{} {:?} {:?} {client:?} {:?}",
                c.shape_id, c.anchor, c.image, c.text
            )
        })
        .collect()
}

/// The values of the attribute `attr` in `text`.
fn values<'a>(text: &'a str, attr: &str) -> Vec<&'a str> {
    let key = format!(" {attr}=\"");
    text.match_indices(&key)
        .map(|(i, _)| {
            let rest = &text[i + key.len()..];
            &rest[..rest.find('"').unwrap()]
        })
        .collect()
}

#[test]
fn form_controls_keep_their_vml_and_their_copies_in_the_drawing() {
    let src = file("excel_features.xlsx");
    let before = controls_of(&src, "sheet3.xml");
    assert_eq!(before.len(), 5);
    let saved = write(&read(&src));
    let after = controls_of(&saved, "sheet3.xml");
    assert_eq!(shapes_of(&after), shapes_of(&before));
    // With what the sheet's `controls` and the properties of the controls say.
    assert_eq!(
        after.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["実行ボタン", "確認", "支店", "回数", "選択1"]
    );
    assert_eq!(after[1].linked_cell(), Some("$B$2"));

    let parts = Files::of(&saved);
    let vml = parts.texts("xl/drawings/vmlDrawing");
    for c in &before {
        assert!(
            vml.contains(&format!("o:spid=\"_x0000_s{}\"", c.shape_id)),
            "{}: {vml}",
            c.name
        );
    }
    // The blocks of numbers of the notes' frames (1) and of the controls (2).
    assert!(
        vml.contains(r#"<o:idmap v:ext="edit" data="1,2"/>"#),
        "{vml}"
    );
    // No two shapes have one number.
    let mut ids: Vec<&str> = values(&vml, "o:spid");
    ids.extend(
        values(&vml, "id")
            .into_iter()
            .filter(|v| v.starts_with("_x0000_s")),
    );
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "{vml}");
    // The note is there too.
    assert!(vml.contains(r#"ObjectType="Note""#));
    // The copies in the drawing, inside mc:AlternateContent as Excel writes
    // them.
    let drawing = parts.texts("xl/drawings/drawing");
    for c in &before {
        let spid = format!(r#"<a14:compatExt spid="_x0000_s{}"/>"#, c.shape_id);
        let at = drawing.find(&spid).unwrap_or_else(|| panic!("{}", c.name));
        assert!(
            drawing[..at].rfind("<mc:Choice").unwrap()
                > drawing[..at].rfind("</mc:AlternateContent>").unwrap_or(0)
        );
    }

    // Read and written again: the same.
    let again = write(&read(&saved));
    assert_eq!(controls_of(&again, "sheet3.xml"), after);
}

#[test]
fn activex_controls_keep_their_vml_and_its_picture() {
    let src = file("activex_controls.xlsm");
    let before = controls_of(&src, "sheet1.xml");
    let saved = write(&read(&src));
    assert_eq!(
        shapes_of(&controls_of(&saved, "sheet1.xml")),
        shapes_of(&before)
    );
    let parts = Files::of(&saved);
    let vml = parts.text("xl/drawings/vmlDrawing1.vml");
    // The type of shape the controls are of, written as read (without
    // children).
    assert!(vml.contains(r#"<v:shapetype id="_x0000_t201""#), "{vml}");
    assert!(vml.contains(r#"ObjectType="Checkbox""#) && vml.contains(r#"ObjectType="List""#));
    // The picture Excel shows for the ActiveX button.
    let relid = values(&vml, "o:relid");
    assert_eq!(relid.len(), 1, "{vml}");
    let rels = parts.text("xl/drawings/_rels/vmlDrawing1.vml.rels");
    let target = rels
        .split("<Relationship ")
        .find(|r| r.contains(&format!("Id=\"{}\"", relid[0])))
        .and_then(|r| {
            values(&format!(" {r}"), "Target")
                .first()
                .map(|t| t.to_string())
        })
        .unwrap();
    let media = format!("xl/{}", target.trim_start_matches("../"));
    assert!(parts.0.contains_key(&media), "{media}");
}

#[test]
fn controls_move_with_rows_and_columns() {
    let src = file("excel_features.xlsx");
    let before = controls_of(&src, "sheet3.xml");
    let mut book = read(&src);
    let name = book.sheet(2).unwrap().name().to_string();
    // Two rows above all of them, one column before all of them.
    book.edit_lines(&name, &LineEdit::insert_rows(1, 2), &mut |_, _| None)
        .unwrap();
    book.edit_lines(&name, &LineEdit::insert_columns(1, 1), &mut |_, _| None)
        .unwrap();
    let saved = write(&book);
    let after = controls_of(&saved, "sheet3.xml");
    assert_eq!(after.len(), before.len());
    for (b, a) in before.iter().zip(&after) {
        let (bf, af) = (
            b.anchor.as_ref().unwrap().from.unwrap(),
            a.anchor.as_ref().unwrap().from.unwrap(),
        );
        assert_eq!((af.0, af.2), (bf.0 + 1, bf.2 + 2), "{}", b.name);
    }
    // The VML anchors moved as well.
    let vml = Files::of(&saved).texts("xl/drawings/vmlDrawing");
    let mut book = read(&src);
    let sheet = book.sheet_mut(2).unwrap();
    let anchors = |vml: &str| -> Vec<Vec<u32>> {
        vml.split("<x:Anchor>")
            .skip(1)
            .map(|a| {
                a[..a.find('<').unwrap()]
                    .split(',')
                    .map(|v| v.trim().parse().unwrap())
                    .collect()
            })
            .collect()
    };
    let was: Vec<Vec<u32>> = sheet
        .vml_controls()
        .iter()
        .flat_map(|c| anchors(&c.xml()))
        .collect();
    let now = anchors(&vml);
    for w in &was {
        let moved = vec![
            w[0] + 1,
            w[1],
            w[2] + 2,
            w[3],
            w[4] + 1,
            w[5],
            w[6] + 2,
            w[7],
        ];
        assert!(now.contains(&moved), "{w:?} → {now:?}");
    }

    // Removed again: where they were.
    let mut book = read(&saved);
    book.edit_lines(&name, &LineEdit::remove_rows(1, 2), &mut |_, _| None)
        .unwrap();
    book.edit_lines(&name, &LineEdit::remove_columns(1, 1), &mut |_, _| None)
        .unwrap();
    let back = controls_of(&write(&book), "sheet3.xml");
    for (b, a) in before.iter().zip(&back) {
        assert_eq!(a.anchor, b.anchor, "{}", b.name);
    }
}

#[test]
fn a_copy_of_a_control_changed_through_the_model_stays_one() {
    let src = file("excel_features.xlsx");
    let mut book = read(&src);
    let sheet = book.sheet_mut(2).unwrap();
    let mut changed = 0;
    for anchor in sheet
        .worksheet_drawing_mut()
        .two_cell_anchor_collection_mut()
    {
        let Some(shape) = anchor.shape_mut() else {
            continue;
        };
        let props = shape
            .non_visual_shape_properties_mut()
            .non_visual_drawing_properties_mut();
        if props.control_shape_id() == 0 {
            continue;
        }
        let name = format!("{}2", props.name());
        props.set_name(name);
        changed += 1;
    }
    assert_eq!(changed, 5);
    let saved = write(&book);
    let drawing = Files::of(&saved).texts("xl/drawings/drawing");
    for id in 2049..=2053 {
        let spid = format!(r#"<a14:compatExt spid="_x0000_s{id}"/>"#);
        let at = drawing
            .find(&spid)
            .unwrap_or_else(|| panic!("{id}: {drawing}"));
        let choice = drawing[..at].rfind("<mc:Choice").unwrap();
        assert!(drawing[choice..at].contains("Requires=\"a14\""));
        assert!(drawing[..at].rfind("</mc:AlternateContent>").unwrap_or(0) < choice);
    }
    assert!(drawing.contains("name=\"実行ボタン2\""), "{drawing}");
}

/// The formulas of the controls in VML (the cell linked, the range of the
/// list) are rewritten with the others.
#[test]
fn the_formulas_of_controls_in_vml_are_rewritten() {
    let mut book = read(&file("excel_features.xlsx"));
    let name = book.sheet(2).unwrap().name().to_string();
    book.edit_lines(&name, &LineEdit::insert_rows(1, 2), &mut |_, f| {
        (f == "$B$2").then(|| "$B$4".to_string())
    })
    .unwrap();
    let vml = Files::of(&write(&book)).texts("xl/drawings/vmlDrawing");
    assert!(vml.contains("<x:FmlaLink>$B$4</x:FmlaLink>"), "{vml}");
    assert!(!vml.contains("<x:FmlaLink>$B$2</x:FmlaLink>"), "{vml}");
}
