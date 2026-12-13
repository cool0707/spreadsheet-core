//! Parts of a package kept as they were read and written back without being
//! looked into: the charts of the drawings (`xl/charts/chart1.xml`,
//! `chartEx1.xml`), with the parts they refer to (their styles and colors,
//! the workbook embedded for their data, the drawing of the shapes drawn on
//! them and its pictures).
//!
//! The model of a chart of this crate (`ChartSpace`) leaves out much of what
//! a chart has (and the kinds it does not know entirely), so a chart that was
//! read is kept like this instead.
//!
//! The same for the parts the model has nothing for, which the workbook and
//! its sheets refer to (`KeptContent`): external links, slicers and
//! timelines with their caches, the properties of form controls, custom XML.

use std::{
    cell::RefCell,
    collections::HashMap,
    io::{
        self,
        Read,
    },
};

use quick_xml::{
    Reader,
    Writer,
    events::Event,
};

use crate::{
    helper::{
        const_str::{
            CONTENT_TYPES,
            PKG_MEDIA,
        },
    },
    reader::driver::{
        get_attribute,
        join_paths,
    },
    structs::{
        WriterManager,
        XlsxError,
    },
    writer::relationships::PartRelationships,
};

/// How deep the parts a chart refers to are followed.
const MAX_DEPTH: usize = 8;

/// What a package is read from.
trait Package {
    /// The content of the entry named `path`.
    fn read(&self, path: &str) -> Result<Vec<u8>, zip::result::ZipError>;
}

/// A zip archive, with the names of its entries.
struct Archive<R> {
    arv:   RefCell<zip::ZipArchive<R>>,
    /// Name -> index.
    exact: HashMap<String, usize>,
    /// Name with `/` for `\` and in lower case -> index (the first of them):
    /// files written by other tools name their entries so.
    loose: HashMap<String, usize>,
}

impl<R: Read + io::Seek> Archive<R> {
    fn new(reader: R) -> Result<Self, zip::result::ZipError> {
        let mut arv = zip::ZipArchive::new(reader)?;
        let mut exact = HashMap::new();
        let mut loose = HashMap::new();
        for i in 0..arv.len() {
            let Ok(name) = arv.by_index_raw(i).map(|f| f.name().to_string()) else {
                continue;
            };
            loose
                .entry(name.replace('\\', "/").to_ascii_lowercase())
                .or_insert(i);
            exact.entry(name).or_insert(i);
        }
        Ok(Self {
            arv: RefCell::new(arv),
            exact,
            loose,
        })
    }
}

impl<R: Read + io::Seek> Package for Archive<R> {
    fn read(&self, path: &str) -> Result<Vec<u8>, zip::result::ZipError> {
        let index = self
            .exact
            .get(path)
            .or_else(|| {
                self.loose
                    .get(&path.replace('\\', "/").to_ascii_lowercase())
            })
            .copied()
            .ok_or(zip::result::ZipError::FileNotFound)?;
        let mut arv = self.arv.borrow_mut();
        let mut file = arv.by_index(index)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        Ok(data)
    }
}

/// The package being read: the one place its parts are read from, with
/// their content types. A part is read when the reader of what refers to it
/// asks for it, and nothing of the package stays once the workbook is read.
pub(crate) struct PartStore<'a> {
    package:   Box<dyn Package + 'a>,
    /// `Override` of `[Content_Types].xml`: part name (`/xl/...`) -> type.
    overrides: HashMap<String, String>,
    /// `Default` of `[Content_Types].xml`: extension (lower case) -> type.
    defaults:  HashMap<String, String>,
    /// The same as they were read, in their order: (extension, type).
    extension_types: Vec<(String, String)>,
    /// The pivot caches the workbook refers to (their names).
    workbook_caches: std::sync::OnceLock<Vec<String>>,
}

