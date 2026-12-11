use std::io;

use quick_xml::{
    Reader,
    events::Event,
};

use super::{
    XlsxError,
    driver::{
        get_attribute,
        xml_read_loop,
    },
};
use crate::{
    helper::const_str::CONTENT_TYPES,
    structs::Workbook,
};

pub(crate) fn read<R: io::Read + io::Seek>(
    arv: &mut zip::ZipArchive<R>,
    wb: &mut Workbook,
) -> Result<(), XlsxError> {
    let r = io::BufReader::new(super::driver::zip_by_name(arv, CONTENT_TYPES)?);
    let mut reader = Reader::from_reader(r);
    reader.config_mut().trim_text(true);
    let mut list: Vec<(String, String)> = Vec::new();
    let mut defaults: Vec<(String, String)> = Vec::new();

    xml_read_loop!(
        reader,
        Event::Empty(ref e) => {
            match e.name().into_inner() {
                b"Override" => {
                    if let (Some(part_name), Some(content_type)) =
                        (get_attribute(e, b"PartName"), get_attribute(e, b"ContentType"))
                    {
                        list.push((part_name, content_type));
                    }
                }
                b"Default" => {
                    if let (Some(extension), Some(content_type)) =
                        (get_attribute(e, b"Extension"), get_attribute(e, b"ContentType"))
                    {
                        defaults.push((extension, content_type));
                    }
                }
                _ => {}
            }
        },
        Event::Eof => break,
    );

    wb.set_backup_context_types(list);
    wb.set_backup_default_types(defaults);
    Ok(())
}
