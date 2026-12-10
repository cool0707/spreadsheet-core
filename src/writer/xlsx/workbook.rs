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
        MC_IGNORABLE_WB,
        MC_NS,
        PKG_WORKBOOK,
        REL_OFC_NS,
        SHEET_MAIN_NS,
        SHEET_MS_REVISION_NS,
        X15_NS,
        XR2_NS,
        XR6_NS,
        XR10_NS,
    },
    structs::{
        Workbook,
        WriterManager,
    },
};

pub(crate) fn write<W: io::Seek + io::Write>(
    wb: &Workbook,
    writer_mng: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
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

    let mut index = 1;
    for worksheet in wb.sheet_collection_no_check() {
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        let id = index.to_string();
        let r_id = format!("rId{index}");
        attributes.push(("name", worksheet.name()).into());
        attributes.push(("sheetId", &id).into());
        attributes.push(("r:id", &r_id).into());
        if worksheet.has_state() {
            attributes.push(("state", worksheet.state_str()).into());
        }

        // sheet
        write_start_tag(&mut writer, "sheet", attributes, true);

        index += 1;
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
        for sheet in wb.sheet_collection_no_check() {
            for defined_name in sheet.defined_names() {
                defined_name.write_to(&mut writer);
            }
        }

        write_end_tag(&mut writer, "definedNames");
    }

    // calcPr
    wb.calculation_properties().write_to(&mut writer);

    // oleSize, customWorkbookViews (kept as read)
    write_kept(wb, &mut writer, "oleSize");
    write_kept(wb, &mut writer, "customWorkbookViews");

    // pivotCaches
    let pivot_cache_definition_collection = wb.pivot_caches();
    if !pivot_cache_definition_collection.is_empty() {
        write_start_tag(&mut writer, "pivotCaches", vec![], false);
        for (_, val2, _) in pivot_cache_definition_collection {
            let r_id = format!("rId{index}");
            write_start_tag(
                &mut writer,
                "pivotCache",
                vec![("cacheId", &val2).into(), ("r:id", &r_id).into()],
                true,
            );
            index += 1;
        }
        write_end_tag(&mut writer, "pivotCaches");
    }

    // pivotCaches (kept as read, with the pivot tables)
    write_kept(wb, &mut writer, "pivotCaches");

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

    writer_mng.add_writer(PKG_WORKBOOK, writer)
}

/// Writes the elements named `name` kept as they were read.
fn write_kept(wb: &Workbook, writer: &mut Writer<io::Cursor<Vec<u8>>>, name: &str) {
    wb.kept_relationships().write_trees(name, writer);
}
