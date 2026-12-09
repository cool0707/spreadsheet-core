//! An XML tree that can be edited and written back: for what the structs of
//! this crate do not read (elements and attributes they do not know, parts
//! they do not model), kept as read and written in the same place.
//!
//! Its shape is that of [xot](https://github.com/faassen/xot) (MIT; an
//! `indextree` arena and the names, namespaces and prefixes in registries),
//! cut down to what the parts of a workbook need:
//!
//! - Attributes and namespace declarations are held in their element, not as
//!   nodes of their own.
//! - The prefix of each element and attribute is kept as read, and written
//!   again: Excel names prefixes in values (`mc:Ignorable="x14ac"`, `mc:Choice
//!   Requires="a14"`), so they cannot be chosen anew on writing.
//! - No DTD or entities beyond those of XML (a workbook has none), no parser
//!   but `quick_xml`'s, no HTML and no Unicode normalization.
//!
//! [`xml_tree`](crate::xml_tree) stays as it is: a read-only tree of local
//! names, for drawing what a part holds.
//!
//! A tree read from inside a part ([`Tree::read_element`]) remembers the
//! namespaces declared around it ([`Tree::set_context`]), and declares
//! those its elements use when it is written on its own.

use std::{
    collections::HashMap,
    fmt,
    io,
};

use indextree::{
    Arena,
    NodeId,
};
use quick_xml::{
    Reader,
    Writer,
    XmlVersion,
    events::{
        BytesStart,
        Event,
    },
};

/// The nodes of a tree are named by their `NodeId` in its arena.
pub type Node = NodeId;

/// A prefix (`a` of `a:xfrm`; 0 is no prefix).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct PrefixId(u32);

/// A namespace (its URI; 0 is no namespace).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct NamespaceId(u32);

/// A local name (`xfrm` of `a:xfrm`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct LocalId(u32);

/// A qualified name as written: its prefix and local name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Name {
    pub prefix: PrefixId,
    pub local:  LocalId,
}

/// FNV-1a: the names of a part are few and short, and come from the file,
/// but a collision only costs time.
#[derive(Clone, Copy)]
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl std::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

type FnvMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<Fnv>>;

/// Strings held once each, by number. Looked up one by one while they are
/// few (most trees are a shape or less, with a handful of names), by a map
/// from then on.
#[derive(Clone, Debug, Default)]
struct Interned {
    list:  Vec<Box<str>>,
    index: Option<Box<FnvMap<Box<str>, u32>>>,
}

impl Interned {
    /// More strings than this are looked up by the map.
    const FEW: usize = 12;

    fn with_empty() -> Self {
        let mut i = Self::default();
        i.add("");
        i
    }

    fn add(&mut self, s: &str) -> u32 {
        if let Some(n) = self.get(s) {
            return n;
        }
        let n = u32::try_from(self.list.len()).expect("fewer than 2^32 names");
        self.list.push(s.into());
        if let Some(index) = &mut self.index {
            index.insert(s.into(), n);
        } else if self.list.len() > Self::FEW {
            let index = self.list.iter().zip(0..).map(|(s, n)| (s.clone(), n));
            self.index = Some(Box::new(index.collect()));
        }
        n
    }

    fn get(&self, s: &str) -> Option<u32> {
        match &self.index {
            Some(index) => index.get(s).copied(),
            None => (0..)
                .zip(&self.list)
                .find(|(_, l)| &***l == s)
                .map(|(n, _)| n),
        }
    }

    fn str(&self, n: u32) -> &str {
        &self.list[n as usize]
    }
}

/// An element: its name as written, its attributes and the namespaces it
/// declares, each in the order read.
#[derive(Clone, Debug)]
pub struct Element {
    name:       Name,
    attributes: Vec<Attribute>,
    namespaces: Vec<(PrefixId, NamespaceId)>,
    /// Read as `<a></a>` with nothing in it: written so again, not `<a/>`.
    end_tag:    bool,
}

/// An attribute; its value as it reads (unescaped).
#[derive(Clone, Debug)]
pub struct Attribute {
    name:  Name,
    value: String,
}

/// What a node of the tree is.
#[derive(Clone, Debug)]
pub enum Value {
    /// The root of the tree, above the document element (or the element read
    /// from inside a part).
    Root,
    Element(Element),
    /// Text, unescaped.
    Text(String),
    /// A `CDATA` section, written as one again.
    CData(String),
    Comment(String),
    ProcessingInstruction(String),
}

