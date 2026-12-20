use std::io;

use quick_xml::{
    Writer,
    events::{
        BytesDecl,
        Event,
    },
};

use super::{
    XlsxError,
    driver::{
        write_end_tag,
        write_new_line,
        write_start_tag,
    },
};
use crate::{
    helper::const_str::{
        JSA_PROJECT_NS,
        MC_IGNORABLE_WB,
        MC_NS,
        PERSION_NS,
        PIVOT_CACHE_NS,
        PKG_WORKBOOK,
        PKG_WORKBOOK_RELS,
        REL_OFC_NS,
        SHARED_STRINGS_NS,
        SHEET_MAIN_NS,
        SHEET_METADATA_NS,
        SHEET_MS_REVISION_NS,
        STYLES_NS,
        THEME_NS,
        VBA_PROJECT_NS,
        WORKSHEET_NS,
        X15_NS,
        XR2_NS,
        XR6_NS,
        XR10_NS,
    },
    structs::{
        Workbook,
        WriterManager,
    },
    writer::relationships::PartRelationships,
};

/// The parts of the workbook written besides its sheets.
#[derive(Clone, Copy, Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each says whether one part is written"
)]
pub(crate) struct WorkbookParts {
    pub(crate) shared_strings: bool,
    pub(crate) cell_metadata:  bool,
    pub(crate) calc_chain:     bool,
    pub(crate) rich_data:      bool,
}

/// Writes the workbook and its relationships.
pub(crate) fn write<W: io::Seek + io::Write>(
    wb: &Workbook,
    parts: WorkbookParts,
    pivot_caches: &[(u32, String)],
    writer_mng: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    // The relationships read that what is written as it was read refers to
    // (by the ids read): the first, for their ids to stay.
    let mut rels = PartRelationships::new();
    wb.kept_content().add_relationships(&mut rels, writer_mng)?;
    let _ids = crate::tree::RelationshipIds::enter(rels.renamed());

    let mut writer = Writer::new(io::Cursor::new(Vec::new()));
    // XML header
    writer
        .write_event(Event::Decl(BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )))
        .unwrap();
    write_new_line(&mut writer);

    // workbook
    // (The elements kept as read do not declare what the root does.)
    let _scope = crate::tree::WrittenScope::enter(&[
        ("", SHEET_MAIN_NS),
        ("r", REL_OFC_NS),
        ("mc", MC_NS),
        ("x15", X15_NS),
        ("xr", SHEET_MS_REVISION_NS),
        ("xr2", XR2_NS),
        ("xr6", XR6_NS),
        ("xr10", XR10_NS),
    ]);
    write_start_tag(
        &mut writer,
        "workbook",
        vec![
            ("xmlns", SHEET_MAIN_NS).into(),
            ("xmlns:r", REL_OFC_NS).into(),
            ("xmlns:mc", MC_NS).into(),
            ("xmlns:x15", X15_NS).into(),
            ("xmlns:xr", SHEET_MS_REVISION_NS).into(),
            ("xmlns:xr2", XR2_NS).into(),
            ("xmlns:xr6", XR6_NS).into(),
            ("xmlns:xr10", XR10_NS).into(),
            ("mc:Ignorable", MC_IGNORABLE_WB).into(),
        ],
        false,
    );

    // fileVersion (as read, or Excel's)
    match wb.file_version() {
        Some(v) => v.write_to(&mut writer),
        None => crate::structs::FileVersion::excel().write_to(&mut writer),
    }

    // fileSharing
    if let Some(v) = wb.file_sharing() {
        v.write_to(&mut writer);
    }

    // workbookPr
    let mut attributes: crate::structs::AttrCollection = Vec::new();
    if wb.date1904() {
        attributes.push(("date1904", "1").into());
    }
    attributes.push(("filterPrivacy", "1").into());
    if wb.has_macros() {
        attributes.push(("codeName", wb.code_name().unwrap_or("ThisWorkbook")).into());
    } else if let Some(code_name) = wb.code_name() {
        attributes.push(("codeName", code_name).into());
    }
    for (k, v) in wb.workbook_pr_attributes() {
        attributes.push((&**k, &**v).into());
    }
    write_start_tag(&mut writer, "workbookPr", attributes, true);

    // Where Excel saved it (`x15ac:absPath`, kept as read): the paths of the
    // external links relative to it are taken from there.
    write_kept(wb, &mut writer, "mc:AlternateContent");

    // The revision of the workbook saved by Excel (kept as read).
    write_kept(wb, &mut writer, "xr:revisionPtr");

    // workbookProtection
    if let Some(v) = wb.workbook_protection() {
        v.write_to(&mut writer);
    }

    // bookViews
    write_start_tag(&mut writer, "bookViews", vec![], false);

    // workbookView
    wb.workbook_view().write_to(&mut writer, wb.sheet_count());

    write_end_tag(&mut writer, "bookViews");

    // // sheets
    write_start_tag(&mut writer, "sheets", vec![], false);

    for (index, worksheet) in (1..).zip(wb.sheet_collection()) {
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        let id = index.to_string();
        let r_id = if worksheet.is_chart_sheet() {
            rels.add(
                crate::helper::const_str::CHART_SHEET_NS,
                &format!("chartsheets/sheet{index}.xml"),
            )
        } else {
            rels.add(WORKSHEET_NS, &format!("worksheets/sheet{index}.xml"))
        };
        attributes.push(("name", worksheet.name()).into());
        attributes.push(("sheetId", &id).into());
        attributes.push(("r:id", &r_id).into());
        if worksheet.has_state() {
            attributes.push(("state", worksheet.state_str()).into());
        }

        // sheet
        write_start_tag(&mut writer, "sheet", attributes, true);
    }
    write_end_tag(&mut writer, "sheets");

    // functionGroups (kept as read)
    write_kept(wb, &mut writer, "functionGroups");

    // externalReferences (kept as read, with the external links)
    write_kept(wb, &mut writer, "externalReferences");

    // definedNames
    if wb.has_defined_names() {
        write_start_tag(&mut writer, "definedNames", vec![], false);

        for defined_name in wb.defined_names() {
            defined_name.write_to(&mut writer);
        }

        write_end_tag(&mut writer, "definedNames");
    }

    // calcPr
    wb.calculation_properties().write_to(&mut writer);

    // oleSize, customWorkbookViews (kept as read)
    write_kept(wb, &mut writer, "oleSize");
    write_kept(wb, &mut writer, "customWorkbookViews");

    // pivotCaches (kept as read with the pivot tables when the model could
    // not read them)
    if wb.kept_content().has("pivotCaches") {
        write_kept(wb, &mut writer, "pivotCaches");
    } else if !pivot_caches.is_empty() {
        write_start_tag(&mut writer, "pivotCaches", Vec::new(), false);
        for (id, path) in pivot_caches {
            let r_id = rels.add(PIVOT_CACHE_NS, path.trim_start_matches("xl/"));
            let id = id.to_string();
            write_start_tag(
                &mut writer,
                "pivotCache",
                vec![
                    ("cacheId", id.as_str()).into(),
                    ("r:id", r_id.as_str()).into(),
                ],
                true,
            );
        }
        write_end_tag(&mut writer, "pivotCaches");
    }

    // smartTagPr ... webPublishObjects (kept as read)
    for name in [
        "smartTagPr",
        "smartTagTypes",
        "webPublishing",
        "fileRecoveryPr",
        "webPublishObjects",
    ] {
        write_kept(wb, &mut writer, name);
    }

    // extLst (kept as read: slicer and timeline caches, ...)
    write_kept(wb, &mut writer, "extLst");

    write_end_tag(&mut writer, "workbook");

    writer_mng.add_part(PKG_WORKBOOK, workbook_type(wb), writer)?;

    // The parts the workbook does not refer to.
    rels.add(STYLES_NS, "styles.xml");
    rels.add(THEME_NS, "theme/theme1.xml");
    if parts.shared_strings {
        rels.add(SHARED_STRINGS_NS, "sharedStrings.xml");
    }
    if parts.cell_metadata {
        rels.add(SHEET_METADATA_NS, "metadata.xml");
    }
    if parts.calc_chain {
        rels.add(crate::helper::const_str::CALC_CHAIN_NS, "calcChain.xml");
    }
    if parts.rich_data {
        for (rel_type, target) in wb.rich_data().workbook_relationships() {
            rels.add(rel_type, target);
        }
    }
    if wb.has_macros() {
        rels.add(VBA_PROJECT_NS, "vbaProject.bin");
    }
    if wb.has_jsa_macros() {
        rels.add(JSA_PROJECT_NS, "jsaProject.bin");
    }
    if wb.has_threaded_comments() {
        rels.add(PERSION_NS, "persons/person.xml");
    }
    rels.write(PKG_WORKBOOK_RELS, writer_mng)
}

