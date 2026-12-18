//! What an element has that its struct does not read: the child elements
//! and attributes it does not know, kept as trees with where they were
//! (after which of the children the struct knows), and written back there.
//!
//! In a struct:
//!
//! ```ignore
//! pub struct ShapeProperties {
//!     // ...
//!     unknown: Unknown,
//! }
//!
//! // Reading: every child is shown to `seen`, the ones no arm reads are
//! // given to `keep`.
//! let mut unknown = UnknownReader::default();
//! xml_read_loop!(
//!     reader,
//!     Event::Start(ref e) => {
//!         unknown.seen(e);
//!         match e.name().into_inner() {
//!             b"a:xfrm" => { /* ... */ }
//!             _ => unknown.keep(reader, e, false),
//!         }
//!     },
//!     Event::Empty(ref e) => {
//!         unknown.seen(e);
//!         match e.name().into_inner() {
//!             b"a:noFill" => { /* ... */ }
//!             _ => unknown.keep(reader, e, true),
//!         }
//!     },
//!     Event::End(ref e) => {
//!         if e.name().into_inner() == b"xdr:spPr" {
//!             self.unknown = unknown.finish();
//!             return;
//!         }
//!     },
//! );
//!
//! // Writing: after each child the struct writes.
//! let mut unknown = self.unknown.writer();
//! unknown.start(writer);
//! if let Some(v) = &self.transform2d {
//!     v.write_to(writer);
//!     unknown.after(writer, "a:xfrm");
//! }
//! // ...
//! unknown.finish(writer);
//! ```
//!
//! The trees are read with the namespaces declared around them, which the
//! reader of the part gives ([`NamespaceScope`]); they declare the ones they
//! use when the part is written, but those its writer says it declares
//! itself ([`WrittenScope`]).

use std::{
    cell::RefCell,
    fmt,
    io,
};

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use super::{
    Context,
    Node,
    Tree,
};

thread_local! {
    /// The namespaces declared around what is being read, for each scope
    /// entered: the last is the one in force.
    static READ: RefCell<Vec<Context>> = const { RefCell::new(Vec::new()) };
    /// The namespaces the part being written declares on its root.
    static WRITTEN: RefCell<Context> = const { RefCell::new(Context(None)) };
    /// `WELL_KNOWN`, shared by the trees read with it.
    static OFFICE: Context = Context::new(WELL_KNOWN);
    /// The ids of relationships written otherwise than read: (as read, as
    /// written).
    static RELATIONSHIP_IDS: RefCell<Vec<(Box<str>, String)>> = const { RefCell::new(Vec::new()) };
}

/// The prefixes Office writes, for a tree read without the namespaces
/// declared around it.
pub(crate) const WELL_KNOWN: [(&str, &str); 17] = [
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    (
        "r",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    ),
    (
        "xdr",
        "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing",
    ),
    (
        "c",
        "http://schemas.openxmlformats.org/drawingml/2006/chart",
    ),
    (
        "mc",
        "http://schemas.openxmlformats.org/markup-compatibility/2006",
    ),
    (
        "a14",
        "http://schemas.microsoft.com/office/drawing/2010/main",
    ),
    (
        "a16",
        "http://schemas.microsoft.com/office/drawing/2014/main",
    ),
    (
        "x14",
        "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main",
    ),
    (
        "x14ac",
        "http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac",
    ),
    (
        "x15",
        "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main",
    ),
    (
        "xr",
        "http://schemas.microsoft.com/office/spreadsheetml/2014/revision",
    ),
    (
        "xr2",
        "http://schemas.microsoft.com/office/spreadsheetml/2015/revision2",
    ),
    (
        "xr3",
        "http://schemas.microsoft.com/office/spreadsheetml/2016/revision3",
    ),
    ("xm", "http://schemas.microsoft.com/office/excel/2006/main"),
    ("v", "urn:schemas-microsoft-com:vml"),
    ("o", "urn:schemas-microsoft-com:office:office"),
    ("x", "urn:schemas-microsoft-com:office:excel"),
];

/// While it lives, the trees read ([`UnknownReader::keep`],
/// [`read_element`]) take the namespaces given as declared around them.
/// The reader of a part makes one from the root of the part.
pub(crate) struct NamespaceScope(());