/// How to read.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadOptions {
    /// VML (and its HTML in text boxes) has `<br>` without an end: read it
    /// as an empty element, and close it where the element around it ends.
    pub lenient_br: bool,
}

/// An XML tree: an arena of nodes under a root, and the names in it.
#[derive(Clone)]
pub struct Tree {
    arena:      Arena<Value>,
    root:       NodeId,
    prefixes:   Interned,
    namespaces: Interned,
    locals:     Interned,
    /// The namespaces declared around where it was read, that its elements
    /// may use without declaring them.
    context:    Vec<(PrefixId, NamespaceId)>,
}

impl Default for Tree {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_xml())
    }
}

/// Two trees are equal when they write the same XML.
impl PartialEq for Tree {
    fn eq(&self, other: &Self) -> bool {
        self.to_xml() == other.to_xml()
    }
}

/// An error reading XML.
#[derive(Debug)]
pub enum TreeError {
    Xml(quick_xml::Error),
    /// An end tag that closes no element, or the end of the input with
    /// elements open.
    Unbalanced,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(e) => write!(f, "{e}"),
            Self::Unbalanced => f.write_str("the elements do not end where they should"),
        }
    }
}

impl std::error::Error for TreeError {}

impl From<quick_xml::Error> for TreeError {
    fn from(e: quick_xml::Error) -> Self {
        Self::Xml(e)
    }
}

impl From<quick_xml::events::attributes::AttrError> for TreeError {
    fn from(e: quick_xml::events::attributes::AttrError) -> Self {
        Self::Xml(e.into())
    }
}

impl Tree {
    /// An empty tree (a root without children).
    #[must_use]
    pub fn new() -> Self {
        let mut arena = Arena::new();
        let root = arena.new_node(Value::Root);
        Self {
            arena,
            root,
            prefixes: Interned::with_empty(),
            namespaces: Interned::with_empty(),
            locals: Interned::with_empty(),
            context: Vec::new(),
        }
    }

    // ---- names ----

    /// The name `qname` (`a:xfrm`, `col`), added to the names of the tree.
    pub fn name(&mut self, qname: &str) -> Name {
        let (prefix, local) = split_qname(qname);
        Name {
            prefix: PrefixId(self.prefixes.add(prefix)),
            local:  LocalId(self.locals.add(local)),
        }
    }

    /// The name `qname` when the tree has it (for looking it up: a name
    /// the tree does not have is on none of its nodes).
    #[must_use]
    pub fn find_name(&self, qname: &str) -> Option<Name> {
        let (prefix, local) = split_qname(qname);
        Some(Name {
            prefix: PrefixId(self.prefixes.get(prefix)?),
            local:  LocalId(self.locals.get(local)?),
        })
    }

    /// The prefix of a name (`""` for none).
    #[must_use]
    pub fn prefix_str(&self, prefix: PrefixId) -> &str {
        self.prefixes.str(prefix.0)
    }

    #[must_use]
    pub fn local_str(&self, local: LocalId) -> &str {
        self.locals.str(local.0)
    }

    #[must_use]
    pub fn namespace_str(&self, namespace: NamespaceId) -> &str {
        self.namespaces.str(namespace.0)
    }

    /// The namespace `uri`, added to the tree.
    pub fn namespace(&mut self, uri: &str) -> NamespaceId {
        NamespaceId(self.namespaces.add(uri))
    }

    /// A name as written (`a:xfrm`).
    #[must_use]
    pub fn qname(&self, name: Name) -> String {
        let prefix = self.prefix_str(name.prefix);
        let local = self.local_str(name.local);
        if prefix.is_empty() {
            local.to_string()
        } else {
            format!("{prefix}:{local}")
        }
    }

