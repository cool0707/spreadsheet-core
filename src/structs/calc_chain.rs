//! The calculation chain of the workbook (`xl/calcChain.xml`): the order
//! Excel last calculated the cells with formulas in. Kept as read, and
//! written with the cells that still have formulas only: Excel asks to repair
//! a workbook whose chain names a cell without one, and adds the cells it
//! does not name.

use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::Event,
};

use crate::{
    reader::driver::get_attribute,
    structs::Workbook,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    /// The `sheetId` of its sheet as read.
    sheet: Box<str>,
    /// The cell (`A1`).
    cell:  Box<str>,
    /// Its other attributes (`a`, `l`, `s`, `t`).
    other: Vec<(Box<str>, Box<str>)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CalcChain {
    entries: Vec<Entry>,
}

impl CalcChain {
    /// The chain of `xml` (`calcChain.xml`). An entry without `i` is on the
    /// sheet of the one before it.
    pub(crate) fn read(xml: &[u8]) -> Self {
        let mut reader = Reader::from_reader(xml);
        let mut entries = Vec::new();
        let mut sheet: Box<str> = "".into();
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Empty(ref e) | Event::Start(ref e)) if e.local_name().as_ref() == b"c" => {
                    if let Some(i) = get_attribute(e, b"i") {
                        sheet = i.into();
                    }
                    let Some(cell) = get_attribute(e, b"r") else {
                        continue;
                    };
                    let other = e
                        .attributes()
                        .flatten()
                        .filter(|a| !matches!(a.key.as_ref(), b"r" | b"i"))
                        .filter_map(|a| {
                            let value = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok()?;
                            Some((
                                String::from_utf8_lossy(a.key.as_ref()).into(),
                                value.as_ref().into(),
                            ))
                        })
                        .collect();
                    entries.push(Entry {
                        sheet: sheet.clone(),
                        cell: cell.into(),
                        other,
                    });
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
        Self { entries }
    }

    /// The chain as it is written for `wb` (`None` when it names no cell):
    /// the entries of the sheets it has, of the cells that have formulas (of
    /// the sheets read, all), each with the number of its sheet as written.
    pub(crate) fn xml(&self, wb: &Workbook) -> Option<Vec<u8>> {
        if self.entries.is_empty() {
            return None;
        }
        let sheets = wb.sheet_collection_no_check();
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        let mut any = false;
        for entry in &self.entries {
            let Some(index) = sheets
                .iter()
                .position(|s| !s.sheet_id().is_empty() && *s.sheet_id() == *entry.sheet)
            else {
                continue;
            };
            // (A cell without a formula, or an array formula that is no longer
            // one or the other way round: Excel does not open such a chain.)
            let sheet = &sheets[index];
            if sheet.is_deserialized() {
                let Some(formula) = sheet
                    .cell(&*entry.cell)
                    .filter(|c| c.is_formula())
                    .and_then(crate::structs::Cell::formula_obj)
                else {
                    continue;
                };
                let array = *formula.formula_type() == crate::structs::CellFormulaValues::Array;
                let marked = entry.other.iter().any(|(k, v)| &**k == "a" && matches!(&**v, "1" | "true"));
                if array != marked {
                    continue;
                }
            }
            if !any {
                write_start_tag(
                    &mut writer,
                    "calcChain",
                    vec![(
                        "xmlns",
                        "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
                    )
                        .into()],
                    false,
                );
                any = true;
            }
            // (`i` on each, as Excel writes it: Excel does not open a
            // workbook whose chain leaves it out after the first.)
            let number = (index + 1).to_string();
            let mut attributes: crate::structs::AttrCollection =
                vec![("r", &*entry.cell).into(), ("i", &number).into()];
            for (k, v) in &entry.other {
                attributes.push((&**k, &**v).into());
            }
            write_start_tag(&mut writer, "c", attributes, true);
        }
        if !any {
            return None;
        }
        write_end_tag(&mut writer, "calcChain");
        let mut out = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n".to_vec();
        out.extend(writer.into_inner().into_inner());
        Some(out)
    }
}
