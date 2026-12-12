use std::{
    fs::File,
    io,
    path::Path,
};

use super::driver;
use crate::{
    XlsxError,
    helper::const_str::{
        CALC_CHAIN_NS,
        COMMENTS_NS,
        DRAWINGS_NS,
        PERSION_NS,
        PKG_WORKBOOK,
        SHEET_METADATA_NS,
        TABLE_NS,
        THEME_NS,
        THREADED_COMMENT_NS,
        VML_DRAWING_NS,
    },
    structs::{
        CellMetadata,
        PartStore,
        ReadRelationship,
        RichData,
        SharedStringTable,
        Stylesheet,
        Workbook,
        Worksheet,
        drawing::Theme,
    },
};

pub(crate) mod chart;
pub(crate) mod comment;
mod doc_props_app;
mod doc_props_core;
mod doc_props_custom;
pub(crate) mod drawing;
mod jsa_project_bin;
mod shared_strings;
mod styles;
pub(crate) mod table;
mod theme;
pub(crate) mod threaded_comment;
mod vba_project_bin;
pub(crate) mod vml_drawing;
mod workbook;
pub(crate) mod worksheet;
mod worksheet_namespace;

/// Reads a workbook from a reader.
///
/// # Errors
///
/// When the package or a part the model reads cannot be read.
pub fn read_reader<R: io::Read + io::Seek>(reader: R) -> Result<Workbook, XlsxError> {
    let store = &PartStore::open(reader)?;

    let mut book = workbook::read(store)?;
    doc_props_app::read(store, &mut book)?;
    doc_props_core::read(store, &mut book)?;
    doc_props_custom::read(store, &mut book)?;
    vba_project_bin::read(store, &mut book)?;
    jsa_project_bin::read(store, &mut book)?;
    book.set_types_read(
        store.override_type(PKG_WORKBOOK),
        store.override_type(crate::helper::const_str::PKG_JSA_PROJECT),
    );
    book.set_extension_types(store.extension_types().to_vec());
    let workbook_rels = store.relationships(PKG_WORKBOOK);
    let part_of = |rel_type: &str| {
        workbook_rels
            .iter()
            .find(|r| r.rel_type == rel_type && !r.external)
            .map(|r| workbook_rels.path(r))
    };

    book.set_theme(match part_of(THEME_NS) {
        Some(path) => theme::read(store, &path)?,
        None => Theme::default_value(),
    });
    // What the `cm` (dynamic array formulas) and the `vm` (rich values) of
    // the cells mean.
    if let Some(data) = part_of(SHEET_METADATA_NS).and_then(|path| store.bytes(&path)) {
        book.set_cell_metadata(CellMetadata::read(data.as_slice()));
    }
    // The calculation chain.
    if let Some(data) = part_of(CALC_CHAIN_NS).and_then(|path| store.bytes(&path)) {
        book.set_calc_chain(crate::structs::CalcChain::read(&data));
    }
    // The authors of the threaded comments.
    if let Some(data) = part_of(PERSION_NS).and_then(|path| store.bytes(&path)) {
        *book.persons_mut() = crate::structs::office2019::person::Person::read_list(&data);
    }
    // What the `vm` of the cells refers to (pictures placed in cells).
    book.set_rich_data(RichData::read(&workbook_rels));

    // The parts the model has nothing for, kept as they were read.
    for rel in workbook_rels.iter() {
        if !rel.external && crate::structs::KeptRelationships::is_kept_type(&rel.rel_type) {
            book.kept_relationships_mut().add(
                store,
                &rel.id,
                &rel.rel_type,
                &workbook_rels.path(rel),
            );
        }
    }
    let package_rels = store.relationships("");
    for rel in package_rels.iter() {
        if !rel.external && crate::structs::is_package_kept_type(&rel.rel_type) {
            book.package_relationships_mut().add(
                store,
                &rel.id,
                &rel.rel_type,
                &package_rels.path(rel),
            );
        }
    }

    let shared_strings = &shared_strings::read(store)?;
    styles::read(store, &mut book)?;

    let stylesheet = book.stylesheet().clone();
    let cell_metadata = book.cell_metadata().clone();
    for sheet in book.sheet_collection_mut() {
        let Some(path) = workbook_rels
            .find(sheet.r_id())
            .map(|rel| workbook_rels.path(rel))
        else {
            continue;
        };
        read_sheet(
            sheet,
            store,
            &path,
            shared_strings,
            &stylesheet,
            &cell_metadata,
        )?;
    }

    Ok(book)
}

