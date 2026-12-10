//! The relationships of a part as it is written: one list for each part
//! (the workbook, a sheet, a drawing, a VML drawing, a part kept as read),
//! which gives each relationship its id while the part is written and then
//! writes them (`_rels/<part>.rels`).
//!
//! The ids that must stay as they were read go first: what refers to them
//! is written as it was read and is not rewritten (the parts kept as read
//! name their own relationships, the data of a `SmartArt` diagram names the
//! relationship of the drawing to its drawing). A relationship read is
//! given its id when it is free ([`PartRelationships::add_read`]), and the
//! elements written as they were read have the ids read replaced by those
//! written ([`PartRelationships::renamed`], [`crate::tree::RelationshipIds`]).
//! The others are numbered as they are met (`rId1`, `rId2`... but those
//! taken).

use std::{
    collections::{
        HashSet,
        VecDeque,
    },
    io::{
        self,
        Cursor,
    },
};

use quick_xml::{
    Writer,
    events::{
        BytesDecl,
        Event,
    },
};

use super::driver::{
    write_end_tag,
    write_new_line,
    write_start_tag,
};
use crate::{
    helper::const_str::REL_NS,
    structs::{
        WriterManager,
        XlsxError,
    },
};

/// The ids read written with others: (as read, as written).
pub(crate) type Renamed = Vec<(Box<str>, String)>;

/// How the ids of relationships made here (not read) start: they are
/// written with new ones (`rIdNew1025`, of a control made here).
pub(crate) const MADE_ID: &str = "rIdNew";

#[derive(Clone, Debug)]
struct Relationship {
    id:       String,
    rel_type: String,
    target:   String,
    external: bool,
}

/// The relationships of a part being written.
#[derive(Debug, Default)]
pub(crate) struct PartRelationships {
    list:       Vec<Relationship>,
    /// The ids given or kept for relationships to come.
    taken:      HashSet<String>,
    /// The ids read and those they are written with.
    reads:      Vec<(Box<str>, String)>,
    /// The number of the next id to try (`rId<n>`).
    next:       u32,
    /// The targets of the charts of a drawing, in the order the drawing
    /// writes them.
    charts:     VecDeque<String>,
    /// The id of the relationship of the next chart, when it is one of a
    /// part kept as read (added with it).
    kept_chart: Option<String>,
}

impl PartRelationships {
    pub(crate) fn new() -> Self {
        Self {
            next: 1,
            ..Self::default()
        }
    }

    /// Those of a drawing whose charts are written to `charts` (their
    /// targets, in the order the drawing writes them).
    pub(crate) fn with_charts(charts: Vec<String>) -> Self {
        Self {
            charts: charts.into(),
            ..Self::new()
        }
    }

    fn fresh_id(&mut self) -> String {
        loop {
            let id = format!("rId{}", self.next);
            self.next += 1;
            if self.taken.insert(id.clone()) {
                return id;
            }
        }
    }

    fn find(&self, rel_type: &str, target: &str, external: bool) -> Option<&str> {
        self.list
            .iter()
            .find(|r| r.rel_type == rel_type && r.target == target && r.external == external)
            .map(|r| r.id.as_str())
    }

    fn push(&mut self, id: &str, rel_type: &str, target: &str, external: bool) {
        self.list.push(Relationship {
            id: id.to_string(),
            rel_type: rel_type.to_string(),
            target: target.to_string(),
            external,
        });
    }

    /// The id of the relationship of the type `rel_type` to `target` (a
    /// part, by its name relative to this one or from the root of the
    /// package): that of the same one given before, or a new one.
    pub(crate) fn add(&mut self, rel_type: &str, target: &str) -> String {
        self.add_target(rel_type, target, false)
    }

    /// As [`Self::add`], to an external target (an address).
    pub(crate) fn add_external(&mut self, rel_type: &str, target: &str) -> String {
        self.add_target(rel_type, target, true)
    }

    fn add_target(&mut self, rel_type: &str, target: &str, external: bool) -> String {
        if let Some(id) = self.find(rel_type, target, external) {
            return id.to_string();
        }
        let id = self.fresh_id();
        self.push(&id, rel_type, target, external);
        id
    }

    /// The target of the next chart of a drawing, and the id of the
    /// relationship to it.
    pub(crate) fn add_chart(&mut self) -> String {
        if let Some(id) = self.kept_chart.take() {
            return id;
        }
        let target = self.charts.pop_front().unwrap_or_default();
        // (Each chart has a relationship of its own.)
        let id = self.fresh_id();
        self.push(&id, crate::helper::const_str::CHART_NS, &target, false);
        id
    }

    /// The next chart written refers to the part kept as read whose
    /// relationship has the id `id` (instead of the next of `charts`);
    /// `None`: to the next of `charts` again.
    pub(crate) fn use_kept_chart(&mut self, id: Option<String>) {
        self.kept_chart = id;
    }

