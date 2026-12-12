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