impl<'a> PartStore<'a> {
    /// The package in `reader`.
    pub(crate) fn open<R: Read + io::Seek + 'a>(reader: R) -> Result<Self, XlsxError> {
        let mut store = Self {
            package:   Box::new(Archive::new(reader)?),
            overrides: HashMap::new(),
            defaults:  HashMap::new(),
            extension_types: Vec::new(),
            workbook_caches: std::sync::OnceLock::new(),
        };
        if let Some(data) = store.bytes(CONTENT_TYPES) {
            store.read_content_types(&data);
        }
        Ok(store)
    }

    /// The part at `path`, to read from: an error when it is not there or
    /// cannot be read.
    pub(crate) fn part_reader(
        &self,
        path: &str,
    ) -> Result<io::Cursor<Vec<u8>>, zip::result::ZipError> {
        self.package.read(path).map(io::Cursor::new)
    }

    /// The content of the part at `path`, when it is there.
    pub(crate) fn bytes(&self, path: &str) -> Option<Vec<u8>> {
        self.package.read(path).ok()
    }

    /// The content of the XML part at `path` as UTF-8.
    pub(crate) fn xml(&self, path: &str) -> Option<Vec<u8>> {
        self.bytes(path).map(crate::reader::driver::xml_as_utf8)
    }

    /// The relationships of the part at `path` (none when it has no
    /// relationships part); of the package with `""`.
    pub(crate) fn relationships(&self, path: &str) -> Relationships<'_> {
        Relationships {
            store: self,
            dir:   directory(path).to_string(),
            list:  self
                .bytes(&rels_path(path))
                .map(|data| read_relationships(&data))
                .unwrap_or_default(),
        }
    }

    fn read_content_types(&mut self, data: &[u8]) {
        let mut reader = Reader::from_reader(data);
        reader.config_mut().trim_text(true);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e) | Event::Empty(e)) => match e.local_name().into_inner() {
                    b"Override" => {
                        if let (Some(name), Some(t)) = (
                            get_attribute(&e, b"PartName"),
                            get_attribute(&e, b"ContentType"),
                        ) {
                            self.overrides.insert(name, t);
                        }
                    }
                    b"Default" => {
                        if let (Some(ext), Some(t)) = (
                            get_attribute(&e, b"Extension"),
                            get_attribute(&e, b"ContentType"),
                        ) {
                            self.defaults.insert(ext.to_ascii_lowercase(), t.clone());
                            self.extension_types.push((ext, t));
                        }
                    }
                    _ => {}
                },
                Ok(Event::Eof) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    /// The type `[Content_Types].xml` gives the part at `path` by its name
    /// (an `Override`; names are compared without regard to case).
    pub(crate) fn override_type(&self, path: &str) -> Option<String> {
        let name = format!("/{path}");
        self.overrides
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(&name))
            .map(|(_, t)| t.clone())
    }

    /// The types `[Content_Types].xml` gives by extension, as read.
    pub(crate) fn extension_types(&self) -> &[(String, String)] {
        &self.extension_types
    }

    /// A part of the content `data` named `path`, of the type the package
    /// gives that name (a picture the model would write, kept with what
    /// refers to it).
    pub(crate) fn part_of(&self, path: &str, data: Vec<u8>) -> KeptPart {
        KeptPart::new(path, &self.content_type(path), data)
    }

    fn content_type(&self, path: &str) -> String {
        if let Some(t) = self.overrides.get(&format!("/{path}")) {
            return t.clone();
        }
        let ext = extension(path).to_ascii_lowercase();
        if let Some(t) = self.defaults.get(&ext) {
            return t.clone();
        }
        if ext == "xml" {
            "application/xml".to_string()
        } else {
            "application/octet-stream".to_string()
        }
    }

    /// The relationships of the part at `path` (a table) of types kept, read
    /// from the file: (id, type, the part they go to).
    pub(crate) fn kept_relationships_of(&self, path: &str) -> Vec<(String, String, String)> {
        let Some(rels) = self.bytes(&rels_path(path)) else { return Vec::new() };
        read_relationships(&rels)
            .into_iter()
            .filter(|r| !r.external && KeptContent::is_kept_type(&r.rel_type))
            .map(|r| {
                let target = join_paths(directory(path), &r.target);
                (r.id, r.rel_type, target)
            })
            .collect()
    }

    /// Whether `path` is a pivot cache the workbook refers to.
    fn is_workbook_cache(&self, path: &str) -> bool {
        self.workbook_caches
            .get_or_init(|| {
                let rels = self.relationships(crate::helper::const_str::PKG_WORKBOOK);
                rels.list
                    .iter()
                    .filter(|r| !r.external && r.rel_type.ends_with("/pivotCacheDefinition"))
                    .map(|r| rels.path(r))
                    .filter(|p| self.bytes(p).is_some())
                    .collect()
            })
            .iter()
            .any(|p| p == path)
    }

    /// The part and the parts it refers to, when it is in the store.
    pub(crate) fn part(&self, path: &str) -> Option<KeptPart> {
        self.part_at(path, 0)
    }

    fn part_at(&self, path: &str, depth: usize) -> Option<KeptPart> {
        let data = self.bytes(path)?;
        let mut relationships = Vec::new();
        if let Some(rels) = self.bytes(&rels_path(path)) {
            for rel in read_relationships(&rels) {
                let target = (!rel.external).then(|| join_paths(directory(path), &rel.target));
                // A pivot cache is the workbook's: a pivot table refers to
                // the one the workbook keeps, and has none of its own.
                let shared = target.filter(|t| self.is_workbook_cache(t));
                let part = if rel.external || depth >= MAX_DEPTH || shared.is_some() {
                    None
                } else {
                    self.part_at(&join_paths(directory(path), &rel.target), depth + 1)
                };
                relationships.push(KeptRelationship {
                    id:       rel.id,
                    rel_type: rel.rel_type,
                    target:   rel.target,
                    external: rel.external,
                    part:     part.map(Box::new),
                    shared,
                });
            }
        }
        Some(KeptPart {
            path: path.to_string(),
            content_type: self.content_type(path),
            content: Content::new(path, data),
            relationships,
        })
    }
}