    /// Takes the id for the relationship read as `read`: it when it is free
    /// (and not one made here: [`MADE_ID`]), or a new one. The elements written
    /// as they were read have `read` replaced by it ([`Self::renamed`]).
    pub(crate) fn reserve(&mut self, read: &str) -> String {
        if let Some((_, id)) = self.reads.iter().find(|(r, _)| &**r == read) {
            return id.clone();
        }
        let keep = !read.is_empty() && !read.starts_with(MADE_ID);
        let id = if keep && self.taken.insert(read.to_string()) {
            read.to_string()
        } else {
            self.fresh_id()
        };
        self.reads.push((read.into(), id.clone()));
        id
    }

    /// Starts again the ids read ([`Self::reserve`], [`Self::renamed`]):
    /// for what was read from another part, or another anchor of a drawing
    /// (which may have been copied from another drawing), whose ids read
    /// are not those before.
    pub(crate) fn begin_reads(&mut self) {
        self.reads.clear();
    }

    /// Gives the relationship of the id `id` (from [`Self::reserve`]) its
    /// type and target.
    pub(crate) fn set(&mut self, id: &str, rel_type: &str, target: &str, external: bool) {
        if !self.list.iter().any(|r| r.id == id) {
            self.push(id, rel_type, target, external);
        }
    }

    /// The relationship read as `read`, of the type `rel_type` to `target`:
    /// with the id read when it is free ([`Self::reserve`]).
    pub(crate) fn add_read(
        &mut self,
        read: &str,
        rel_type: &str,
        target: &str,
        external: bool,
    ) -> String {
        let id = self.reserve(read);
        self.set(&id, rel_type, target, external);
        id
    }

    /// The ids read written with others: (as read, as written).
    pub(crate) fn renamed(&self) -> Vec<(Box<str>, String)> {
        self.reads
            .iter()
            .filter(|(read, id)| **read != **id)
            .cloned()
            .collect()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The part of the relationships (`.rels`).
    pub(crate) fn to_writer(&self) -> Writer<Cursor<Vec<u8>>> {
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        writer
            .write_event(Event::Decl(BytesDecl::new(
                "1.0",
                Some("UTF-8"),
                Some("yes"),
            )))
            .unwrap();
        write_new_line(&mut writer);
        write_start_tag(
            &mut writer,
            "Relationships",
            vec![("xmlns", REL_NS).into()],
            false,
        );
        for r in &self.list {
            let mut attributes: crate::structs::AttrCollection = vec![
                ("Id", r.id.as_str()).into(),
                ("Type", r.rel_type.as_str()).into(),
                ("Target", r.target.as_str()).into(),
            ];
            if r.external {
                attributes.push(("TargetMode", "External").into());
            }
            write_start_tag(&mut writer, "Relationship", attributes, true);
        }
        write_end_tag(&mut writer, "Relationships");
        writer
    }

    /// Writes them to `path` (a `.rels` part), when there are some.
    pub(crate) fn write<W: io::Seek + io::Write>(
        &self,
        path: &str,
        writer_mng: &mut WriterManager<W>,
    ) -> Result<(), XlsxError> {
        if self.is_empty() {
            return Ok(());
        }
        writer_mng.add_writer(path, self.to_writer())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_read_are_kept_when_free_and_the_others_numbered_around_them() {
        let mut rels = PartRelationships::new();
        assert_eq!(rels.add_read("rId2", "t", "a", false), "rId2");
        assert_eq!(rels.add("t", "b"), "rId1");
        assert_eq!(rels.add("t", "c"), "rId3");
        // The same target: the same relationship.
        assert_eq!(rels.add("t", "b"), "rId1");
        // An id read taken: another, and those read are renamed.
        assert_eq!(rels.add_read("rId1", "t", "d", false), "rId4");
        assert_eq!(rels.renamed(), vec![("rId1".into(), "rId4".to_string())]);
        // Read again: the same.
        assert_eq!(rels.reserve("rId1"), "rId4");
        assert_eq!(rels.reserve("rId2"), "rId2");
        // Made here: a new one.
        assert_eq!(rels.reserve("rIdNew1025"), "rId5");
        // Read from elsewhere: those taken are not given again.
        rels.begin_reads();
        assert_eq!(rels.reserve("rId2"), "rId6");
        assert_eq!(rels.renamed(), vec![("rId2".into(), "rId6".to_string())]);
        let xml = String::from_utf8(rels.to_writer().into_inner().into_inner()).unwrap();
        assert!(
            xml.contains(r#"<Relationship Id="rId2" Type="t" Target="a"/>"#),
            "{xml}"
        );
        assert!(
            xml.contains(r#"<Relationship Id="rId4" Type="t" Target="d"/>"#),
            "{xml}"
        );
    }
}
