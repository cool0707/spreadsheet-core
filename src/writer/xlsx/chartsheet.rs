//! A chart sheet (`xl/chartsheets/sheetN.xml`): a sheet of nothing but its
//! drawing (a chart, or an Excel canvas). The model holds it as a worksheet
//! ([`Worksheet::is_chart_sheet`]); it is written with what a chart sheet
//! has of a worksheet's (`CT_Chartsheet`), in the order of the schema.

use std::io;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesDecl,
        BytesEnd,
        BytesStart,
        Event,
    },
};

use super::{
    XlsxError,
    driver::{
        write_end_tag,
        write_new_line,
        write_start_tag,
        write_text_node_no_escape,
    },
    worksheet::SheetParts,
};
use crate::{
    helper::const_str::{
        CHART_SHEET_TYPE,
        DRAWINGS_NS,
        MC_NS,
        PKG_CHART_SHEET,
        PKG_CHART_SHEET_RELS,
        PRINTER_SETTINGS_NS,
        REL_OFC_NS,
        SHEET_MAIN_NS,
        VML_DRAWING_NS,
    },
    structs::{
        Worksheet,
        WriterManager,
    },
    writer::relationships::PartRelationships,
};

type InternalWriter = Writer<io::Cursor<Vec<u8>>>;

/// The attributes of a chart sheet's `sheetView` (`CT_ChartsheetView`).
const VIEW: &[&str] = &["tabSelected", "zoomScale", "workbookViewId", "zoomToFit"];
/// Of its `sheetProtection` (`CT_ChartsheetProtection`).
const PROTECTION: &[&str] = &[
    "password",
    "algorithmName",
    "hashValue",
    "saltValue",
    "spinCount",
    "content",
    "objects",
];
/// Of its `pageSetup` (`CT_CsPageSetup`).
const PAGE_SETUP: &[&str] = &[
    "paperSize",
    "paperHeight",
    "paperWidth",
    "firstPageNumber",
    "orientation",
    "usePrinterDefaults",
    "blackAndWhite",
    "draft",
    "useFirstPageNumber",
    "horizontalDpi",
    "verticalDpi",
    "copies",
    "r:id",
];

