//! Chart sheets (`xl/chartsheets/`): a sheet of nothing but its drawing (a
//! chart, or an Excel canvas) is written back as a chart sheet, not as a
//! worksheet.

use std::io::{
    Cursor,
    Read,
    Write,
};

use umya_spreadsheet::{
    reader,
    writer,
};
use zip::{
    ZipArchive,
    ZipWriter,
    write::SimpleFileOptions,
};

/// A workbook of a worksheet (`Data`) and a chart sheet (`Canvas`) whose
/// drawing is an Excel canvas (a chartEx part with a dashboard), with an
/// empty chart as its fallback.
fn workbook() -> Vec<u8> {
    let parts: [(&str, &str); 12] = [
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/chartsheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/><Override PartName="/xl/charts/chartEx1.xml" ContentType="application/vnd.ms-office.chartex+xml"/><Override PartName="/xl/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#,
        ),
        (
            "docProps/app.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><Application>Microsoft Excel</Application></Properties>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="Canvas" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="_xlchart.v7.0" hidden="1">Data!$A$1:$B$2</definedName></definedNames></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet" Target="chartsheets/sheet1.xml"/></Relationships>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView tabSelected="1" workbookViewId="0"/></sheetViews><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Region</t></is></c><c r="B1" t="inlineStr"><is><t>Sales</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>North</t></is></c><c r="B2"><v>5000</v></c></row></sheetData></worksheet>"#,
        ),
        (
            "xl/chartsheets/sheet1.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<chartsheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetPr><tabColor rgb="FF00B050"/></sheetPr><sheetViews><sheetView zoomScale="90" workbookViewId="0" zoomToFit="1"/></sheetViews><sheetProtection content="1" objects="1"/><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/><pageSetup orientation="landscape"/><drawing r:id="rId1"/></chartsheet>"#,
        ),
        (
            "xl/chartsheets/_rels/sheet1.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/></Relationships>"#,
        ),
        (
            "xl/drawings/drawing1.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="8667750" cy="6296025"/><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:cx7="http://schemas.microsoft.com/office/drawing/2016/5/13/chartex" Requires="cx7"><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chart xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame></mc:Choice><mc:Fallback><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="0" name=""/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId2"/></a:graphicData></a:graphic></xdr:graphicFrame></mc:Fallback></mc:AlternateContent><xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>"#,
        ),
        (
            "xl/drawings/_rels/drawing1.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2014/relationships/chartEx" Target="../charts/chartEx1.xml"/></Relationships>"#,
        ),
        (
            "xl/charts/chart1.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#,
        ),
        (
            "xl/charts/chartEx1.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData><cx:data id="0"><cx:strDim type="cat"><cx:f>_xlchart.v7.0</cx:f></cx:strDim></cx:data></cx:chartData><cx:dashboard entrypoint="index"><cx:bindings><cx:binding name="sales" id="0" type="cat"/></cx:bindings><cx:artifacts><cx:artifact name="index" type="html">&lt;p&gt;canvas&lt;/p&gt;</cx:artifact></cx:artifacts></cx:dashboard></cx:chartSpace>"#,
        ),
    ];
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The parts of the package `bytes`, as text.
fn parts(bytes: &[u8]) -> std::collections::HashMap<String, String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut s = String::new();
            f.read_to_string(&mut s).unwrap();
            (f.name().to_string(), s)
        })
        .collect()
}

/// The target of the relationship of the type ending in `kind` in `rels`.
fn target<'a>(rels: &'a str, kind: &str) -> &'a str {
    let at = rels
        .find(&format!("relationships/{kind}\""))
        .unwrap_or_else(|| panic!("no {kind} in {rels}"));
    let rel = &rels[rels[..at].rfind("<Relationship ").unwrap()..];
    let rel = &rel[..rel.find("/>").unwrap()];
    let t = &rel[rel.find("Target=\"").unwrap() + 8..];
    &t[..t.find('"').unwrap()]
}

/// The part a target of a relationship of a part in `xl/<folder>/` names
/// (`../drawings/drawing1.xml`, `/xl/drawings/drawing1.xml`).
fn part_of(target: &str) -> String {
    match target.strip_prefix('/') {
        Some(t) => t.to_string(),
        None => format!("xl/{}", target.trim_start_matches("../")),
    }
}