/// A part kept as it was read, with the parts it refers to.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeptPart {
    /// Its name in the file read (`xl/charts/chart1.xml`).
    path:          String,
    content_type:  String,
    content:       Content,
    relationships: Vec<KeptRelationship>,
}

/// The content of a part kept: the XML as a tree, or the bytes as read (of
/// the parts that are not XML or are not well formed, and of the records of
/// a pivot cache: big, with values only, which nothing changes). Nothing
/// rewrites the bytes.
#[derive(Clone, Debug)]
enum Content {
    Bytes(Vec<u8>),
    Xml {
        /// The XML declaration as read (`<?xml version="1.0"...?>`), or empty.
        declaration: String,
        tree:        Box<crate::tree::Tree>,
    },
}

impl Default for Content {
    fn default() -> Self {
        Self::Bytes(Vec::new())
    }
}

impl Content {
    fn new(path: &str, data: Vec<u8>) -> Self {
        if !extension(path).eq_ignore_ascii_case("xml")
            || path.contains("/pivotCacheRecords")
        {
            return Self::Bytes(data);
        }
        let data = crate::reader::driver::xml_as_utf8(data);
        // The declaration with the white space after it, as read (a tree
        // would have its line ends normalized).
        let mut start = 0;
        if data.starts_with(b"<?xml") {
            if let Some(end) = data.windows(2).position(|w| w == b"?>") {
                start = end + 2;
                while data.get(start).is_some_and(u8::is_ascii_whitespace) {
                    start += 1;
                }
            }
        }
        let Ok(declaration) = std::str::from_utf8(&data[..start]) else {
            return Self::Bytes(data);
        };
        match crate::tree::Tree::parse(&data[start..]) {
            Ok(tree) if tree.document_element().is_some() => Self::Xml {
                declaration: declaration.to_string(),
                tree:        Box::new(tree),
            },
            _ => Self::Bytes(data),
        }
    }

