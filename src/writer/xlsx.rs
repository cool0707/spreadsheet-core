use std::{
    fs,
    fs::File,
    io,
    io::Read,
    path::Path,
};

use super::driver;
use crate::{
    XlsxError,
    helper::crypt::encrypt,
    structs::{
        Workbook,
        Worksheet,
        WriterManager,
    },
};

pub(crate) mod chart;
pub(crate) mod comment;
pub(crate) mod content_types;
pub(crate) mod doc_props_app;
pub(crate) mod doc_props_core;
pub(crate) mod doc_props_custom;
pub(crate) mod drawing;
pub(crate) mod embeddings;
pub(crate) mod jsa_project_bin;
pub(crate) mod media;
pub(crate) mod metadata;
pub(crate) mod person;
pub(crate) mod pivot_cache;
pub(crate) mod pivot_table;
pub(crate) mod printer_settings;
pub(crate) mod rels;
pub(crate) mod shared_strings;
pub(crate) mod styles;
pub(crate) mod table;
pub(crate) mod theme;
pub(crate) mod threaded_comment;
pub(crate) mod vba_project_bin;
pub(crate) mod vml_drawing;
pub(crate) mod workbook;
pub(crate) mod worksheet;

fn write_zip_to_writer<W: io::Write + io::Seek>(
    wb: &Workbook,
    writer: W,
    is_light: bool,
) -> Result<(), XlsxError> {
    let arv = zip::ZipWriter::new(writer);
    let mut writer_manager = WriterManager::new(arv);
    {
        writer_manager.set_is_light(is_light);

        // Add docProps
        doc_props_app::write(wb, &mut writer_manager)?;
        doc_props_core::write(wb, &mut writer_manager)?;
        doc_props_custom::write(wb, &mut writer_manager)?;
        vba_project_bin::write(wb, &mut writer_manager)?;
        jsa_project_bin::write(wb, &mut writer_manager)?;
        rels::write(wb, &mut writer_manager)?;
        theme::write(wb.theme(), &mut writer_manager)?;
        person::write(wb, &mut writer_manager)?;

        let shared_string_table = wb.shared_string_table();
        let mut stylesheet = wb.stylesheet().clone();
        // The cell metadata the written cells refer to. Sheets written as
        // they were read refer to the blocks of the file read.
        let has_raw_sheets = wb
            .sheet_collection_no_check()
            .iter()
            .any(|worksheet| !worksheet.is_deserialized());
        let mut cell_metadata = wb.cell_metadata().for_writing(has_raw_sheets);

        // The sheets written as they were read first (the names of their
        // parts are taken), then the others with the parts of their objects.
        for (index, worksheet) in wb.sheet_collection_no_check().iter().enumerate() {
            if !worksheet.is_deserialized() {
                worksheet
                    .raw_data_of_worksheet()
                    .write((index + 1).try_into().unwrap(), &mut writer_manager)?;
            }
        }
        for (index, worksheet) in wb.sheet_collection_no_check().iter().enumerate() {
            if worksheet.is_deserialized() {
                write_sheet(
                    wb,
                    index + 1,
                    worksheet,
                    &SheetWriting {
                        shared_string_table: &shared_string_table,
                        has_macros:          wb.has_macros(),
                    },
                    &mut stylesheet,
                    &mut cell_metadata,
                    &mut writer_manager,
                )?;
            }
        }

        // Finalize file list and add remaining components
        writer_manager.file_list_sort();
        shared_strings::write(&shared_string_table, &mut writer_manager)?;
        styles::write(&stylesheet, &mut writer_manager)?;
        // The rich values, when cells still refer to them.
        let has_rich_data = cell_metadata.has_values() && !wb.rich_data().is_empty();
        if has_rich_data {
            wb.rich_data().write(&mut writer_manager)?;
        }
        let has_cell_metadata = metadata::write(&cell_metadata, &mut writer_manager)?;
        // The calculation chain read, of the cells that still have formulas.
        let calc_chain = match wb.calc_chain().xml(wb) {
            Some(xml) => {
                writer_manager.add_bin(crate::helper::const_str::PKG_CALC_CHAIN, &xml)?;
                true
            }
            None => false,
        };
        let parts = workbook::WorkbookParts {
            shared_strings: shared_string_table.read().unwrap().has_value(),
            cell_metadata: has_cell_metadata,
            rich_data: has_rich_data,
            calc_chain,
        };
        workbook::write(wb, parts, &mut writer_manager)?;
        content_types::write(wb, &mut writer_manager)?;
    }

    writer_manager.finish()?;
    Ok(())
}

