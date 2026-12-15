//! The controls of a sheet changed as Excel changes them
//! (`Worksheet::edit_control`): in all the places each is kept (its VML
//! shape, its entry of `<controls>`, its properties or its data, its mirror
//! in the drawing).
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
    drawingml::sizes::Sizes,
    reader,
    structs::{
        ControlEdit,
        ControlError,
        NewFormControl,
        drawing::spreadsheet::{
            EditAsValues,
            ObjectPlace,
            Order,
        },
    },
    writer,
};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("./tests/test_files/{name}")).unwrap()
}

fn read(bytes: &[u8]) -> Workbook {
    reader::xlsx::read_reader(Cursor::new(bytes)).unwrap()
}

/// The parts of the workbook written.
fn parts(book: &Workbook) -> HashMap<String, Vec<u8>> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(out)).unwrap();
    let mut files = HashMap::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        files.insert(f.name().trim_start_matches('/').to_string(), data);
    }
    files
}

fn text(files: &HashMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8_lossy(&files[name]).into_owned()
}

/// The text of the parts whose names start with `prefix`.
fn texts(files: &HashMap<String, Vec<u8>>, prefix: &str) -> String {
    let mut names: Vec<&String> = files.keys().filter(|n| n.starts_with(prefix)).collect();
    names.sort();
    names.iter().map(|n| text(files, n)).collect()
}

/// The VML shape of the control `id`.
fn vml_shape(vml: &str, id: u32) -> String {
    let at = vml.find(&format!("_x0000_s{id}\"")).unwrap();
    let start = vml[..at].rfind("<v:shape ").unwrap();
    let end = at + vml[at..].find("</v:shape>").unwrap();
    vml[start..end].to_string()
}

/// The entry of `<controls>` of the control `id`.
fn entry(sheet: &str, id: u32) -> String {
    let at = sheet.find(&format!("shapeId=\"{id}\"")).unwrap();
    let start = sheet[..at].rfind("<control ").unwrap();
    let end = at + sheet[at..].find("</control>").unwrap();
    sheet[start..end].to_string()
}

/// The mirror in the drawing of the control `id`.
fn mirror(drawing: &str, id: u32) -> String {
    let at = drawing.find(&format!("spid=\"_x0000_s{id}\"")).unwrap();
    let start = drawing[..at].rfind("<mc:AlternateContent").unwrap();
    let end = at + drawing[at..].find("</mc:AlternateContent>").unwrap();
    drawing[start..end].to_string()
}

/// Columns of 64 px, rows of 20 px.
fn sizes() -> Sizes {
    Sizes::new(64.0, 20.0)
}

/// The book of form controls (its third sheet), changed by `edit` of the
/// control `id`.
fn edited(id: u32, edit: &ControlEdit) -> (Workbook, Option<(String, String)>) {
    let mut book = read(&file("excel_features.xlsx"));
    let cell = book
        .sheet_mut(2)
        .unwrap()
        .edit_control(&sizes(), ShapeId(id), edit)
        .unwrap();
    (book, cell)
}

fn sheet3(files: &HashMap<String, Vec<u8>>) -> (String, String, String) {
    (
        text(files, "xl/worksheets/sheet3.xml"),
        texts(files, "xl/drawings/vmlDrawing"),
        texts(files, "xl/drawings/drawing"),
    )
}

#[test]
fn a_control_is_moved_and_sized_in_all_its_places() {
    let place = ObjectPlace::At {
        col:    1,
        row:    1,
        dx:     0.0,
        dy:     0.0,
        width:  Some(100.0),
        height: Some(20.0),
    };
    let (book, cell) = edited(
        2050,
        &ControlEdit {
            place: Some(place),
            ..Default::default()
        },
    );
    assert_eq!(cell, None);
    let (sheet, vml, drawing) = sheet3(&parts(&book));
    let shape = vml_shape(&vml, 2050);
    assert!(
        shape.contains("<x:Anchor>1, 0, 1, 0, 2, 36, 2, 0</x:Anchor>"),
        "{shape}"
    );
    assert!(
        shape.contains("margin-left:48pt;margin-top:15pt;width:75pt;height:15pt"),
        "{shape}"
    );
    let e = entry(&sheet, 2050);
    assert!(
        e.contains(
            "<from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:\
             rowOff>0</xdr:rowOff></from><to><xdr:col>2</xdr:col><xdr:colOff>342900</xdr:\
             colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></to>"
        ),
        "{e}"
    );
    let m = mirror(&drawing, 2050);
    assert!(
        m.contains("<xdr:col>2</xdr:col><xdr:colOff>342900</xdr:colOff>"),
        "{m}"
    );
    assert!(m.contains("<a:off x=\"609600\" y=\"190500\"/>"), "{m}");
    assert!(m.contains("<a:ext cx=\"952500\" cy=\"190500\"/>"), "{m}");
}