    /// The namespaces declared around where the tree was read: (prefix,
    /// URI).
    pub fn set_context<'a>(&mut self, declarations: impl IntoIterator<Item = (&'a str, &'a str)>) {
        for (prefix, uri) in declarations {
            let p = PrefixId(self.prefixes.add(prefix));
            let n = NamespaceId(self.namespaces.add(uri));
            if let Some(d) = self.context.iter_mut().find(|d| d.0 == p) {
                d.1 = n;
            } else {
                self.context.push((p, n));
            }
        }
    }

    /// The namespaces declared around where the tree was read: (prefix,
    /// URI).
    pub fn context(&self) -> impl Iterator<Item = (&str, &str)> {
        self.context
            .iter()
            .map(|(p, n)| (self.prefix_str(*p), self.namespace_str(*n)))
    }

    // ---- reading ----

    /// Reads a document (or any XML whose top elements are balanced: a
    /// fragment of several elements and text is read under the root).
    pub fn parse(xml: &[u8]) -> Result<Self, TreeError> {
        Self::parse_with(xml, ReadOptions::default())
    }

    pub fn parse_with(xml: &[u8], options: ReadOptions) -> Result<Self, TreeError> {
        let mut tree = Self::new();
        let mut reader = Reader::from_reader(xml);
        reader.config_mut().check_end_names = !options.lenient_br;
        let root = tree.root;
        let mut buf = Vec::new();
        tree.read_into(&mut reader, &mut buf, root, None, options)?;
        Ok(tree)
    }

    /// Reads the element `start` that `reader` just read (`empty`: it was
    /// `<x/>`) and what is in it, to its end: a tree with that element under
    /// its root. `context`: the namespaces declared around it.
    pub fn read_element<R: io::BufRead>(
        reader: &mut Reader<R>,
        start: &BytesStart<'_>,
        empty: bool,
        context: &[(String, String)],
    ) -> Result<Self, TreeError> {
        let mut tree = Self::new();
        tree.set_context(context.iter().map(|(p, u)| (p.as_str(), u.as_str())));
        let root = tree.root;
        let element = tree.element_from(start)?;
        let node = tree.arena.new_node(Value::Element(element));
        root.append(node, &mut tree.arena);
        if !empty {
            let mut buf = Vec::new();
            tree.read_into(reader, &mut buf, node, Some(node), ReadOptions::default())?;
        }
        Ok(tree)
    }

    /// Reads the children of `parent` until its end (`until`: the element
    /// whose end ends the reading; `None`: to the end of the input).
    fn read_into<R: io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        buf: &mut Vec<u8>,
        parent: NodeId,
        until: Option<NodeId>,
        options: ReadOptions,
    ) -> Result<(), TreeError> {
        let br = options.lenient_br.then(|| self.name("br"));
        let mut open: Vec<NodeId> = vec![parent];
        loop {
            buf.clear();
            let event = reader.read_event_into(buf)?;
            let current = *open.last().expect("the parent stays open");
            match event {
                Event::Start(e) => {
                    let element = self.element_from(&e)?;
                    let is_br = br == Some(element.name);
                    let node = self.arena.new_node(Value::Element(element));
                    current.append(node, &mut self.arena);
                    if !is_br {
                        open.push(node);
                    }
                }
                Event::Empty(e) => {
                    let element = self.element_from(&e)?;
                    let node = self.arena.new_node(Value::Element(element));
                    current.append(node, &mut self.arena);
                }
                Event::End(e) => {
                    if br.is_some() {
                        // `</br>` of a `<br>` read as empty: left out.
                        let name = self.find_name(&String::from_utf8_lossy(e.name().into_inner()));
                        if name.is_some() && name == br {
                            continue;
                        }
                    }
                    if current.children(&self.arena).next().is_none() {
                        if let Some(e) = self.element_mut(current) {
                            e.end_tag = true;
                        }
                    }
                    if open.len() == 1 {
                        if until == Some(current) {
                            return Ok(());
                        }
                        // An end that closes no element read here.
                        return Err(TreeError::Unbalanced);
                    }
                    open.pop();
                }
                Event::Text(t) => {
                    let text = t.xml10_content().map_err(quick_xml::Error::from)?;
                    self.push_text(current, &text);
                }
                Event::GeneralRef(g) => {
                    let text = match g.resolve_char_ref() {
                        Ok(Some(c)) => c.to_string(),
                        _ => match g.decode().map_err(quick_xml::Error::from)?.as_ref() {
                            "amp" => "&".into(),
                            "lt" => "<".into(),
                            "gt" => ">".into(),
                            "quot" => "\"".into(),
                            "apos" => "'".into(),
                            other => format!("&{other};"),
                        },
                    };
                    self.push_text(current, &text);
                }
                Event::CData(t) => {
                    let text = t.decode().map_err(quick_xml::Error::from)?.into_owned();
                    let node = self.arena.new_node(Value::CData(text));
                    current.append(node, &mut self.arena);
                }
                Event::Comment(t) => {
                    let text = t.decode().map_err(quick_xml::Error::from)?.into_owned();
                    let node = self.arena.new_node(Value::Comment(text));
                    current.append(node, &mut self.arena);
                }
                Event::PI(t) => {
                    let text = String::from_utf8_lossy(&t).into_owned();
                    let node = self.arena.new_node(Value::ProcessingInstruction(text));
                    current.append(node, &mut self.arena);
                }
                // The declaration is written by whoever writes the part.
                Event::Decl(_) | Event::DocType(_) => {}
                Event::Eof => {
                    return if until.is_none() && open.len() == 1 {
                        Ok(())
                    } else {
                        Err(TreeError::Unbalanced)
                    };
                }
            }
        }
    }

    /// Text after the last child of `parent`: added to it when that is text.
    fn push_text(&mut self, parent: NodeId, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = parent.children(&self.arena).next_back() {
            if let Value::Text(t) = self.arena[last].get_mut() {
                t.push_str(text);
                return;
            }
        }
        let node = self.arena.new_node(Value::Text(text.to_string()));
        parent.append(node, &mut self.arena);
    }

    fn element_from(&mut self, e: &BytesStart<'_>) -> Result<Element, TreeError> {
        let name = self.name(&String::from_utf8_lossy(e.name().into_inner()));
        let mut attributes = Vec::new();
        let mut namespaces = Vec::new();
        for a in e.attributes().with_checks(false) {
            let a = a?;
            let key = String::from_utf8_lossy(a.key.as_ref());
            let value = a.normalized_value(XmlVersion::Implicit1_0)?.into_owned();
            if key.as_ref() == "xmlns" {
                namespaces.push((PrefixId(0), self.namespace(&value)));
            } else if let Some(prefix) = key.strip_prefix("xmlns:") {
                let p = PrefixId(self.prefixes.add(prefix));
                namespaces.push((p, self.namespace(&value)));
            } else {
                let name = self.name(&key);
                attributes.push(Attribute { name, value });
            }
        }
        Ok(Element {
            name,
            attributes,
            namespaces,
            end_tag: false,
        })
    }

    // ---- nodes ----

    /// The root, above the top elements.
    #[must_use]
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The first element under the root.
    #[must_use]
    pub fn document_element(&self) -> Option<NodeId> {
        self.children(self.root).find(|&n| self.is_element(n))
    }

    #[must_use]
    pub fn value(&self, node: NodeId) -> &Value {
        self.arena[node].get()
    }

    pub fn value_mut(&mut self, node: NodeId) -> &mut Value {
        self.arena[node].get_mut()
    }

    #[must_use]
    pub fn element(&self, node: NodeId) -> Option<&Element> {
        match self.value(node) {
            Value::Element(e) => Some(e),
            _ => None,
        }
    }

    fn element_mut(&mut self, node: NodeId) -> Option<&mut Element> {
        match self.value_mut(node) {
            Value::Element(e) => Some(e),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_element(&self, node: NodeId) -> bool {
        matches!(self.value(node), Value::Element(_))
    }

    /// The name of an element.
    #[must_use]
    pub fn node_name(&self, node: NodeId) -> Option<Name> {
        self.element(node).map(|e| e.name)
    }

    /// The name of an element as written (`a:xfrm`).
    #[must_use]
    pub fn node_qname(&self, node: NodeId) -> Option<String> {
        self.node_name(node).map(|n| self.qname(n))
    }

    /// The local name of an element (`xfrm` of `a:xfrm`).
    #[must_use]
    pub fn local_name(&self, node: NodeId) -> Option<&str> {
        self.node_name(node).map(|n| self.local_str(n.local))
    }

    /// The namespace of an element (that of its prefix, where it is
    /// declared in the tree or the tree's context).
    #[must_use]
    pub fn node_namespace(&self, node: NodeId) -> Option<&str> {
        let name = self.node_name(node)?;
        let uri = std::iter::once(node)
            .chain(node.ancestors(&self.arena).skip(1))
            .filter_map(|n| self.element(n))
            .flat_map(|e| e.namespaces.iter())
            .chain(self.context.iter())
            .find(|d| d.0 == name.prefix)
            .map(|d| d.1)?;
        Some(self.namespace_str(uri))
    }

    /// Whether `node` is an element named `qname` (`a:xfrm`).
    #[must_use]
    pub fn is(&self, node: NodeId, qname: &str) -> bool {
        match (self.node_name(node), self.find_name(qname)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    #[must_use]
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.arena[node].parent()
    }

    #[must_use]
    pub fn children(&self, node: NodeId) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        node.children(&self.arena)
    }

    /// The child elements of `node`.
    pub fn child_elements(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(node).filter(|&n| self.is_element(n))
    }

    /// The first child element of `node` named `qname`.
    #[must_use]
    pub fn child(&self, node: NodeId, qname: &str) -> Option<NodeId> {
        let name = self.find_name(qname)?;
        self.children(node)
            .find(|&n| self.node_name(n) == Some(name))
    }

    /// `node` and all below it, in document order.
    pub fn descendants(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        node.descendants(&self.arena)
    }

    /// The first element named `qname` at or below `node`, in document
    /// order.
    #[must_use]
    pub fn find(&self, node: NodeId, qname: &str) -> Option<NodeId> {
        let name = self.find_name(qname)?;
        self.descendants(node)
            .find(|&n| self.node_name(n) == Some(name))
    }

    /// The elements named `qname` at or below `node`, in document order.
    #[must_use]
    pub fn find_all(&self, node: NodeId, qname: &str) -> Vec<NodeId> {
        let Some(name) = self.find_name(qname) else {
            return Vec::new();
        };
        self.descendants(node)
            .filter(|&n| self.node_name(n) == Some(name))
            .collect()
    }

    /// The first element at or below `node` whose local name is `local`,
    /// whatever its prefix.
    #[must_use]
    pub fn find_local(&self, node: NodeId, local: &str) -> Option<NodeId> {
        let local = LocalId(self.locals.get(local)?);
        self.descendants(node)
            .find(|&n| self.node_name(n).is_some_and(|m| m.local == local))
    }

    // ---- attributes ----

    /// The attributes of an element: (name, value), in order.
    pub fn attributes(&self, node: NodeId) -> impl Iterator<Item = (Name, &str)> {
        self.element(node)
            .into_iter()
            .flat_map(|e| e.attributes.iter().map(|a| (a.name, a.value.as_str())))
    }

    /// The attribute `qname` of an element (unescaped).
    #[must_use]
    pub fn attribute(&self, node: NodeId, qname: &str) -> Option<&str> {
        let name = self.find_name(qname)?;
        self.element(node)?
            .attributes
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.value.as_str())
    }

    /// Sets the attribute `qname` of an element (where it was, or after the
    /// others).
    pub fn set_attribute(&mut self, node: NodeId, qname: &str, value: impl Into<String>) {
        let name = self.name(qname);
        let value = value.into();
        let Some(e) = self.element_mut(node) else {
            return;
        };
        match e.attributes.iter_mut().find(|a| a.name == name) {
            Some(a) => a.value = value,
            None => e.attributes.push(Attribute { name, value }),
        }
    }

    /// Takes the attribute `qname` away; its value.
    pub fn remove_attribute(&mut self, node: NodeId, qname: &str) -> Option<String> {
        let name = self.find_name(qname)?;
        let e = self.element_mut(node)?;
        let i = e.attributes.iter().position(|a| a.name == name)?;
        Some(e.attributes.remove(i).value)
    }

    /// Changes the attributes of an element with `f`, which gets each
    /// qualified name and value and returns the new value, or `None` to
    /// leave it.
    pub fn rewrite_attributes(
        &mut self,
        node: NodeId,
        f: &mut dyn FnMut(&str, &str) -> Option<String>,
    ) {
        let Some(e) = self.element(node) else { return };
        let new: Vec<(usize, String)> = e
            .attributes
            .iter()
            .enumerate()
            .filter_map(|(i, a)| f(&self.qname(a.name), &a.value).map(|v| (i, v)))
            .collect();
        if let Some(e) = self.element_mut(node) {
            for (i, v) in new {
                e.attributes[i].value = v;
            }
        }
    }

    /// The namespaces an element declares: (prefix, URI).
    pub fn declarations(&self, node: NodeId) -> impl Iterator<Item = (&str, &str)> {
        self.element(node).into_iter().flat_map(|e| {
            e.namespaces
                .iter()
                .map(|(p, n)| (self.prefix_str(*p), self.namespace_str(*n)))
        })
    }

    // ---- text ----

    /// The text in `node` and below it.
    #[must_use]
    pub fn text(&self, node: NodeId) -> String {
        let mut out = String::new();
        for n in self.descendants(node) {
            if let Value::Text(t) | Value::CData(t) = self.value(n) {
                out.push_str(t);
            }
        }
        out
    }

    /// Replaces what is in `node` with the text `text`.
    pub fn set_text(&mut self, node: NodeId, text: impl Into<String>) {
        let children: Vec<NodeId> = self.children(node).collect();
        for c in children {
            c.remove_subtree(&mut self.arena);
        }
        let text = text.into();
        if !text.is_empty() {
            let t = self.arena.new_node(Value::Text(text));
            node.append(t, &mut self.arena);
        }
    }

    // ---- changing the tree ----

    /// A new element `qname`, not yet in the tree.
    pub fn new_element(&mut self, qname: &str) -> NodeId {
        let name = self.name(qname);
        self.arena.new_node(Value::Element(Element {
            name,
            attributes: Vec::new(),
            namespaces: Vec::new(),
            end_tag: false,
        }))
    }

    /// A new text node, not yet in the tree.
    pub fn new_text(&mut self, text: impl Into<String>) -> NodeId {
        self.arena.new_node(Value::Text(text.into()))
    }

    /// Puts `node` (new, or taken out of its place) last in `parent`.
    pub fn append(&mut self, parent: NodeId, node: NodeId) {
        node.detach(&mut self.arena);
        parent.append(node, &mut self.arena);
    }

    /// Puts `node` first in `parent`.
    pub fn prepend(&mut self, parent: NodeId, node: NodeId) {
        node.detach(&mut self.arena);
        parent.prepend(node, &mut self.arena);
    }

    /// Puts `node` just before `sibling`.
    pub fn insert_before(&mut self, sibling: NodeId, node: NodeId) {
        node.detach(&mut self.arena);
        sibling.insert_before(node, &mut self.arena);
    }

    /// Puts `node` just after `sibling`.
    pub fn insert_after(&mut self, sibling: NodeId, node: NodeId) {
        node.detach(&mut self.arena);
        sibling.insert_after(node, &mut self.arena);
    }

    /// Takes `node` out of its place, keeping it (to put it elsewhere).
    pub fn detach(&mut self, node: NodeId) {
        node.detach(&mut self.arena);
    }

    /// Takes `node` and all below it away.
    pub fn remove(&mut self, node: NodeId) {
        node.remove_subtree(&mut self.arena);
    }

    /// Copies `node` of `other` and all below it into this tree (not yet in
    /// its place); the names are those of this tree.
    pub fn import(&mut self, other: &Self, node: NodeId) -> NodeId {
        let value = self.import_value(other, other.value(node));
        let copy = self.arena.new_node(value);
        let children: Vec<NodeId> = other.children(node).collect();
        for c in children {
            let child = self.import(other, c);
            copy.append(child, &mut self.arena);
        }
        copy
    }

    fn import_value(&mut self, other: &Self, value: &Value) -> Value {
        let name = |tree: &mut Self, n: Name| Name {
            prefix: PrefixId(tree.prefixes.add(other.prefix_str(n.prefix))),
            local:  LocalId(tree.locals.add(other.local_str(n.local))),
        };
        match value {
            Value::Element(e) => Value::Element(Element {
                name:       name(self, e.name),
                attributes: e
                    .attributes
                    .iter()
                    .map(|a| Attribute {
                        name:  name(self, a.name),
                        value: a.value.clone(),
                    })
                    .collect(),
                namespaces: e
                    .namespaces
                    .iter()
                    .map(|(p, n)| {
                        (
                            PrefixId(self.prefixes.add(other.prefix_str(*p))),
                            NamespaceId(self.namespaces.add(other.namespace_str(*n))),
                        )
                    })
                    .collect(),
                end_tag:    e.end_tag,
            }),
            v => v.clone(),
        }
    }

    // ---- writing ----

    /// Writes what is under the root. The top elements declare the
    /// namespaces of the context they use and do not declare themselves.
    pub fn write<W: io::Write>(&self, writer: &mut Writer<W>) -> io::Result<()> {
        for top in self.children(self.root) {
            self.write_node(writer, top, true)?;
        }
        Ok(())
    }

    /// Writes `node` and what is below it; `standalone`: declaring the
    /// namespaces of the context it uses.
    pub fn write_node<W: io::Write>(
        &self,
        writer: &mut Writer<W>,
        node: NodeId,
        standalone: bool,
    ) -> io::Result<()> {
        let mut out = Vec::new();
        self.serialize(node, standalone, &mut out);
        writer.get_mut().write_all(&out)
    }

    /// The XML under the root.
    #[must_use]
    pub fn to_xml(&self) -> String {
        let mut out = Vec::new();
        for top in self.children(self.root) {
            self.serialize(top, true, &mut out);
        }
        String::from_utf8(out).expect("the tree holds strings")
    }

    /// The XML under the root, for inside an element that declares the
    /// namespaces `declared` (prefix, URI): the top elements declare the
    /// others they use.
    #[must_use]
    pub fn to_xml_within(&self, declared: &[(&str, &str)]) -> String {
        let mut out = Vec::new();
        for top in self.children(self.root) {
            let mut extra = self.context_used(top);
            extra.retain(|(p, n)| {
                !declared.contains(&(self.prefix_str(*p), self.namespace_str(*n)))
            });
            self.serialize_with(top, &extra, true, &mut out);
        }
        String::from_utf8(out).expect("the tree holds strings")
    }

    /// The XML under the root in one form, for comparing trees read from
    /// different places: every namespace declared on the top element (those
    /// its elements declare and those of the context they use), by prefix.
    /// As [`Self::to_xml`] when a prefix stands for two namespaces in it.
    #[must_use]
    pub fn canonical_xml(&self) -> String {
        let mut out = Vec::new();
        for top in self.children(self.root) {
            let mut all = self.context_used(top);
            let mut hoist = true;
            for e in self.descendants(top).filter_map(|n| self.element(n)) {
                for d in &e.namespaces {
                    match all.iter().find(|a| a.0 == d.0) {
                        Some(a) if a.1 != d.1 => hoist = false,
                        Some(_) => {}
                        None => all.push(*d),
                    }
                }
            }
            if hoist {
                all.sort_by_key(|d| self.prefix_str(d.0));
                self.serialize_with(top, &all, false, &mut out);
            } else {
                self.serialize(top, true, &mut out);
            }
        }
        String::from_utf8(out).expect("the tree holds strings")
    }

    /// The XML of `node` and what is below it.
    #[must_use]
    pub fn node_xml(&self, node: NodeId, standalone: bool) -> String {
        let mut out = Vec::new();
        self.serialize(node, standalone, &mut out);
        String::from_utf8(out).expect("the tree holds strings")
    }

    /// The prefixes of the context used at or below `node` (by an element,
    /// an attribute or the value of `mc:Ignorable` and `Requires`) and not
    /// declared there.
    fn context_used(&self, node: NodeId) -> Vec<(PrefixId, NamespaceId)> {
        if self.context.is_empty() {
            return Vec::new();
        }
        let mut used: Vec<(PrefixId, NamespaceId)> = Vec::new();
        let mark = |p: PrefixId, used: &mut Vec<(PrefixId, NamespaceId)>| {
            if let Some(d) = self.context.iter().find(|d| d.0 == p) {
                if !used.contains(d) {
                    used.push(*d);
                }
            }
        };
        for n in self.descendants(node) {
            let Some(e) = self.element(n) else { continue };
            mark(e.name.prefix, &mut used);
            for a in &e.attributes {
                // (Unprefixed attributes are in no namespace.)
                if a.name.prefix != PrefixId(0) {
                    mark(a.name.prefix, &mut used);
                }
                let local = self.local_str(a.name.local);
                if matches!(
                    local,
                    "Ignorable" | "Requires" | "ProcessContent" | "MustUnderstand"
                ) {
                    for p in a.value.split_whitespace() {
                        if let Some(p) = self.prefixes.get(p) {
                            mark(PrefixId(p), &mut used);
                        }
                    }
                }
            }
        }
        // In the order of the context; those the element declares itself
        // stay as they are.
        used.sort_by_key(|d| self.context.iter().position(|c| c == d));
        if let Some(e) = self.element(node) {
            used.retain(|d| !e.namespaces.iter().any(|own| own.0 == d.0));
        }
        used
    }

    fn serialize(&self, node: NodeId, standalone: bool, out: &mut Vec<u8>) {
        let extra = if standalone {
            self.context_used(node)
        } else {
            Vec::new()
        };
        self.serialize_with(node, &extra, true, out);
    }

    /// Writes `node` and what is below it, declaring `extra` on it; `own`:
    /// and on each element the namespaces it declares.
    fn serialize_with(
        &self,
        node: NodeId,
        extra: &[(PrefixId, NamespaceId)],
        own: bool,
        out: &mut Vec<u8>,
    ) {
        // Iterative, so that deep trees cannot run out of stack.
        enum Step {
            Open(NodeId),
            Close(NodeId),
        }
        let mut stack = vec![Step::Open(node)];
        let mut first = true;
        while let Some(step) = stack.pop() {
            match step {
                Step::Open(n) => {
                    match self.value(n) {
                        Value::Root => {
                            for c in self.children(n).rev() {
                                stack.push(Step::Open(c));
                            }
                        }
                        Value::Element(e) => {
                            out.push(b'<');
                            self.push_name(e.name, out);
                            if own {
                                for (p, uri) in &e.namespaces {
                                    self.push_declaration(*p, *uri, out);
                                }
                            }
                            if first {
                                for (p, uri) in extra {
                                    self.push_declaration(*p, *uri, out);
                                }
                            }
                            for a in &e.attributes {
                                out.push(b' ');
                                self.push_name(a.name, out);
                                out.extend_from_slice(b"=\"");
                                escape_attribute(&a.value, out);
                                out.push(b'"');
                            }
                            if n.children(&self.arena).next().is_none() && !e.end_tag {
                                out.extend_from_slice(b"/>");
                            } else {
                                out.push(b'>');
                                stack.push(Step::Close(n));
                                for c in self.children(n).rev() {
                                    stack.push(Step::Open(c));
                                }
                            }
                        }
                        Value::Text(t) => escape_text(t, out),
                        Value::CData(t) => {
                            out.extend_from_slice(b"<![CDATA[");
                            out.extend_from_slice(t.as_bytes());
                            out.extend_from_slice(b"]]>");
                        }
                        Value::Comment(t) => {
                            out.extend_from_slice(b"<!--");
                            out.extend_from_slice(t.as_bytes());
                            out.extend_from_slice(b"-->");
                        }
                        Value::ProcessingInstruction(t) => {
                            out.extend_from_slice(b"<?");
                            out.extend_from_slice(t.as_bytes());
                            out.extend_from_slice(b"?>");
                        }
                    }
                    first = false;
                }
                Step::Close(n) => {
                    if let Some(e) = self.element(n) {
                        out.extend_from_slice(b"</");
                        self.push_name(e.name, out);
                        out.push(b'>');
                    }
                }
            }
        }
    }

    fn push_name(&self, name: Name, out: &mut Vec<u8>) {
        let prefix = self.prefix_str(name.prefix);
        if !prefix.is_empty() {
            out.extend_from_slice(prefix.as_bytes());
            out.push(b':');
        }
        out.extend_from_slice(self.local_str(name.local).as_bytes());
    }

    fn push_declaration(&self, prefix: PrefixId, uri: NamespaceId, out: &mut Vec<u8>) {
        let prefix = self.prefix_str(prefix);
        if prefix.is_empty() {
            out.extend_from_slice(b" xmlns=\"");
        } else {
            out.extend_from_slice(b" xmlns:");
            out.extend_from_slice(prefix.as_bytes());
            out.extend_from_slice(b"=\"");
        }
        escape_attribute(self.namespace_str(uri), out);
        out.push(b'"');
    }
}

