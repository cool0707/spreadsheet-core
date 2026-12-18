//! Changing the objects of a drawing as Excel does
//! (`WorksheetDrawing::edit_object`): a drawing with a chart, a shape with
//! text, a group of a shape and a line, a shape anchored to one cell and one
//! anchored to the sheet, in a workbook; changed, written and
//! read back.

use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    ObjectId,
    drawingml::sizes::Sizes,
    reader,
    structs::{
        Workbook,
        drawing::spreadsheet::{
            Bevel3d,
            EditAsValues,
            EditError,
            Effect,
            Gradient,
            ObjectEdit,
            ObjectPlace,
            Order,
            TextFont,
            Which,
        },
    },
    tree::Tree,
    writer,
};

const CHART: &str = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>4</xdr:col><xdr:colOff>476250</xdr:colOff><xdr:row>17</xdr:row><xdr:rowOff>14287</xdr:rowOff></xdr:from><xdr:to><xdr:col>11</xdr:col><xdr:colOff>247650</xdr:colOff><xdr:row>32</xdr:row><xdr:rowOff>166687</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="グラフ 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>"#;

const RECT: &str = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>5</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="3" name="Rect 2"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="609600" y="190500"/><a:ext cx="1219200" cy="762000"/></a:xfrm><a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:ln w="12700"><a:solidFill><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:solidFill><a:prstDash val="dash"/></a:ln></xdr:spPr><xdr:txBody><a:bodyPr vertOverflow="clip" horzOverflow="clip" rtlCol="0" anchor="t"/><a:lstStyle/><a:p><a:pPr algn="l"/><a:r><a:rPr kumimoji="1" lang="ja-JP" altLang="en-US" sz="1400"/><a:t>Old</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#;

const GROUP: &str = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>5</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>7</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="6" name="Group 5"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="3048000" y="190500"/><a:ext cx="1219200" cy="381000"/><a:chOff x="3048000" y="190500"/><a:chExt cx="1219200" cy="381000"/></a:xfrm></xdr:grpSpPr><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="4" name="Ellipse 3"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="3048000" y="190500"/><a:ext cx="609600" cy="381000"/></a:xfrm><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:cxnSp macro=""><xdr:nvCxnSpPr><xdr:cNvPr id="5" name="Line 4"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr><a:xfrm><a:off x="3657600" y="190500"/><a:ext cx="609600" cy="381000"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom></xdr:spPr></xdr:cxnSp></xdr:grpSp><xdr:clientData/></xdr:twoCellAnchor>"#;

const PLAIN: &str = r#"<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>8</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="914400" cy="914400"/><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="8" name="Plain 7"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="609600" y="1524000"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/></xdr:oneCellAnchor>"#;

const ABSOLUTE: &str = r#"<xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="952500" cy="476250"/><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="9" name="Abs 8"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/></xdr:absoluteAnchor>"#;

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

fn book() -> Workbook {
    let drawing = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{CHART}{RECT}{GROUP}{PLAIN}{ABSOLUTE}</xdr:wsDr>"#
    );
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    reader::xlsx::read_reader(Cursor::new(file)).unwrap()
}

/// Columns 64 px wide, rows 20 px high.
fn sizes() -> Sizes {
    Sizes::new(64.0, 20.0)
}

fn edit(book: &mut Workbook, which: Which<'_>, edit: &ObjectEdit) -> Result<(), EditError> {
    book.sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .edit_object(&sizes(), which, edit)
}

/// The anchors of the drawing written, as XML.
fn anchors(book: &Workbook) -> Vec<String> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(out)).unwrap();
    let mut xml = Vec::new();
    archive
        .by_name("xl/drawings/drawing1.xml")
        .unwrap()
        .read_to_end(&mut xml)
        .unwrap();
    let tree = Tree::parse(&xml).unwrap();
    let root = tree.document_element().unwrap();
    tree.child_elements(root)
        .map(|a| tree.node_xml(a, false))
        .collect()
}

/// The anchor holding the object named `name`.
fn anchor_of(book: &Workbook, name: &str) -> String {
    let key = format!("name=\"{name}\"");
    anchors(book)
        .into_iter()
        .find(|a| a.contains(&key))
        .unwrap_or_else(|| panic!("no {name}"))
}

fn marker(col: u32, col_off: i64, row: u32, row_off: i64) -> String {
    format!(
        "<xdr:col>{col}</xdr:col><xdr:colOff>{col_off}</xdr:colOff><xdr:row>{row}</xdr:row><xdr:\
         rowOff>{row_off}</xdr:rowOff>"
    )
}

#[test]
fn unchanged_objects_are_written_as_read() {
    let book = book();
    let all = anchors(&book);
    assert_eq!(all.len(), 5, "{all:#?}");
    assert!(all[1].contains("name=\"Rect 2\""));
    assert!(all[4].contains("absoluteAnchor"));
}

