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
    helper::const_str::PKG_THEME,
    structs::{
        WriterManager,
        drawing::Theme,
    },
};

pub(crate) fn write<W: io::Seek + io::Write>(
    theme: &Theme,
    writer_mng: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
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

    // (As it was read, with the colors and the fonts of the model.)
    if let Some(tree) = theme.written_tree() {
        if let Some(root) = tree.document_element() {
            tree.write_node(&mut writer, root, false)?;
            return writer_mng.add_part(PKG_THEME, crate::helper::const_str::THEME_TYPE, writer);
        }
    }

    // a:theme
    theme.write_to(&mut writer);

    writer_mng.add_part(PKG_THEME, crate::helper::const_str::THEME_TYPE, writer)
}