/// Writes the chart sheet `worksheet` (its number `sheet_no`, from 1), whose
/// objects were written as `parts`, and its relationships.
pub(crate) fn write<W: io::Seek + io::Write>(
    sheet_no: usize,
    worksheet: &Worksheet,
    has_macros: bool,
    parts: &SheetParts,
    writer_mng: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    let mut rels = PartRelationships::new();
    worksheet
        .kept_content()
        .add_relationships(&mut rels, writer_mng)?;
    let _ids = crate::tree::RelationshipIds::enter(rels.renamed());

    let mut writer = Writer::new(io::Cursor::new(Vec::new()));
    let _scope =
        crate::tree::WrittenScope::enter(&[("", SHEET_MAIN_NS), ("r", REL_OFC_NS), ("mc", MC_NS)]);
    writer
        .write_event(Event::Decl(BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )))
        .unwrap();
    write_new_line(&mut writer);
    write_start_tag(
        &mut writer,
        "chartsheet",
        vec![
            ("xmlns", SHEET_MAIN_NS).into(),
            ("xmlns:r", REL_OFC_NS).into(),
            ("xmlns:mc", MC_NS).into(),
        ],
        false,
    );

    // sheetPr: its code name (`published` too), its tab's color.
    let mut attributes: crate::structs::AttrCollection = Vec::new();
    let code_name = worksheet
        .code_name()
        .or_else(|| has_macros.then(|| worksheet.name()));
    if let Some(code_name) = code_name {
        attributes.push(("codeName", code_name).into());
    }
    for (k, v) in worksheet.sheet_pr_attributes() {
        if &**k == "published" {
            attributes.push((&**k, &**v).into());
        }
    }
    match worksheet.tab_color() {
        Some(color) => {
            write_start_tag(&mut writer, "sheetPr", attributes, false);
            color.write_to_tab_color(&mut writer);
            write_end_tag(&mut writer, "sheetPr");
        }
        None => write_start_tag(&mut writer, "sheetPr", attributes, true),
    }

    // sheetViews (a chart sheet has one at least).
    let mut views = Writer::new(io::Cursor::new(Vec::new()));
    worksheet.sheets_views().write_to(&mut views);
    let views = written(views);
    if views.is_empty() {
        write_text_node_no_escape(
            &mut writer,
            r#"<sheetViews><sheetView workbookViewId="0"/></sheetViews>"#,
        );
    } else {
        write_text_node_no_escape(
            &mut writer,
            only(&views, &|depth, _| match depth {
                0 => Some(&[]),
                1 => Some(VIEW),
                _ => None,
            }),
        );
    }

    if let Some(protection) = worksheet.sheet_protection() {
        let mut out = Writer::new(io::Cursor::new(Vec::new()));
        protection.write_to(&mut out);
        let out = written(out);
        // (A worksheet's `sheet`: a chart sheet's `content`.)
        let out = out.replace(" sheet=\"", " content=\"");
        write_text_node_no_escape(&mut writer, only(&out, &|_, _| Some(PROTECTION)));
    }
    worksheet
        .kept_content()
        .write_trees("customSheetViews", &mut writer);

    worksheet.page_margins().write_to(&mut writer);
    if worksheet.page_setup().has_param() {
        let printer_settings = parts
            .printer_settings
            .as_ref()
            .filter(|_| worksheet.page_setup().object_data().is_some())
            .map(|target| rels.add(PRINTER_SETTINGS_NS, target));
        let mut out = Writer::new(io::Cursor::new(Vec::new()));
        worksheet
            .page_setup()
            .write_to(&mut out, printer_settings.as_deref());
        write_text_node_no_escape(&mut writer, only(&written(out), &|_, _| Some(PAGE_SETUP)));
    }
    worksheet.header_footer().write_to(&mut writer);

    // drawing (required), then the VML drawing.
    for (name, rel_type, target) in [
        ("drawing", DRAWINGS_NS, &parts.drawing),
        ("legacyDrawing", VML_DRAWING_NS, &parts.vml_drawing),
    ] {
        if let Some(target) = target {
            let r_id = rels.add(rel_type, target);
            write_start_tag(&mut writer, name, vec![("r:id", &r_id).into()], true);
        }
    }
    for name in ["legacyDrawingHF", "drawingHF", "picture", "webPublishItems"] {
        worksheet.kept_content().write_trees(name, &mut writer);
    }
    if worksheet.kept_content().has("ext") {
        write_start_tag(&mut writer, "extLst", vec![], false);
        worksheet.kept_content().write_trees("ext", &mut writer);
        write_end_tag(&mut writer, "extLst");
    }
    write_end_tag(&mut writer, "chartsheet");

    let target = format!("{PKG_CHART_SHEET}{sheet_no}.xml");
    writer_mng.add_part(&target, CHART_SHEET_TYPE, writer)?;
    rels.write(
        &format!("{PKG_CHART_SHEET_RELS}{sheet_no}.xml.rels"),
        writer_mng,
    )
}

/// Which elements [`only`] keeps, by their depth (from 0) and name, and
/// the attributes it keeps of them (None: the element left out).
type Keep = dyn Fn(usize, &[u8]) -> Option<&'static [&'static str]>;

/// What `writer` wrote, as text.
fn written(writer: InternalWriter) -> String {
    String::from_utf8(writer.into_inner().into_inner()).unwrap_or_default()
}

/// The elements of `xml` that `keep` keeps (by their depth, from 0, and
/// name), with the attributes it names of them (None: the element and all it
/// holds left out).
fn only(xml: &str, keep: &Keep) -> String {
    let mut reader = Reader::from_str(xml);
    let mut out = Writer::new(io::Cursor::new(Vec::new()));
    let mut depth = 0usize;
    // (The depth of an element left out, while in it.)
    let mut skipping: Option<usize> = None;
    let start = |e: &BytesStart<'_>, allowed: &[&str]| {
        let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
        let mut s = BytesStart::new(name);
        for a in e.attributes().flatten() {
            if allowed.iter().any(|n| n.as_bytes() == a.key.as_ref()) {
                s.push_attribute(a);
            }
        }
        s
    };
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if skipping.is_none() {
                    match keep(depth, e.name().as_ref()) {
                        Some(allowed) => {
                            let s = start(&e, allowed);
                            out.write_event(Event::Start(s)).unwrap();
                        }
                        None => skipping = Some(depth),
                    }
                }
                depth += 1;
            }
            Ok(Event::Empty(e)) => {
                if skipping.is_none() {
                    if let Some(allowed) = keep(depth, e.name().as_ref()) {
                        let s = start(&e, allowed);
                        out.write_event(Event::Empty(s)).unwrap();
                    }
                }
            }
            Ok(Event::End(e)) => {
                depth = depth.saturating_sub(1);
                match skipping {
                    Some(d) if d == depth => skipping = None,
                    Some(_) => {}
                    None => {
                        let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                        out.write_event(Event::End(BytesEnd::new(name))).unwrap();
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(other) => {
                if skipping.is_none() {
                    out.write_event(other).unwrap();
                }
            }
        }
    }
    written(out)
}