impl NamespaceScope {
    /// The namespaces `start` declares, over those around it.
    pub(crate) fn enter(start: &BytesStart<'_>) -> Self {
        Self::enter_with(&declarations(start))
    }

    /// The namespaces of `context`, over those around it.
    pub(crate) fn enter_with(context: &Context) -> Self {
        READ.with_borrow_mut(|read| {
            let scope = match read.last() {
                Some(around) => around.with(context.iter()),
                None => context.clone(),
            };
            read.push(scope);
        });
        Self(())
    }
}

impl Drop for NamespaceScope {
    fn drop(&mut self) {
        READ.with_borrow_mut(|read| {
            read.pop();
        });
    }
}

/// While it lives, the trees written do not declare the namespaces given
/// (the part's root declares them).
pub(crate) struct WrittenScope {
    before: Context,
}

impl WrittenScope {
    pub(crate) fn enter(declared: &[(&str, &str)]) -> Self {
        Self {
            before: WRITTEN.replace(Context::new(declared.iter().copied())),
        }
    }

    /// The namespaces given declared too, with those declared already (an
    /// element inside the part declares them).
    pub(crate) fn add(declared: &[(&str, &str)]) -> Self {
        let now = WRITTEN.with_borrow(|w| w.with(declared.iter().copied()));
        Self {
            before: WRITTEN.replace(now),
        }
    }
}

impl Drop for WrittenScope {
    fn drop(&mut self) {
        WRITTEN.set(std::mem::take(&mut self.before));
    }
}

/// While it lives, the trees written have the ids of relationships given
/// in their prefixed attributes (`r:id`, `r:embed`...) written with the new
/// ones: the relationships of an object the model writes, which it does not
/// read, written with ids of their own.
pub(crate) struct RelationshipIds {
    before: Vec<(Box<str>, String)>,
}

impl RelationshipIds {
    pub(crate) fn enter(ids: Vec<(Box<str>, String)>) -> Self {
        Self {
            before: RELATIONSHIP_IDS.replace(ids),
        }
    }
}

impl Drop for RelationshipIds {
    fn drop(&mut self) {
        RELATIONSHIP_IDS.set(std::mem::take(&mut self.before));
    }
}

/// The new id of a relationship (`RelationshipIds`), for a prefixed
/// attribute.
fn new_id(ids: &[(Box<str>, String)], qname: &str, value: &str) -> Option<String> {
    if !qname.contains(':') {
        return None;
    }
    ids.iter()
        .find(|(old, _)| &**old == value)
        .map(|(_, new)| new.clone())
}

