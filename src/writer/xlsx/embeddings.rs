use std::io;

use super::XlsxError;
use crate::{
    helper::const_str::{
        OLE_OBJECT_NS,
        PACKAGE_NS,
    },
    structs::{
        Worksheet,
        WriterManager,
    },
};

/// Writes what the OLE objects of the sheet embed; returns, for each, the
/// type of the relationship to it and its name relative to the sheet.
pub(crate) fn write<W: io::Seek + io::Write>(
    worksheet: &Worksheet,
    writer_mng: &mut WriterManager<W>,
) -> Result<Vec<Option<(&'static str, String)>>, XlsxError> {
    let mut list = Vec::new();
    for ole_object in worksheet.ole_objects().ole_object() {
        let rel_type = if ole_object.is_bin() {
            Some(OLE_OBJECT_NS)
        } else if ole_object.is_package() {
            // A workbook, a document of Word, a presentation...
            Some(PACKAGE_NS)
        } else {
            None
        };
        let embedded = match (rel_type, ole_object.object_part()) {
            (Some(rel_type), Some(part)) => {
                let path = part.write(writer_mng)?;
                Some((rel_type, super::printer_settings::from_sheet(&path)))
            }
            _ => None,
        };
        list.push(embedded);
    }
    Ok(list)
}
