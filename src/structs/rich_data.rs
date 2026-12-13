use std::io::{
    self,
};


use crate::structs::{
        KeptPart,
        Relationships,
        WriterManager,
        XlsxError,
    };

/// The rich values of a workbook: what the value metadata of its cells
/// (`vm`) refers to. A picture placed in a cell is one, and so are the
/// values of the linked data types and of `IMAGE`.
///
/// They are the parts the workbook refers to with the rich data
/// relationships (`xl/richData/rdrichvalue.xml`, its structures and types,
/// `richValueRel.xml`, ...) and the parts those refer to (the pictures in
/// `xl/media`). This crate does not look into them: they are kept as they
/// were read and written back when cells still refer to them, so the index
/// of a rich value stays what it was.
#[derive(Clone, Debug, Default)]
pub(crate) struct RichData {
    /// The type of the workbook's relationship to each part, and the part
    /// (with what it refers to: `richValueRel.xml` and its pictures).
    parts: Vec<(String, KeptPart)>,
}

/// Whether a relationship of the workbook is one to a part of the rich
/// data: `.../office/2017/06/relationships/rdRichValue`, `rdRichValueStructure`,
/// `rdRichValueTypes`, `rdArray`, `rdSupportingPropertyBag`, `richStyles`,
/// `.../office/2022/10/relationships/richValueRel`, ...
pub(crate) fn is_rich_data_relationship(rel_type: &str) -> bool {
    let Some(rest) = rel_type.strip_prefix("http://schemas.microsoft.com/office/") else {
        return false;
    };
    let name = rest.rsplit('/').next().unwrap_or_default();
    name.starts_with("rd") || name.starts_with("richValue") || name.starts_with("richStyles")
}

impl RichData {
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The relationships of the workbook to the parts: (type, target).
    pub(crate) fn workbook_relationships(&self) -> impl Iterator<Item = (&str, &str)> {
        self.parts.iter().map(|(rel_type, part)| {
            (
                rel_type.as_str(),
                part.path().strip_prefix("xl/").unwrap_or(part.path()),
            )
        })
    }

    /// Reads the parts the relationships of the workbook refer to. A part
    /// that cannot be read is left out.
    pub(crate) fn read(workbook_rels: &Relationships<'_>) -> Self {
        let store = workbook_rels.store();
        let parts = workbook_rels
            .iter()
            .filter(|rel| !rel.external && is_rich_data_relationship(&rel.rel_type))
            .filter_map(|rel| {
                let part = store.part(&workbook_rels.path(rel))?;
                Some((rel.rel_type.clone(), part))
            })
            .collect();
        Self { parts }
    }

    /// Writes the parts.
    pub(crate) fn write<W: io::Seek + io::Write>(
        &self,
        writer_mng: &mut WriterManager<W>,
    ) -> Result<(), XlsxError> {
        for (_, part) in &self.parts {
            part.write(writer_mng)?;
        }
        Ok(())
    }
}

/// A picture placed in a cell (Excel's "Place in Cell"), or the picture of
/// `IMAGE("https://...")`, which the file does not have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellPicture {
    /// The part it is in (`xl/media/image1.png`); empty for a picture of a
    /// web address.
    pub name: String,
    /// Empty for a picture of a web address.
    pub data: Vec<u8>,
    /// The alternative text.
    pub alt:  String,
}

impl RichData {
    fn part(&self, rel_type: &str) -> Option<&KeptPart> {
        self.parts
            .iter()
            .find(|(t, _)| t.rsplit('/').next() == Some(rel_type))
            .map(|(_, p)| p)
    }

    /// The rich values that are pictures, by their index (None for those
    /// that are not).
    pub(crate) fn pictures(&self) -> Vec<Option<CellPicture>> {
        let tree = |name: &str| self.part(name).and_then(KeptPart::tree);
        let (Some(values), Some(structures)) = (tree("rdRichValue"), tree("rdRichValueStructure")) else {
            return Vec::new();
        };
        let local = |t: &crate::tree::Tree, n| t.local_name(n).unwrap_or_default().to_string();
        let elements = |t: &'_ crate::tree::Tree, name: &str| -> Vec<crate::tree::Node> {
            t.descendants(t.root()).filter(|&n| t.local_name(n) == Some(name)).collect()
        };
        // The structures: their type and the names of their keys.
        let structs: Vec<(String, Vec<String>)> = elements(structures, "s")
            .into_iter()
            .map(|s| {
                let keys = structures
                    .child_elements(s)
                    .filter(|&k| local(structures, k) == "k")
                    .map(|k| structures.attribute(k, "n").unwrap_or_default().to_string())
                    .collect();
                (structures.attribute(s, "t").unwrap_or_default().to_string(), keys)
            })
            .collect();
        // richValueRel.xml: the pictures by their place.
        let rel_part = self.part("richValueRel");
        let pictures: Vec<Option<&KeptPart>> = rel_part
            .and_then(KeptPart::tree)
            .map(|t| {
                elements(t, "rel")
                    .into_iter()
                    .map(|r| {
                        let id = t.attributes(r).find(|(a, _)| t.local(*a) == "id").map(|(_, v)| v)?;
                        rel_part?.related_by_id(id)
                    })
                    .collect()
            })
            .unwrap_or_default();
        elements(values, "rv")
            .into_iter()
            .map(|v| {
                let (kind, keys) = values.attribute(v, "s").and_then(|s| s.parse::<usize>().ok()).and_then(|s| structs.get(s))?;
                let vals: Vec<String> = values
                    .child_elements(v)
                    .filter(|&x| local(values, x) == "v")
                    .map(|x| values.text(x).into_owned())
                    .collect();
                let get = |key: &str| keys.iter().position(|k| k == key).and_then(|i| vals.get(i));
                let alt = get("Text").cloned().unwrap_or_default();
                match get("_rvRel:LocalImageIdentifier").and_then(|i| i.trim().parse::<usize>().ok()) {
                    Some(i) => {
                        let part = pictures.get(i).copied().flatten()?;
                        Some(CellPicture { name: part.path().to_string(), data: part.data().into_owned(), alt })
                    }
                    None if kind == "_webImage" => Some(CellPicture { alt, ..CellPicture::default() }),
                    None => None,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rich_data_relationship_types() {
        for name in [
            "2017/06/relationships/rdRichValue",
            "2017/06/relationships/rdRichValueStructure",
            "2017/06/relationships/rdRichValueTypes",
            "2017/06/relationships/rdArray",
            "2017/06/relationships/richStyles",
            "2017/06/relationships/rdSupportingPropertyBag",
            "2022/10/relationships/richValueRel",
            "2020/07/relationships/rdRichValueWebImage",
        ] {
            assert!(is_rich_data_relationship(&format!(
                "http://schemas.microsoft.com/office/{name}"
            )));
        }
        assert!(!is_rich_data_relationship(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata"
        ));
        assert!(!is_rich_data_relationship(
            "http://schemas.microsoft.com/office/2017/10/relationships/person"
        ));
    }
}