/// The namespaces a start tag declares.
pub(crate) fn declarations(start: &BytesStart<'_>) -> Context {
    let list: Vec<(&str, std::borrow::Cow<'_, str>)> = start
        .attributes()
        .with_checks(false)
        .flatten()
        .filter_map(|a| {
            let key = a.key.into_inner();
            let prefix = if key == b"xmlns" {
                ""
            } else {
                std::str::from_utf8(key.strip_prefix(b"xmlns:")?).ok()?
            };
            let uri = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()?;
            Some((prefix, uri))
        })
        .collect();
    Context::new(list.iter().map(|(prefix, uri)| (*prefix, &**uri)))
}

/// Reads the element `start` (just read by `reader`) into a tree, with the
/// namespaces declared around it ([`NamespaceScope`]; the prefixes Office
/// writes when there is none). `None` when the XML ends before it does.
pub(crate) fn read_element<R: io::BufRead>(
    reader: &mut Reader<R>,
    start: &BytesStart<'_>,
    empty: bool,
) -> Option<Tree> {
    let context = READ
        .with_borrow(|read| read.last().filter(|c| !c.is_empty()).cloned())
        .unwrap_or_else(|| OFFICE.with(Clone::clone));
    Tree::read_element(reader, start, empty, &context).ok()
}

/// Writes a tree inside the part being written: its top elements declare
/// the namespaces they use that the part does not ([`WrittenScope`]).
pub(crate) fn write_tree<W: io::Write>(tree: &Tree, writer: &mut Writer<W>) {
    let renamed = RELATIONSHIP_IDS.with_borrow(|ids| {
        if ids.is_empty() {
            return None;
        }
        let uses = |t: &Tree, n| {
            t.attributes(n)
                .any(|(k, v)| new_id(ids, t.qname(k), v).is_some())
        };
        if !tree.descendants(tree.root()).any(|n| uses(tree, n)) {
            return None;
        }
        let mut tree = tree.clone();
        let nodes: Vec<_> = tree.descendants(tree.root()).collect();
        for node in nodes {
            tree.rewrite_attributes(node, &mut |k, v| new_id(ids, k, v));
        }
        Some(tree)
    });
    let tree = renamed.as_ref().unwrap_or(tree);
    WRITTEN.with_borrow(|written| tree.write_within(writer, written).unwrap());
}

/// Whether an attribute names a relationship of the part (`o:relid`,
/// `r:id`, `o:href`).
fn refers(qname: &str) -> bool {
    let local = qname.rsplit(':').next().unwrap_or(qname);
    matches!(local, "relid" | "href") || qname == "r:id"
}

/// The namespaces declared around the element `node` of `tree` and on it:
/// those of the tree's context, then those of the elements it is in.
fn namespaces_at(tree: &Tree, node: Node) -> Context {
    let mut chain = vec![node];
    while let Some(parent) = tree.parent(chain[chain.len() - 1]) {
        chain.push(parent);
    }
    chain
        .iter()
        .rev()
        .fold(tree.context().clone(), |context, &n| {
            context.with(tree.declarations(n))
        })
}

/// A child kept: after the `n`-th (from 0) child named `name` that the
/// struct knows; `None`: before all of them.
#[derive(Clone, PartialEq)]
struct Child {
    after: Option<(Box<str>, u32)>,
    tree:  Tree,
}

#[derive(Clone, Default, PartialEq)]
struct Data {
    attributes: Vec<(Box<str>, Box<str>)>,
    /// The namespaces of the prefixes of `attributes`: (`xmlns:a14`, its
    /// name), declared where they are written when the part does not.
    namespaces: Vec<(Box<str>, Box<str>)>,
    children:   Vec<Child>,
}

/// What an element has that its struct does not read. See the module.
#[derive(Clone, Default, PartialEq)]
pub struct Unknown(Option<Box<Data>>);

impl fmt::Debug for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(data) = &self.0 else {
            return f.write_str("Unknown");
        };
        let mut d = f.debug_struct("Unknown");
        if !data.attributes.is_empty() {
            d.field("attributes", &data.attributes);
        }
        for c in &data.children {
            d.field("child", &c.tree);
        }
        d.finish()
    }
}

