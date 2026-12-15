//! What the structs of the model do not read stays where it was when they
//! are written (`umya_spreadsheet::tree::Unknown`): a shape changed through
//! the model, which is then written from the model, keeps the children of
//! its `spPr` and `effectLst` the model has nothing for.

use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    Workbook,
    reader,
    writer,
};

const DRAWING: &str = "xl/drawings/drawing1.xml";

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

fn part(file: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// The package with `edit` applied to the part `name`.
fn edit(file: &[u8], name: &str, edit: impl Fn(String) -> String) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let part = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if part == name {
            data = edit(String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(part, options).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// The `spPr` of the shape the tests change (the first of the file read,
/// by its size).
fn first_shape_properties(drawing: &str) -> &str {
    let size = drawing
        .find(r#"<a:ext cx="1000000" cy="500000"/>"#)
        .unwrap();
    let start = drawing[..size].rfind("<xdr:spPr").unwrap();
    let end = drawing[start..].find("</xdr:spPr>").unwrap();
    &drawing[start..start + end]
}

const PATTERN: &str = concat!(
    r#"<a:pattFill prst="pct5"><a:fgClr><a:srgbClr val="FF0000"/></a:fgClr>"#,
    r#"<a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill>"#,
);
const SCENE: &str = concat!(
    r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#,
    r#"<a:sp3d prstMaterial="matte"><a:bevelT w="63500" h="25400"/></a:sp3d>"#,
);
const EXTENSION: &str = concat!(
    r#"<a:extLst><a:ext uri="{909E8E84-426E-40DD-AFC4-6F175D3DCCD1}">"#,
    r#"<a14:hiddenFill xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main">"#,
    r#"<a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a14:hiddenFill></a:ext></a:extLst>"#,
);
const REFLECTION: &str = r#"<a:reflection blurRad="6350" stA="52000" endA="300" endPos="35000" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/>"#;

/// `drawing_shapes.xlsx` with, in its first shape, a pattern in place of
/// the fill, 3-D settings, an extension and effects.
fn with_unknown_children() -> Vec<u8> {
    edit(&file("drawing_shapes.xlsx"), DRAWING, |text| {
        let start = text.find("<xdr:spPr").unwrap();
        let end = start + text[start..].find("</xdr:spPr>").unwrap();
        let properties = &text[start..end];
        let fill_start = properties.find("<a:solidFill>").unwrap();
        let fill_end = properties.find("</a:solidFill>").unwrap() + "</a:solidFill>".len();
        let new = format!(
            "{}{PATTERN}{}<a:effectLst>{REFLECTION}</a:effectLst>{SCENE}{EXTENSION}",
            &properties[..fill_start],
            &properties[fill_end..],
        );
        format!("{}{new}{}", &text[..start], &text[end..])
    })
}

#[test]
fn a_changed_shape_keeps_the_children_the_model_does_not_read() {
    let mut book = read(&with_unknown_children());
    let anchor = &mut book
        .sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .two_cell_anchor_collection_mut()[0];
    anchor.from_marker_mut().set_col(3);
    {
        let properties = anchor.shape().unwrap().shape_properties();
        assert!(properties.unknown().child("a:pattFill").is_some());
        assert!(properties.unknown().child("a:scene3d").is_some());
    }
    let drawing = part(&write(&book), DRAWING);
    // Written from the model...
    assert!(
        drawing.contains("<xdr:from><xdr:col>3</xdr:col>"),
        "{drawing}"
    );
    // ...with what it does not read, in the order of the schema.
    let properties = first_shape_properties(&drawing);
    let at = |what: &str| {
        properties
            .find(what)
            .unwrap_or_else(|| panic!("no {what} in {properties}"))
    };
    assert!(at("<a:prstGeom") < at(PATTERN));
    assert!(at(PATTERN) < at("<a:ln"));
    assert!(at("<a:ln") < at(&format!("<a:effectLst>{REFLECTION}</a:effectLst>")));
    assert!(at("<a:effectLst>") < at(SCENE));
    assert!(at(SCENE) < at(EXTENSION));

    // Read again and changed again: the same.
    let mut book = read(&write(&book));
    let anchor = &mut book
        .sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .two_cell_anchor_collection_mut()[0];
    anchor.from_marker_mut().set_col(4);
    let again = part(&write(&book), DRAWING);
    assert_eq!(
        first_shape_properties(&again),
        properties,
        "the second time"
    );
}

#[test]
fn a_fill_of_the_model_replaces_one_it_does_not_read() {
    let mut book = read(&with_unknown_children());
    let anchor = &mut book
        .sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .two_cell_anchor_collection_mut()[0];
    let properties = anchor.shape_mut().unwrap().shape_properties_mut();
    let mut fill = umya_spreadsheet::drawing::SolidFill::default();
    let mut color = umya_spreadsheet::drawing::RgbColorModelHex::default();
    color.set_val("00FF00");
    fill.set_rgb_color_model_hex(color);
    properties.set_solid_fill(fill);
    // An effect of the model next to the one it does not read.
    let mut glow = umya_spreadsheet::drawing::Glow::default();
    glow.set_radius(63500);
    properties.effect_list_mut().unwrap().set_glow(glow);

    let drawing = part(&write(&book), DRAWING);
    let properties = first_shape_properties(&drawing);
    assert!(!properties.contains("<a:pattFill"), "{properties}");
    assert!(
        properties.contains(r#"<a:srgbClr val="00FF00"/>"#),
        "{properties}"
    );
    // (`a:glow` is before `a:reflection` in the schema.)
    let glow = properties.find("<a:glow").unwrap();
    assert!(
        glow < properties.find("<a:reflection").unwrap(),
        "{properties}"
    );
    assert!(properties.contains(SCENE), "{properties}");
}

#[test]
fn the_path_of_a_freeform_stays_when_the_shape_changes() {
    let before = part(&file("drawing_shapes.xlsx"), DRAWING);
    let start = before.find("<a:custGeom>").unwrap();
    let end = start + before[start..].find("</a:custGeom>").unwrap() + "</a:custGeom>".len();
    let path = &before[start..end];

    let mut book = read(&file("drawing_shapes.xlsx"));
    let drawing = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    for anchor in drawing.two_cell_anchor_collection_mut() {
        let col = anchor.from_marker().col();
        anchor.from_marker_mut().set_col(col + 1);
    }
    let after = part(&write(&book), DRAWING);
    // (`<a:avLst></a:avLst>` is written `<a:avLst/>`.)
    let written = |xml: &str| {
        xml.replace("></a:avLst>", "/>")
            .replace("></a:gdLst>", "/>")
    };
    assert!(
        written(&after).contains(&written(path)),
        "{path}\n\n{after}"
    );
}

#[test]
fn text_settings_and_tiled_pictures_stay_when_written_from_the_model() {
    // A shape whose text has 3-D settings and a flat text, and a picture
    // tiled (not stretched) at a resolution of its own.
    const BODY: &str = concat!(
        r#"<a:bodyPr vertOverflow="clip" rtlCol="0" anchor="t"><a:normAutofit/>"#,
        r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#,
        r#"<a:flatTx z="100"/></a:bodyPr>"#,
    );
    let shapes = edit(&file("drawing_shapes.xlsx"), DRAWING, |text| {
        text.replacen(
            r#"<a:bodyPr vertOverflow="clip" rtlCol="0" anchor="t"/>"#,
            BODY,
            1,
        )
    });
    let mut book = read(&shapes);
    book.sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .two_cell_anchor_collection_mut()[0]
        .from_marker_mut()
        .set_col(3);
    let drawing = part(&write(&book), DRAWING);
    assert!(
        drawing.contains("<xdr:from><xdr:col>3</xdr:col>"),
        "{drawing}"
    );
    assert!(drawing.contains(BODY), "{drawing}");

    const TILE: &str = r#"<a:tile tx="0" ty="0" sx="100000" sy="100000" flip="none" algn="tl"/>"#;
    let tiled = edit(&file("issue_219.xlsx"), DRAWING, |text| {
        text.replace(
            "<xdr:blipFill>",
            r#"<xdr:blipFill dpi="96" rotWithShape="1">"#,
        )
        .replace("<a:stretch><a:fillRect/></a:stretch>", TILE)
    });
    let mut book = read(&tiled);
    let image = &mut book
        .sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .image_collection_mut()[0];
    let umya_spreadsheet::drawing::spreadsheet::DrawingAnchor::Two(anchor) = image else {
        panic!("the picture is in an anchor of two cells");
    };
    anchor.from_marker_mut().set_col(2);
    let drawing = part(&write(&book), DRAWING);
    assert!(
        drawing.contains("<xdr:from><xdr:col>2</xdr:col>"),
        "{drawing}"
    );
    assert!(drawing.contains(r#"dpi="96""#), "{drawing}");
    assert!(drawing.contains(TILE), "{drawing}");
    assert!(!drawing.contains("<a:stretch>"), "{drawing}");
}