#[test]
fn a_chart_sheet_is_written_as_one() {
    let mut book = reader::xlsx::read_reader(Cursor::new(workbook())).unwrap();
    assert!(!book.sheet(0).unwrap().is_chart_sheet());
    assert!(book.sheet(1).unwrap().is_chart_sheet());
    // (An edit of the other sheet.)
    book.sheet_mut(0)
        .unwrap()
        .cell_mut("B2")
        .set_value_number(42);
    let mut out = Vec::new();
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    let files = parts(&out);

    let rels = &files["xl/_rels/workbook.xml.rels"];
    assert_eq!(target(rels, "worksheet"), "worksheets/sheet1.xml");
    assert_eq!(target(rels, "chartsheet"), "chartsheets/sheet2.xml");
    assert!(
        files["[Content_Types].xml"].contains(r#"<Override PartName="/xl/chartsheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml"/>"#),
        "{}",
        files["[Content_Types].xml"]
    );
    assert!(!files.contains_key("xl/worksheets/sheet2.xml"));

    // What a chart sheet has, in the order of the schema; nothing of a
    // worksheet's.
    let sheet = &files["xl/chartsheets/sheet2.xml"];
    let body = &sheet[sheet.find("<chartsheet ").unwrap()..];
    let order = [
        "<sheetPr><tabColor rgb=\"FF00B050\"/></sheetPr>",
        "<sheetViews><sheetView zoomScale=\"90\" zoomToFit=\"1\" \
         workbookViewId=\"0\"/></sheetViews>",
        "<sheetProtection content=\"1\" objects=\"1\"/>",
        "<pageMargins ",
        "<pageSetup orientation=\"landscape\"/>",
        "<drawing r:id=",
        "</chartsheet>",
    ];
    let mut at = 0;
    for part in order {
        let found = body[at..]
            .find(part)
            .unwrap_or_else(|| panic!("{part} after {at} in {body}"));
        at += found + part.len();
    }
    for absent in ["<sheetData", "<dimension", "<sheetFormatPr", "sheet=\""] {
        assert!(!body.contains(absent), "{absent} in {body}");
    }

    // Its drawing, with the canvas and its fallback.
    let drawing = part_of(target(
        &files["xl/chartsheets/_rels/sheet2.xml.rels"],
        "drawing",
    ));
    let name = drawing.rsplit('/').next().unwrap();
    let chart_ex = part_of(target(
        &files[&format!("xl/drawings/_rels/{name}.rels")],
        "chartEx",
    ));
    assert!(files[&chart_ex].contains("<cx:dashboard entrypoint=\"index\">"));

    // The sheets as Excel lists them: the worksheets, then the charts.
    let app = &files["docProps/app.xml"];
    assert!(
        app.contains("<vt:lpstr>Worksheets</vt:lpstr></vt:variant><vt:variant><vt:i4>1</vt:i4>"),
        "{app}"
    );
    assert!(
        app.contains("<vt:lpstr>Charts</vt:lpstr></vt:variant><vt:variant><vt:i4>1</vt:i4>"),
        "{app}"
    );

    // Read again: still a chart sheet, of the same name and place.
    let again = reader::xlsx::read_reader(Cursor::new(out)).unwrap();
    assert_eq!(again.sheet(1).unwrap().name(), "Canvas");
    assert!(again.sheet(1).unwrap().is_chart_sheet());
    assert!(!again.sheet(0).unwrap().is_chart_sheet());
}

/// A workbook without chart sheets lists its worksheets alone.
#[test]
fn worksheets_alone() {
    let book = umya_spreadsheet::new_file();
    let mut out = Vec::new();
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    let files = parts(&out);
    let app = &files["docProps/app.xml"];
    assert!(
        app.contains("<vt:vector size=\"2\" baseType=\"variant\">"),
        "{app}"
    );
    assert!(!app.contains("Charts"), "{app}");
    assert!(!files.keys().any(|k| k.starts_with("xl/chartsheets/")));
}