impl Unknown {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0
            .as_ref()
            .is_none_or(|d| d.attributes.is_empty() && d.children.is_empty())
    }

    /// The child elements kept, in the order read, each with where it was:
    /// after the `n`-th (from 0) child named so that the struct knows, or
    /// before all of them.
    pub(crate) fn placed(&self) -> impl Iterator<Item = (Option<(&str, u32)>, &Tree)> {
        self.0.iter().flat_map(|d| {
            d.children
                .iter()
                .map(|c| (c.after.as_ref().map(|(n, i)| (&**n, *i)), &c.tree))
        })
    }

    /// The child elements kept, in the order read.
    pub fn children(&self) -> impl Iterator<Item = &Tree> {
        self.0
            .iter()
            .flat_map(|d| d.children.iter().map(|c| &c.tree))
    }

    /// The child elements kept, to change them.
    pub fn children_mut(&mut self) -> impl Iterator<Item = &mut Tree> {
        self.0
            .iter_mut()
            .flat_map(|d| d.children.iter_mut().map(|c| &mut c.tree))
    }

    /// The first child kept whose element is named `qname` (`a:pattFill`).
    #[must_use]
    pub fn child(&self, qname: &str) -> Option<&Tree> {
        self.children()
            .find(|t| t.document_element().is_some_and(|e| t.is(e, qname)))
    }

    /// Takes away the children kept whose element is named `qname`; whether
    /// there was one.
    pub fn remove_children(&mut self, qname: &str) -> bool {
        let Some(data) = &mut self.0 else {
            return false;
        };
        let before = data.children.len();
        data.children.retain(|c| {
            !c.tree
                .document_element()
                .is_some_and(|e| c.tree.is(e, qname))
        });
        data.children.len() != before
    }

    /// Keeps `tree` as a child, written after the children the struct
    /// knows.
    pub fn add_child(&mut self, tree: Tree) {
        let last = self
            .0
            .as_ref()
            .and_then(|d| d.children.last())
            .and_then(|c| c.after.clone());
        self.0
            .get_or_insert_default()
            .children
            .push(Child { after: last, tree });
    }

    /// The children kept after a child named `from` that the struct knows
    /// kept after its first one named `to` instead (`None`: before all the
    /// children it knows): for a struct that writes `from` elsewhere, or
    /// no more.
    pub(crate) fn replace_after(&mut self, from: &str, to: Option<&str>) {
        let Some(data) = &mut self.0 else {
            return;
        };
        for c in &mut data.children {
            if c.after.as_ref().is_some_and(|(name, _)| &**name == from) {
                c.after = to.map(|name| (name.into(), 0));
            }
        }
    }

    /// The attributes kept: (name as written, value).
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .flat_map(|d| d.attributes.iter().map(|(k, v)| (&**k, &**v)))
    }

    /// The value of the attribute kept named `name` (as written).
    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes().find(|(k, _)| *k == name).map(|(_, v)| v)
    }

    /// Sets (`Some`) or takes away (`None`) the attribute kept named `name`:
    /// a new one is written after those read.
    pub fn set_attribute(&mut self, name: &str, value: Option<&str>) {
        match value {
            Some(v) => {
                let data = self.0.get_or_insert_default();
                match data.attributes.iter_mut().find(|(k, _)| &**k == name) {
                    Some(entry) => entry.1 = v.into(),
                    None => data.attributes.push((name.into(), v.into())),
                }
            }
            None => {
                if let Some(data) = &mut self.0 {
                    data.attributes.retain(|(k, _)| &**k != name);
                }
            }
        }
    }

    /// Keeps an attribute as read (one without a prefix, or one whose
    /// prefix the part declares where it is written).
    pub(crate) fn keep_attribute(&mut self, name: &str, value: &str) {
        self.0
            .get_or_insert_default()
            .attributes
            .push((name.into(), value.into()));
    }

    /// Keeps the attributes of `start` that are not in `known` (nor
    /// declarations of namespaces).
    pub(crate) fn read_attributes(&mut self, start: &BytesStart<'_>, known: &[&[u8]]) {
        let mut own: Option<Context> = None;
        for a in start.attributes().with_checks(false).flatten() {
            let key = a.key.as_ref();
            if known.contains(&key) || key == b"xmlns" || key.starts_with(b"xmlns:") {
                continue;
            }
            let Ok(value) = a.normalized_value(quick_xml::XmlVersion::Implicit1_0) else {
                continue;
            };
            let key = String::from_utf8_lossy(key);
            let data = self.0.get_or_insert_default();
            // Its prefix's namespace: declared on the element (as Office
            // writes `mc:Ignorable` and `a14:...` on a color), around it, or
            // one Office writes.
            if let Some((prefix, _)) = key.split_once(':').filter(|(p, _)| *p != "xml") {
                let declaration = format!("xmlns:{prefix}");
                if !data.namespaces.iter().any(|(d, _)| **d == declaration) {
                    let own = own.get_or_insert_with(|| declarations(start));
                    let uri = own
                        .get(prefix)
                        .map(str::to_string)
                        .or_else(|| {
                            READ.with_borrow(|r| {
                                r.last().and_then(|c| c.get(prefix)).map(str::to_string)
                            })
                        })
                        .or_else(|| {
                            WELL_KNOWN
                                .iter()
                                .find(|(p, _)| *p == prefix)
                                .map(|(_, u)| (*u).to_string())
                        });
                    if let Some(uri) = uri {
                        data.namespaces.push((declaration.into(), uri.into()));
                    }
                }
            }
            data.attributes.push((key.into(), value.into()));
        }
    }

    /// As [`Self::read_attributes`], of the element `node` of `tree`: the
    /// attributes whose names are not in `known`.
    pub(crate) fn read_node_attributes(&mut self, tree: &Tree, node: Node, known: &[&str]) {
        for (name, value) in tree.attributes(node) {
            let key = tree.qname(name);
            if known.contains(&key) || refers(key) {
                continue;
            }
            let data = self.0.get_or_insert_default();
            let prefix = tree.prefix(name);
            // (`mc:Ignorable` lists prefixes, which must be declared too.)
            let listed: Vec<&str> = if key.ends_with(":Ignorable") {
                value.split_whitespace().collect()
            } else {
                Vec::new()
            };
            for prefix in std::iter::once(prefix).chain(listed) {
                if prefix.is_empty() || prefix == "xml" {
                    continue;
                }
                let declaration = format!("xmlns:{prefix}");
                if !data.namespaces.iter().any(|(d, _)| **d == declaration) {
                    let uri = namespaces_at(tree, node)
                        .get(prefix)
                        .map(str::to_string)
                        .or_else(|| {
                            WELL_KNOWN
                                .iter()
                                .find(|(p, _)| *p == prefix)
                                .map(|(_, u)| (*u).to_string())
                        });
                    if let Some(uri) = uri {
                        data.namespaces.push((declaration.into(), uri.into()));
                    }
                }
            }
            data.attributes.push((key.into(), value.into()));
        }
    }

    /// Adds the attributes kept to those to write.
    pub(crate) fn write_attributes<'a>(
        &'a self,
        attributes: &mut crate::structs::AttrCollection<'a>,
    ) {
        let Some(data) = &self.0 else {
            return;
        };
        for (declaration, uri) in &data.namespaces {
            let prefix = declaration.strip_prefix("xmlns:").unwrap_or_default();
            let declared = WRITTEN.with_borrow(|w| w.get(prefix) == Some(&**uri))
                || attributes.iter().any(|a| a.0 == &**declaration);
            if !declared {
                attributes.push((&**declaration, &**uri).into());
            }
        }
        for (key, value) in self.attributes() {
            attributes.push((key, value).into());
        }
    }

    /// For writing the children kept among those the struct writes.
    pub(crate) fn writer(&self) -> UnknownWriter<'_> {
        UnknownWriter {
            children: self.0.as_ref().map_or(&[], |d| &d.children),
            written:  0,
            counts:   Vec::new(),
        }
    }
}