/// Reads a workbook from a file.
///
/// # Errors
///
/// When the file cannot be opened, or as [`read_reader`].
///
/// # Examples
/// ```
/// let path = std::path::Path::new("./tests/test_files/aaa.xlsx");
/// let mut book = umya_spreadsheet::reader::xlsx::read(path).unwrap();
/// ```
#[inline]
pub fn read<P: AsRef<Path>>(path: P) -> Result<Workbook, XlsxError> {
    read_reader(File::open(path)?)
}

/// The sheet at `path` and the parts it refers to: its drawing, comments,
/// tables, controls, and the parts kept as they were read.
fn read_sheet(
    worksheet: &mut Worksheet,
    store: &PartStore<'_>,
    path: &str,
    shared_string_table: &SharedStringTable,
    stylesheet: &Stylesheet,
    cell_metadata: &CellMetadata,
) -> Result<(), XlsxError> {
    let relationships = store.relationships(path);
    {
        let source = store.xml(path).unwrap_or_default();
        worksheet::read(
            worksheet,
            &source,
            &relationships,
            shared_string_table,
            stylesheet,
        )?;
    }
    if !cell_metadata.is_empty() {
        for cell in worksheet.cells_crate_mut().collection_mut() {
            cell.resolve_cell_metadata(cell_metadata);
        }
    }

    let part = |rel: &ReadRelationship| store.xml(&relationships.path(rel)).unwrap_or_default();
    for rel in relationships.iter().filter(|r| !r.external) {
        let target = relationships.path(rel);
        match rel.rel_type.as_str() {
            // drawing, chart
            DRAWINGS_NS => {
                drawing::read(
                    worksheet,
                    &part(rel),
                    Some(&store.relationships(&target)),
                    store,
                );
            }
            // comment
            COMMENTS_NS => {
                comment::read(worksheet, &part(rel));
            }
            // threaded_comment
            THREADED_COMMENT_NS => {
                threaded_comment::read(worksheet, &part(rel));
            }
            // table
            TABLE_NS => {
                table::read(worksheet, &part(rel))?;
                // The query table of a table of external data.
                let kept = store.kept_relationships_of(&target);
                if let Some(table) = worksheet.tables_mut().last_mut() {
                    for (id, rel_type, target) in kept {
                        table
                            .kept_relationships_mut()
                            .add(store, &id, &rel_type, &target);
                    }
                }
            }
            // The part of a control of the sheet's `controls`.
            rel_type
                if (rel_type.ends_with("/ctrlProp") || rel_type.ends_with("/control"))
                    && !worksheet.sheet_controls().is_empty()
                    && store.part(&target).is_some_and(|part| {
                        worksheet
                            .sheet_controls_mut()
                            .attach(&rel.id, rel_type, part)
                    }) => {}
            rel_type
                if crate::structs::KeptRelationships::is_kept_type(rel_type)
                    // The picture of an ActiveX control (its controlPr),
                    // what the elements kept as read refer to.
                    || (crate::structs::is_sheet_kept_target(rel_type)
                        && worksheet.refers_to_kept(&rel.id)) =>
            {
                worksheet
                    .kept_relationships_mut()
                    .add(store, &rel.id, rel_type, &target);
            }
            _ => {}
        }
    }
    for rel in relationships.iter().filter(|r| !r.external) {
        // vmlDrawing (not that of the headers and footers, kept as read)
        if rel.rel_type == VML_DRAWING_NS && !worksheet.refers_to_kept(&rel.id) {
            let target = relationships.path(rel);
            vml_drawing::read(worksheet, &part(rel), Some(&store.relationships(&target)));
        }
    }
    Ok(())
}