    fn bytes(&self) -> std::borrow::Cow<'_, [u8]> {
        match self {
            Self::Bytes(data) => std::borrow::Cow::Borrowed(data),
            Self::Xml { declaration, tree } => {
                let mut out = declaration.clone();
                out.push_str(&tree.to_xml());
                std::borrow::Cow::Owned(out.into_bytes())
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
struct KeptRelationship {
    id:       String,
    rel_type: String,
    /// As it was in the file.
    target:   String,
    external: bool,
    /// The part it refers to, when that was in the file.
    part:     Option<Box<KeptPart>>,
    /// The name (as read) of the part it refers to when that is not its own
    /// but the workbook's (a pivot cache, of a pivot table): the workbook
    /// keeps it, rewrites it and writes it, under that name.
    shared:   Option<String>,
}

impl KeptPart {
    /// Its name and the names of the parts it refers to, as read.
    pub(crate) fn each_path(&self, f: &mut dyn FnMut(&str)) {
        f(&self.path);
        for r in &self.relationships {
            if let Some(part) = &r.part {
                part.each_path(f);
            }
        }
    }

    /// Writes the part and the parts it refers to, each under its own name
    /// when that is free and under the next free one like it when not, and
    /// returns the name it was written under.
    pub(crate) fn write<W: io::Seek + io::Write>(
        &self,
        writer_mng: &mut WriterManager<W>,
    ) -> Result<String, XlsxError> {
        let path = free_name(writer_mng, &self.path);
        writer_mng.add_bin(&path, &self.content.bytes())?;
        writer_mng.add_content_type(&path, &self.content_type);
        if self.relationships.is_empty() {
            return Ok(path);
        }

        let mut targets = Vec::with_capacity(self.relationships.len());
        for relationship in &self.relationships {
            targets.push(match &relationship.part {
                Some(part) => {
                    let written = part.write(writer_mng)?;
                    // (As read, when it is written where it was read.)
                    if written == part.path && path == self.path {
                        relationship.target.clone()
                    } else {
                        format!("/{written}")
                    }
                }
                None => match &relationship.shared {
                    // (The workbook writes it under the name read.)
                    Some(shared) if path != self.path => format!("/{shared}"),
                    _ => relationship.target.clone(),
                },
            });
        }

        // (Written as read: with the ids read.)
        let mut rels = PartRelationships::new();
        for (r, target) in self.relationships.iter().zip(&targets) {
            rels.add_read(&r.id, &r.rel_type, target, r.external);
        }
        rels.write(&rels_path(&path), writer_mng)?;
        Ok(path)
    }

    /// Rewrites the XML of the part and the parts it refers to (but
    /// external links: their sheets are another workbook's).
    pub(crate) fn rewrite_xml(&mut self, rw: &mut dyn crate::helper::rewrite::XmlRewrite) {
        if self.path.starts_with("xl/externalLinks/") {
            return;
        }
        match &mut self.content {
            Content::Xml { tree, .. } => {
                crate::helper::rewrite::rewrite_tree(tree, rw);
            }
            Content::Bytes(_) => {}
        }
        for relationship in &mut self.relationships {
            if let Some(part) = &mut relationship.part {
                part.rewrite_xml(rw);
            }
        }
    }

    /// A part of the content `data` named `path` (in the package), written
    /// under that name when it is free.
    pub(crate) fn new(path: &str, content_type: &str, data: Vec<u8>) -> Self {
        Self {
            path: path.to_string(),
            content: Content::new(path, data),
            content_type: content_type.to_string(),
            relationships: Vec::new(),
        }
    }

    /// With a relationship (`rId1`, `rId2`...) of the type `rel_type` to
    /// `part`, whose name is `target` from it.
    pub(crate) fn with_related(mut self, rel_type: &str, target: &str, part: KeptPart) -> Self {
        self.relationships.push(KeptRelationship {
            id:       format!("rId{}", self.relationships.len() + 1),
            rel_type: rel_type.to_string(),
            target:   target.to_string(),
            external: false,
            part:     Some(Box::new(part)),
            shared:   None,
        });
        self
    }

    /// The part as a reader of the model takes it: its name as read, its
    /// content and what it refers to (but the parts the workbook holds for
    /// it: the cache of a pivot table).
    pub(crate) fn as_related(&self) -> crate::drawingml::model::RelatedPart<'_> {
        use crate::drawingml::model::{
            Relationship,
            RelatedPart,
            Target,
        };
        RelatedPart {
            name: self.path.clone(),
            data: self.content.bytes(),
            relationships: self
                .relationships
                .iter()
                .filter_map(|r| {
                    let target = match &r.part {
                        Some(part) => Target::Part(part.as_related()),
                        None if r.external => Target::External(r.target.clone()),
                        None => return None,
                    };
                    Some((
                        r.id.clone(),
                        Relationship {
                            rel_type: r.rel_type.clone(),
                            target,
                        },
                    ))
                })
                .collect(),
        }
    }

    /// The content as it will be written.
    pub(crate) fn data(&self) -> std::borrow::Cow<'_, [u8]> {
        self.content.bytes()
    }

    /// A part of the bytes `data` (never read as XML, whatever its name).
    pub(crate) fn binary(path: &str, content_type: &str, data: Vec<u8>) -> Self {
        Self {
            path: path.to_string(),
            content: Content::Bytes(data),
            content_type: content_type.to_string(),
            relationships: Vec::new(),
        }
    }

    /// The bytes, when it is kept as bytes.
    pub(crate) fn bytes_mut(&mut self) -> Option<&mut Vec<u8>> {
        match &mut self.content {
            Content::Bytes(data) => Some(data),
            Content::Xml { .. } => None,
        }
    }

    /// The content, when it is kept as bytes (not as a tree).
    pub(crate) fn bytes(&self) -> Option<&[u8]> {
        match &self.content {
            Content::Bytes(data) => Some(data),
            Content::Xml { .. } => None,
        }
    }

    /// The XML, when it is kept as a tree.
    pub(crate) fn tree(&self) -> Option<&crate::tree::Tree> {
        match &self.content {
            Content::Xml { tree, .. } => Some(tree),
            Content::Bytes(_) => None,
        }
    }

    pub(crate) fn tree_mut(&mut self) -> Option<&mut crate::tree::Tree> {
        match &mut self.content {
            Content::Xml { tree, .. } => Some(tree),
            Content::Bytes(_) => None,
        }
    }

    pub(crate) fn set_data(&mut self, data: Vec<u8>) {
        self.content = Content::new(&self.path, data);
    }

    /// Its name in the file read.
    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    /// The part it refers to by a relationship of the type ending in
    /// `rel_type` (`activeXControlBinary`).
    pub(crate) fn related(&self, rel_type: &str) -> Option<&KeptPart> {
        self.relationships
            .iter()
            .find(|r| r.rel_type.rsplit('/').next() == Some(rel_type))
            .and_then(|r| r.part.as_deref())
    }

    /// The type and the target of its relationship `id`.
    pub(crate) fn relationship(&self, id: &str) -> Option<(String, String)> {
        self.relationships
            .iter()
            .find(|r| r.id == id)
            .map(|r| (r.rel_type.clone(), r.target.clone()))
    }

    /// Makes its relationship `id` one to the address `target` outside the
    /// package, of the type `rel_type` (added when it has none).
    pub(crate) fn set_external_relationship(&mut self, id: &str, rel_type: &str, target: &str) {
        let r = KeptRelationship {
            id:       id.to_string(),
            rel_type: rel_type.to_string(),
            target:   target.to_string(),
            external: true,
            part:     None,
            shared:   None,
        };
        match self.relationships.iter_mut().find(|r| r.id == id) {
            Some(old) => *old = r,
            None => self.relationships.push(r),
        }
    }

    /// The part it refers to by the relationship `id`.
    pub(crate) fn related_by_id(&self, id: &str) -> Option<&KeptPart> {
        self.relationships
            .iter()
            .find(|r| r.id == id)
            .and_then(|r| r.part.as_deref())
    }

    pub(crate) fn related_mut(&mut self, rel_type: &str) -> Option<&mut KeptPart> {
        self.relationships
            .iter_mut()
            .find(|r| r.rel_type.rsplit('/').next() == Some(rel_type))
            .and_then(|r| r.part.as_deref_mut())
    }

    /// The content as text.
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.content.bytes()).into_owned()
    }

    /// The value of the first attribute of the local name `local` in the
    /// XML (`relId`).
    pub(crate) fn attribute_value(&self, local: &str) -> Option<String> {
        let tree = self.tree()?;
        tree.descendants(tree.root()).find_map(|n| {
            tree.attributes(n)
                .find(|(a, _)| tree.local(*a) == local && !tree.qname(*a).starts_with("xmlns"))
                .map(|(_, v)| v.to_string())
        })
    }

    /// The attributes of the local name `local` whose value is `from` given
    /// the value `to`.
    pub(crate) fn replace_attribute_value(&mut self, local: &str, from: &str, to: &str) {
        let Some(tree) = self.tree_mut() else { return };
        let found: Vec<_> = tree
            .descendants(tree.root())
            .flat_map(|n| {
                tree.attributes(n)
                    .filter(|(a, v)| tree.local(*a) == local && *v == from)
                    .map(|(a, _)| (n, tree.qname(a).to_string()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (node, qname) in found {
            tree.set_attribute(node, &qname, to);
        }
    }
}

/// Relationships of the workbook or of a sheet to parts the model has
/// nothing for (external links, slicers and timelines with their caches, the
/// properties of form controls, custom XML), kept with those parts, and the
/// elements of the workbook or sheet that refer to them (`externalReferences`,
/// `extLst`...) as they were read. They are written back with the ids read
/// when they are free ([`PartRelationships::add_read`]); the elements kept are
/// written with the ids read replaced by those written
/// ([`crate::tree::RelationshipIds`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct KeptContent {
    /// (id read, type, the part).
    list: Vec<(String, String, KeptPart)>,
    /// (name of the element, the element as read).
    xml:  Vec<(String, crate::tree::Tree)>,
    /// The namespaces the root of the part read declared (`xmlns:xr2`...):
    /// the elements kept may use them.
    namespaces: Vec<(String, String)>,
}

impl KeptContent {
    /// The names of the parts kept, as read.
    pub(crate) fn each_path(&self, f: &mut dyn FnMut(&str)) {
        for (_, _, part) in &self.list {
            part.each_path(f);
        }
    }

    /// Whether the model leaves relationships of this type out (they are
    /// kept instead).
    pub(crate) fn is_kept_type(rel_type: &str) -> bool {
        matches!(
            rel_type.rsplit('/').next(),
            Some(
                "externalLink" | "slicerCache" | "timelineCache" | "customXml" | "slicer" | "timeline" | "ctrlProp" | "control"
                    | "pivotTable" | "pivotCacheDefinition" | "connections" | "queryTable" | "powerPivotData"
            )
        )
    }

    /// Keeps the relationship `id` to the part at `path` (in the package),
    /// when the store has it.
    pub(crate) fn add(&mut self, store: &PartStore, id: &str, rel_type: &str, path: &str) {
        if let Some(part) = store.part(path) {
            self.list.push((id.to_string(), rel_type.to_string(), part));
        }
    }

    /// The parts kept: (id read, type, the part).
    pub(crate) fn parts(&self) -> impl Iterator<Item = (&str, &str, &KeptPart)> {
        self.list
            .iter()
            .map(|(id, rel_type, part)| (id.as_str(), rel_type.as_str(), part))
    }

    /// Takes the relationship `id` away (with its part).
    pub(crate) fn remove(&mut self, id: &str) {
        self.list.retain(|(read, _, _)| read != id);
    }

    /// Keeps the relationship `id` to `part` (written with that id when it
    /// is free).
    pub(crate) fn push(&mut self, id: &str, rel_type: &str, part: KeptPart) {
        self.list.push((id.to_string(), rel_type.to_string(), part));
    }

    /// Takes the elements kept with this name away.
    pub(crate) fn remove_trees(&mut self, name: &str) {
        self.xml.retain(|(n, _)| n != name);
    }

    /// Remembers the namespaces the root element `e` declares, but the
    /// default one (the kept elements are in the same).
    pub(crate) fn set_namespaces(&mut self, e: &quick_xml::events::BytesStart<'_>) {
        self.namespaces = root_namespaces(e);
    }

    /// Whether an element kept refers to the relationship `id` (`r:id`).
    pub(crate) fn refers_to(&self, id: &str) -> bool {
        self.xml.iter().any(|(_, tree)| {
            tree.descendants(tree.root())
                .any(|n| tree.attribute(n, "r:id") == Some(id))
        })
    }

    /// The namespaces the root of the part read declared, for reading the
    /// elements kept in them.
    pub(crate) fn context(&self) -> crate::tree::Context {
        crate::tree::Context::new(
            self.namespaces
                .iter()
                .map(|(k, v)| (k.strip_prefix("xmlns:").unwrap_or(k), v.as_str())),
        )
    }

    /// Keeps the element `xml` (named `name`), read in the namespaces of the
    /// root.
    pub(crate) fn add_xml(&mut self, name: &str, xml: &str) {
        let options = crate::tree::ReadOptions {
            lenient_br: name.starts_with("v:"),
            ..Default::default()
        };
        if let Ok(mut tree) = crate::tree::Tree::parse_with(xml.as_bytes(), options) {
            tree.set_context(self.context());
            self.xml.push((name.to_string(), tree));
        }
    }

    /// Keeps the element `tree` (named `name`).
    pub(crate) fn add_tree(&mut self, name: &str, tree: crate::tree::Tree) {
        self.xml.push((name.to_string(), tree));
    }

    /// Rewrites the parts and the elements kept.
    pub(crate) fn rewrite_xml(&mut self, rw: &mut dyn crate::helper::rewrite::XmlRewrite) {
        for (_, _, part) in &mut self.list {
            part.rewrite_xml(rw);
        }
        self.rewrite_kept_elements(rw);
    }

    /// Rewrites the elements kept (not the parts).
    pub(crate) fn rewrite_kept_elements(&mut self, rw: &mut dyn crate::helper::rewrite::XmlRewrite) {
        for (_, tree) in &mut self.xml {
            if crate::helper::rewrite::rewrite_tree(tree, rw) {
                crate::helper::rewrite::remove_emptied_tree(tree);
            }
        }
    }

    /// Moves the areas and cells of the elements of a sheet kept as read
    /// (custom views, the ranges users may edit, the errors not to flag, the
    /// sort, scenarios, watches, smart tags) for rows or columns inserted or
    /// removed; takes away what goes with the cells removed, and an element
    /// left with nothing in it.
    pub(crate) fn shift_elements(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        const MOVED: [&str; 6] = ["protectedRanges", "customSheetViews", "sortState", "scenarios", "cellWatches", "smartTags"];
        self.xml.retain_mut(|(name, tree)| {
            if !MOVED.contains(&name.as_str()) {
                return true;
            }
            let mut rw = crate::helper::rewrite::KeptAreaXml::new(edit);
            crate::helper::rewrite::rewrite_tree(tree, &mut rw);
            crate::helper::rewrite::remove_marked_tree(tree);
            // (These hold one or more of their children.)
            !matches!(name.as_str(), "protectedRanges" | "cellWatches" | "smartTags")
                || tree
                    .document_element()
                    .is_some_and(|e| tree.child_elements(e).next().is_some())
        });
    }

    /// The areas of the pivot tables kept (the `ref` of their `location`).
    pub(crate) fn pivot_locations(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (_, rel_type, part) in &self.list {
            if !rel_type.ends_with("/pivotTable") {
                continue;
            }
            let Some(tree) = part.tree() else { continue };
            let location = tree
                .document_element()
                .and_then(|root| tree.child_elements(root).find(|&c| tree.local_name(c) == Some("location")));
            if let Some(r) = location.and_then(|l| tree.attribute(l, "ref")) {
                out.push(r.to_string());
            }
        }
        out
    }

    /// The elements kept with this name, as read.
    pub(crate) fn trees<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a crate::tree::Tree> {
        self.xml.iter().filter(move |(n, _)| n == name).map(|(_, t)| t)
    }

    /// The type of VML shapes kept with the id `id` (`_x0000_t201`).
    pub(crate) fn shapetype(&self, id: &str) -> Option<&crate::tree::Tree> {
        self.trees("v:shapetype").find(|t| {
            t.document_element()
                .is_some_and(|e| t.attribute(e, "id") == Some(id))
        })
    }

    /// Whether elements with this name are kept.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.trees(name).next().is_some()
    }

    /// Writes the elements kept with this name.
    pub(crate) fn write_trees<W: io::Write>(&self, name: &str, writer: &mut Writer<W>) {
        for tree in self.trees(name) {
            crate::tree::write_tree(tree, writer);
        }
    }

    /// Adds the relationships kept to those of the part being written
    /// (`rels`), with the ids read when they are free, writing their parts.
    pub(crate) fn add_relationships<W: io::Seek + io::Write>(
        &self,
        rels: &mut PartRelationships,
        writer_mng: &mut WriterManager<W>,
    ) -> Result<(), XlsxError> {
        for (read, rel_type, part) in &self.list {
            let path = part.write(writer_mng)?;
            rels.add_read(read, rel_type, &format!("/{path}"), false);
        }
        Ok(())
    }
}

/// Whether the package's relationship (`_rels/.rels`) of this type goes to
/// a part the model has nothing for, kept as read: the sensitivity label
/// (`docMetadata/LabelInfo.xml`), the customized ribbon (`customUI`), add-ins
/// of the task pane... All but the workbook and its properties, which the
/// model writes, the thumbnail and the digital signatures (which would not
/// match what is written).
pub(crate) fn is_package_kept_type(rel_type: &str) -> bool {
    !matches!(
        rel_type.rsplit('/').next(),
        Some("officeDocument" | "core-properties" | "extended-properties" | "custom-properties" | "thumbnail" | "origin")
    )
}

/// The part a relationship of a part in `dir` goes to ("" for the package).
pub(crate) fn join_part(dir: &str, target: &str) -> String {
    if dir.is_empty() {
        normalize_part(target.trim_start_matches('/'))
    } else {
        join_paths(dir, target)
    }
}

fn normalize_part(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

/// The relationships of a sheet kept when an element kept as read refers to
/// them (`r:id`): pictures, printer settings (of custom views), custom
/// properties, the drawings of the pictures of headers and footers
/// (`legacyDrawingHF`). The model reads others of the same types for itself.
pub(crate) fn is_sheet_kept_target(rel_type: &str) -> bool {
    matches!(
        rel_type.rsplit('/').next(),
        Some("image" | "printerSettings" | "customProperty" | "vmlDrawing")
    )
}

/// The namespaces (`xmlns:xr9`...) a root element declares, but the default one.
pub(crate) fn root_namespaces(e: &quick_xml::events::BytesStart<'_>) -> Vec<(String, String)> {
    e.attributes()
        .with_checks(false)
        .flatten()
        .filter(|a| a.key.as_ref().starts_with(b"xmlns:"))
        .map(|a| (String::from_utf8_lossy(a.key.as_ref()).to_string(), String::from_utf8_lossy(&a.value).to_string()))
        .collect()
}

/// The name to write a part under: its own when it is free, or the next
/// free one like it (`chart3.xml` -> `chart4.xml`). While the sheets are
/// written, pictures get names of their own (`xl/media/chartImage1.png`), as
/// the pictures of the sheets are written after the drawings and would take
/// theirs; once they are, a picture keeps its name when it is free.
fn free_name<W: io::Seek + io::Write>(writer_mng: &mut WriterManager<W>, path: &str) -> String {
    let dir = directory(path);
    let ext = extension(path);
    let name = file_name(path);
    let stem = name.strip_suffix(&format!(".{ext}")).unwrap_or(name);
    let is_media = dir == PKG_MEDIA;
    let settled = writer_mng.sheets_written();
    if (!is_media || settled) && !writer_mng.check_file_exist(path) {
        return path.to_string();
    }
    let stem = if is_media && settled {
        "image"
    } else if is_media {
        "chartImage"
    } else {
        stem.trim_end_matches(|c: char| c.is_ascii_digit())
    };
    let dot_ext = if ext.is_empty() {
        String::new()
    } else {
        format!(".{ext}")
    };
    let mut index = 0;
    loop {
        index += 1;
        let new_path = format!("{dir}/{stem}{index}{dot_ext}");
        if !writer_mng.check_file_exist(&new_path) {
            return new_path;
        }
    }
}

/// The name of the relationships part of a part (`xl/tables/table1.xml` ->
/// `xl/tables/_rels/table1.xml.rels`).
pub(crate) fn relationships_path(path: &str) -> String {
    rels_path(path)
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn extension(path: &str) -> &str {
    file_name(path).rsplit_once('.').map_or("", |(_, ext)| ext)
}

fn rels_path(path: &str) -> String {
    let dir = directory(path);
    if dir.is_empty() {
        format!("_rels/{}.rels", file_name(path))
    } else {
        format!("{dir}/_rels/{}.rels", file_name(path))
    }
}

/// The relationships of a part, as read.
pub(crate) struct Relationships<'s> {
    store: &'s PartStore<'s>,
    /// The folder of the part they are of.
    dir:   String,
    list:  Vec<ReadRelationship>,
}

/// The part a relationship goes to.
pub(crate) struct Related {
    /// Its name in the package.
    pub(crate) path: String,
    /// Its content (empty when the package has no such part).
    pub(crate) data: Vec<u8>,
}

impl Related {
    /// The name of its file (`image1.png`).
    pub(crate) fn file_name(&self) -> &str {
        file_name(&self.path)
    }

    /// The extension of its file, in lower case.
    pub(crate) fn extension(&self) -> String {
        extension(&self.path).to_lowercase()
    }
}

impl Relationships<'_> {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &ReadRelationship> {
        self.list.iter()
    }

    pub(crate) fn find(&self, id: &str) -> Option<&ReadRelationship> {
        self.list.iter().find(|r| r.id == id)
    }

    /// The name in the package of the part a relationship goes to (empty
    /// for what is outside the package).
    pub(crate) fn path(&self, rel: &ReadRelationship) -> String {
        if rel.external {
            String::new()
        } else {
            join_part(&self.dir, &rel.target)
        }
    }

    /// The part the relationship `id` goes to, read.
    pub(crate) fn related(&self, id: &str) -> Option<Related> {
        let rel = self.find(id).filter(|r| !r.external)?;
        let path = self.path(rel);
        let data = self.store.xml(&path).unwrap_or_default();
        Some(Related { path, data })
    }

    /// The part the relationship `id` goes to, to keep as its bytes, with
    /// the type the package gives it.
    pub(crate) fn binary(&self, id: &str) -> Option<KeptPart> {
        let related = self.related(id)?;
        let content_type = self.store.content_type(&related.path);
        Some(KeptPart::binary(&related.path, &content_type, related.data))
    }

    /// The package they were read from.
    pub(crate) fn store(&self) -> &PartStore<'_> {
        self.store
    }
}