/// Writes the elements named `name` kept as they were read.
fn write_kept(wb: &Workbook, writer: &mut Writer<io::Cursor<Vec<u8>>>, name: &str) {
    wb.kept_content().write_trees(name, writer);
}

/// The type of the workbook part: the one it was read with (it is that of
/// the file's extension: Excel does not open an `.xlsm` without a VBA
/// project written as an `.xlsx`, nor a template written as a workbook),
/// its macro-enabled form when it has a VBA project.
fn workbook_type(wb: &Workbook) -> &str {
    use crate::helper::const_str::{
        WORKBOOK_MACRO_TYPE,
        WORKBOOK_TYPE,
    };
    const TEMPLATE: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";
    const TEMPLATE_MACRO: &str = "application/vnd.ms-excel.template.macroEnabled.main+xml";
    const ADDIN: &str = "application/vnd.ms-excel.addin.macroEnabled.main+xml";
    let read = wb.content_type_read().filter(|t| {
        [
            WORKBOOK_TYPE,
            WORKBOOK_MACRO_TYPE,
            TEMPLATE,
            TEMPLATE_MACRO,
            ADDIN,
        ]
        .contains(t)
    });
    match (read, wb.has_macros()) {
        (Some(TEMPLATE | TEMPLATE_MACRO), true) => TEMPLATE_MACRO,
        (Some(t @ ADDIN), true) | (Some(t), false) => t,
        (_, true) => WORKBOOK_MACRO_TYPE,
        (None, false) => WORKBOOK_TYPE,
    }
}