/// What the sheets of a workbook are written with.
pub(crate) struct SheetWriting<'a> {
    pub(crate) shared_string_table: &'a std::sync::RwLock<crate::structs::SharedStringTable>,
    pub(crate) has_macros:          bool,
}

/// Writes the sheet `worksheet` (its number `worksheet_no`, from 1): the
/// parts of its objects (its charts, drawing, VML drawing, notes, embedded
/// objects, pictures, printer settings, tables and pivot tables), then the
/// sheet and its relationships.
pub(crate) fn write_sheet<W: io::Write + io::Seek>(
    wb: &Workbook,
    worksheet_no: usize,
    worksheet: &Worksheet,
    writing: &SheetWriting<'_>,
    stylesheet: &mut crate::structs::Stylesheet,
    cell_metadata: &mut crate::structs::CellMetadata,
    writer_manager: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    let parts = write_sheet_objects(wb, worksheet, writer_manager)?;
    worksheet::write(
        worksheet_no.try_into().unwrap(),
        worksheet,
        writing,
        stylesheet,
        cell_metadata,
        &parts,
        writer_manager,
    )
}

/// Writes the parts of the objects of the sheet `worksheet`; returns their
/// names relative to the sheet.
fn write_sheet_objects<W: io::Write + io::Seek>(
    wb: &Workbook,
    worksheet: &Worksheet,
    writer_manager: &mut WriterManager<W>,
) -> Result<worksheet::SheetParts, XlsxError> {
    let some = |no: String, path: &dyn Fn(&str) -> String| (!no.is_empty()).then(|| path(&no));

    // The charts, and the drawing that refers to them.
    let charts = worksheet
        .worksheet_drawing()
        .charts_to_write()
        .map(|chart| {
            chart::write(chart.chart_space(), wb, writer_manager)
                .map(|no| format!("../charts/chart{no}.xml"))
        })
        .collect::<Result<Vec<_>, XlsxError>>()?;
    let drawing = some(drawing::write(worksheet, charts, writer_manager)?, &|no| {
        format!("../drawings/drawing{no}.xml")
    });
    let vml_drawing = some(vml_drawing::write(worksheet, writer_manager)?, &|no| {
        format!("../drawings/vmlDrawing{no}.vml")
    });
    let comments = some(comment::write(worksheet, writer_manager)?, &|no| {
        format!("../comments{no}.xml")
    });
    let threaded_comments = some(threaded_comment::write(worksheet, writer_manager)?, &|no| {
        format!("../threadedComments/threadedComment{no}.xml")
    });
    let ole_objects = embeddings::write(worksheet, writer_manager)?;
    media::write(worksheet, writer_manager)?;
    let printer_settings = match worksheet.page_setup().object_data() {
        Some(_) => some(printer_settings::write(worksheet, writer_manager)?, &|no| {
            format!("../printerSettings/printerSettings{no}.bin")
        }),
        None => None,
    };
    let tables = table::write(worksheet, writer_manager)?
        .into_iter()
        .map(|no| format!("../tables/table{no}.xml"))
        .collect();
    let pivot_tables = pivot_table::write(worksheet, writer_manager)?
        .into_iter()
        .map(|no| format!("../pivotTables/pivotTable{no}.xml"))
        .collect();
    // The caches of the pivot tables (the workbook's relationships go to
    // them; not when only the drawings are written).
    if !writer_manager.drawings_only() {
        pivot_cache::write(worksheet, writer_manager)?;
    }
    Ok(worksheet::SheetParts {
        drawing,
        vml_drawing,
        comments,
        threaded_comments,
        printer_settings,
        ole_objects,
        tables,
        pivot_tables,
    })
}

