use std::io;

use super::XlsxError;
use crate::structs::{
    Worksheet,
    WriterManager,
};

/// Writes the settings of the printer of the sheet; returns their name.
pub(crate) fn write<W: io::Seek + io::Write>(
    worksheet: &Worksheet,
    writer_mng: &mut WriterManager<W>,
) -> Result<String, XlsxError> {
    let part = worksheet.page_setup().object_part().unwrap();
    Ok(from_sheet(&part.write(writer_mng)?))
}

/// The name of the part `path` as the relationships of a sheet give it
/// (`../printerSettings/printerSettings1.bin`).
pub(crate) fn from_sheet(path: &str) -> String {
    match path.strip_prefix("xl/") {
        Some(rest) => format!("../{rest}"),
        None => format!("/{path}"),
    }
}