fn split_qname(qname: &str) -> (&str, &str) {
    qname.split_once(':').unwrap_or(("", qname))
}

/// Text as Excel writes it: `&`, `<` and `>` escaped (and `\r`, which a
/// reader would turn into `\n`).
fn escape_text(s: &str, out: &mut Vec<u8>) {
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let rep: &[u8] = match b {
            b'&' => b"&amp;",
            b'<' => b"&lt;",
            b'>' => b"&gt;",
            b'\r' => b"&#13;",
            _ => continue,
        };
        out.extend_from_slice(&s.as_bytes()[from..i]);
        out.extend_from_slice(rep);
        from = i + 1;
    }
    out.extend_from_slice(&s.as_bytes()[from..]);
}

/// An attribute's value in double quotes: also `"`, and the white space a
/// reader would turn into spaces, as character references.
fn escape_attribute(s: &str, out: &mut Vec<u8>) {
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let rep: &[u8] = match b {
            b'&' => b"&amp;",
            b'<' => b"&lt;",
            b'>' => b"&gt;",
            b'"' => b"&quot;",
            b'\n' => b"&#10;",
            b'\r' => b"&#13;",
            b'\t' => b"&#9;",
            _ => continue,
        };
        out.extend_from_slice(&s.as_bytes()[from..i]);
        out.extend_from_slice(rep);
        from = i + 1;
    }
    out.extend_from_slice(&s.as_bytes()[from..]);
}

mod unknown;

pub use unknown::Unknown;
pub(crate) use unknown::{
    NamespaceScope,
    UnknownReader,
    WrittenScope,
    declarations,
    write_tree,
};

#[cfg(test)]
mod tests;