/// Reads the children a struct does not know. See the module.
#[derive(Default)]
pub(crate) struct UnknownReader {
    data:      Data,
    /// The last child the struct knows, and which one of its name it is.
    last:      Option<(Box<str>, u32)>,
    /// The child just seen, a known one until [`Self::keep`] is given it.
    candidate: Option<Box<str>>,
    /// How many children of each name the struct knew so far.
    counts:    Vec<(Box<str>, u32)>,
}

impl UnknownReader {
    /// A child of the element begins: called for every one of them, before
    /// the struct reads it or gives it to [`Self::keep`].
    pub(crate) fn seen(&mut self, start: &BytesStart<'_>) {
        self.settle();
        self.candidate = Some(String::from_utf8_lossy(start.name().into_inner()).into());
    }

    /// The child seen before was one the struct knows.
    fn settle(&mut self) {
        let Some(name) = self.candidate.take() else {
            return;
        };
        let n = if let Some(c) = self.counts.iter_mut().find(|c| c.0 == name) {
            c.1 += 1;
            c.1
        } else {
            self.counts.push((name.clone(), 0));
            0
        };
        self.last = Some((name, n));
    }

    /// Keeps the child just seen, which the struct does not know, reading
    /// it to its end.
    pub(crate) fn keep<R: io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        start: &BytesStart<'_>,
        empty: bool,
    ) {
        self.candidate = None;
        if let Some(tree) = read_element(reader, start, empty) {
            self.data.children.push(Child {
                after: self.last.clone(),
                tree,
            });
        }
    }

    /// As [`Self::seen`], for a child (named `qname`) of an element of a
    /// tree.
    pub(crate) fn seen_named(&mut self, qname: &str) {
        self.settle();
        self.candidate = Some(qname.into());
    }

    /// As [`Self::keep`], for the child `node` of an element of `tree`: a
    /// copy of it, with the namespaces declared around it. Not one that
    /// refers to other parts (the relationships are those of the model).
    pub(crate) fn keep_node(&mut self, tree: &Tree, node: Node) {
        self.candidate = None;
        let refers = tree
            .descendants(node)
            .any(|n| tree.attributes(n).any(|(name, _)| refers(tree.qname(name))));
        if refers {
            return;
        }
        let mut kept = Tree::new();
        kept.set_context(namespaces_at(tree, node));
        if let Some(copy) = kept.import(tree, node) {
            let root = kept.root();
            kept.append(root, copy);
            self.data.children.push(Child {
                after: self.last.clone(),
                tree:  kept,
            });
        }
    }

    /// What was kept.
    pub(crate) fn finish(self) -> Unknown {
        if self.data.children.is_empty() {
            Unknown(None)
        } else {
            Unknown(Some(Box::new(self.data)))
        }
    }

    /// What was kept, with the attributes `unknown` already holds.
    pub(crate) fn finish_into(self, unknown: &mut Unknown) {
        if !self.data.children.is_empty() {
            unknown.0.get_or_insert_default().children = self.data.children;
        }
    }
}