/// The parts the drawings of the sheets `sheets` (indexes) are read from, as
/// a workbook file (zip) of them: the workbook and its relationships, the
/// theme, those sheets without their rows and cells (their `controls`,
/// `oleObjects`, `legacyDrawing`, ...) and the parts of their objects
/// (drawings, charts, VML drawings, pictures, controls). The objects as the
/// model has them now, written as [`write_writer`] writes them; quicker for
/// it, as no cell is written.
///
/// # Errors
///
/// As [`write_writer`].
///
/// # Panics
///
/// With more sheets than `i32` counts.
pub fn write_drawing_parts(wb: &Workbook, sheets: &[usize]) -> Result<Vec<u8>, XlsxError> {
    let mut cursor = io::Cursor::new(Vec::new());
    let mut writer_manager = WriterManager::new(zip::ZipWriter::new(&mut cursor));
    writer_manager.set_is_light(true);
    writer_manager.set_drawings_only(true);
    theme::write(wb.theme(), &mut writer_manager)?;
    let shared_string_table = wb.shared_string_table();
    let mut stylesheet = wb.stylesheet().clone();
    let mut cell_metadata = wb.cell_metadata().for_writing(true);
    for (index, worksheet) in wb.sheet_collection_no_check().iter().enumerate() {
        if !sheets.contains(&index) {
            continue;
        }
        let worksheet_no = index + 1;
        if worksheet.is_deserialized() {
            write_sheet(
                wb,
                worksheet_no,
                worksheet,
                &SheetWriting {
                    shared_string_table: &shared_string_table,
                    has_macros:          wb.has_macros(),
                },
                &mut stylesheet,
                &mut cell_metadata,
                &mut writer_manager,
            )?;
        } else {
            worksheet
                .raw_data_of_worksheet()
                .write(worksheet_no.try_into().unwrap(), &mut writer_manager)?;
        }
    }
    workbook::write(wb, workbook::WorkbookParts::default(), &mut writer_manager)?;
    writer_manager.finish()?;
    Ok(cursor.into_inner())
}

fn make_buffer(wb: &Workbook, is_light: bool) -> Result<Vec<u8>, XlsxError> {
    let mut cursor = io::Cursor::new(Vec::new());
    write_zip_to_writer(wb, &mut cursor, is_light)?;
    Ok(cursor.into_inner())
}

/// write spreadsheet file to arbitrary writer.
/// # Arguments
/// * `wb` - Workbook structs object.
/// * `writer` - writer to write to.
/// # Return value
/// * `Result` - OK is void. Err is error message.
#[inline]
pub fn write_writer<W: io::Write>(wb: &Workbook, mut writer: W) -> Result<(), XlsxError> {
    let buffer = make_buffer(wb, false)?;
    writer.write_all(&buffer)?;
    Ok(())
}

/// write spreadsheet file to arbitrary writer.
/// # Arguments
/// * `wb` - Workbook structs object.
/// * `writer` - writer to write to.
/// # Return value
/// * `Result` - OK is void. Err is error message.
#[inline]
pub fn write_writer_light<W: io::Write>(wb: &Workbook, mut writer: W) -> Result<(), XlsxError> {
    let buffer = make_buffer(wb, true)?;
    writer.write_all(&buffer)?;
    Ok(())
}

/// write spreadsheet file.
/// # Arguments
/// * `wb` - Workbook structs object.
/// * `path` - file path to save.
/// # Return value
/// * `Result` - OK is void. Err is error message.
/// # Examples
/// ```
/// let mut book = umya_spreadsheet::new_file();
/// let path = std::path::Path::new("./tests/result_files/zzz.xlsx");
/// let _unused = umya_spreadsheet::writer::xlsx::write(&book, path);
/// ```
pub fn write<P: AsRef<Path>>(wb: &Workbook, path: P) -> Result<(), XlsxError> {
    // Fix #328, add default extension
    let extension = match path.as_ref().extension() {
        Some(ext) => ext.to_str().unwrap_or("xlsx"),
        None => "xlsx",
    };
    let path_tmp = path
        .as_ref()
        .with_extension(format!("{}{}", extension, "tmp"));
    if let Err(v) = write_zip_to_writer(wb, io::BufWriter::new(File::create(&path_tmp)?), false) {
        fs::remove_file(path_tmp)?;
        return Err(v);
    }
    fs::rename(path_tmp, path)?;
    Ok(())
}

