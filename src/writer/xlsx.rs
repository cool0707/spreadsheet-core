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

pub(crate) mod chartsheet;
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
pub(crate) mod pivot;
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

/// Writes a workbook as a package: the one sequence its parts are written
/// in.
fn write_package<W: io::Write + io::Seek>(
    wb: &Workbook,
    writer: W,
    is_light: bool,
) -> Result<(), XlsxError> {
    if wb.cells_left_out() {
        return Err(XlsxError::CellsLeftOut);
    }
    let mut writer_manager = WriterManager::new(zip::ZipWriter::new(writer));
    writer_manager.set_is_light(is_light);

    doc_props_app::write(wb, &mut writer_manager)?;
    doc_props_core::write(wb, &mut writer_manager)?;
    doc_props_custom::write(wb, &mut writer_manager)?;
    vba_project_bin::write(wb, &mut writer_manager)?;
    jsa_project_bin::write(wb, &mut writer_manager)?;
    rels::write(wb, &mut writer_manager)?;
    theme::write(wb.theme(), &mut writer_manager)?;
    person::write(wb, &mut writer_manager)?;

    let mut shared_string_table = crate::structs::SharedStrings::default();
    let mut stylesheet = wb.stylesheet().clone();
    // The cell metadata the written cells refer to.
    let mut cell_metadata = wb.cell_metadata().for_writing();
    let font = wb.font_metrics();
    // The pivot caches, which the pivot tables of the sheets refer to.
    let pivot_caches = pivot::write_caches(wb, &mut writer_manager)?;
    for (index, worksheet) in wb.sheet_collection().iter().enumerate() {
        write_sheet(
            index + 1,
            worksheet,
            SheetWriting {
                shared_string_table: &mut shared_string_table,
                has_macros: wb.has_macros(),
                font,
                pivot_caches: &pivot_caches,
            },
            &mut stylesheet,
            &mut cell_metadata,
            &mut writer_manager,
        )?;
    }
    writer_manager.set_sheets_written();

    let mut parts = workbook::WorkbookParts::default();
    writer_manager.file_list_sort();
    shared_strings::write(&shared_string_table, &mut writer_manager)?;
    parts.shared_strings = shared_string_table.has_value();
    styles::write(&stylesheet, &mut writer_manager)?;
    // The rich values, when cells still refer to them.
    parts.rich_data = cell_metadata.has_values() && !wb.rich_data().is_empty();
    if parts.rich_data {
        wb.rich_data().write(&mut writer_manager)?;
    }
    parts.cell_metadata = metadata::write(&cell_metadata, &mut writer_manager)?;
    // The calculation chain read, of the cells that still have formulas.
    if let Some(xml) = wb.calc_chain().xml(wb) {
        writer_manager.add_bin_part(
            crate::helper::const_str::PKG_CALC_CHAIN,
            crate::helper::const_str::CALC_CHAIN_TYPE,
            &xml,
        )?;
        parts.calc_chain = true;
    }
    workbook::write(wb, parts, &pivot_caches, &mut writer_manager)?;
    content_types::write(wb, &mut writer_manager)?;

    writer_manager.finish()?;
    Ok(())
}

/// What the sheets of a workbook are written with.
pub(crate) struct SheetWriting<'a> {
    pub(crate) shared_string_table: &'a mut crate::structs::SharedStrings,
    pub(crate) has_macros:          bool,
    /// The sizes of the font the workbook is shown in
    /// ([`Workbook::font_metrics`](crate::structs::Workbook::font_metrics)):
    /// for the default height of the rows and width of the columns.
    pub(crate) font:                crate::metrics::FontMetrics,
    /// The pivot caches written ([`pivot::write_caches`]).
    pub(crate) pivot_caches:        &'a [(u32, String)],
}

/// Writes the sheet `worksheet` (its number `worksheet_no`, from 1): the
/// parts of its objects (its charts, drawing, VML drawing, notes, embedded
/// objects, pictures, printer settings, tables and pivot tables), then the
/// sheet and its relationships.
pub(crate) fn write_sheet<W: io::Write + io::Seek>(
    worksheet_no: usize,
    worksheet: &Worksheet,
    writing: SheetWriting<'_>,
    stylesheet: &mut crate::structs::Stylesheet,
    cell_metadata: &mut crate::structs::CellMetadata,
    writer_manager: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    let parts = write_sheet_objects(worksheet, writing.pivot_caches, writer_manager)?;
    if worksheet.is_chart_sheet() {
        return chartsheet::write(
            worksheet_no,
            worksheet,
            writing.has_macros,
            &parts,
            writer_manager,
        );
    }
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
    worksheet: &Worksheet,
    pivot_caches: &[(u32, String)],
    writer_manager: &mut WriterManager<W>,
) -> Result<worksheet::SheetParts, XlsxError> {
    let some = |no: String, path: &dyn Fn(&str) -> String| (!no.is_empty()).then(|| path(&no));

    let drawing = some(drawing::write(worksheet, writer_manager)?, &|no| {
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
    let printer_settings = match worksheet.page_setup().object_part() {
        Some(_) => Some(printer_settings::write(worksheet, writer_manager)?),
        None => None,
    };
    let tables = table::write(worksheet, writer_manager)?
        .into_iter()
        .map(|no| format!("../tables/table{no}.xml"))
        .collect();
    let pivot_tables = pivot::write_tables(worksheet, pivot_caches, writer_manager)?;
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

fn make_buffer(wb: &Workbook, is_light: bool) -> Result<Vec<u8>, XlsxError> {
    let mut cursor = io::Cursor::new(Vec::new());
    write_package(wb, &mut cursor, is_light)?;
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
    if let Err(v) = write_package(wb, io::BufWriter::new(File::create(&path_tmp)?), false) {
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
    if let Err(v) = write_package(wb, io::BufWriter::new(File::create(&path_tmp)?), true) {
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