#[test]
fn a_check_box_is_checked_and_its_cell_given() {
    let (book, cell) = edited(
        2050,
        &ControlEdit {
            checked: Some(true),
            ..Default::default()
        },
    );
    assert_eq!(cell, Some(("$B$2".to_string(), "TRUE".to_string())));
    let files = parts(&book);
    let (_, vml, _) = sheet3(&files);
    let shape = vml_shape(&vml, 2050);
    assert!(
        shape.contains("<x:NoThreeD/>\n  <x:Checked>1</x:Checked></x:ClientData>")
            || shape.contains("<x:Checked>1</x:Checked>"),
        "{shape}"
    );
    let props = texts(&files, "xl/ctrlProps/");
    assert!(props.contains("checked=\"Checked\""), "{props}");
}

#[test]
fn a_spin_button_is_given_a_value_in_its_range() {
    let (book, cell) = edited(
        2052,
        &ControlEdit {
            value: Some(5),
            step: Some(2),
            ..Default::default()
        },
    );
    assert_eq!(cell, Some(("$B$4".to_string(), "5".to_string())));
    let files = parts(&book);
    let shape = vml_shape(&sheet3(&files).1, 2052);
    assert!(shape.contains("<x:Val>5</x:Val>"), "{shape}");
    assert!(shape.contains("<x:Inc>2</x:Inc>"), "{shape}");
    let props = texts(&files, "xl/ctrlProps/");
    assert!(props.contains("inc=\"2\""), "{props}");
    assert!(props.contains("val=\"5\""), "{props}");
}

#[test]
fn what_a_control_does_not_have_or_out_of_range_is_refused() {
    let mut book = read(&file("excel_features.xlsx"));
    let sheet = book.sheet_mut(2).unwrap();
    for (id, edit, error) in [
        (
            2051,
            ControlEdit {
                selected: Some(4),
                ..Default::default()
            },
            ControlError::ItemOutOfRange(3),
        ),
        (
            2052,
            ControlEdit {
                value: Some(11),
                ..Default::default()
            },
            ControlError::ValueOutside(11, 1, 10),
        ),
        (
            2049,
            ControlEdit {
                link: Some(Some("$C$1".into())),
                ..Default::default()
            },
            ControlError::Lacks("link"),
        ),
        (
            2050,
            ControlEdit {
                rename: Some("支店".into()),
                ..Default::default()
            },
            ControlError::NameTaken,
        ),
        (2054, ControlEdit::default(), ControlError::NotFound),
    ] {
        let before = format!("{:?}", sheet.sheet_controls());
        assert_eq!(sheet.edit_control(&sizes(), ShapeId(id), &edit), Err(error));
        assert_eq!(format!("{:?}", sheet.sheet_controls()), before);
    }
}

