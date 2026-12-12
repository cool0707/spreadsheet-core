// a:extLst
use std::io::Cursor;

use quick_xml::Writer;


#[derive(Clone, Default, Debug)]
pub struct ExtensionList {}
impl ExtensionList {
    #[allow(dead_code)]
    #[inline]
    pub(crate) fn write_to(_writer: &mut Writer<Cursor<Vec<u8>>>) {
        unimplemented!()
    }
}
