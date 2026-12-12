use std::{
    io,
    path::Path,
};

use crate::{
    helper::const_str::{
        PKG_DRAWINGS_RELS,
        PKG_SHEET_RELS,
        PKG_VML_DRAWING_RELS,
    },
    structs::raw::{
            RawFile,
            RawRelationships,
        },
};

#[derive(Clone, Debug, Default)]
pub(crate) struct RawWorksheet {
    worksheet_file:     RawFile,
    relationships_list: Vec<RawRelationships>,
}
impl RawWorksheet {
    #[inline]
    pub(crate) fn worksheet_file(&self) -> &RawFile {
        &self.worksheet_file
    }

    #[inline]
    pub(crate) fn worksheet_file_mut(&mut self) -> &mut RawFile {
        &mut self.worksheet_file
    }

    #[inline]
    pub(crate) fn relationships_list(&self) -> &[RawRelationships] {
        &self.relationships_list
    }

    #[inline]
    pub(crate) fn set_relationships(&mut self, value: RawRelationships) -> &mut Self {
        self.relationships_list.push(value);
        self
    }

    #[inline]
    pub(crate) fn worksheet_relationships(&self) -> Option<&RawRelationships> {
        self.relationships_list()
            .iter()
            .find(|&relationships| relationships.file_target().starts_with(PKG_SHEET_RELS))
    }

    pub(crate) fn drawing_relationships(&self) -> Option<&RawRelationships> {
        self.relationships_list()
            .iter()
            .find(|&relationships| relationships.file_target().starts_with(PKG_DRAWINGS_RELS))
    }

    pub(crate) fn vml_drawing_relationships(&self) -> Option<&RawRelationships> {
        self.relationships_list().iter().find(|&relationships| {
            relationships
                .file_target()
                .starts_with(PKG_VML_DRAWING_RELS)
        })
    }

    pub(crate) fn read<R: io::Read + io::Seek>(
        &mut self,
        arv: &mut zip::read::ZipArchive<R>,
        target: &str,
    ) {
        self.worksheet_file_mut().set_attributes(arv, "xl", target);

        let base_path = self.worksheet_file().path();
        let target = self.worksheet_file().make_rel_name();
        self.read_rawrelationships(arv, &base_path, &target, None);
    }

    pub(crate) fn read_rawrelationships<R: io::Read + io::Seek>(
        &mut self,
        arv: &mut zip::read::ZipArchive<R>,
        base_path: &str,
        target: &str,
        source_file: Option<&Path>,
    ) {
        let mut obj = RawRelationships::default();
        if obj.set_attributes(arv, base_path, target, source_file) {
            for relationship in obj.relationship_list() {
                let rels_base_path = relationship.raw_file().path();
                let rels_target = relationship.raw_file().make_rel_name();
                self.read_rawrelationships(arv, &rels_base_path, &rels_target, source_file);
            }
            self.set_relationships(obj);
        }
    }
}
