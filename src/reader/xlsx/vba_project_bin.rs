use std::{
    io,
    io::Read,
};

use super::XlsxError;
use crate::{
    helper::const_str::PKG_VBA_PROJECT,
    structs::Workbook,
};

pub(crate) fn read(
    store: &crate::structs::PartStore<'_>,
    wb: &mut Workbook,
) -> Result<(), XlsxError> {
    let mut r = io::BufReader::new(match store.part_reader(PKG_VBA_PROJECT) {
        Ok(v) => v,
        Err(zip::result::ZipError::FileNotFound) => {
            return Ok(());
        }
        Err(e) => {
            return Err(e.into());
        }
    });
    let mut buf = Vec::new();
    r.read_to_end(&mut buf)?;
    drop(r);

    wb.set_macros_code(buf);

    // Its signatures (vbaProjectSignature.bin, ...Agile.bin, ...V3.bin).
    let rels = store.relationships(PKG_VBA_PROJECT);
    let signatures = rels
        .iter()
        .filter(|rel| !rel.external && rel.rel_type.contains("vbaProjectSignature"))
        .filter_map(|rel| Some((rel.rel_type.clone(), store.part(&rels.path(rel))?)))
        .collect();
    wb.set_vba_signatures(signatures);

    Ok(())
}
