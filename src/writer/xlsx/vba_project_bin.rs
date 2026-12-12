use std::io;

use super::XlsxError;
use crate::{
    helper::const_str::PKG_VBA_PROJECT,
    structs::{
        Workbook,
        WriterManager,
    },
};

use crate::writer::relationships::PartRelationships;

pub(crate) fn write<W: io::Seek + io::Write>(
    wb: &Workbook,
    writer_mng: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    if !wb.has_macros() {
        return Ok(());
    }
    let writer = wb.macros_code().unwrap();
    writer_mng.add_bin_part(PKG_VBA_PROJECT, crate::helper::const_str::VBA_TYPE, writer)?;
    // The signatures of the project as it was read.
    if wb.vba_signatures().is_empty() {
        return Ok(());
    }
    let mut rels = PartRelationships::new();
    for (rel_type, part) in wb.vba_signatures() {
        let path = part.write(writer_mng)?;
        rels.add(rel_type, path.strip_prefix("xl/").unwrap_or(&path));
    }
    rels.write("xl/_rels/vbaProject.bin.rels", writer_mng)
}