#[test]
fn a_shape_is_moved_and_sized_over_cells() {
    let mut book = book();
    let e = ObjectEdit {
        place: Some(ObjectPlace::Cells {
            from_col: 2,
            from_row: 3,
            to_col:   4,
            to_row:   3,
        }),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    // (The line between two cells is the later one's.)
    assert!(a.contains(&marker(2, 0, 3, 0)), "{a}");
    assert!(a.contains(&marker(5, 0, 4, 0)), "{a}");
    assert!(
        a.contains(r#"<a:off x="1219200" y="571500"/><a:ext cx="1828800" cy="190500"/>"#),
        "{a}"
    );
    // The rest as it was.
    assert!(a.contains(r#"<a:prstDash val="dash"/>"#), "{a}");
}

#[test]
fn a_shape_is_moved_keeping_its_size_or_proportion() {
    let mut book = book();
    let e = ObjectEdit {
        place: Some(ObjectPlace::At {
            col:    0,
            row:    0,
            dx:     10.0,
            dy:     5.0,
            width:  Some(64.0),
            height: None,
        }),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    // 128 × 80 made 64 wide: 40 high.
    assert!(a.contains(&marker(0, 95250, 0, 47625)), "{a}");
    assert!(a.contains(&marker(1, 95250, 2, 47625)), "{a}");
}

#[test]
fn a_shape_gets_a_text_with_its_fonts() {
    let mut book = book();
    let e = ObjectEdit {
        text: Some("one\n\nthree".into()),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    assert!(a.contains(r#"anchor="t""#), "{a}");
    assert_eq!(a.matches("<a:p>").count(), 3, "{a}");
    assert_eq!(a.matches(r#"<a:pPr algn="l"/>"#).count(), 3, "{a}");
    assert!(a.contains(r#"sz="1400"/><a:t>one</a:t>"#), "{a}");
    assert!(a.contains(r#"sz="1400"/><a:t>three</a:t>"#), "{a}");
    assert!(a.contains("<a:endParaRPr"), "{a}");
    assert!(!a.contains("Old"), "{a}");
}

#[test]
fn a_shape_without_text_gets_a_centered_body() {
    let mut book = book();
    let e = ObjectEdit {
        text: Some("Hi".into()),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Plain 7"), &e).unwrap();
    let a = anchor_of(&book, "Plain 7");
    assert!(a.contains(r#"anchor="ctr""#), "{a}");
    assert!(a.contains(r#"<a:pPr algn="ctr"/>"#), "{a}");
    assert!(a.contains(r#"sz="1100""#), "{a}");
    assert!(a.contains("<a:t>Hi</a:t>"), "{a}");
}

#[test]
fn the_fill_line_and_rotation_are_set() {
    let mut book = book();
    let e = ObjectEdit {
        fill: Some(Some("FF0000".into())),
        line: Some(None),
        line_width: Some(2.0),
        rotation: Some(90.0),
        flip_h: Some(true),
        adjust: Some(vec![("adj".into(), 30000)]),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    assert!(a.contains(r#"rot="5400000""#), "{a}");
    assert!(a.contains(r#"flipH="1""#), "{a}");
    assert!(
        a.contains(r#"<a:avLst><a:gd name="adj" fmla="val 30000"/></a:avLst>"#),
        "{a}"
    );
    assert!(
        a.contains(r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:ln w="25400"><a:noFill/><a:prstDash val="dash"/></a:ln>"#),
        "{a}"
    );
    assert!(!a.contains("accent1"), "{a}");
    // Turned sideways: its anchor is its box turned (128 × 80 around
    // (128, 60): from (88, -4), on the sheet from (88, 0), to (168, 124)),
    // its transform its box.
    assert!(a.contains(&marker(1, 228600, 0, 0)), "{a}");
    assert!(a.contains(&marker(2, 381000, 6, 38100)), "{a}");
    assert!(a.contains(r#"<a:off x="609600" y="190500"/>"#), "{a}");

    // Turned back.
    let e = ObjectEdit {
        rotation: Some(0.0),
        flip_h: Some(false),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    assert!(!a.contains("rot="), "{a}");
    assert!(!a.contains("flipH"), "{a}");
    // (80 × 124 around (128, 62) turned: from (66, 22) to (190, 102).)
    assert!(a.contains(&marker(1, 19050, 1, 19050)), "{a}");
    assert!(a.contains(&marker(2, 590550, 5, 19050)), "{a}");
}

#[test]
fn effects_are_set_and_taken_away() {
    let mut book = book();
    let e = ObjectEdit {
        shadow: Some(Some(Effect::default())),
        glow: Some(Some(Effect {
            color: Some("00FF00".into()),
            transparency: Some(25.0),
            size: Some(10.0),
            ..Default::default()
        })),
        reflection: Some(Some(Effect {
            size: Some(50.0),
            ..Default::default()
        })),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    assert!(
        a.contains(r#"<a:effectLst><a:glow rad="127000"><a:srgbClr val="00FF00"><a:alpha val="75000"/></a:srgbClr></a:glow><a:outerShdw blurRad="50800" dist="38100" dir="2700000" algn="tl" rotWithShape="0"><a:prstClr val="black"><a:alpha val="40000"/></a:prstClr></a:outerShdw><a:reflection blurRad="6350" stA="52000" endA="300" endPos="50000" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/></a:effectLst>"#),
        "{a}"
    );

    let e = ObjectEdit {
        shadow: Some(Some(Effect {
            transparency: Some(60.0),
            angle: Some(90.0),
            ..Default::default()
        })),
        glow: Some(None),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    assert!(!a.contains("glow"), "{a}");
    assert!(
        a.contains(r#"dir="5400000" algn="tl" rotWithShape="0"><a:prstClr val="black"><a:alpha val="40000"/></a:prstClr>"#),
        "{a}"
    );
}

#[test]
fn gradients_dashes_soft_edges_bevels_and_fonts_are_set() {
    let mut book = book();
    let e = ObjectEdit {
        gradient: Some(Gradient {
            stops: vec![(0.0, "FF0000".into()), (100.0, "0000FF".into())],
            angle: 90.0,
            path:  None,
        }),
        line_dash: Some("sysDot".into()),
        soft_edge: Some(Some(5.0)),
        bevel: Some(Some(Bevel3d {
            kind:   "circle".into(),
            width:  6.0,
            height: 6.0,
        })),
        font: Some(TextFont {
            name: Some("Meiryo".into()),
            size: Some(18.0),
            bold: Some(true),
            underline: Some(true),
            color: Some("00FF00".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    for part in [
        r#"<a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="1"/></a:gradFill><a:ln"#,
        r#"<a:prstDash val="sysDot"/>"#,
        r#"<a:effectLst><a:softEdge rad="63500"/></a:effectLst><a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d><a:bevelT w="76200" h="76200"/></a:sp3d></xdr:spPr>"#,
        r#"sz="1800" b="1" u="sng"><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill><a:latin typeface="Meiryo"/><a:ea typeface="Meiryo"/></a:rPr><a:t>Old</a:t>"#,
    ] {
        assert!(a.contains(part), "{part}\n{a}");
    }
    assert!(
        !a.contains("<a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill><a:ln"),
        "{a}"
    );

    // A gradient from the center; the soft edge and the bevel taken away (with
    // the scene).
    let e = ObjectEdit {
        gradient: Some(Gradient {
            stops: vec![(0.0, "FFFFFF".into()), (100.0, "000000".into())],
            angle: 0.0,
            path:  Some("circle".into()),
        }),
        soft_edge: Some(None),
        bevel: Some(None),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Rect 2"), &e).unwrap();
    let a = anchor_of(&book, "Rect 2");
    assert!(
        a.contains(r#"</a:gsLst><a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path></a:gradFill>"#),
        "{a}"
    );
    assert!(
        !a.contains("softEdge") && !a.contains("scene3d") && !a.contains("sp3d"),
        "{a}"
    );
    assert_eq!(
        edit(
            &mut book,
            Which::Name("Rect 2"),
            &ObjectEdit {
                line_dash: Some("wavy".into()),
                ..Default::default()
            }
        ),
        Err(EditError::Dash)
    );
}

/// A shape whose effects have colors of every kind, their alphas before
/// other transforms: a color of the theme, one the model keeps as read
/// (`a:sysClr`), and an effect it keeps as read (`a:blur`).
const EFFECTS: &str = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>5</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="3" name="Fx 2"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="609600" y="190500"/><a:ext cx="1219200" cy="762000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:effectLst><a:blur rad="100"/><a:glow rad="12700"><a:schemeClr val="accent2"><a:alpha val="40000"/><a:satMod val="175000"/></a:schemeClr></a:glow><a:outerShdw blurRad="50800" dist="38100" dir="2700000" kx="10"><a:sysClr val="windowText" lastClr="000000"><a:alpha val="40000"/><a:shade val="50000"/></a:sysClr></a:outerShdw><a:reflection stA="45000" endPos="65000" dist="50800" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/></a:effectLst></xdr:spPr></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#;

#[test]
fn the_colors_of_effects_keep_their_other_transforms() {
    let drawing = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{EFFECTS}</xdr:wsDr>"#
    );
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    let mut book = reader::xlsx::read_reader(Cursor::new(file)).unwrap();

    // A transparency: the alpha after the other transforms of the color.
    let fade = Effect {
        transparency: Some(25.0),
        ..Default::default()
    };
    let e = ObjectEdit {
        shadow: Some(Some(fade.clone())),
        glow: Some(Some(fade.clone())),
        reflection: Some(Some(Effect {
            distance: Some(3.0),
            ..fade
        })),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Fx 2"), &e).unwrap();
    let a = anchor_of(&book, "Fx 2");
    assert!(
        a.contains(r#"<a:effectLst><a:blur rad="100"/><a:glow rad="12700"><a:schemeClr val="accent2"><a:satMod val="175000"/><a:alpha val="75000"/></a:schemeClr></a:glow><a:outerShdw blurRad="50800" dist="38100" dir="2700000" kx="10"><a:sysClr val="windowText" lastClr="000000"><a:shade val="50000"/><a:alpha val="75000"/></a:sysClr></a:outerShdw><a:reflection stA="75000" endPos="65000" dist="38100" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/></a:effectLst>"#),
        "{a}"
    );

    // A color: in place of the one it has, with its alpha; opaque, without.
    let e = ObjectEdit {
        shadow: Some(Some(Effect {
            color: Some("112233".into()),
            ..Default::default()
        })),
        glow: Some(Some(Effect {
            color: Some("445566".into()),
            transparency: Some(0.0),
            ..Default::default()
        })),
        reflection: Some(None),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Fx 2"), &e).unwrap();
    let a = anchor_of(&book, "Fx 2");
    assert!(
        a.contains(r#"<a:effectLst><a:blur rad="100"/><a:glow rad="12700"><a:srgbClr val="445566"/></a:glow><a:outerShdw blurRad="50800" dist="38100" dir="2700000" kx="10"><a:srgbClr val="112233"><a:alpha val="75000"/></a:srgbClr></a:outerShdw></a:effectLst>"#),
        "{a}"
    );
}

#[test]
fn the_text_box_is_set() {
    let mut book = book();
    let e = ObjectEdit {
        text_anchor: Some("b".into()),
        text_wrap: Some(false),
        inset: Some([Some(1.0), None, None, Some(0.0)]),
        text_auto_fit: Some(true),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Plain 7"), &e).unwrap();
    let a = anchor_of(&book, "Plain 7");
    assert!(a.contains(r#"wrap="none""#), "{a}");
    assert!(a.contains(r#"lIns="12700""#), "{a}");
    assert!(a.contains(r#"bIns="0""#), "{a}");
    assert!(a.contains(r#"anchor="b""#), "{a}");
    assert!(a.contains("<a:spAutoFit/>"), "{a}");
}

#[test]
fn properties_order_names_and_deletion() {
    let mut book = book();
    let e = ObjectEdit {
        placement: Some(EditAsValues::OneCell),
        print: Some(false),
        lock_text: Some(false),
        macro_name: Some(Some("Module1.Go".into())),
        hidden: Some(true),
        rename: Some("Renamed".into()),
        order: Some(Order::Front),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(3)), &e).unwrap();
    let all = anchors(&book);
    let a = &all[4];
    assert!(a.contains(r#"<xdr:twoCellAnchor editAs="oneCell">"#), "{a}");
    assert!(
        a.contains(r#"<xdr:clientData fPrintsWithSheet="0"/>"#),
        "{a}"
    );
    assert!(a.contains(r#"fLocksText="0""#), "{a}");
    assert!(a.contains(r#"macro="[0]!Module1.Go""#), "{a}");
    assert!(a.contains(r#"name="Renamed""#), "{a}");
    assert!(a.contains(r#"hidden="1""#), "{a}");

    let e = ObjectEdit {
        order: Some(Order::Backward),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Renamed"), &e).unwrap();
    assert!(anchors(&book)[3].contains("Renamed"));

    let e = ObjectEdit {
        delete: true,
        ..Default::default()
    };
    edit(&mut book, Which::Name("Renamed"), &e).unwrap();
    let all = anchors(&book);
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|a| !a.contains("Renamed")));
}

#[test]
fn an_anchor_of_one_cell_is_made_one_of_two_for_its_placement() {
    let mut book = book();
    let e = ObjectEdit {
        placement: Some(EditAsValues::Absolute),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Plain 7"), &e).unwrap();
    let a = anchor_of(&book, "Plain 7");
    assert!(
        a.starts_with(r#"<xdr:twoCellAnchor editAs="absolute">"#),
        "{a}"
    );
    // 96 × 96 from (64, 160).
    assert!(a.contains(&marker(1, 0, 8, 0)), "{a}");
    assert!(a.contains(&marker(2, 304800, 12, 152400)), "{a}");
    // In its place among the others.
    assert!(anchors(&book)[3].contains("Plain 7"));
}

#[test]
fn a_chart_is_moved_and_written_as_read() {
    let mut book = book();
    let e = ObjectEdit {
        place: Some(ObjectPlace::Cells {
            from_col: 0,
            from_row: 0,
            to_col:   1,
            to_row:   1,
        }),
        rename: Some("Chart".into()),
        ..Default::default()
    };
    edit(&mut book, Which::Name("グラフ 1"), &e).unwrap();
    let a = anchor_of(&book, "Chart");
    assert!(a.contains(&marker(0, 0, 0, 0)), "{a}");
    assert!(a.contains(&marker(2, 0, 2, 0)), "{a}");
    // Its frame's transform as it was.
    assert!(
        a.contains(r#"<a:off x="0" y="0"/><a:ext cx="0" cy="0"/>"#),
        "{a}"
    );
    let e = ObjectEdit {
        fill: Some(None),
        ..Default::default()
    };
    assert_eq!(
        edit(&mut book, Which::Name("Chart"), &e),
        Err(EditError::Chart)
    );
}

#[test]
fn an_object_anchored_to_the_sheet_is_moved_and_formatted() {
    let mut book = book();
    let e = ObjectEdit {
        place: Some(ObjectPlace::At {
            col:    1,
            row:    1,
            dx:     0.0,
            dy:     0.0,
            width:  None,
            height: None,
        }),
        hidden: Some(true),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Abs 8"), &e).unwrap();
    let a = anchor_of(&book, "Abs 8");
    assert!(
        a.contains(r#"<xdr:pos x="609600" y="190500"/><xdr:ext cx="952500" cy="476250"/>"#),
        "{a}"
    );
    assert!(a.contains(r#"<a:off x="609600" y="190500"/>"#), "{a}");
    assert!(a.contains(r#"hidden="1""#), "{a}");
    // Its text and format, as the model changes them.
    let e = ObjectEdit {
        text: Some("x\ny".into()),
        fill: Some(Some("FF0000".into())),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Abs 8"), &e).unwrap();
    let a = anchor_of(&book, "Abs 8");
    assert!(a.starts_with("<xdr:absoluteAnchor>"), "{a}");
    assert!(
        a.contains("<a:t>x</a:t>") && a.contains("<a:t>y</a:t>"),
        "{a}"
    );
    assert!(a.contains(r#"<a:srgbClr val="FF0000"/>"#), "{a}");
    assert!(a.contains(r#"<xdr:pos x="609600" y="190500"/>"#), "{a}");
    assert!(a.contains(r#"hidden="1""#), "{a}");
    // Placed with the cells: an anchor of two cells over the same box.
    let e = ObjectEdit {
        placement: Some(EditAsValues::OneCell),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Abs 8"), &e).unwrap();
    let a = anchor_of(&book, "Abs 8");
    assert!(
        a.starts_with(r#"<xdr:twoCellAnchor editAs="oneCell">"#),
        "{a}"
    );
    assert!(
        a.contains(
            "<xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:\
             rowOff>0</xdr:rowOff></xdr:from>"
        ),
        "{a}"
    );
    assert!(a.contains("<a:t>x</a:t>"), "{a}");
    let drawing = book.sheet(0).unwrap().worksheet_drawing();
    assert!(drawing.absolute_anchor_collection().is_empty());
}

#[test]
fn an_object_of_a_group_is_moved_and_its_groups_grow() {
    let mut book = book();
    // The ellipse (64 × 40 at (320, 20)) moved 64 px left and made 128 high:
    // out of the group, which is made larger to hold it.
    let e = ObjectEdit {
        place: Some(ObjectPlace::At {
            col:    4,
            row:    1,
            dx:     0.0,
            dy:     0.0,
            width:  Some(64.0),
            height: Some(128.0),
        }),
        fill: Some(Some("0000FF".into())),
        text: Some("in".into()),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(4)), &e).unwrap();
    let a = anchor_of(&book, "Group 5");
    assert!(
        a.contains(r#"<a:off x="2438400" y="190500"/><a:ext cx="609600" cy="1219200"/></a:xfrm><a:prstGeom prst="ellipse">"#),
        "{a}"
    );
    assert!(
        a.contains(r#"<a:off x="2438400" y="190500"/><a:ext cx="1828800" cy="1219200"/><a:chOff x="2438400" y="190500"/><a:chExt cx="1828800" cy="1219200"/>"#),
        "{a}"
    );
    assert!(a.contains(&marker(4, 0, 1, 0)), "{a}");
    assert!(a.contains(&marker(7, 0, 7, 76200)), "{a}");
    assert!(a.contains(r#"<a:srgbClr val="0000FF"/>"#), "{a}");
    assert!(a.contains("<a:t>in</a:t>"), "{a}");

    // A line has no fill; a group's objects are ordered among themselves,
    // their placement is the group's.
    let e = ObjectEdit {
        fill: Some(None),
        ..Default::default()
    };
    assert_eq!(
        edit(&mut book, Which::Id(ObjectId(5)), &e),
        Err(EditError::Line)
    );
    let e = ObjectEdit {
        placement: Some(EditAsValues::Absolute),
        ..Default::default()
    };
    assert_eq!(
        edit(&mut book, Which::Id(ObjectId(5)), &e),
        Err(EditError::InGroup)
    );
}

#[test]
fn an_object_of_a_group_is_ordered_among_the_group_s() {
    let mut book = book();
    let order = |o| ObjectEdit {
        order: Some(o),
        ..Default::default()
    };
    let at = |book: &Workbook, name: &str| anchor_of(book, "Group 5").find(name).unwrap();
    assert!(at(&book, "Ellipse 3") < at(&book, "Line 4"));
    // The ellipse over the line, in the group (the group where it was).
    let before = anchors(&book).iter().position(|a| a.contains("Group 5"));
    edit(&mut book, Which::Id(ObjectId(4)), &order(Order::Forward)).unwrap();
    assert!(at(&book, "Line 4") < at(&book, "Ellipse 3"));
    assert_eq!(
        anchors(&book).iter().position(|a| a.contains("Group 5")),
        before
    );
    // Already on top: as it was.
    edit(&mut book, Which::Id(ObjectId(4)), &order(Order::Front)).unwrap();
    assert!(at(&book, "Line 4") < at(&book, "Ellipse 3"));
    edit(&mut book, Which::Id(ObjectId(4)), &order(Order::Back)).unwrap();
    assert!(at(&book, "Ellipse 3") < at(&book, "Line 4"));
}

#[test]
fn the_objects_of_a_group_are_deleted_with_it_when_last() {
    let mut book = book();
    let delete = ObjectEdit {
        delete: true,
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(4)), &delete).unwrap();
    let a = anchor_of(&book, "Group 5");
    assert!(!a.contains("Ellipse 3"), "{a}");
    assert!(a.contains("Line 4"), "{a}");
    edit(&mut book, Which::Id(ObjectId(5)), &delete).unwrap();
    let all = anchors(&book);
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|a| !a.contains("Group 5")));
}

#[test]
fn what_is_not_there_is_not_changed() {
    let mut book = book();
    let e = ObjectEdit {
        text: Some("x".into()),
        ..Default::default()
    };
    assert_eq!(
        edit(&mut book, Which::Name("Nothing"), &e),
        Err(EditError::NotFound)
    );
    assert_eq!(
        edit(&mut book, Which::Id(ObjectId(5)), &e),
        Err(EditError::NoText)
    );
    let e = ObjectEdit {
        adjust: Some(vec![("adj".into(), 1)]),
        ..Default::default()
    };
    assert_eq!(
        edit(&mut book, Which::Id(ObjectId(6)), &e),
        Err(EditError::NotShape)
    );
}

#[test]
fn the_text_of_objects_of_a_group_anchored_to_the_sheet_is_changed() {
    // A group of an absolute anchor.
    const KEPT_GROUP: &str = r#"<xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="952500" cy="476250"/><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="20" name="Kept group"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/><a:chOff x="0" y="0"/><a:chExt cx="952500" cy="476250"/></a:xfrm></xdr:grpSpPr><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="21" name="In group"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="ja-JP" sz="1200"/><a:t>前</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:cxnSp macro=""><xdr:nvCxnSpPr><xdr:cNvPr id="22" name="Line in group"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="0"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom></xdr:spPr></xdr:cxnSp></xdr:grpSp><xdr:clientData/></xdr:absoluteAnchor>"#;
    let drawing = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{CHART}{KEPT_GROUP}</xdr:wsDr>"#
    );
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    let mut book = reader::xlsx::read_reader(Cursor::new(file)).unwrap();
    let text = |t: &str| ObjectEdit {
        text: Some(t.into()),
        ..Default::default()
    };
    // The text of the shape of the group: its run's properties kept.
    edit(&mut book, Which::Id(ObjectId(21)), &text("後\n二行")).unwrap();
    let a = anchor_of(&book, "Kept group");
    assert!(a.starts_with("<xdr:absoluteAnchor>"), "{a}");
    assert!(
        a.contains(r#"<a:rPr lang="ja-JP" sz="1200"/><a:t>後</a:t>"#),
        "{a}"
    );
    assert!(a.contains("<a:t>二行</a:t>"), "{a}");
    // A line of the group holds no text; its format is not changed here.
    assert_eq!(
        edit(&mut book, Which::Id(ObjectId(22)), &text("x")),
        Err(EditError::NoText)
    );
    let fill = ObjectEdit {
        fill: Some(Some("FF0000".into())),
        ..Default::default()
    };
    // Its format, its name, its place (the group grows, its anchor with it), as
    // the model's groups.
    edit(&mut book, Which::Id(ObjectId(21)), &fill).unwrap();
    let rename = ObjectEdit {
        rename: Some("改名".into()),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(21)), &rename).unwrap();
    let a = anchor_of(&book, "Kept group");
    assert!(a.contains(r#"<a:srgbClr val="FF0000"/>"#), "{a}");
    assert!(a.contains(r#"name="改名""#), "{a}");
    assert!(a.contains("<a:t>後</a:t>"), "{a}");
    let moved = ObjectEdit {
        place: Some(ObjectPlace::At {
            col:    0,
            row:    3,
            dx:     0.0,
            dy:     0.0,
            width:  None,
            height: None,
        }),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(21)), &moved).unwrap();
    let a = anchor_of(&book, "Kept group");
    assert!(a.starts_with("<xdr:absoluteAnchor>"), "{a}");
    // (Row 3 at 60 px: 571500 EMU; down to 571500 + 476250.)
    assert!(a.contains(r#"<a:off x="0" y="571500"/>"#), "{a}");
    assert!(a.contains(r#"<xdr:ext cx="952500" cy="1047750"/>"#), "{a}");
    // Its order among the group's objects.
    edit(
        &mut book,
        Which::Id(ObjectId(21)),
        &ObjectEdit {
            order: Some(Order::Front),
            ..Default::default()
        },
    )
    .unwrap();
    let a = anchor_of(&book, "Kept group");
    assert!(a.find("Line in group") < a.find("改名"), "{a}");
    // Deleted: the group with its last object, the anchor with it.
    let delete = ObjectEdit {
        delete: true,
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(22)), &delete).unwrap();
    assert!(!anchor_of(&book, "Kept group").contains("Line in group"));
    edit(&mut book, Which::Id(ObjectId(21)), &delete).unwrap();
    assert!(!anchors(&book).iter().any(|a| a.contains("Kept group")));
}

#[test]
fn objects_anchored_to_the_sheet_with_relationships_are_formatted_and_moved() {
    // A shape filled with a picture and linked to an address, and a group of
    // a picture and a shape, of absolute anchors.
    const FILLED: &str = r#"<xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="952500" cy="476250"/><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="30" name="Filled"><a:hlinkClick xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId3"/></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:blipFill><a:blip xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="ja-JP" sz="1200"/><a:t>前</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:absoluteAnchor>"#;
    const GROUP: &str = r#"<xdr:absoluteAnchor><xdr:pos x="0" y="952500"/><xdr:ext cx="952500" cy="476250"/><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="40" name="Pictured group"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="952500"/><a:ext cx="952500" cy="476250"/><a:chOff x="0" y="952500"/><a:chExt cx="952500" cy="476250"/></a:xfrm></xdr:grpSpPr><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="41" name="Pic in group"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="0" y="952500"/><a:ext cx="476250" cy="476250"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="42" name="Shape in group"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="476250" y="952500"/><a:ext cx="476250" cy="476250"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp></xdr:grpSp><xdr:clientData/></xdr:absoluteAnchor>"#;
    let drawing = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{CHART}{FILLED}{GROUP}</xdr:wsDr>"#
    );
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/" TargetMode="External"/></Relationships>"#;
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    let file = replaced(
        &file,
        "xl/drawings/_rels/drawing1.xml.rels",
        rels.as_bytes(),
    );
    let mut book = reader::xlsx::read_reader(Cursor::new(file)).unwrap();

    // The shape's line and text: its picture fill and its link kept.
    let lined = ObjectEdit {
        line: Some(Some("00FF00".into())),
        text: Some("後".into()),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(30)), &lined).unwrap();
    // The picture of the group moved: the group grows.
    let moved = ObjectEdit {
        place: Some(ObjectPlace::At {
            col:    0,
            row:    8,
            dx:     0.0,
            dy:     0.0,
            width:  None,
            height: None,
        }),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(41)), &moved).unwrap();

    // Written: each id refers to what it did.
    let mut out = Vec::new();
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(out)).unwrap();
    let mut read = |name: &str| {
        let mut s = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut s)
            .unwrap();
        s
    };
    let xml = read("xl/drawings/drawing1.xml");
    let rels = read("xl/drawings/_rels/drawing1.xml.rels");
    let target = |id: &str| {
        let key = format!(r#"Id="{id}""#);
        let at = rels.find(&key).unwrap_or_else(|| panic!("{id}: {rels}"));
        let rest = &rels[at..];
        let t = rest.find("Target=\"").unwrap() + 8;
        rest[t..t + rest[t..].find('"').unwrap()].to_string()
    };
    let ids = |attr: &str| -> Vec<String> {
        xml.match_indices(attr)
            .map(|(at, _)| {
                let v = &xml[at + attr.len()..];
                v[..v.find('"').unwrap()].to_string()
            })
            .collect()
    };
    let embeds = ids(r#"r:embed=""#);
    assert_eq!(embeds.len(), 2, "{xml}");
    for id in embeds {
        assert!(target(&id).ends_with(".png"), "{id}: {rels}");
    }
    let links = ids(r#"r:id=""#);
    assert!(
        links.iter().any(|id| target(id) == "https://example.com/"),
        "{xml}"
    );
    let tree = Tree::parse(xml.as_bytes()).unwrap();
    let root = tree.document_element().unwrap();
    let all: Vec<String> = tree
        .child_elements(root)
        .map(|a| tree.node_xml(a, false))
        .collect();
    let filled = all.iter().find(|a| a.contains("Filled")).unwrap();
    assert!(filled.starts_with("<xdr:absoluteAnchor>"), "{filled}");
    assert!(filled.contains("<a:blipFill>"), "{filled}");
    assert!(filled.contains(r#"<a:srgbClr val="00FF00"/>"#), "{filled}");
    assert!(filled.contains("<a:t>後</a:t>"), "{filled}");
    let group = all.iter().find(|a| a.contains("Pictured group")).unwrap();
    assert!(group.starts_with("<xdr:absoluteAnchor>"), "{group}");
    // (Row 8 at 160 px: 1524000 EMU; the group from 952500 down to
    // 1524000 + 476250.)
    assert!(group.contains(r#"<a:off x="0" y="1524000"/>"#), "{group}");
    assert!(
        group.contains(r#"<xdr:ext cx="952500" cy="1047750"/>"#),
        "{group}"
    );
    assert!(group.contains("Pic in group"), "{group}");
    assert!(group.contains("Shape in group"), "{group}");
}

/// An object Excel 2010 and later draw from the `mc:Choice`, the others
/// from the `mc:Fallback`.
const ALTERNATE: &str = r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14"><xdr:twoCellAnchor><xdr:from><xdr:col>8</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>10</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="10" name="Alt 9" descr="Choice only"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="4876800" y="190500"/><a:ext cx="1219200" cy="381000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr anchor="t"/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1200"/><a:t>Choice</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Choice><mc:Fallback><xdr:twoCellAnchor><xdr:from><xdr:col>8</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>10</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="10" name="Alt 9"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="4876800" y="190500"/><a:ext cx="1219200" cy="381000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr anchor="t"/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1200"/><a:t>Fallback</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Fallback></mc:AlternateContent>"#;

fn book_with_alternate() -> Workbook {
    let drawing = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{RECT}{ALTERNATE}{PLAIN}</xdr:wsDr>"#
    );
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    reader::xlsx::read_reader(Cursor::new(file)).unwrap()
}

#[test]
fn the_anchors_of_an_alternate_content_are_read_into_the_model() {
    let book = book_with_alternate();
    let all = anchors(&book);
    assert_eq!(all.len(), 3, "{all:#?}");
    assert_eq!(all[1], ALTERNATE);
    let drawing = book.sheet(0).unwrap().worksheet_drawing();
    let alternates = drawing.alternate_content_collection();
    assert_eq!(alternates.len(), 1);
    let alternate = &alternates[0];
    assert_eq!(alternate.choices()[0].requires(), "a14");
    let names: Vec<&str> = alternate
        .anchors()
        .map(|a| {
            a.shape()
                .unwrap()
                .non_visual_shape_properties()
                .non_visual_drawing_properties()
                .name()
        })
        .collect();
    assert_eq!(names, ["Alt 9", "Alt 9"]);
    let listed = drawing.listed_objects();
    let names: Vec<&str> = listed.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Rect 2", "Alt 9", "Plain 7"]);
}

#[test]
fn the_choice_and_the_fallback_are_changed_alike() {
    let mut book = book_with_alternate();
    let e = ObjectEdit {
        place: Some(ObjectPlace::Cells {
            from_col: 2,
            from_row: 3,
            to_col:   4,
            to_row:   3,
        }),
        text: Some("New".into()),
        rename: Some("Renamed".into()),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Alt 9"), &e).unwrap();
    let all = anchors(&book);
    let a = &all[1];
    assert!(a.starts_with("<mc:AlternateContent"), "{a}");
    assert!(a.contains(r#"<mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14">"#), "{a}");
    assert_eq!(a.matches(&marker(2, 0, 3, 0)).count(), 2, "{a}");
    assert_eq!(a.matches(&marker(5, 0, 4, 0)).count(), 2, "{a}");
    assert_eq!(a.matches(r#"name="Renamed""#).count(), 2, "{a}");
    assert_eq!(a.matches("<a:t>New</a:t>").count(), 2, "{a}");
    assert!(
        !a.contains("Choice</a:t>") && !a.contains("Fallback</a:t>"),
        "{a}"
    );
    // What only the choice had, kept.
    assert_eq!(a.matches(r#"descr="Choice only""#).count(), 1, "{a}");

    let e = ObjectEdit {
        order: Some(Order::Front),
        ..Default::default()
    };
    edit(&mut book, Which::Name("Renamed"), &e).unwrap();
    assert!(anchors(&book)[2].starts_with("<mc:AlternateContent"));

    let e = ObjectEdit {
        delete: true,
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(10)), &e).unwrap();
    let all = anchors(&book);
    assert_eq!(all.len(), 2, "{all:#?}");
    assert!(all.iter().all(|a| !a.contains("AlternateContent")));
}

#[test]
fn the_anchors_of_an_alternate_content_move_with_the_rows() {
    let mut book = book_with_alternate();
    let name = book.sheet(0).unwrap().name().to_string();
    book.edit_lines(
        &name,
        &umya_spreadsheet::helper::rewrite::LineEdit::insert_rows(1, 2),
    )
    .unwrap();
    let a = &anchors(&book)[1];
    assert_eq!(a.matches(&marker(8, 0, 3, 0)).count(), 2, "{a}");
    assert_eq!(a.matches(&marker(10, 0, 5, 0)).count(), 2, "{a}");
}

/// The parts of the charts of a file written, by name.
fn chart_parts(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        if f.name().starts_with("xl/charts/chart") {
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).unwrap();
            out.push((f.name().to_string(), bytes));
        }
    }
    out
}

#[test]
fn a_chart_moved_keeps_its_part_as_read_and_takes_another() {
    let mut book = book();
    let mut read = Vec::new();
    writer::xlsx::write_writer(&book, &mut read).unwrap();
    let e = ObjectEdit {
        place: Some(ObjectPlace::Cells {
            from_col: 0,
            from_row: 0,
            to_col:   1,
            to_row:   1,
        }),
        ..Default::default()
    };
    edit(&mut book, Which::Name("グラフ 1"), &e).unwrap();
    let mut moved = Vec::new();
    writer::xlsx::write_writer(&book, &mut moved).unwrap();
    assert_eq!(chart_parts(&moved), chart_parts(&read));
    // One relationship to it, which the frame refers to.
    let mut rels = String::new();
    zip::ZipArchive::new(Cursor::new(moved.clone()))
        .unwrap()
        .by_name("xl/drawings/_rels/drawing1.xml.rels")
        .unwrap()
        .read_to_string(&mut rels)
        .unwrap();
    assert_eq!(rels.matches("relationships/chart\"").count(), 1, "{rels}");
    let id = rels
        .split("Id=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let a = anchor_of(&book, "グラフ 1");
    assert!(a.contains(&format!("r:id=\"{id}\"")), "{a}\n{rels}");
    let a = anchor_of(&book, "グラフ 1");
    assert!(a.contains(&marker(0, 0, 0, 0)), "{a}");

    // Its part replaced after it was moved.
    let drawing = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    let old = drawing.chart_xml(ObjectId(2)).unwrap();
    let new = old.replace("</c:chartSpace>", "<!-- changed --></c:chartSpace>");
    drawing
        .set_chart_xml(ObjectId(2), new.into_bytes())
        .unwrap();
    assert_eq!(
        drawing.chart_frames(),
        vec![(ObjectId(2), "グラフ 1".to_string())]
    );
    let mut out = Vec::new();
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    let parts = chart_parts(&out);
    assert_eq!(parts.len(), chart_parts(&read).len());
    let changed = parts
        .iter()
        .filter(|p| String::from_utf8_lossy(&p.1).contains("<!-- changed -->"))
        .count();
    assert_eq!(changed, 1);
    let a = anchor_of(&book, "グラフ 1");
    assert!(a.contains(&marker(0, 0, 0, 0)), "{a}");
}

#[test]
fn a_chart_runs_a_macro() {
    // (Its frame is kept as read: the macro is set on it.)
    let mut book = book();
    let e = ObjectEdit {
        macro_name: Some(Some("Sheet1.chartClick".into())),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(2)), &e).unwrap();
    let all = anchors(&book);
    let chart = all.iter().find(|a| a.contains("グラフ 1")).unwrap();
    assert!(
        chart.contains(r#"<xdr:graphicFrame macro="[0]!Sheet1.chartClick">"#),
        "{chart}"
    );
    let e = ObjectEdit {
        macro_name: Some(None),
        ..Default::default()
    };
    edit(&mut book, Which::Id(ObjectId(2)), &e).unwrap();
    let all = anchors(&book);
    let chart = all.iter().find(|a| a.contains("グラフ 1")).unwrap();
    assert!(chart.contains(r#"<xdr:graphicFrame macro="">"#), "{chart}");
}

/// Rows and columns sized: an object that neither moves nor sizes with the
/// cells stays where it was on the sheet, one that moves but does not size
/// keeps its size from its cell, one that does both stretches.
#[test]
fn objects_are_placed_again_as_rows_and_columns_change_their_sizes() {
    let mut book = book();
    for (id, placement) in [(3, EditAsValues::Absolute), (6, EditAsValues::OneCell)] {
        let e = ObjectEdit {
            placement: Some(placement),
            ..Default::default()
        };
        edit(&mut book, Which::Id(ObjectId(id)), &e).unwrap();
    }
    // Row 1 (index 0) 80 px high, column B (index 1) 16 px wide.
    let mut now = sizes();
    now.set_height(0, 80.0).set_width(1, 16.0);
    book.sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .keep_placed(&sizes(), &now);
    // Rect 2 was at (64, 20)-(192, 100) and stays there: from the start of
    // column B, 20 px into row 1; to 48 px into column D (B 64-80, C 80-144, D
    // 144-208), the start of row 3 (row 1 0-80, row 2 80-100).
    let rect = anchor_of(&book, "Rect 2");
    assert!(rect.contains(&marker(1, 0, 0, 190_500)), "{rect}");
    assert!(rect.contains(&marker(3, 457_200, 2, 0)), "{rect}");
    // Group 5 from F2, where F2 now is (272, 80), 128 × 40 px as it was: to the
    // start of column H (F 272-336, G 336-400) and of row 4 (row 2 80-100, row
    // 3 100-120).
    let group = anchor_of(&book, "Group 5");
    assert!(group.contains(&marker(5, 0, 1, 0)), "{group}");
    assert!(group.contains(&marker(7, 0, 3, 0)), "{group}");
    // The chart stretches: its markers as they were.
    let chart = anchor_of(&book, "グラフ 1");
    assert!(chart.contains(&marker(4, 476_250, 17, 14_287)), "{chart}");
}
