// sst
use std::{
    collections::HashMap,
    io::Cursor,
    sync::Arc,
};

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::{
    CellValue,
    SharedStringItem,
};
use crate::{
    helper::const_str::SHEET_MAIN_NS,
    reader::driver::xml_read_loop,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

/// The shared strings of a file, as read: the cells refer to them by their
/// places.
#[derive(Clone, Default, Debug)]
pub(crate) struct SharedStringTable {
    shared_string_item: Vec<SharedStringItem>,
}

impl SharedStringTable {
    #[inline]
    pub(crate) fn shared_string_item(&self) -> &[SharedStringItem] {
        &self.shared_string_item
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
    ) {
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                if e.name().into_inner() == b"si" {
                    let mut shared_string_item = SharedStringItem::default();
                    shared_string_item.set_attributes(reader, e);

                    self.shared_string_item.push(shared_string_item);
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"sst" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "sst")
        );
    }

}

/// A string the writer shares.
#[derive(Debug)]
enum Shared {
    /// Text alone: the cells that hold the same allocation, or the same
    /// text, share it.
    Plain(Arc<str>),
    /// Rich text, or text with its phonetic reading.
    Item(Box<SharedStringItem>),
}

/// The shared strings of a file being written: made by the writer as it
/// writes the cells, for that file only.
#[derive(Default, Debug)]
pub(crate) struct SharedStrings {
    list:  Vec<Shared>,
    /// Text alone -> its place.
    plain: HashMap<Arc<str>, usize>,
    /// The XML of the others -> their place.
    items: HashMap<Vec<u8>, usize>,
    /// How many cells refer to them.
    count: usize,
}

impl SharedStrings {
    #[inline]
    pub(crate) fn has_value(&self) -> bool {
        !self.list.is_empty()
    }

    /// The place of the text of the cell `value` (shared from now on).
    pub(crate) fn set_cell(&mut self, value: &CellValue) -> usize {
        self.count += 1;
        let phonetic = value.phonetic();
        if let (super::CellRawValue::String(text), None) = (value.raw_value(), phonetic) {
            if let Some(n) = self.plain.get(&**text) {
                return *n;
            }
            let n = self.list.len();
            self.plain.insert(text.clone(), n);
            self.list.push(Shared::Plain(text.clone()));
            return n;
        }

        let mut item = SharedStringItem::default();
        if let Some(v) = value.text() {
            item.set_text(v);
        }
        if let Some(v) = value.rich_text() {
            item.set_rich_text(v);
        }
        item.set_phonetic(phonetic);
        let mut xml = Writer::new(Cursor::new(Vec::new()));
        item.write_to(&mut xml);
        let n = self.list.len();
        match self.items.entry(xml.into_inner().into_inner()) {
            std::collections::hash_map::Entry::Occupied(e) => *e.get(),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(n);
                self.list.push(Shared::Item(Box::new(item)));
                n
            }
        }
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // sst
        write_start_tag(
            writer,
            "sst",
            vec![
                ("xmlns", SHEET_MAIN_NS).into(),
                ("count", self.count.to_string()).into(),
                ("uniqueCount", &self.list.len().to_string()).into(),
            ],
            false,
        );

        // si
        for shared in &self.list {
            match shared {
                Shared::Plain(text) => SharedStringItem::write_plain(text, writer),
                Shared::Item(item) => item.write_to(writer),
            }
        }

        write_end_tag(writer, "sst");
    }
}
