use std::{
    fs::File,
    io,
    path::Path,
};

use super::driver;
use crate::{
    XlsxError,
    helper::const_str::{
        COMMENTS_NS,
        DRAWINGS_NS,
        PERSION_NS,
        SHEET_METADATA_NS,
        TABLE_NS,
        THEME_NS,
        THREADED_COMMENT_NS,
        VML_DRAWING_NS,
    },
    structs::{
        CellMetadata,
        PartStore,
        RichData,
        SharedStringTable,
        Stylesheet,
        Workbook,
        Worksheet,
        drawing::Theme,
        raw::RawWorksheet,
    },
};

pub(crate) mod chart;
pub(crate) mod comment;
mod content_types;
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
mod workbook_rels;
pub(crate) mod worksheet;
mod worksheet_namespace;

/// Reads a workbook from a reader.
///
/// # Errors
///
/// When the package or a part the model reads cannot be read.
pub fn read_reader<R: io::Read + io::Seek>(reader: R) -> Result<Workbook, XlsxError> {
    let mut arv = zip::read::ZipArchive::new(reader)?;

    let mut book = workbook::read(&mut arv)?;
    doc_props_app::read(&mut arv, &mut book)?;
    doc_props_core::read(&mut arv, &mut book)?;
    doc_props_custom::read(&mut arv, &mut book)?;
    vba_project_bin::read(&mut arv, &mut book)?;
    jsa_project_bin::read(&mut arv, &mut book)?;
    content_types::read(&mut arv, &mut book)?;
    let workbook_rel = workbook_rels::read(&mut arv)?;

    book.set_theme(Theme::default_value());
    for (_, type_value, rel_target) in &workbook_rel {
        if type_value == THEME_NS {
            let theme = theme::read(&mut arv, rel_target)?;
            book.set_theme(theme);
        }
    }

    // What the `cm` (dynamic array formulas) and the `vm` (rich values) of
    // the cells mean.
    for (_, type_value, rel_target) in &workbook_rel {
        if type_value == SHEET_METADATA_NS {
            if let Ok(file) = driver::zip_by_name(&mut arv, &format!("xl/{rel_target}")) {
                book.set_cell_metadata(CellMetadata::read(io::BufReader::new(file)));
            }
        }
    }

    // The calculation chain.
    for (_, type_value, rel_target) in &workbook_rel {
        if type_value == crate::helper::const_str::CALC_CHAIN_NS {
            let path = driver::join_paths("xl", rel_target);
            if let Ok(mut file) = driver::zip_by_name(&mut arv, &path) {
                let mut data = Vec::new();
                if io::Read::read_to_end(&mut file, &mut data).is_ok() {
                    book.set_calc_chain(crate::structs::CalcChain::read(&data));
                }
            }
        }
    }

    // The authors of the threaded comments.
    for (_, type_value, rel_target) in &workbook_rel {
        if type_value == PERSION_NS {
            let path = driver::join_paths("xl", rel_target);
            if let Ok(mut file) = driver::zip_by_name(&mut arv, &path) {
                let mut data = Vec::new();
                if io::Read::read_to_end(&mut file, &mut data).is_ok() {
                    *book.persons_mut() =
                        crate::structs::office2019::person::Person::read_list(&data);
                }
            }
        }
    }

    // What the `vm` of the cells refers to (pictures placed in cells).
    book.set_rich_data(RichData::read(&mut arv, &workbook_rel));

    // What the charts of the drawings are made of (and the other parts kept
    // as they were read).
    let store = PartStore::read(&mut arv);
    for (id, rel_type, target) in &workbook_rel {
        if crate::structs::KeptRelationships::is_kept_type(rel_type) {
            let path = driver::join_paths("xl", target);
            book.kept_relationships_mut()
                .add(&store, id, rel_type, &path);
        }
    }
    if let Some(rels) = crate::structs::read_part(&mut arv, "_rels/.rels") {
        for rel in crate::structs::read_relationships(&rels) {
            if !rel.external && crate::structs::is_package_kept_type(&rel.rel_type) {
                let path = crate::structs::join_part("", &rel.target);
                book.package_relationships_mut()
                    .add(&store, &rel.id, &rel.rel_type, &path);
            }
        }
    }
    shared_strings::read(&mut arv, &mut book)?;
    styles::read(&mut arv, &mut book)?;

    let shared_strings = book.shared_string_table();
    let shared_strings = &*shared_strings.read().unwrap();
    let stylesheet = book.stylesheet().clone();
    let cell_metadata = book.cell_metadata().clone();
    for sheet in book.sheet_collection_mut() {
        for (rel_id, _, rel_target) in &workbook_rel {
            if sheet.r_id() != rel_id {
                continue;
            }
            let mut raw_worksheet = RawWorksheet::default();
            raw_worksheet.read(&mut arv, rel_target);
            read_sheet(
                sheet,
                &raw_worksheet,
                shared_strings,
                &stylesheet,
                &cell_metadata,
                &store,
            )?;
        }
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

/// A sheet and the parts it refers to: its drawing, comments, tables,
/// controls, and the parts kept as they were read.
fn read_sheet(
    worksheet: &mut Worksheet,
    raw_data_of_worksheet: &RawWorksheet,
    shared_string_table: &SharedStringTable,
    stylesheet: &Stylesheet,
    cell_metadata: &CellMetadata,
    chart_parts: &PartStore,
) -> Result<(), XlsxError> {
    worksheet::read(
        worksheet,
        raw_data_of_worksheet,
        shared_string_table,
        stylesheet,
    )?;
    if !cell_metadata.is_empty() {
        for cell in worksheet.cells_crate_mut().collection_mut() {
            cell.resolve_cell_metadata(cell_metadata);
        }
    }

    let Some(v) = raw_data_of_worksheet.worksheet_relationships() else {
        return Ok(());
    };
    for relationship in v.relationship_list() {
        match relationship.get_type() {
            // drawing, chart
            DRAWINGS_NS => {
                drawing::read(
                    worksheet,
                    relationship.raw_file(),
                    raw_data_of_worksheet.drawing_relationships(),
                    chart_parts,
                );
            }
            // comment
            COMMENTS_NS => {
                comment::read(worksheet, relationship.raw_file());
            }
            // threaded_comment
            THREADED_COMMENT_NS => {
                threaded_comment::read(worksheet, relationship.raw_file());
            }
            // table
            TABLE_NS => {
                table::read(worksheet, relationship.raw_file())?;
                // The query table of a table of external data.
                let sheet_path = raw_data_of_worksheet.worksheet_file().file_target();
                let dir = sheet_path.rsplit_once('/').map_or("", |(d, _)| d);
                let path = driver::join_paths(dir, relationship.target());
                let kept = chart_parts.kept_relationships_of(&path);
                if let Some(table) = worksheet.tables_mut().last_mut() {
                    for (id, rel_type, target) in kept {
                        table.kept_relationships_mut().add(
                            chart_parts,
                            &id,
                            &rel_type,
                            &target,
                        );
                    }
                }
            }
            // The part of a control of the sheet's `controls`.
            rel_type
                if (rel_type.ends_with("/ctrlProp") || rel_type.ends_with("/control"))
                    && !worksheet.sheet_controls().is_empty()
                    && {
                        let sheet_path = raw_data_of_worksheet.worksheet_file().file_target();
                        let dir = sheet_path.rsplit_once('/').map_or("", |(d, _)| d);
                        let path = driver::join_paths(dir, relationship.target());
                        chart_parts.part(&path).is_some_and(|part| {
                            worksheet.sheet_controls_mut().attach(
                                relationship.id(),
                                rel_type,
                                part,
                            )
                        })
                    } => {}
            rel_type
                if crate::structs::KeptRelationships::is_kept_type(rel_type)
                    // The picture of an ActiveX control (its controlPr),
                    // what the elements kept as read refer to.
                    || (crate::structs::is_sheet_kept_target(rel_type)
                        && worksheet.refers_to_kept(relationship.id())) =>
            {
                let sheet_path = raw_data_of_worksheet.worksheet_file().file_target();
                let dir = sheet_path.rsplit_once('/').map_or("", |(d, _)| d);
                let path = driver::join_paths(dir, relationship.target());
                worksheet.kept_relationships_mut().add(
                    chart_parts,
                    relationship.id(),
                    rel_type,
                    &path,
                );
            }
            _ => {}
        }
    }
    for relationship in v.relationship_list() {
        // vmlDrawing (not that of the headers and footers, kept as read)
        if relationship.get_type() == VML_DRAWING_NS
            && !worksheet.refers_to_kept(relationship.id())
        {
            vml_drawing::read(
                worksheet,
                relationship.raw_file(),
                raw_data_of_worksheet.vml_drawing_relationships(),
            );
        }
    }
    Ok(())
}