/// Writes the children kept among those a struct writes. See the module.
pub(crate) struct UnknownWriter<'a> {
    children: &'a [Child],
    /// The children are written in order: those before this one are.
    written:  usize,
    counts:   Vec<(&'a str, u32)>,
}

impl UnknownWriter<'_> {
    /// Before the first child the struct writes.
    pub(crate) fn start<W: io::Write>(&mut self, writer: &mut Writer<W>) {
        while let Some(c) = self.children.get(self.written) {
            if c.after.is_some() {
                break;
            }
            write_tree(&c.tree, writer);
            self.written += 1;
        }
    }

    /// After the struct wrote a child named `name`: writes the children
    /// kept that were after it, and those before it not written yet (the
    /// child they were after is not written any more).
    pub(crate) fn after<W: io::Write>(&mut self, writer: &mut Writer<W>, name: &str) {
        let n = if let Some(c) = self.counts.iter_mut().find(|c| c.0 == name) {
            c.1 += 1;
            c.1
        } else {
            // (The name lives as long as the children: one of them
            // names it, or nothing is after it.)
            let Some(key) = self.children.iter().find_map(|c| match &c.after {
                Some((k, _)) if &**k == name => Some(&**k),
                _ => None,
            }) else {
                return;
            };
            self.counts.push((key, 0));
            0
        };
        let Some(last) = self
            .children
            .iter()
            .rposition(|c| matches!(&c.after, Some((k, m)) if &**k == name && *m == n))
        else {
            return;
        };
        while self.written <= last {
            write_tree(&self.children[self.written].tree, writer);
            self.written += 1;
        }
    }

    /// After the last child the struct writes: the children kept that are
    /// not written yet.
    pub(crate) fn finish<W: io::Write>(&mut self, writer: &mut Writer<W>) {
        while let Some(c) = self.children.get(self.written) {
            write_tree(&c.tree, writer);
            self.written += 1;
        }
    }
}

/// Writes the children kept among those a struct writes, by the order the
/// schema gives the children (`order`: their names as written, known and
/// unknown): for an element whose children the model adds and removes, and
/// Excel reads only in that order. A child kept that `order` does not name
/// goes after the one it was read after.
pub(crate) struct OrderedWriter<'a> {
    children: &'a [Child],
    order:    &'static [&'static str],
    /// Where each child goes: twice the place of its name in `order`, or
    /// that of the one it was after and one more.
    keys:     Vec<usize>,
    done:     Vec<bool>,
}

