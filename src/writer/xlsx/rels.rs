use std::io;

use super::XlsxError;
use crate::{
    helper::const_str::{
        ARC_APP,
        ARC_CORE,
        ARC_CUSTOM,
        COREPROPS_REL,
        CUSTOM_PROPS_REL,
        CUSTOMUI_NS,
        OFCDOC_NS,
        PKG_WORKBOOK,
        XPROPS_REL,
    },
    structs::{
        Workbook,
        WriterManager,
    },
    writer::relationships::PartRelationships,
};

pub(crate) fn write<W: io::Seek + io::Write>(
    wb: &Workbook,
    writer_mng: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    let mut rels = PartRelationships::new();
    // The parts kept as read (the sensitivity label, the ribbon...).
    wb.package_relationships()
        .add_relationships(&mut rels, writer_mng)?;

    rels.add(OFCDOC_NS, PKG_WORKBOOK);
    rels.add(COREPROPS_REL, ARC_CORE);
    rels.add(XPROPS_REL, ARC_APP);
    if !wb
        .properties()
        .custom_properties()
        .custom_document_property_list()
        .is_empty()
    {
        rels.add(CUSTOM_PROPS_REL, ARC_CUSTOM);
    }
    // a custom UI in workbook ?
    if wb.has_ribbon() {
        rels.add(CUSTOMUI_NS, "xl/todo.xml"); // TODO
    }

    rels.write("_rels/.rels", writer_mng)
}
