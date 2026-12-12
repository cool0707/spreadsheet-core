use std::io;

use quick_xml::{
    Reader,
    events::Event,
};

use super::XlsxError;
use crate::{
    helper::const_str::PKG_SHARED_STRINGS,
    structs::SharedStringTable,
    xml_read_loop,
};

pub(crate) fn read<R: io::Read + io::Seek>(
    arv: &mut zip::ZipArchive<R>,
) -> Result<SharedStringTable, XlsxError> {
    let mut table = SharedStringTable::default();
    let r = io::BufReader::new(match super::driver::zip_by_name(arv, PKG_SHARED_STRINGS) {
        Ok(v) => v,
        Err(zip::result::ZipError::FileNotFound) => {
            return Ok(table);
        }
        Err(e) => {
            return Err(e.into());
        }
    });
    let mut reader = Reader::from_reader(r);
    reader.config_mut().trim_text(false);

    xml_read_loop!(
        reader,
        Event::Start(ref e) => {
            if e.name().into_inner() == b"sst" {
                table.set_attributes(&mut reader, e);
            }
        },
        Event::Eof => break,
    );

    Ok(table)
}
