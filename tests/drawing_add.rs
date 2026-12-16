//! Objects put on a drawing as Excel 2021 puts them
//! (`WorksheetDrawing::add_object`), duplicated as its 複製 makes them
//! (`duplicate_object`), and the part of a chart replaced (`set_chart_xml`):
//! written and read back.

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
            AddError,
            AddObject,
            CONNECTORS,
            EditError,
            FreeformPath,
            ListedObject,
            NewObject,
            ObjectEdit,
            ObjectName,
            ObjectPlace,
            PathSegment,
            Which,
            picture_info,
        },
    },
    tree::Tree,
    writer,
};

const CHART: &str = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>17</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>11</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>32</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="グラフ 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>"#;

const GROUP: &str = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>5</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>7</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="6" name="グループ化 5"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="3048000" y="190500"/><a:ext cx="1219200" cy="381000"/><a:chOff x="3048000" y="190500"/><a:chExt cx="1219200" cy="381000"/></a:xfrm></xdr:grpSpPr><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="4" name="楕円 3"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="3048000" y="190500"/><a:ext cx="609600" cy="381000"/></a:xfrm><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:cxnSp macro=""><xdr:nvCxnSpPr><xdr:cNvPr id="5" name="My line"/><xdr:cNvCxnSpPr><a:stCxn id="4" idx="6"/></xdr:cNvCxnSpPr></xdr:nvCxnSpPr><xdr:spPr><a:xfrm><a:off x="3657600" y="190500"/><a:ext cx="609600" cy="381000"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom></xdr:spPr></xdr:cxnSp></xdr:grpSp><xdr:clientData/></xdr:twoCellAnchor>"#;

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
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{CHART}{GROUP}</xdr:wsDr>"#
    );
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    reader::xlsx::read_reader(Cursor::new(file)).unwrap()
}

/// Columns 64 px wide, rows 20 px high.
fn sizes() -> Sizes {
    Sizes::new(64.0, 20.0)
}

fn written(book: &Workbook) -> Vec<u8> {
    let mut out = Vec::new();
    writer::xlsx::write_writer(book, &mut out).unwrap();
    out
}

fn part(file: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut data = Vec::new();
    archive.by_name(name).ok()?.read_to_end(&mut data).unwrap();
    Some(data)
}

/// The anchors of the drawing written, as XML.
fn anchors(file: &[u8]) -> Vec<String> {
    let xml = part(file, "xl/drawings/drawing1.xml").unwrap();
    let tree = Tree::parse(&xml).unwrap();
    let root = tree.document_element().unwrap();
    tree.child_elements(root)
        .map(|a| tree.node_xml(a, false))
        .collect()
}

/// A PNG of `w` × `h` pixels (its header and end).
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n".to_vec();
    data.extend(13u32.to_be_bytes());
    data.extend(b"IHDR");
    data.extend(w.to_be_bytes());
    data.extend(h.to_be_bytes());
    data.extend([8, 6, 0, 0, 0]);
    data.extend([0; 4]);
    data.extend(0u32.to_be_bytes());
    data.extend(b"IEND");
    data.extend([0; 4]);
    data
}

fn at(col: u32, row: u32) -> ObjectPlace {
    ObjectPlace::At {
        col,
        row,
        dx: 0.0,
        dy: 0.0,
        width: None,
        height: None,
    }
}