/// write spreadsheet file.
/// # Arguments
/// * `wb` - Workbook structs object.
/// * `path` - file path to save.
/// # Return value
/// * `Result` - OK is void. Err is error message.
/// # Examples
/// ```
/// let mut book = umya_spreadsheet::new_file();
/// let path = std::path::Path::new("./tests/result_files/zzz.xlsx");
/// let _unused = umya_spreadsheet::writer::xlsx::write_light(&book, path);
/// ```
pub fn write_light<P: AsRef<Path>>(wb: &Workbook, path: P) -> Result<(), XlsxError> {
    let extension = path.as_ref().extension().unwrap().to_str().unwrap();
    let path_tmp = path
        .as_ref()
        .with_extension(format!("{}{}", extension, "tmp"));
    if let Err(v) = write_zip_to_writer(wb, io::BufWriter::new(File::create(&path_tmp)?), true) {
        fs::remove_file(path_tmp)?;
        return Err(v);
    }
    fs::rename(path_tmp, path)?;
    Ok(())
}

/// write spreadsheet file with password.
/// # Arguments
/// * `wb` - Workbook structs object.
/// * `path` - file path to save.
/// * `password` - password.
/// # Return value
/// * `Result` - OK is void. Err is error message.
/// # Examples
/// ```
/// let mut book = umya_spreadsheet::new_file();
/// let path = std::path::Path::new("./tests/result_files/zzz_password.xlsx");
/// let _unused = umya_spreadsheet::writer::xlsx::write_with_password(&book, path, "password");
/// ```
pub fn write_with_password<P: AsRef<Path>>(
    wb: &Workbook,
    path: P,
    password: &str,
) -> Result<(), XlsxError> {
    let extension = path.as_ref().extension().unwrap().to_str().unwrap();
    let path_tmp = path
        .as_ref()
        .with_extension(format!("{}{}", extension, "tmp"));
    let buffer = match make_buffer(wb, false) {
        Ok(v) => v,
        Err(v) => {
            fs::remove_file(path_tmp)?;
            return Err(v);
        }
    };

    // set password
    encrypt(&path_tmp, &buffer, password);

    fs::rename(path_tmp, path)?;
    Ok(())
}

/// write spreadsheet file with password.
/// # Arguments
/// * `wb` - Workbook structs object.
/// * `path` - file path to save.
/// * `password` - password.
/// # Return value
/// * `Result` - OK is void. Err is error message.
/// # Examples
/// ```
/// let mut book = umya_spreadsheet::new_file();
/// let path = std::path::Path::new("./tests/result_files/zzz_password.xlsx");
/// let _unused =
///     umya_spreadsheet::writer::xlsx::write_with_password_light(&book, path, "password");
/// ```
pub fn write_with_password_light<P: AsRef<Path>>(
    wb: &Workbook,
    path: P,
    password: &str,
) -> Result<(), XlsxError> {
    let extension = path.as_ref().extension().unwrap().to_str().unwrap();
    let path_tmp = path
        .as_ref()
        .with_extension(format!("{}{}", extension, "tmp"));
    let buffer = match make_buffer(wb, true) {
        Ok(v) => v,
        Err(v) => {
            fs::remove_file(path_tmp)?;
            return Err(v);
        }
    };

    // set password
    encrypt(&path_tmp, &buffer, password);

    fs::rename(path_tmp, path)?;
    Ok(())
}

/// write spreadsheet file with password.
/// # Arguments
/// * `from_path` - file path from readfile.
/// * `to_path` - file path to save.
/// * `password` - password.
/// # Return value
/// * `Result` - OK is void. Err is error message.
/// # Examples
/// ```
/// let from_path = std::path::Path::new("./tests/test_files/aaa.xlsx");
/// let to_path = std::path::Path::new("./tests/result_files/zzz_password2.xlsx");
/// let _unused = umya_spreadsheet::writer::xlsx::set_password(&from_path, &to_path, "password");
/// ```
pub fn set_password<P: AsRef<Path>>(
    from_path: P,
    to_path: P,
    password: &str,
) -> Result<(), XlsxError> {
    let mut file = File::open(from_path).unwrap();
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer).unwrap();

    // set password
    encrypt(&to_path, &buffer, password);

    Ok(())
}