pub(crate) struct ReadRelationship {
    pub(crate) id:       String,
    pub(crate) rel_type: String,
    pub(crate) target:   String,
    pub(crate) external: bool,
}

pub(crate) fn read_relationships(data: &[u8]) -> Vec<ReadRelationship> {
    let mut reader = Reader::from_reader(data);
    reader.config_mut().trim_text(true);
    let mut list = Vec::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                if e.local_name().into_inner() != b"Relationship" {
                    continue;
                }
                let (Some(id), Some(rel_type), Some(target)) = (
                    get_attribute(&e, b"Id"),
                    get_attribute(&e, b"Type"),
                    get_attribute(&e, b"Target"),
                ) else {
                    continue;
                };
                let external = get_attribute(&e, b"TargetMode").as_deref() == Some("External");
                list.push(ReadRelationship {
                    id,
                    rel_type,
                    target,
                    external,
                });
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_text_of_the_formulas_changes() {
        let xml = concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            "\n",
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:ser>"#,
            r#"<c:tx><c:strRef><c:f>'A&amp;B'!$B$1</c:f></c:strRef></c:tx>"#,
            r#"<c:val><c:numRef><c:f>'A&amp;B'!$B$2:$B$4</c:f><c:numCache><c:formatCode>General</c:formatCode></c:numCache></c:numRef></c:val>"#,
            r#"</c:ser></c:chartSpace>"#,
        );
        let adjust = |sheet: &str| {
            let mut part = KeptPart::new("xl/charts/chart1.xml", "", xml.as_bytes().to_vec());
            let edit = crate::helper::rewrite::LineEdit::insert_rows(2, 1);
            let mut moved = crate::helper::formula::lines_edited(sheet, &edit);
            let mut f = crate::helper::formula::Rewriter::new(&mut moved);
            part.rewrite_xml(&mut crate::helper::rewrite::FormulaXml { host: None, f: &mut f });
            String::from_utf8(part.data().into_owned()).unwrap()
        };
        assert_eq!(adjust("A&B"), xml.replace("$B$2:$B$4", "$B$3:$B$5"));
        assert_eq!(adjust("Other"), xml);
    }
}
