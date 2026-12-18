//! Writing the pivot caches of the workbook and the pivot tables of its
//! sheets ([`crate::structs::pivot`]).

use std::io;

use super::XlsxError;
use crate::{
    helper::const_str::{
        EXTERNAL_LINK_PATH_NS,
        PIVOT_CACHE_NS,
        PIVOT_CACHE_TYPE,
        PIVOT_RECORDS_NS,
        PIVOT_RECORDS_TYPE,
        PIVOT_TABLE_TYPE,
    },
    structs::{
        Workbook,
        Worksheet,
        WriterManager,
        pivot::xml,
    },
    writer::relationships::PartRelationships,
};

/// The caches written: (`cacheId`, the name of the definition in the
/// package, `xl/pivotCache/pivotCacheDefinition1.xml`).
pub(crate) type WrittenCaches = Vec<(u32, String)>;

/// The first number `n` from 1 none of whose names `names(n)` is taken.
fn free_number<W: io::Seek + io::Write>(
    writer_mng: &mut WriterManager<W>,
    names: impl Fn(usize) -> Vec<String>,
) -> usize {
    (1..=usize::MAX)
        .find(|&n| names(n).iter().all(|p| !writer_mng.check_file_exist(p)))
        .unwrap_or(1)
}

/// Writes the caches of the workbook (their definitions and records).
pub(crate) fn write_caches<W: io::Seek + io::Write>(
    wb: &Workbook,
    writer_mng: &mut WriterManager<W>,
) -> Result<WrittenCaches, XlsxError> {
    let mut out = Vec::new();
    for cache in &wb.pivot_caches {
        let n = free_number(writer_mng, |n| {
            vec![
                format!("xl/pivotCache/pivotCacheDefinition{n}.xml"),
                format!("xl/pivotCache/pivotCacheRecords{n}.xml"),
            ]
        });
        let definition = format!("xl/pivotCache/pivotCacheDefinition{n}.xml");
        let mut rels = PartRelationships::new();
        let records_id = match xml::write_records(cache) {
            Some(writer) => {
                writer_mng.add_part(
                    &format!("xl/pivotCache/pivotCacheRecords{n}.xml"),
                    PIVOT_RECORDS_TYPE,
                    writer,
                )?;
                Some(rels.add(PIVOT_RECORDS_NS, &format!("pivotCacheRecords{n}.xml")))
            }
            None => None,
        };
        let source_id = cache
            .source
            .external
            .as_deref()
            .map(|target| rels.add_external(EXTERNAL_LINK_PATH_NS, target));
        writer_mng.add_part(
            &definition,
            PIVOT_CACHE_TYPE,
            xml::write_cache(cache, records_id.as_deref(), source_id.as_deref()),
        )?;
        rels.write(
            &format!("xl/pivotCache/_rels/pivotCacheDefinition{n}.xml.rels"),
            writer_mng,
        )?;
        out.push((cache.id, definition));
    }
    Ok(out)
}

/// Writes the pivot tables of the sheet (those whose cache was written);
/// returns their names relative to the sheet.
pub(crate) fn write_tables<W: io::Seek + io::Write>(
    worksheet: &Worksheet,
    caches: &[(u32, String)],
    writer_mng: &mut WriterManager<W>,
) -> Result<Vec<String>, XlsxError> {
    let mut out = Vec::new();
    for t in worksheet.pivot_tables() {
        let Some((_, cache)) = caches.iter().find(|(id, _)| *id == t.cache_id) else {
            continue;
        };
        let n = free_number(writer_mng, |n| {
            vec![format!("xl/pivotTables/pivotTable{n}.xml")]
        });
        let path = format!("xl/pivotTables/pivotTable{n}.xml");
        writer_mng.add_part(&path, PIVOT_TABLE_TYPE, xml::write_table(t))?;
        let mut rels = PartRelationships::new();
        rels.add(
            PIVOT_CACHE_NS,
            &format!("../{}", cache.trim_start_matches("xl/")),
        );
        rels.write(
            &format!("xl/pivotTables/_rels/pivotTable{n}.xml.rels"),
            writer_mng,
        )?;
        out.push(format!("../pivotTables/pivotTable{n}.xml"));
    }
    Ok(out)
}