#[test]
fn a_shape_is_put_as_excel_puts_it_over_the_others() {
    let mut book = book();
    let d = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    let id = d
        .add_object(
            &sizes(),
            &AddObject {
                object: NewObject::Shape {
                    kind: "rect".into(),
                    text: "A\nB".into(),
                    flip: (false, false),
                },
                place:  Some(at(1, 1)),
                name:   ObjectName::Numbered("正方形/長方形".into()),
                id:     None,
            },
        )
        .unwrap();
    // (The smallest id from 2 that no object has.)
    assert_eq!(id, ObjectId(3));
    let line = d
        .add_object(
            &sizes(),
            &AddObject {
                object: NewObject::Shape {
                    kind: "arrow".into(),
                    text: String::new(),
                    flip: (true, false),
                },
                place:  Some(ObjectPlace::Cells {
                    from_col: 0,
                    from_row: 0,
                    to_col:   1,
                    to_row:   0,
                }),
                name:   ObjectName::Given("矢印".into()),
                id:     Some(ObjectId(4)),
            },
        )
        .unwrap();
    // (An id taken is not given.)
    assert_eq!(line, ObjectId(7));
    let file = written(&book);
    let all = anchors(&file);
    assert_eq!(all.len(), 4, "{all:#?}");
    let rect = &all[2];
    assert!(
        rect.contains(r#"<xdr:cNvPr id="3" name="正方形/長方形 2"/>"#),
        "{rect}"
    );
    // 96 × 96 px from B2: to C6.
    assert!(
        rect.contains(
            "<xdr:to><xdr:col>2</xdr:col><xdr:colOff>304800</xdr:colOff><xdr:row>5</xdr:row><xdr:\
             rowOff>152400</xdr:rowOff></xdr:to>"
        ),
        "{rect}"
    );
    assert!(rect.contains(r#"<a:prstGeom prst="rect">"#), "{rect}");
    assert!(
        rect.contains(r#"<a:p><a:pPr algn="ctr"/><a:r><a:rPr kumimoji="1" lang="ja-JP" altLang="en-US" sz="1100"/><a:t>A</a:t></a:r></a:p>"#),
        "{rect}"
    );
    let arrow = &all[3];
    assert!(
        arrow.contains(r#"<xdr:cNvPr id="7" name="矢印"/>"#),
        "{arrow}"
    );
    assert!(arrow.contains(r#"<a:xfrm flipH="1">"#), "{arrow}");
    assert!(arrow.contains(r#"<a:tailEnd type="triangle"/>"#), "{arrow}");
    // Read back: changed as any other.
    let mut again = reader::xlsx::read_reader(Cursor::new(file)).unwrap();
    let e = ObjectEdit {
        text: Some("C".into()),
        ..Default::default()
    };
    again
        .sheet_mut(0)
        .unwrap()
        .worksheet_drawing_mut()
        .edit_object(&sizes(), Which::Id(ObjectId(3)), &e)
        .unwrap();
    assert!(anchors(&written(&again))[2].contains("<a:t>C</a:t>"));
}

#[test]
fn connectors_are_put_with_their_geometry_and_arrowheads() {
    let mut book = book();
    let d = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    for (kind, ..) in CONNECTORS {
        d.add_object(
            &sizes(),
            &AddObject {
                object: NewObject::Shape {
                    kind: kind.into(),
                    text: String::new(),
                    flip: (false, false),
                },
                place:  Some(at(1, 1)),
                name:   ObjectName::Given(kind.into()),
                id:     None,
            },
        )
        .unwrap();
    }
    let all = anchors(&written(&book));
    for (kind, prst, head, tail) in CONNECTORS {
        let a = all
            .iter()
            .find(|a| a.contains(&format!(r#"name="{kind}"/>"#)))
            .unwrap_or_else(|| panic!("{kind}: {all:#?}"));
        assert!(a.contains("<xdr:cxnSp "), "{a}");
        assert!(a.contains(&format!(r#"<a:prstGeom prst="{prst}">"#)), "{a}");
        assert_eq!(a.contains(r#"<a:headEnd type="triangle"/>"#), head, "{a}");
        assert_eq!(a.contains(r#"<a:tailEnd type="triangle"/>"#), tail, "{a}");
    }
}

#[test]
fn freeforms_and_vertical_text_boxes_are_put_as_excel_draws_them_and_freeforms_edited() {
    let mut book = book();
    let d = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    let mut add = |object: NewObject, name: &str| {
        d.add_object(
            &sizes(),
            &AddObject {
                object,
                place: Some(at(1, 1)),
                name: ObjectName::Given(name.into()),
                id: None,
            },
        )
        .unwrap();
    };
    let points = vec![(0.0, 40.0), (20.0, 0.0), (40.0, 30.0)];
    add(
        NewObject::Freeform {
            points: points.clone(),
            closed: false,
            smooth: false,
        },
        "open",
    );
    add(
        NewObject::Freeform {
            points,
            closed: true,
            smooth: true,
        },
        "closed",
    );
    add(
        NewObject::Shape {
            kind: "verticalTextBox".into(),
            text: "縦".into(),
            flip: (false, false),
        },
        "vertical",
    );
    // 頂点の編集: the points of the open one moved (its box with them), a curve
    // put in; the others not freeforms, or given too many paths.
    let path = |segments: Vec<PathSegment>| FreeformPath {
        width: 476_250,
        height: 381_000,
        segments,
    };
    let moved = ObjectEdit {
        place: Some(ObjectPlace::At {
            col:    1,
            row:    1,
            dx:     0.0,
            dy:     0.0,
            width:  Some(50.0),
            height: Some(40.0),
        }),
        path: Some(vec![path(vec![
            PathSegment::MoveTo(0, 381_000),
            PathSegment::CubicTo([(95_250, 0), (285_750, 0), (476_250, 190_500)]),
            PathSegment::LineTo(381_000, 285_750),
        ])]),
        ..Default::default()
    };
    d.edit_object(&sizes(), Which::Name("open"), &moved)
        .unwrap();
    assert_eq!(
        d.edit_object(&sizes(), Which::Name("vertical"), &moved),
        Err(EditError::NotFreeform)
    );
    let twice = ObjectEdit {
        path: Some(vec![path(vec![PathSegment::MoveTo(0, 0)]); 2]),
        ..Default::default()
    };
    assert_eq!(
        d.edit_object(&sizes(), Which::Name("closed"), &twice),
        Err(EditError::PathCount)
    );
    let unmoved = ObjectEdit {
        path: Some(vec![path(vec![PathSegment::LineTo(0, 0)])]),
        ..Default::default()
    };
    assert_eq!(
        d.edit_object(&sizes(), Which::Name("closed"), &unmoved),
        Err(EditError::PathCount)
    );
    let file = written(&book);
    let all = anchors(&file);
    let of = |name: &str| {
        all.iter()
            .find(|a| a.contains(&format!(r#"name="{name}"/>"#)))
            .unwrap()
            .clone()
    };
    let open = of("open");
    assert!(!open.contains("<a:prstGeom"), "{open}");
    assert!(
        open.contains(
            r#"<a:pathLst><a:path w="476250" h="381000"><a:moveTo><a:pt x="0" y="381000"/></a:moveTo><a:cubicBezTo><a:pt x="95250" y="0"/><a:pt x="285750" y="0"/><a:pt x="476250" y="190500"/></a:cubicBezTo><a:lnTo><a:pt x="381000" y="285750"/></a:lnTo></a:path></a:pathLst>"#
        ),
        "{open}"
    );
    assert_eq!(open.matches("<a:custGeom>").count(), 1, "{open}");
    assert!(open.contains("<a:noFill/>"), "{open}");
    // Its new box: 50 × 40 px.
    assert!(
        open.contains("<a:ext cx=\"476250\" cy=\"381000\"/>"),
        "{open}"
    );
    let closed = of("closed");
    assert_eq!(closed.matches("<a:cubicBezTo>").count(), 3, "{closed}");
    assert!(closed.contains("<a:close/></a:path>"), "{closed}");
    assert!(!closed.contains("<a:noFill/>"), "{closed}");
    let vertical = of("vertical");
    assert!(vertical.contains(r#"vert="eaVert""#), "{vertical}");
    assert!(
        vertical.contains(r#"<xdr:cNvSpPr txBox="1"/>"#),
        "{vertical}"
    );
    // Read back as written.
    let again = reader::xlsx::read_reader(Cursor::new(file.clone())).unwrap();
    assert_eq!(anchors(&written(&again)), all);
}

#[test]
fn a_picture_is_put_with_its_own_size_and_file() {
    let mut book = book();
    assert_eq!(picture_info(&png(96, 48)).unwrap().2, (96.0, 48.0));
    let media = book.free_media_name("png");
    let d = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    let id = d
        .add_object(
            &sizes(),
            &AddObject {
                object: NewObject::Picture {
                    data:  png(96, 48),
                    media: media.clone(),
                },
                place:  Some(at(2, 3)),
                name:   ObjectName::Numbered("図".into()),
                id:     Some(ObjectId(10)),
            },
        )
        .unwrap();
    assert_eq!(id, ObjectId(10));
    let bad = d.add_object(
        &sizes(),
        &AddObject {
            object: NewObject::Picture {
                data:  b"not a picture".to_vec(),
                media: "x.png".into(),
            },
            place:  None,
            name:   ObjectName::Numbered("図".into()),
            id:     None,
        },
    );
    assert_eq!(bad, Err(AddError::PictureFormat));
    let file = written(&book);
    let all = anchors(&file);
    let pic = all.last().unwrap();
    assert!(
        pic.starts_with(r#"<xdr:twoCellAnchor editAs="oneCell">"#),
        "{pic}"
    );
    assert!(pic.contains(r#"<xdr:cNvPr id="10" name="図 9"/>"#), "{pic}");
    // 96 × 48 px from C4: to D6.
    assert!(
        pic.contains(
            "<xdr:to><xdr:col>3</xdr:col><xdr:colOff>304800</xdr:colOff><xdr:row>5</xdr:row><xdr:\
             rowOff>76200</xdr:rowOff></xdr:to>"
        ),
        "{pic}"
    );
    assert_eq!(
        part(&file, &format!("xl/media/{media}")).as_deref(),
        Some(png(96, 48).as_slice())
    );
    let rels =
        String::from_utf8(part(&file, "xl/drawings/_rels/drawing1.xml.rels").unwrap()).unwrap();
    assert!(rels.contains(&format!("../media/{media}")), "{rels}");
}

#[test]
fn a_chart_is_put_and_its_part_replaced() {
    let mut book = book();
    let d = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    let xml = b"<?xml version=\"1.0\"?><c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart/></c:chartSpace>".to_vec();
    let taken = d.add_object(
        &sizes(),
        &AddObject {
            object: NewObject::Chart { xml: xml.clone() },
            place:  None,
            name:   ObjectName::Given("グラフ 1".into()),
            id:     None,
        },
    );
    assert_eq!(taken, Err(AddError::NameTaken));
    let id = d
        .add_object(
            &sizes(),
            &AddObject {
                object: NewObject::Chart { xml: xml.clone() },
                place:  Some(at(0, 40)),
                name:   ObjectName::Given("売上".into()),
                id:     None,
            },
        )
        .unwrap();
    assert_eq!(
        d.chart_frames(),
        vec![
            (ObjectId(2), "グラフ 1".to_string()),
            (id, "売上".to_string())
        ]
    );
    assert_eq!(d.chart_xml(id).unwrap().as_bytes(), xml.as_slice());
    // The chart of the file changed: its part replaced.
    let old = d.chart_xml(ObjectId(2)).unwrap();
    assert!(old.contains("chartSpace"));
    let new = old.replace("</c:chartSpace>", "<!-- changed --></c:chartSpace>");
    d.set_chart_xml(ObjectId(2), new.clone().into_bytes())
        .unwrap();
    let e = ObjectEdit {
        place: Some(at(1, 1)),
        ..Default::default()
    };
    d.edit_object(&sizes(), Which::Id(ObjectId(2)), &e).unwrap();
    let file = written(&book);
    let all = anchors(&file);
    assert_eq!(all.len(), 3, "{all:#?}");
    assert!(
        all[0].contains("グラフ 1") && all[0].contains("<xdr:col>1</xdr:col>"),
        "{}",
        all[0]
    );
    assert!(all[2].contains(r#"name="売上""#), "{}", all[2]);
    let mut charts = Vec::new();
    let mut archive = zip::ZipArchive::new(Cursor::new(file.clone())).unwrap();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        if f.name().starts_with("xl/charts/chart") {
            let mut s = String::new();
            f.read_to_string(&mut s).unwrap();
            charts.push((f.name().to_string(), s));
        }
    }
    assert!(charts.iter().any(|c| c.1.contains("<!-- changed -->")));
    let made = charts
        .iter()
        .find(|c| c.1.as_bytes() == xml.as_slice())
        .expect("the new chart's part");
    let types = String::from_utf8(part(&file, "[Content_Types].xml").unwrap()).unwrap();
    assert!(
        types.contains(&format!(
            "PartName=\"/{}\" \
             ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"",
            made.0
        )),
        "{types}"
    );
}

#[test]
fn an_object_is_duplicated_with_new_ids_and_names() {
    let mut book = book();
    let d = book.sheet_mut(0).unwrap().worksheet_drawing_mut();
    // (Excel's names: those of the group and the ellipse.)
    let base = |c: &umya_spreadsheet::structs::drawing::spreadsheet::CopyOf<'_>| match c.element {
        "grpSp" => Some("グループ化".to_string()),
        "sp" if c.preset == "ellipse" => Some("楕円".to_string()),
        _ => None,
    };
    let id = d
        .duplicate_object(&sizes(), Which::Name("グループ化 5"), None, None, &base)
        .unwrap();
    assert_eq!(id, ObjectId(3));
    assert_eq!(
        d.duplicate_object(&sizes(), Which::Id(ObjectId(2)), None, None, &base),
        Err(AddError::NotCopied)
    );
    assert_eq!(
        d.duplicate_object(&sizes(), Which::Id(ObjectId(99)), None, None, &base),
        Err(AddError::NotFound)
    );
    let file = written(&book);
    let all = anchors(&file);
    assert_eq!(all.len(), 3, "{all:#?}");
    let copy = &all[2];
    assert!(
        copy.contains(r#"<xdr:cNvPr id="3" name="グループ化 2"/>"#),
        "{copy}"
    );
    assert!(
        copy.contains(r#"<xdr:cNvPr id="7" name="楕円 6"/>"#),
        "{copy}"
    );
    assert!(
        copy.contains(r#"<xdr:cNvPr id="8" name="My line"/>"#),
        "{copy}"
    );
    // Joined to the copy of the ellipse.
    assert!(copy.contains(r#"<a:stCxn id="7" idx="6"/>"#), "{copy}");
    // 16 px right of and below the original (F2): F2 + (16, 16).
    assert!(
        copy.contains(
            "<xdr:from><xdr:col>5</xdr:col><xdr:colOff>152400</xdr:colOff><xdr:row>1</xdr:\
             row><xdr:rowOff>152400</xdr:rowOff></xdr:from>"
        ),
        "{copy}"
    );
    // The original as it was.
    assert!(
        all[1].contains(r#"<a:stCxn id="4" idx="6"/>"#),
        "{}",
        all[1]
    );
}

#[test]
fn the_objects_are_listed_with_their_texts_and_cells() {
    // A shape of two lines (a line break) and a field among its runs.
    const LINES: &str = r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>8</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>10</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="8" name="四角形 7"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="64" y="160"/><a:ext cx="128" cy="40"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>上</a:t></a:r><a:br/><a:r><a:t>下</a:t></a:r></a:p><a:p><a:fld id="{1}" type="datetime1"><a:t>2026/1/1</a:t></a:fld><a:r><a:t> まで</a:t></a:r></a:p></xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#;
    let drawing = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{CHART}{GROUP}{LINES}</xdr:wsDr>"#
    );
    let file = std::fs::read("./tests/test_files/aaa.xlsx").unwrap();
    let file = replaced(&file, "xl/drawings/drawing1.xml", drawing.as_bytes());
    let mut book = reader::xlsx::read_reader(Cursor::new(file)).unwrap();
    let ws = book.sheet_mut(0).unwrap();
    let add = AddObject {
        object: NewObject::Shape {
            kind: "ellipse".into(),
            text: "新しい".into(),
            flip: (false, false),
        },
        place:  Some(at(6, 4)),
        name:   ObjectName::Numbered("楕円".into()),
        id:     None,
    };
    let id = ws
        .worksheet_drawing_mut()
        .add_object(&sizes(), &add)
        .unwrap();
    let listed = |id: u32, name: &str, text: &str, from: (u32, u32)| ListedObject {
        id:      ObjectId(id),
        name:    name.into(),
        text:    text.into(),
        from:    Some(from),
        control: None,
    };
    assert_eq!(
        ws.listed_objects(),
        [
            listed(2, "グラフ 1", "", (4, 17)),
            listed(6, "グループ化 5", "", (5, 1)),
            listed(8, "四角形 7", "上\n下\n2026/1/1 まで", (1, 8)),
            listed(id.0, &format!("楕円 {}", id.0 - 1), "新しい", (6, 4)),
        ]
    );
}
