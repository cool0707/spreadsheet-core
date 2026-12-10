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
        let embedded = if ole_object.is_bin() {
            let data = ole_object.object_data().unwrap();
            let file_no = writer_mng.add_file_at_ole_object(data)?;
            Some((OLE_OBJECT_NS, format!("oleObject{file_no}.bin")))
        } else if ole_object.is_xlsx() {
            let data = ole_object.object_data().unwrap();
            let file_no = writer_mng.add_file_at_excel(data)?;
            Some((
                PACKAGE_NS,
                format!("Microsoft_Excel_Worksheet{file_no}.xlsx"),
            ))
        } else if ole_object.is_package() {
            // A document of Word, a presentation, a workbook with macros...
            let data = ole_object.object_data().unwrap_or_default();
            let name = writer_mng.add_file_at_package(data, ole_object.object_extension())?;
            Some((PACKAGE_NS, name))
        } else {
            None
        };
        list.push(embedded.map(|(rel_type, name)| (rel_type, format!("../embeddings/{name}"))));
    }
    Ok(list)
}
