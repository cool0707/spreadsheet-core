use std::io;

use quick_xml::{
    Writer,
    events::{
        BytesDecl,
        Event,
    },
};

use super::{
    XlsxError,
    driver::write_new_line,
};
use crate::{
    helper::const_str::PKG_DRAWINGS_RELS,
    structs::{
        Worksheet,
        WriterManager,
    },
    writer::relationships::PartRelationships,
};

/// Writes the drawing of the sheet and its relationships; returns its
/// number ("" without one).
pub(crate) fn write<W: io::Seek + io::Write>(
    worksheet: &Worksheet,
    writer_mng: &mut WriterManager<W>,
) -> Result<String, XlsxError> {
    if !worksheet.has_drawing_object() {
        return Ok(String::new());
    }

    let mut writer = Writer::new(io::Cursor::new(Vec::new()));
    // XML header
    writer
        .write_event(Event::Decl(BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )))
        .unwrap();
    write_new_line(&mut writer);

    let mut rels = PartRelationships::new();
    let drawing = worksheet.worksheet_drawing();
    let renamed = drawing.add_part_relationships(&mut rels, writer_mng)?;
    drawing.write_to(&mut writer, worksheet.ole_objects(), &mut rels, &renamed);

    let file_no = writer_mng.add_file_at_drawing(writer)?;
    rels.write(
        &format!("{PKG_DRAWINGS_RELS}{file_no}.xml.rels"),
        writer_mng,
    )?;
    Ok(file_no.to_string())
}
