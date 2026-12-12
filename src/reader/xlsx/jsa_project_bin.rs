use std::{
    io,
    io::Read,
};

use super::XlsxError;
use crate::{
    helper::const_str::PKG_JSA_PROJECT,
    structs::Workbook,
};

pub(crate) fn read(
    store: &crate::structs::PartStore<'_>,
    wb: &mut Workbook,
) -> Result<(), XlsxError> {
    let mut r = io::BufReader::new(match store.part_reader(PKG_JSA_PROJECT) {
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

    wb.set_jsa_macros_code(buf);

    Ok(())
}
