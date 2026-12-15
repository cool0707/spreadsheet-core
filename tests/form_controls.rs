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
    ShapeId,
    Workbook,
    drawingml::{
        controls::Control,
        package::Package,
    },
    helper::rewrite::LineEdit,
    reader,
    tree::Tree,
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
    fn xml(&self, part: &str) -> Option<Tree> {
        Tree::read_lenient(self.0.get(part)?)
    }
}

/// The controls of the sheet `sheet` (`sheet3.xml`...) as a reader of the
/// file sees them, by their numbers.
fn controls_of(file: &[u8], sheet: &str) -> Vec<Control> {
    let part = format!("xl/worksheets/{sheet}");
    let files = Files::of(file);
    let book = umya_spreadsheet::reader::xlsx::read_reader(Cursor::new(file)).unwrap();
    let ws = book
        .sheet_collection()
        .iter()
        .find(|ws| files.sheet_part(ws.name()).as_deref() == Some(part.as_str()))
        .unwrap();
    let mut list = umya_spreadsheet::drawingml::controls::controls_of(ws);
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
    // The block of numbers of the controls and of the note's frame, which
    // keeps its number as read (as Excel wrote them all: 2049...2054).
    assert!(vml.contains(r#"<o:idmap v:ext="edit" data="2"/>"#), "{vml}");
    assert!(vml.contains(r#"id="_x0000_s2054""#), "{vml}");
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
    book.edit_lines(&name, &LineEdit::insert_rows(1, 2))
        .unwrap();
    book.edit_lines(&name, &LineEdit::insert_columns(1, 1))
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
    book.edit_lines(&name, &LineEdit::remove_rows(1, 2))
        .unwrap();
    book.edit_lines(&name, &LineEdit::remove_columns(1, 1))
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
    let anchors = sheet
        .worksheet_drawing_mut()
        .alternate_content_collection_mut()
        .into_iter()
        .flat_map(|a| a.anchors_mut());
    for anchor in anchors {
        let Some(shape) = anchor.shape_mut() else {
            continue;
        };
        let props = shape
            .non_visual_shape_properties_mut()
            .non_visual_drawing_properties_mut();
        if props.control_shape_id().is_none() {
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
    book.edit_lines(&name, &LineEdit::insert_rows(1, 2))
        .unwrap();
    let vml = Files::of(&write(&book)).texts("xl/drawings/vmlDrawing");
    assert!(vml.contains("<x:FmlaLink>$B$4</x:FmlaLink>"), "{vml}");
    assert!(!vml.contains("<x:FmlaLink>$B$2</x:FmlaLink>"), "{vml}");
}

/// The sheet's `controls` with the ids of the relationships and the
/// declarations of namespaces left out, and the parts each control's
/// relationship goes to (their contents, the XML declaration left out).
fn sheet_controls_of(file: &[u8], sheet: &str) -> (String, Vec<Vec<u8>>) {
    let files = Files::of(file);
    let xml = files.text(&format!("xl/worksheets/{sheet}"));
    let start = xml.find("<controls").unwrap();
    let end = xml.find("</controls>").unwrap() + "</controls>".len();
    let controls = &xml[start..end];
    let rels = files.text(&format!("xl/worksheets/_rels/{sheet}.rels"));
    let mut parts = Vec::new();
    for id in values(controls, "r:id") {
        let at = rels.find(&format!("Id=\"{id}\"")).unwrap();
        let rel = &rels[rels[..at].rfind('<').unwrap()..];
        let target = values(&rel[..rel.find("/>").unwrap()], "Target")[0];
        let name = format!(
            "xl/{}",
            target.trim_start_matches("/xl/").trim_start_matches("../")
        );
        let data = files.0[&name].clone();
        let text = String::from_utf8_lossy(&data);
        let body = text
            .find("?>")
            .map_or(&text[..], |i| text[i + 2..].trim_start());
        // (An ActiveX control's data, by its part's relationship.)
        let mut out = body.as_bytes().to_vec();
        let own = format!("xl/activeX/_rels/{}.rels", name.rsplit('/').next().unwrap());
        if let Some(r) = files.0.get(&own) {
            let r = String::from_utf8_lossy(r);
            let bin = values(&r, "Target")[0]
                .rsplit('/')
                .next()
                .unwrap()
                .to_string();
            out.extend(&files.0[&format!("xl/activeX/{bin}")]);
        }
        parts.push(out);
    }
    let mut plain = String::new();
    let mut rest = controls;
    // Without `r:id="..."` and `xmlns:...="..."`.
    while let Some(i) = rest.find(' ') {
        plain.push_str(&rest[..i]);
        rest = &rest[i..];
        let attr = &rest[1..];
        if attr.starts_with("r:id=\"") || attr.starts_with("xmlns") {
            let q = attr.find('"').unwrap();
            let close = attr[q + 1..].find('"').unwrap();
            rest = &attr[q + 1 + close + 1..];
        } else {
            plain.push(' ');
            rest = attr;
        }
    }
    plain.push_str(rest);
    (plain, parts)
}

/// The sheet's `controls` (each control's name, settings and anchor) and the
/// parts of the controls (a form control's properties, an ActiveX control's
/// part and data) are read into the model and written as they were.
#[test]
fn the_controls_of_the_sheet_and_their_parts_are_written_as_read() {
    for (name, sheet, index) in [
        ("excel_features.xlsx", "sheet3.xml", 2),
        ("activex_controls.xlsm", "sheet1.xml", 0),
    ] {
        let src = file(name);
        let book = read(&src);
        assert!(
            !book.sheet(index).unwrap().sheet_controls().is_empty(),
            "{name}"
        );
        let saved = write(&book);
        let (was, was_parts) = sheet_controls_of(&src, sheet);
        let (now, now_parts) = sheet_controls_of(&saved, sheet);
        // (Excel declares `mc` on each `mc:AlternateContent`.)
        assert_eq!(now, was, "{name}");
        assert_eq!(now_parts.len(), was_parts.len(), "{name}");
        for (n, w) in now_parts.iter().zip(&was_parts) {
            assert_eq!(
                String::from_utf8_lossy(n),
                String::from_utf8_lossy(w),
                "{name}"
            );
        }
        // Read again, the same.
        let again = write(&read(&saved));
        assert_eq!(sheet_controls_of(&again, sheet), (now, now_parts), "{name}");
    }
}

/// A control's settings and properties are in the model.
#[test]
fn the_controls_of_the_sheet_are_in_the_model() {
    let book = read(&file("excel_features.xlsx"));
    let controls = book.sheet(2).unwrap().sheet_controls();
    let button = controls.get(ShapeId(2049)).unwrap();
    assert_eq!(button.name(), Some("実行ボタン"));
    let pr = button.properties().unwrap();
    assert_eq!(pr.print, Some(false));
    let anchor = pr.anchor.as_ref().unwrap();
    assert!(anchor.move_with_cells && anchor.size_with_cells);
    assert_eq!((anchor.from.col, anchor.from.col_off), (3, 476_250));
    let drop = controls
        .list()
        .iter()
        .find(|c| c.form().is_some_and(|f| f.object_type() == "Drop"))
        .unwrap();
    let form = drop.form().unwrap();
    assert_eq!(form.get("fmlaRange"), Some("$D$2:$D$4"));
    assert_eq!(form.number("sel"), Some(2));
    let book = read(&file("activex_controls.xlsm"));
    let controls = book.sheet(0).unwrap().sheet_controls();
    let button = controls.get(ShapeId(1026)).unwrap();
    assert!(button.is_activex());
    let Some(umya_spreadsheet::structs::ControlPart::ActiveX(part)) = button.part() else {
        panic!()
    };
    assert!(part.xml().contains("persistStream"));
    assert_eq!(part.data().map(<[u8]>::len), Some(92));
}

/// The formulas of the properties of form controls follow the cells.
#[test]
fn the_formulas_of_the_properties_of_controls_are_rewritten() {
    let mut book = read(&file("excel_features.xlsx"));
    let name = book.sheet(2).unwrap().name().to_string();
    book.edit_lines(&name, &LineEdit::insert_rows(1, 2))
        .unwrap();
    let props = Files::of(&write(&book)).texts("xl/ctrlProps/");
    assert!(props.contains("fmlaLink=\"$B$5\""), "{props}");
    assert!(!props.contains("fmlaLink=\"$B$3\""), "{props}");
}

/// An embedded object is named as Excel names it: by its mirror in the
/// drawing ("Object 1"), not by its program.
#[test]
fn an_embedded_object_has_the_name_of_its_mirror() {
    let book = umya_spreadsheet::reader::xlsx::read("./tests/test_files/aaa.xlsm").unwrap();
    let names: Vec<String> = book
        .sheet_collection()
        .iter()
        .flat_map(umya_spreadsheet::drawingml::controls::controls_of)
        .filter(|c| c.kind == "Pict")
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["Object 2", "Object 3", "Object 4", "Object 1"]);
}

/// Excel 2010 keeps `<controls>` in an `mc:AlternateContent` of the sheet:
/// the controls with their settings in its `mc:Choice`, the same without
/// them in its `mc:Fallback`. The reader takes the `mc:Choice` (the
/// `mc:Fallback` read after it took the settings away).
#[test]
fn the_controls_excel_2010_keeps_in_an_alternate_content_are_read() {
    use std::io::Write;
    let src = file("excel_features.xlsx");
    let mut archive = zip::ZipArchive::new(Cursor::new(&src[..])).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "xl/worksheets/sheet3.xml" {
            let xml = String::from_utf8(data).unwrap();
            let start = xml.find("<controls>").unwrap();
            let end = xml.find("</controls>").unwrap() + "</controls>".len();
            let fallback =
                r#"<controls><control shapeId="2049" r:id="rId3" name="実行ボタン"/></controls>"#;
            data = format!(
                r#"{}<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="x14">{}</mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>{}"#,
                &xml[..start],
                &xml[start..end],
                &xml[end..]
            )
            .into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&data).unwrap();
    }
    let file = out.finish().unwrap().into_inner();
    let book = read(&file);
    let button = book
        .sheet(2)
        .unwrap()
        .sheet_controls()
        .get(ShapeId(2049))
        .unwrap();
    assert_eq!(button.name(), Some("実行ボタン"));
    assert!(
        button
            .properties()
            .and_then(|p| p.anchor.as_ref())
            .is_some()
    );
    assert_eq!(
        sheet_controls_of(&write(&book), "sheet3.xml"),
        sheet_controls_of(&src, "sheet3.xml")
    );
}
