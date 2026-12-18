//! Reading the pivot caches of the workbook and the pivot tables of its
//! sheets into the model ([`crate::structs::pivot`]).

use crate::{
    helper::const_str::{
        EXTERNAL_LINK_PATH_NS,
        PIVOT_RECORDS_NS,
    },
    structs::{
        PartStore,
        Workbook,
        pivot::xml,
    },
};

/// Reads the caches `pivotCaches` of the workbook lists (kept as read by the
/// reader of the workbook) into the model, and takes that list away. When
/// one of them cannot be read, the caches and the pivot tables stay kept as
/// read, and it returns `false`. The ids (in the relationships of the
/// workbook) of the caches read are put in `read`.
pub(crate) fn read_caches(
    store: &PartStore<'_>,
    book: &mut Workbook,
    read: &mut Vec<String>,
) -> bool {
    let rels = store.relationships(crate::helper::const_str::PKG_WORKBOOK);
    let mut list: Vec<(u32, String)> = Vec::new();
    for tree in book.kept_content().trees("pivotCaches") {
        let Some(root) = tree.document_element() else {
            continue;
        };
        for c in tree.child_elements(root) {
            if tree.local_name(c) != Some("pivotCache") {
                continue;
            }
            let id = tree.attribute(c, "cacheId").and_then(|v| v.parse().ok());
            let rid = tree.attribute(c, "r:id");
            match (id, rid) {
                (Some(id), Some(rid)) => list.push((id, rid.to_string())),
                _ => return false,
            }
        }
    }
    let mut caches = Vec::with_capacity(list.len());
    for (id, rid) in &list {
        let Some(rel) = rels.find(rid).filter(|r| !r.external) else {
            return false;
        };
        let path = rels.path(rel);
        let Some(definition) = store.xml(&path) else {
            return false;
        };
        let own = store.relationships(&path);
        let records = own
            .iter()
            .find(|r| r.rel_type == PIVOT_RECORDS_NS && !r.external)
            .and_then(|r| store.xml(&own.path(r)));
        let external = own
            .iter()
            .find(|r| r.rel_type == EXTERNAL_LINK_PATH_NS && r.external)
            .map(|r| r.target.clone());
        let Some(cache) =
            xml::read_cache(&definition, records.as_deref(), *id, external.as_deref())
        else {
            return false;
        };
        caches.push(cache);
    }
    book.kept_content_mut().remove_trees("pivotCaches");
    book.pivot_caches = caches;
    read.extend(list.into_iter().map(|(_, rid)| rid));
    true
}
