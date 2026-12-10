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
pub(crate) mod drawing_rels;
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
pub(crate) mod vml_drawing_rels;
pub(crate) mod workbook;
pub(crate) mod workbook_rels;
pub(crate) mod worksheet;
pub(crate) mod worksheet_rels;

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

        // Process each worksheet
        wb.sheet_collection_no_check()
            .iter()
            .enumerate()
            .try_for_each(|(index, worksheet)| {
                let worksheet_no = index + 1;
                if worksheet.is_deserialized() {
                    worksheet::write(
                        worksheet_no.try_into().unwrap(),
                        worksheet,
                        &shared_string_table,
                        &mut stylesheet,
                        &mut cell_metadata,
                        wb.has_macros(),
                        &mut writer_manager,
                    )
                } else {
                    worksheet
                        .raw_data_of_worksheet()
                        .write(worksheet_no.try_into().unwrap(), &mut writer_manager)
                }
            })?;

        // Process objects associated with worksheets
        wb.sheet_collection_no_check()
            .iter()
            .enumerate()
            .try_for_each(|(index, worksheet)| {
                if !worksheet.is_deserialized() {
                    return Ok(());
                }
                write_sheet_objects(wb, index + 1, worksheet, &mut writer_manager)
            })?;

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
        workbook::write(wb, &mut writer_manager)?;

        let has_shared_string_table = shared_string_table.read().unwrap().has_value();
        workbook_rels::write(
            wb,
            has_shared_string_table,
            has_cell_metadata,
            has_rich_data,
            &mut writer_manager,
        )?;
        content_types::write(wb, &mut writer_manager)?;
    }

    writer_manager.finish()?;
    Ok(())
}

/// The parts of the objects of the sheet `worksheet` (its number
/// `worksheet_no`, from 1): its charts, drawing, VML drawing, notes,
/// embedded objects, pictures, printer settings, tables and pivot tables,
/// and its relationships.
fn write_sheet_objects<W: io::Write + io::Seek>(
    wb: &Workbook,
    worksheet_no: usize,
    worksheet: &Worksheet,
    writer_manager: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    // Add charts
    let chart_no_list: Result<Vec<String>, XlsxError> = worksheet
        .worksheet_drawing()
        .charts_to_write()
        .map(|chart| chart::write(chart.chart_space(), wb, writer_manager))
        .collect();

    let chart_no_list = chart_no_list?;

    // Add drawing and its relationships
    let (drawing_no, rel_list) = drawing::write(worksheet, writer_manager)?;
    drawing_rels::write(
        worksheet,
        &drawing_no,
        &chart_no_list,
        &rel_list,
        writer_manager,
    )?;

    // Add vml drawing and its relationships
    let (vml_drawing_no, rel_list) = vml_drawing::write(worksheet, writer_manager)?;
    vml_drawing_rels::write(worksheet, &vml_drawing_no, &rel_list, writer_manager)?;

    // Add comments
    let comment_no = comment::write(worksheet, writer_manager)?;

    // Add threaded_comment
    let threaded_comment_no = threaded_comment::write(worksheet, writer_manager)?;

    // Add ole_object and excel
    let (ole_object_no_list, excel_no_list) = embeddings::write(worksheet, writer_manager)?;

    // Add Media
    media::write(worksheet, writer_manager)?;

    // Add printer settings
    let printer_settings_no = worksheet
        .page_setup()
        .object_data()
        .map_or_else(String::new, |_| {
            printer_settings::write(worksheet, writer_manager).unwrap_or_default()
        });

    // Add tables
    let table_no_list = table::write(worksheet, writer_manager)?;

    // Add pivot tables and caches
    let pivot_table_no_list = pivot_table::write(worksheet, writer_manager)?;
    // (Not when only the drawings are written: the workbook refers to
    // them, no sheet.)
    let pivot_cache_no_list = if writer_manager.drawings_only() {
        Vec::new()
    } else {
        pivot_cache::write(worksheet, writer_manager)?
    };

    // Add worksheet relationships
    worksheet_rels::write(
        worksheet,
        &worksheet_no.to_string(),
        &drawing_no,
        &vml_drawing_no,
        &comment_no,
        &threaded_comment_no,
        &ole_object_no_list,
        &excel_no_list,
        &printer_settings_no,
        &table_no_list,
        &pivot_table_no_list,
        &pivot_cache_no_list,
        writer_manager,
    )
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
            worksheet::write(
                worksheet_no.try_into().unwrap(),
                worksheet,
                &shared_string_table,
                &mut stylesheet,
                &mut cell_metadata,
                wb.has_macros(),
                &mut writer_manager,
            )?;
            write_sheet_objects(wb, worksheet_no, worksheet, &mut writer_manager)?;
        } else {
            worksheet
                .raw_data_of_worksheet()
                .write(worksheet_no.try_into().unwrap(), &mut writer_manager)?;
        }
    }
    workbook::write(wb, &mut writer_manager)?;
    workbook_rels::write(wb, false, false, false, &mut writer_manager)?;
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