impl Unknown {
    pub(crate) fn ordered(&self, order: &'static [&'static str]) -> OrderedWriter<'_> {
        let children: &[Child] = self.0.as_ref().map_or(&[], |d| &d.children);
        let place = |name: &str| order.iter().position(|o| *o == name);
        let mut keys: Vec<usize> = Vec::with_capacity(children.len());
        for (i, c) in children.iter().enumerate() {
            let own = c
                .tree
                .document_element()
                .and_then(|e| c.tree.node_qname(e))
                .and_then(place);
            let key = match (own, &c.after) {
                (Some(at), _) => at * 2,
                (None, after) => {
                    let marker = match after {
                        Some((name, _)) => place(name).map_or(usize::MAX, |at| at * 2 + 1),
                        None => 0,
                    };
                    // After the child kept just before it, read after the
                    // same known child.
                    match i.checked_sub(1) {
                        Some(p) if children[p].after == c.after => marker.max(keys[p]),
                        _ => marker,
                    }
                }
            };
            keys.push(key);
        }
        OrderedWriter {
            children,
            order,
            keys,
            done: vec![false; children.len()],
        }
    }
}

impl OrderedWriter<'_> {
    /// Before the struct writes a child named `name`: writes the children
    /// kept that go before it.
    pub(crate) fn before<W: io::Write>(&mut self, writer: &mut Writer<W>, name: &str) {
        let Some(limit) = self.order.iter().position(|o| *o == name) else {
            return;
        };
        self.write_below(writer, limit * 2);
    }

    /// After the last child the struct writes: the rest.
    pub(crate) fn finish<W: io::Write>(&mut self, writer: &mut Writer<W>) {
        self.write_below(writer, usize::MAX);
        for (i, c) in self.children.iter().enumerate() {
            if !self.done[i] {
                write_tree(&c.tree, writer);
                self.done[i] = true;
            }
        }
    }

    fn write_below<W: io::Write>(&mut self, writer: &mut Writer<W>, limit: usize) {
        // In the order of the schema; those of one place as they were read.
        let mut list: Vec<usize> = (0..self.children.len())
            .filter(|&i| !self.done[i] && self.keys[i] < limit)
            .collect();
        list.sort_by_key(|&i| self.keys[i]);
        for i in list {
            write_tree(&self.children[i].tree, writer);
            self.done[i] = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use quick_xml::events::Event;

    use super::*;

    /// A struct that knows `<k>` and `<m>`.
    fn round_trip(xml: &str, write: &[&str]) -> String {
        let mut reader = Reader::from_str(xml);
        let mut unknown = UnknownReader::default();
        let mut kept = Unknown::default();
        let mut depth = 0;
        loop {
            match reader.read_event().unwrap() {
                Event::Start(e) if depth == 0 => {
                    kept.read_attributes(&e, &[b"id"]);
                    depth = 1;
                }
                Event::Start(e) => {
                    unknown.seen(&e);
                    match e.name().into_inner() {
                        b"k" | b"m" => {
                            reader.read_to_end(e.name()).unwrap();
                        }
                        _ => unknown.keep(&mut reader, &e, false),
                    }
                }
                Event::Empty(e) => {
                    unknown.seen(&e);
                    match e.name().into_inner() {
                        b"k" | b"m" => {}
                        _ => unknown.keep(&mut reader, &e, true),
                    }
                }
                Event::End(_) | Event::Eof => break,
                _ => {}
            }
        }
        unknown.finish_into(&mut kept);

        let mut writer = Writer::new(Cursor::new(Vec::new()));
        let mut attributes: crate::structs::AttrCollection = vec![("id", "1").into()];
        kept.write_attributes(&mut attributes);
        crate::writer::driver::write_start_tag(&mut writer, "r", attributes, false);
        let mut w = kept.writer();
        w.start(&mut writer);
        for name in write {
            crate::writer::driver::write_start_tag(&mut writer, *name, vec![], true);
            w.after(&mut writer, name);
        }
        w.finish(&mut writer);
        crate::writer::driver::write_end_tag(&mut writer, "r");
        String::from_utf8(writer.into_inner().into_inner()).unwrap()
    }

    #[test]
    fn children_and_attributes_come_back_where_they_were() {
        let xml = r#"<r id="1" other="a &amp; b"><u1/><k/><u2 x="1"><deep>t</deep></u2><u3/><m/><k/><u4/></r>"#;
        assert_eq!(round_trip(xml, &["k", "m", "k"]), xml);
    }

    #[test]
    fn children_after_one_not_written_any_more_are_still_written() {
        let xml = r#"<r id="1"><k/><u1/><m/><u2/><k/><u3/></r>"#;
        // `m` is gone: what was after it is written at the next child.
        assert_eq!(
            round_trip(xml, &["k", "k"]),
            r#"<r id="1"><k/><u1/><k/><u2/><u3/></r>"#
        );
        // Nothing written: all of them at the end.
        assert_eq!(round_trip(xml, &[]), r#"<r id="1"><u1/><u2/><u3/></r>"#);
        // More written than read.
        assert_eq!(
            round_trip(xml, &["k", "m", "m", "k", "k"]),
            r#"<r id="1"><k/><u1/><m/><u2/><m/><k/><u3/><k/></r>"#
        );
    }

    #[test]
    fn children_in_the_order_of_the_schema() {
        const ORDER: [&str; 5] = ["a", "k", "b", "m", "c"];
        let read = |xml: &str| {
            let mut reader = Reader::from_str(xml);
            let mut unknown = UnknownReader::default();
            loop {
                match reader.read_event().unwrap() {
                    Event::Empty(e) => {
                        unknown.seen(&e);
                        if !matches!(e.name().into_inner(), b"k" | b"m") {
                            unknown.keep(&mut reader, &e, true);
                        }
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            unknown.finish()
        };
        let write = |unknown: &Unknown, known: &[&str]| {
            let mut writer = Writer::new(Cursor::new(Vec::new()));
            let mut w = unknown.ordered(&ORDER);
            for name in known {
                w.before(&mut writer, name);
                crate::writer::driver::write_start_tag(&mut writer, *name, vec![], true);
            }
            w.finish(&mut writer);
            String::from_utf8(writer.into_inner().into_inner()).unwrap()
        };
        let unknown = read("<r><a/><k/><b/><x/><m/><c/></r>");
        assert_eq!(write(&unknown, &["k", "m"]), "<a/><k/><b/><x/><m/><c/>");
        // The model takes one away and adds none: the order stays.
        assert_eq!(write(&unknown, &["m"]), "<a/><b/><x/><m/><c/>");
        // Read without the children the model then adds.
        let unknown = read("<r><c/><b/><x/></r>");
        assert_eq!(write(&unknown, &["k", "m"]), "<k/><b/><x/><m/><c/>");
    }

    #[test]
    fn namespaces_of_the_part() {
        let xml = r#"<r xmlns:p="urn:p" xmlns:q="urn:q"><p:u q:a="1"/></r>"#;
        let mut reader = Reader::from_str(xml);
        let Event::Start(root) = reader.read_event().unwrap() else {
            panic!()
        };
        let scope = NamespaceScope::enter(&root);
        let Event::Empty(e) = reader.read_event().unwrap() else {
            panic!()
        };
        let tree = read_element(&mut reader, &e, true).unwrap();
        drop(scope);
        let write = |tree: &Tree| {
            let mut writer = Writer::new(Vec::new());
            write_tree(tree, &mut writer);
            String::from_utf8(writer.into_inner()).unwrap()
        };
        // On its own: declaring what it uses.
        assert_eq!(
            write(&tree),
            r#"<p:u xmlns:p="urn:p" xmlns:q="urn:q" q:a="1"/>"#
        );
        // In a part that declares one of them (and another under the same
        // prefix).
        let scope = WrittenScope::enter(&[("p", "urn:p"), ("q", "urn:other")]);
        assert_eq!(write(&tree), r#"<p:u xmlns:q="urn:q" q:a="1"/>"#);
        drop(scope);
        assert_eq!(
            write(&tree),
            r#"<p:u xmlns:p="urn:p" xmlns:q="urn:q" q:a="1"/>"#
        );
    }

    #[test]
    fn well_known_prefixes_without_a_scope() {
        let mut reader = Reader::from_str(r#"<a:u r:id="rId1" zz:v="1"/>"#);
        let Event::Empty(e) = reader.read_event().unwrap() else {
            panic!()
        };
        let tree = read_element(&mut reader, &e, true).unwrap();
        assert_eq!(
            tree.to_xml(),
            concat!(
                r#"<a:u xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
                r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
                r#"r:id="rId1" zz:v="1"/>"#
            )
        );
    }
}