#[test]
fn the_item_of_a_combo_box_is_selected() {
    let (book, cell) = edited(
        2051,
        &ControlEdit {
            selected: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(cell, Some(("$B$3".to_string(), "3".to_string())));
    let files = parts(&book);
    assert!(vml_shape(&sheet3(&files).1, 2051).contains("<x:Sel>3</x:Sel>"));
    assert!(texts(&files, "xl/ctrlProps/").contains("sel=\"3\""));
}

#[test]
fn the_text_of_a_button_is_changed_with_its_font() {
    let (book, _) = edited(
        2049,
        &ControlEdit {
            text: Some("走る\n2行".into()),
            ..Default::default()
        },
    );
    let (_, vml, drawing) = sheet3(&parts(&book));
    let shape = vml_shape(&vml, 2049);
    assert!(
        shape.contains(
            "<div style='text-align:center'><font face=\"游ゴシック\" size=\"220\" \
             color=\"#000000\">走る</font></div><div style='text-align:center'><font \
             face=\"游ゴシック\" size=\"220\" color=\"#000000\">2行</font></div>"
        ) || shape.contains(
            "<div style=\"text-align:center\"><font face=\"游ゴシック\" size=\"220\" \
             color=\"#000000\">走る</font></div><div style=\"text-align:center\"><font \
             face=\"游ゴシック\" size=\"220\" color=\"#000000\">2行</font></div>"
        ),
        "{shape}"
    );
    let m = mirror(&drawing, 2049);
    assert!(m.contains("<a:t>走る</a:t>"), "{m}");
    assert!(m.contains("<a:t>2行</a:t>"), "{m}");
    assert!(!m.contains("<a:t>実行</a:t>"), "{m}");
}

#[test]
fn a_control_is_renamed_where_its_name_is() {
    let (book, _) = edited(
        2050,
        &ControlEdit {
            rename: Some("了解".into()),
            ..Default::default()
        },
    );
    let (sheet, vml, drawing) = sheet3(&parts(&book));
    assert!(entry(&sheet, 2050).contains("name=\"了解\""));
    assert!(vml_shape(&vml, 2050).contains("id=\"了解\""));
    assert!(mirror(&drawing, 2050).contains("name=\"了解\""));
}

#[test]
fn a_control_is_deleted_with_its_parts() {
    let (book, _) = edited(
        2051,
        &ControlEdit {
            delete: true,
            ..Default::default()
        },
    );
    let files = parts(&book);
    let (sheet, vml, drawing) = sheet3(&files);
    assert!(!sheet.contains("shapeId=\"2051\""));
    assert!(!vml.contains("_x0000_s2051"));
    assert!(!drawing.contains("_x0000_s2051"));
    let props = texts(&files, "xl/ctrlProps/");
    assert!(!props.contains("objectType=\"Drop\""), "{props}");
    assert_eq!(
        files
            .keys()
            .filter(|n| n.starts_with("xl/ctrlProps/"))
            .count(),
        4
    );
    // (The others stay.)
    assert!(sheet.contains("shapeId=\"2052\""));
    assert!(vml.contains("_x0000_s2052"));
}

#[test]
fn a_control_is_hidden_and_given_a_macro() {
    let (book, _) = edited(
        2049,
        &ControlEdit {
            hidden: Some(true),
            macro_name: Some(Some("Module1.go".into())),
            ..Default::default()
        },
    );
    let (sheet, vml, _) = sheet3(&parts(&book));
    let shape = vml_shape(&vml, 2049);
    assert!(
        shape.contains("mso-wrap-style:tight;visibility:hidden"),
        "{shape}"
    );
    let at_fill = shape.find("<x:AutoFill>").unwrap();
    let at_macro = shape
        .find("<x:FmlaMacro>[0]!Module1.go</x:FmlaMacro>")
        .unwrap();
    assert!(at_fill < at_macro && at_macro < shape.find("<x:TextHAlign>").unwrap());
    assert!(entry(&sheet, 2049).contains("macro=\"[0]!Module1.go\""));
}

#[test]
fn the_placement_and_printing_are_set_where_they_are_kept() {
    let (book, _) = edited(
        2050,
        &ControlEdit {
            placement: Some(EditAsValues::Absolute),
            print: Some(false),
            alt_text: Some("確認の欄".into()),
            ..Default::default()
        },
    );
    let (sheet, vml, drawing) = sheet3(&parts(&book));
    let shape = vml_shape(&vml, 2050);
    let data = &shape[shape.find("<x:ClientData").unwrap()..];
    assert!(
        data.starts_with(
            "<x:ClientData \
             ObjectType=\"Checkbox\"><x:MoveWithCells/><x:SizeWithCells/><x:PrintObject>False</x:\
             PrintObject>"
        ),
        "{data}"
    );
    assert_eq!(data.matches("SizeWithCells").count(), 1);
    let e = entry(&sheet, 2050);
    assert!(e.contains("print=\"0\""), "{e}");
    assert!(e.contains("altText=\"確認の欄\""), "{e}");
    assert!(e.contains("<anchor>"), "{e}");
    let m = mirror(&drawing, 2050);
    assert!(m.contains("editAs=\"absolute\""), "{m}");
    assert!(m.contains("fPrintsWithSheet=\"0\""), "{m}");
}

#[test]
fn a_control_is_put_in_front_of_the_others() {
    let (book, _) = edited(
        2049,
        &ControlEdit {
            order: Some(Order::Front),
            ..Default::default()
        },
    );
    let drawing = sheet3(&parts(&book)).2;
    let at = |id: u32| drawing.find(&format!("spid=\"_x0000_s{id}\"")).unwrap();
    assert!(at(2049) > at(2053));
}

#[test]
fn an_activex_control_is_given_a_caption_and_sized() {
    let mut book = read(&file("activex_controls.xlsm"));
    let sheet = book.sheet_mut(0).unwrap();
    let before = match sheet.sheet_controls().get(ShapeId(1026)).unwrap().part() {
        Some(umya_spreadsheet::structs::ControlPart::ActiveX(p)) => p.data().unwrap().to_vec(),
        _ => panic!("an ActiveX control"),
    };
    let place = ObjectPlace::At {
        col:    6,
        row:    11,
        dx:     0.0,
        dy:     0.0,
        width:  Some(96.0),
        height: Some(48.0),
    };
    sheet
        .edit_control(
            &sizes(),
            ShapeId(1026),
            &ControlEdit {
                text: Some("Go".into()),
                place: Some(place),
                rename: Some("GoButton".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let after = match sheet.sheet_controls().get(ShapeId(1026)).unwrap().part() {
        Some(umya_spreadsheet::structs::ControlPart::ActiveX(p)) => p.data().unwrap().to_vec(),
        _ => panic!("an ActiveX control"),
    };
    assert_ne!(before, after);
    // The caption (compressed: ASCII) and the size in HIMETRIC.
    assert!(after.windows(2).any(|w| w == b"Go"));
    let himetric = |px: f64| ((px * 2540.0 / 96.0).round() as i32).to_le_bytes();
    let size: Vec<u8> = [himetric(96.0), himetric(48.0)].concat();
    assert!(after.windows(8).any(|w| w == size.as_slice()));
    assert_eq!(
        sheet.edit_control(
            &sizes(),
            ShapeId(1026),
            &ControlEdit {
                rename: Some("2nd".into()),
                ..Default::default()
            }
        ),
        Err(ControlError::BadName)
    );
    let files = parts(&book);
    let vml = texts(&files, "xl/drawings/vmlDrawing");
    assert!(
        vml.contains("id=\"GoButton\" o:spid=\"_x0000_s1026\""),
        "{vml}"
    );
    let sheet1 = text(&files, "xl/worksheets/sheet1.xml");
    assert!(entry(&sheet1, 1026).contains("name=\"GoButton\""));
    // (Read again, as written.)
    let again = read(&{
        let mut out = Vec::new();
        writer::xlsx::write_writer(&book, &mut out).unwrap();
        out
    });
    let data = match again
        .sheet(0)
        .unwrap()
        .sheet_controls()
        .get(ShapeId(1026))
        .unwrap()
        .part()
    {
        Some(umya_spreadsheet::structs::ControlPart::ActiveX(p)) => p.data().unwrap().to_vec(),
        _ => panic!("an ActiveX control"),
    };
    assert_eq!(data, after);
}

#[test]
fn a_check_box_is_checked_and_given_a_text() {
    let mut book = read(&file("activex_controls.xlsm"));
    let sheet = book.sheet_mut(0).unwrap();
    let cell = sheet
        .edit_control(
            &sizes(),
            ShapeId(1027),
            &ControlEdit {
                checked: Some(true),
                text: Some("済".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(cell, Some(("$K$17".to_string(), "TRUE".to_string())));
    let files = parts(&book);
    let vml = texts(&files, "xl/drawings/vmlDrawing");
    let shape = vml_shape(&vml, 1027);
    assert!(shape.contains("<x:Checked>1</x:Checked>"), "{shape}");
    assert!(shape.contains(">済</font>"), "{shape}");
}

#[test]
fn a_form_control_is_put_in_all_its_places_and_read_back() {
    let mut book = read(&file("excel_features.xlsx"));
    let before = book.sheet(2).unwrap().listed_objects();
    let ui = ("Yu Gothic UI".to_string(), 10.0);
    let new = NewFormControl {
        kind: "checkBox".into(),
        place: Some(ObjectPlace::At {
            col:    7,
            row:    17,
            dx:     0.0,
            dy:     0.0,
            width:  Some(100.0),
            height: Some(22.0),
        }),
        text: Some("済み".into()),
        link: Some("$I$18".into()),
        checked: true,
        font: ui.clone(),
        ..NewFormControl::default()
    };
    let (id, name) = book.add_form_control(2, &sizes(), &new, &ui).unwrap();
    // A number none of the sheet's shapes has, a name of its own.
    assert!(
        before.iter().all(|o| o.id.0 != id.0 && o.name != name),
        "{id} {name}"
    );
    // (As Excel names it in the language of the workbook: `チェック 6`.)
    assert!(name.starts_with("チェック "), "{name}");
    // Refused: nothing changed.
    let wrong = NewFormControl {
        kind: "dial".into(),
        ..new.clone()
    };
    let kept = book.sheet(2).unwrap().listed_objects();
    assert_eq!(
        book.add_form_control(2, &sizes(), &wrong, &ui),
        Err(ControlError::Kind)
    );
    assert_eq!(book.sheet(2).unwrap().listed_objects(), kept);
    let files = parts(&book);
    let (sheet, vml, drawing) = sheet3(&files);
    let shape = vml_shape(&vml, id.0);
    assert!(shape.contains("ObjectType=\"Checkbox\""), "{shape}");
    assert!(shape.contains("<x:Checked>1</x:Checked>"), "{shape}");
    assert!(shape.contains("済み"), "{shape}");
    assert!(entry(&sheet, id.0).contains(&format!("name=\"{name}\"")));
    assert!(mirror(&drawing, id.0).contains(&format!("name=\"{name}\"")));
    assert!(texts(&files, "xl/ctrlProps/").contains("fmlaLink=\"$I$18\""));
    // Read back: listed in front of the others, with its text.
    let mut out = Vec::new();
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    let again = read(&out);
    let ws = again.sheet(2).unwrap();
    let last = ws
        .listed_objects()
        .into_iter()
        .rfind(|o| o.control.is_some())
        .unwrap();
    // (The mirror's id is its shape's number, as Excel writes it.)
    assert_eq!(
        (last.id.0, last.control, last.name.as_str(), last.from),
        (id.0, Some(id), name.as_str(), Some((7, 17)))
    );
    assert_eq!(ws.control_text(id).as_deref(), Some("済み"));
}

/// The mirrors of the controls of another program's drawing, written
/// without their `mc:AlternateContent`, are read into one (as Excel writes
/// them) and changed with the controls.
#[test]
fn mirrors_written_without_their_alternate_content_are_wrapped() {
    const A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";
    let source = file("excel_features.xlsx");
    let mut archive = zip::ZipArchive::new(Cursor::new(source.as_slice())).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "xl/drawings/drawing3.xml" {
            let xml = String::from_utf8(data).unwrap();
            let open = format!(
                "<mc:AlternateContent \
                 xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:\
                 Choice xmlns:a14=\"{A14}\" Requires=\"a14\">"
            );
            assert_eq!(xml.matches(&open).count(), 5);
            let xml = xml
                .replace(&open, "")
                .replace("</mc:Choice><mc:Fallback/></mc:AlternateContent>", "")
                .replacen("<xdr:wsDr ", &format!("<xdr:wsDr xmlns:a14=\"{A14}\" "), 1);
            assert!(!xml.contains("AlternateContent"));
            data = xml.into_bytes();
        }
        out.start_file(name, options).unwrap();
        std::io::Write::write_all(&mut out, &data).unwrap();
    }
    let unwrapped = out.finish().unwrap().into_inner();

    let mut book = read(&unwrapped);
    let sheet = book.sheet_mut(2).unwrap();
    let drawing = sheet.worksheet_drawing();
    assert_eq!(drawing.alternate_content_collection().len(), 5);
    assert!(drawing.two_cell_anchor_collection().is_empty());
    // As Excel writes them, and changed as the controls are.
    let before = sheet3(&parts(&read(&file("excel_features.xlsx")))).2;
    assert_eq!(sheet3(&parts(&book)).2, before);
    let edit = ControlEdit {
        place: Some(ObjectPlace::Cells {
            from_col: 1,
            from_row: 1,
            to_col:   2,
            to_row:   2,
        }),
        ..Default::default()
    };
    book.sheet_mut(2)
        .unwrap()
        .edit_control(&sizes(), ShapeId(2049), &edit)
        .unwrap();
    let drawing = sheet3(&parts(&book)).2;
    let m = mirror(&drawing, 2049);
    assert!(m.contains(r#"Requires="a14""#), "{m}");
    assert!(
        m.contains("<xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row>"),
        "{m}"
    );
}
