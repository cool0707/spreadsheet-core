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

/// Writes the drawing of the sheet and its relationships, its charts
/// written to `charts` (their targets, in the order the drawing writes
/// them); returns its number ("" without one).
pub(crate) fn write<W: io::Seek + io::Write>(
    worksheet: &Worksheet,
    charts: Vec<String>,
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

    let mut rels = PartRelationships::with_charts(charts);
    let drawing = worksheet.worksheet_drawing();
    let renamed = drawing.add_kept_relationships(&mut rels, writer_mng)?;
    drawing.write_to(&mut writer, worksheet.ole_objects(), &mut rels, &renamed);

    let file_no = writer_mng.add_file_at_drawing(writer)?;
    rels.write(
        &format!("{PKG_DRAWINGS_RELS}{file_no}.xml.rels"),
        writer_mng,
    )?;
    Ok(file_no.to_string())
}

/// The drawing of the sheet as it is written (None without one), with no
/// part written: the relationships of what the model writes have the ids
/// given here (those of its charts go to no part), those of what is kept as
/// read the ids read.
pub(crate) fn xml(worksheet: &Worksheet) -> Option<Vec<u8>> {
    if !worksheet.has_drawing_object() {
        return None;
    }
    let mut writer = Writer::new(io::Cursor::new(Vec::new()));
    let mut rels = PartRelationships::new();
    worksheet
        .worksheet_drawing()
        .write_to(&mut writer, worksheet.ole_objects(), &mut rels, &[]);
    Some(writer.into_inner().into_inner())
}
