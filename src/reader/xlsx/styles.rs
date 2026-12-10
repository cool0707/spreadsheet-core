use std::io;

use quick_xml::{
    Reader,
    events::Event,
};

use super::XlsxError;
use crate::{
    helper::const_str::PKG_STYLES,
    structs::{
        Stylesheet,
        Workbook,
    },
    xml_read_loop,
};

pub fn read<R: io::Read + io::Seek>(
    arv: &mut zip::ZipArchive<R>,
    wb: &mut Workbook,
) -> Result<(), XlsxError> {
    let mut data = Vec::new();
    match super::driver::zip_by_name(arv, PKG_STYLES) {
        Ok(mut v) => {
            io::Read::read_to_end(&mut v, &mut data)?;
        }
        Err(zip::result::ZipError::FileNotFound) => {
            return Ok(());
        }
        Err(e) => {
            return Err(e.into());
        }
    }
    // (`<sz val="11"></sz>`, as some tools write the styles, read as
    // `<sz val="11"/>`.)
    let data =
        crate::reader::driver::collapse_empty_elements(&crate::reader::driver::xml_as_utf8(data));
    let mut reader = Reader::from_reader(io::Cursor::new(data));
    reader.config_mut().trim_text(true);

    xml_read_loop!(
        reader,
        Event::Start(ref e) => {
            if e.name().into_inner() == b"styleSheet" {
                let mut obj = Stylesheet::default();
                obj.set_attributes(&mut reader, e);
                obj.make_style();
                wb.set_stylesheet(obj);
            }
        },
        Event::Eof => break
    );

    Ok(())
}
