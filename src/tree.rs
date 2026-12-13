//! An XML tree that can be edited and written back: for what the structs of
//! this crate do not read (elements and attributes they do not know, parts
//! they do not model), kept as read and written in the same place.
//!
//! It is made for the parts of a workbook: read once, changed in a few
//! places, written on every save, cloned with the model; from a shape of a
//! dozen nodes (of which a workbook has thousands) to a sheet of millions.
//!
//! - **Nodes** are 32 bytes each in one `Vec`, in the order read: the numbers
//!   of the parent, the siblings before and after and the first child (the last
//!   child is the one "before" the first: the siblings are a ring backwards),
//!   what the node is, and where its strings are. Walking a tree as read goes
//!   forward through memory, and until its shape is changed, finding by name is
//!   a scan of the array.
//! - **Strings** (names, values of attributes, text) lie one after another in
//!   one `String`; a node or an attribute holds where its own starts and its
//!   length. A changed string is written over the old one when it fits, and
//!   after the others when not; what is left behind is squeezed out when it is
//!   more than half.
//! - **Attributes** are in one `Vec`, a list for each element, in the order
//!   read. The declarations of namespaces are attributes like the others
//!   (`xmlns:a`), so that they stay where they were among them.
//! - **Names** are held once each, as written (`a:xfrm`: one number for prefix
//!   and local name together): Excel names prefixes in values
//!   (`mc:Ignorable="x14ac"`, `mc:Choice Requires="a14"`), so they cannot be
//!   chosen anew on writing, and a name is then compared as one number.
//!
//! So a tree is four allocations whatever its size (five with more than a
//! few names), reading makes none for a node, and a clone is as many copies
//! of memory.
//!
//! A [`Node`] names a node of one tree. It stays good while that node is in
//! the tree (or taken out, to be put elsewhere); once the node is removed
//! it names nothing: reading through it gives `None`, changing through it
//! does nothing.
//!
//! No DTD or entities beyond those of XML (a workbook has none), no parser
//! but `quick_xml`'s, no HTML and no Unicode normalization.
//!
//! A part read to be looked at rather than kept (a drawing to draw, a chart,
//! VML, a theme) is read with [`Tree::read`] and its kin, which leave out
//! elements nested too deep, and its elements are read by local name
//! ([`Element`]).
//!
//! A tree read from inside a part ([`Tree::read_element`]) remembers the
//! namespaces declared around it ([`Context`]), and declares those its
//! elements use when it is written on its own.

use std::{
    borrow::Cow,
    fmt,
    io,
    num::NonZeroU32,
    sync::Arc,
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

/// A node of a [`Tree`]. See the module for how long it names one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Node {
    /// Where it is in the nodes of the tree.
    index:      NonZeroU32,
    /// How many nodes were removed from that place before it.
    generation: u32,
}

/// A name as written (`a:xfrm`, `col`), of one [`Tree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Name(u32);

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The root of the tree, above the document element (or the element read
    /// from inside a part).
    Root,
    Element,
    Text,
    /// A `CDATA` section, written as one again.
    CData,
    Comment,
    ProcessingInstruction,
}

// What the tag of a node says when it is not the name of an element.
const ROOT: u32 = u32::MAX;
const TEXT: u32 = u32::MAX - 1;
const CDATA: u32 = u32::MAX - 2;
const COMMENT: u32 = u32::MAX - 3;
const PI: u32 = u32::MAX - 4;
/// A place no node is in (the first, and those of removed nodes).
const FREE: u32 = u32::MAX - 5;
/// The tags below are names: the node is an element.
const NAMES: u32 = FREE;

/// Where the root is.
const TOP: u32 = 1;

/// Of an element (`b`): read as `<a></a>` with nothing in it, and written so
/// again, not `<a/>`.
const END_TAG: u32 = 1;

#[derive(Clone, Copy, Default)]
struct NodeData {
    parent:     u32,
    /// The sibling before; of a first child, the last child.
    prev:       u32,
    /// The sibling after (0 for the last). Of a free place: the next one.
    next:       u32,
    first:      u32,
    /// The name of an element, or `ROOT`, `TEXT`, ...
    tag:        u32,
    /// Of an element: its first attribute. Of the others: where their
    /// string starts.
    a:          u32,
    /// Of an element: `END_TAG`. Of the others: the length of their string.
    b:          u32,
    generation: u32,
}

#[derive(Clone, Copy)]
struct Attr {
    /// `FREE` for a place no attribute is in.
    name: u32,
    off:  u32,
    len:  u32,
    /// The next attribute of the element (0 for the last).
    next: u32,
}

#[derive(Clone, Copy)]
struct NameData {
    /// See [`key`].
    key:  u64,
    off:  u32,
    /// Its length (`LENGTH`) and what it is (`XMLNS`, ...).
    bits: u32,
}

/// Of a name: its length (less than half a gigabyte).
const LENGTH: u32 = (1 << 29) - 1;
/// Of a name: it declares a namespace (`xmlns`, `xmlns:a`).
const XMLNS: u32 = 1 << 29;
/// Of a name: as an attribute, its value lists prefixes (`mc:Ignorable`).
const LISTS_PREFIXES: u32 = 1 << 30;
/// Of a name: it has a prefix.
const PREFIXED: u32 = 1 << 31;

/// More names than this are looked up by their hash (fewer one by one:
/// comparing their keys is no slower, and most trees then need no table).
const FEW: usize = 64;

/// Strings left behind are squeezed out when they are more than this (and
/// more than half of all).
const SLACK: usize = if cfg!(test) { 16 } else { 4096 };

/// The namespaces declared around where a tree was read: (prefix, URI).
/// The trees read in one place share it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Context(Option<Arc<[Declaration]>>);

/// (prefix, URI).
type Declaration = (Box<str>, Box<str>);

impl Context {
    /// (prefix, URI), `""` for the default namespace; a prefix given twice
    /// stands for the later URI.
    pub fn new<'a>(declarations: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self::default().with(declarations)
    }

    /// This context with `declarations` over it.
    #[must_use]
    pub fn with<'a>(&self, declarations: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut list: Option<Vec<Declaration>> = None;
        for (prefix, uri) in declarations {
            let list = list.get_or_insert_with(|| self.0.as_deref().unwrap_or_default().to_vec());
            match list.iter_mut().find(|d| &*d.0 == prefix) {
                Some(d) => d.1 = uri.into(),
                None => list.push((prefix.into(), uri.into())),
            }
        }
        match list {
            Some(list) if !list.is_empty() => Self(Some(list.into())),
            Some(_) => Self(None),
            None => self.clone(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        let list = self.0.as_deref().unwrap_or_default();
        list.iter().map(|(p, u)| (&**p, &**u))
    }

    /// The URI `prefix` stands for.
    #[must_use]
    pub fn get(&self, prefix: &str) -> Option<&str> {
        self.iter().find(|d| d.0 == prefix).map(|d| d.1)
    }
}

impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

/// How to read.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadOptions {
    /// VML (and its HTML in text boxes) has `<br>` without an end: read it
    /// as an empty element, and close it where the element around it ends.
    pub lenient_br: bool,
    /// What can be read of input that is not well-formed: up to the first
    /// error (or the end, elements left open), as if it ended there.
    pub partial:    bool,
    /// Elements nested deeper than this (the top element is at 1) are left
    /// out, with what is in them: for a tree a reader walks recursively,
    /// read from a file that comes from anywhere ([`MAX_DEPTH`]).
    pub max_depth:  Option<usize>,
}

/// How deep the elements of a tree read to be looked at
/// ([`Tree::read`]) are kept.
pub const MAX_DEPTH: usize = 256;

impl ReadOptions {
    /// For a tree read to be looked at ([`Tree::read`]): elements nested
    /// deeper than [`MAX_DEPTH`] left out.
    #[must_use]
    pub const fn bounded() -> Self {
        Self {
            lenient_br: false,
            partial:    false,
            max_depth:  Some(MAX_DEPTH),
        }
    }
}

/// An XML tree. See the module.
#[derive(Clone)]
pub struct Tree {
    /// The first is no node (0 is "none" in the links), the second the
    /// root.
    nodes:     Vec<NodeData>,
    /// The first is no attribute, once there is one.
    attrs:     Vec<Attr>,
    text:      String,
    names:     Vec<NameData>,
    /// The names by hash, each as its number plus one (0: none), once they
    /// are more than `FEW`. Its length is a power of two.
    index:     Vec<u32>,
    context:   Context,
    /// The first free place of `nodes` and of `attrs` (0: none).
    free_node: u32,
    free_attr: u32,
    /// How much of `text` nothing refers to.
    garbage:   usize,
    /// The nodes lie in the order of the document (as read: none was added
    /// or moved since).
    in_order:  bool,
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
    /// 4 GB or more.
    TooLarge,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(e) => write!(f, "{e}"),
            Self::Unbalanced => f.write_str("the elements do not end where they should"),
            Self::TooLarge => f.write_str("the XML is 4 GB or more"),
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

fn utf8(bytes: &[u8]) -> Result<&str, TreeError> {
    std::str::from_utf8(bytes)
        .map_err(|e| TreeError::Xml(quick_xml::encoding::EncodingError::from(e).into()))
}

const fn at(n: u32) -> usize {
    n as usize
}

fn number(n: usize) -> u32 {
    u32::try_from(n).expect("a tree holds less than 4 GB")
}

/// The length of a name (255 for more) and its first seven bytes, as one
/// number: two names of up to seven bytes (most are: `c`, `v`, `a:xfrm`,
/// `xdr:col`) are the same when their keys are, with nothing more to compare.
fn key(name: &[u8]) -> u64 {
    let mut key = u64::try_from(name.len().min(255)).unwrap_or(255);
    for b in name.iter().take(7) {
        key = (key << 8) | u64::from(*b);
    }
    key
}

/// Where a name is looked for first among those held by hash (the names of
/// a part are few, and a collision only costs time).
fn slot(key: u64, name: &[u8]) -> usize {
    let mut h = key.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for b in name.iter().skip(7) {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    at(u32::try_from(h >> 32).unwrap_or(0))
}

/// What is read from: a slice (events that borrow from it) or a reader.
trait Source {
    fn next(&mut self) -> Result<Event<'_>, quick_xml::Error>;
}

struct Slice<'a>(Reader<&'a [u8]>);

impl Source for Slice<'_> {
    fn next(&mut self) -> Result<Event<'_>, quick_xml::Error> {
        self.0.read_event()
    }
}

struct Stream<'r, R> {
    reader: &'r mut Reader<R>,
    buf:    Vec<u8>,
}

impl<R: io::BufRead> Source for Stream<'_, R> {
    fn next(&mut self) -> Result<Event<'_>, quick_xml::Error> {
        self.buf.clear();
        self.reader.read_event_into(&mut self.buf)
    }
}

/// What is written to.
trait Sink {
    fn put(&mut self, s: &str);
}

impl Sink for String {
    fn put(&mut self, s: &str) {
        self.push_str(s);
    }
}

/// A writer, and the first error writing to it.
struct Direct<'w, W> {
    writer: &'w mut W,
    result: io::Result<()>,
}

impl<W: io::Write> Sink for Direct<'_, W> {
    fn put(&mut self, s: &str) {
        if self.result.is_ok() {
            self.result = self.writer.write_all(s.as_bytes());
        }
    }
}

/// The children of a node, by their places.
#[derive(Clone)]
struct Children<'a> {
    nodes: &'a [NodeData],
    front: u32,
    back:  u32,
}

impl Iterator for Children<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let n = self.front;
        if n == 0 {
            return None;
        }
        if n == self.back {
            self.front = 0;
            self.back = 0;
        } else {
            self.front = self.nodes[at(n)].next;
        }
        Some(n)
    }
}

impl DoubleEndedIterator for Children<'_> {
    fn next_back(&mut self) -> Option<u32> {
        let n = self.back;
        if n == 0 {
            return None;
        }
        if n == self.front {
            self.front = 0;
            self.back = 0;
        } else {
            self.back = self.nodes[at(n)].prev;
        }
        Some(n)
    }
}

/// A node and all below it in document order, by their places.
#[derive(Clone)]
struct Walk<'a> {
    nodes: &'a [NodeData],
    top:   u32,
    /// The next one (0: no more).
    cur:   u32,
    /// Not 0 for a tree in order: they are the places from `cur` up to
    /// here.
    end:   u32,
}

impl Iterator for Walk<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.end != 0 {
            while self.cur < self.end {
                let n = self.cur;
                self.cur += 1;
                if self.nodes[at(n)].tag != FREE {
                    return Some(n);
                }
            }
            return None;
        }
        let n = self.cur;
        if n == 0 {
            return None;
        }
        let d = &self.nodes[at(n)];
        self.cur = if d.first == 0 {
            following(self.nodes, n, self.top)
        } else {
            d.first
        };
        Some(n)
    }
}

/// The node after `n` and all below it, in the tree under `top` (0: none).
fn following(nodes: &[NodeData], mut n: u32, top: u32) -> u32 {
    loop {
        if n == top || n == 0 {
            return 0;
        }
        let d = &nodes[at(n)];
        if d.next != 0 {
            return d.next;
        }
        n = d.parent;
    }
}

/// The attributes of an element, each with its place.
#[derive(Clone)]
struct Attrs<'a> {
    attrs: &'a [Attr],
    cur:   u32,
}

impl Iterator for Attrs<'_> {
    type Item = (u32, Attr);

    fn next(&mut self) -> Option<(u32, Attr)> {
        let n = self.cur;
        if n == 0 {
            return None;
        }
        let a = self.attrs[at(n)];
        self.cur = a.next;
        Some((n, a))
    }
}

impl Tree {
    /// An empty tree (a root without children).
    #[must_use]
    pub fn new() -> Self {
        Self::with_room(0, 0)
    }

    /// An empty tree with room for `nodes` nodes and `text` bytes of
    /// strings.
    fn with_room(nodes: usize, text: usize) -> Self {
        let none = NodeData {
            tag: FREE,
            ..NodeData::default()
        };
        let root = NodeData {
            tag: ROOT,
            ..NodeData::default()
        };
        let mut list = Vec::with_capacity(nodes + 2);
        list.extend([none, root]);
        Self {
            nodes:     list,
            attrs:     Vec::new(),
            text:      String::with_capacity(text),
            names:     Vec::new(),
            index:     Vec::new(),
            context:   Context::default(),
            free_node: 0,
            free_attr: 0,
            garbage:   0,
            in_order:  true,
        }
    }

    // ---- strings ----

    fn str(&self, off: u32, len: u32) -> &str {
        // (An empty string is nowhere: where it was may be gone.)
        if len == 0 {
            ""
        } else {
            &self.text[at(off)..at(off) + at(len)]
        }
    }

    /// Adds a string: where it is and its length.
    fn put(&mut self, s: &str) -> (u32, u32) {
        if s.is_empty() {
            return (0, 0);
        }
        let off = number(self.text.len());
        self.text.push_str(s);
        (off, number(s.len()))
    }

    /// Puts `new` in place of the string at `off`: where it is and its
    /// length.
    fn replace(&mut self, off: u32, len: u32, new: &str) -> (u32, u32) {
        let (start, old) = (at(off), at(len));
        if old == 0 {
            return self.put(new);
        }
        if start + old == self.text.len() {
            self.text.truncate(start);
            return self.put(new);
        }
        if new.len() <= old && self.text.is_char_boundary(start + new.len()) {
            self.text.replace_range(start..start + new.len(), new);
            self.garbage += old - new.len();
            return (off, number(new.len()));
        }
        self.garbage += old;
        self.put(new)
    }

    /// Squeezes out the strings nothing refers to, when they are many.
    fn tidy(&mut self) {
        if self.garbage <= SLACK || self.garbage < self.text.len() / 2 {
            return;
        }
        let old = std::mem::take(&mut self.text);
        let mut text = String::with_capacity(old.len().saturating_sub(self.garbage));
        let mut keep = |off: &mut u32, len: u32| {
            if len == 0 {
                *off = 0;
                return;
            }
            let s = &old[at(*off)..at(*off) + at(len)];
            *off = number(text.len());
            text.push_str(s);
        };
        for d in &mut self.names {
            keep(&mut d.off, d.bits & LENGTH);
        }
        for a in &mut self.attrs {
            if a.name != FREE {
                keep(&mut a.off, a.len);
            }
        }
        for d in &mut self.nodes {
            if matches!(d.tag, TEXT | CDATA | COMMENT | PI) {
                keep(&mut d.a, d.b);
            }
        }
        self.text = text;
        self.garbage = 0;
    }

    // ---- names ----

    fn name_str(&self, name: u32) -> &str {
        let d = &self.names[at(name)];
        self.str(d.off, d.bits & LENGTH)
    }

    /// Where the local name starts in a name (0 without a prefix).
    fn local_at(&self, name: u32) -> usize {
        if self.flags(name) & PREFIXED == 0 {
            return 0;
        }
        self.name_str(name).find(':').map_or(0, |colon| colon + 1)
    }

    fn name_is(&self, name: u32, qname: &str) -> bool {
        self.name_str(name) == qname
    }

    fn flags(&self, name: u32) -> u32 {
        self.names[at(name)].bits
    }

    /// Of a name that declares a namespace: its prefix (`""` for `xmlns`).
    fn declared(&self, name: u32) -> &str {
        match self.local_at(name) {
            0 => "",
            local => &self.name_str(name)[local..],
        }
    }

    fn prefix_of(&self, name: u32) -> &str {
        &self.name_str(name)[..self.local_at(name).saturating_sub(1)]
    }

    fn lookup(&self, qname: &[u8]) -> Option<u32> {
        let key = key(qname);
        let same = |d: &NameData| {
            d.key == key
                && (qname.len() <= 7 || self.str(d.off, d.bits & LENGTH).as_bytes() == qname)
        };
        if self.index.is_empty() {
            return self.names.iter().position(same).map(number);
        }
        let mask = self.index.len() - 1;
        let mut i = slot(key, qname) & mask;
        loop {
            match self.index[i] {
                0 => return None,
                n if same(&self.names[at(n - 1)]) => return Some(n - 1),
                _ => i = (i + 1) & mask,
            }
        }
    }

    fn intern(&mut self, qname: &str) -> u32 {
        match self.lookup(qname.as_bytes()) {
            Some(n) => n,
            None => self.add_name(qname),
        }
    }

    /// As [`Self::intern`], of a name as read: only a new one is checked to
    /// be UTF-8.
    fn intern_bytes(&mut self, qname: &[u8]) -> Result<u32, TreeError> {
        match self.lookup(qname) {
            Some(n) => Ok(n),
            None if qname.len() > at(LENGTH) => Err(TreeError::TooLarge),
            None => Ok(self.add_name(utf8(qname)?)),
        }
    }

    fn add_name(&mut self, qname: &str) -> u32 {
        let n = number(self.names.len());
        assert!(n < NAMES, "fewer names than nodes");
        assert!(qname.len() <= at(LENGTH), "a name of less than 512 MB");
        let (off, mut bits) = self.put(qname);
        let local = qname.split_once(':').map_or(qname, |(_, local)| {
            bits |= PREFIXED;
            local
        });
        if qname == "xmlns" || qname.starts_with("xmlns:") {
            bits |= XMLNS;
        }
        if matches!(
            local,
            "Ignorable" | "Requires" | "ProcessContent" | "MustUnderstand"
        ) {
            bits |= LISTS_PREFIXES;
        }
        self.names.push(NameData {
            key: key(qname.as_bytes()),
            off,
            bits,
        });
        if self.names.len() * 2 > self.index.len() {
            if self.names.len() > FEW {
                self.index = vec![0; (self.names.len() * 4).next_power_of_two()];
                for m in 0..=n {
                    self.index_name(m);
                }
            }
        } else {
            self.index_name(n);
        }
        n
    }

    fn index_name(&mut self, name: u32) {
        let mask = self.index.len() - 1;
        let mut i = slot(self.names[at(name)].key, self.name_str(name).as_bytes()) & mask;
        while self.index[i] != 0 {
            i = (i + 1) & mask;
        }
        self.index[i] = name + 1;
    }

    /// The name `qname` (`a:xfrm`, `col`), added to the names of the tree.
    pub fn name(&mut self, qname: &str) -> Name {
        Name(self.intern(qname))
    }

    /// The name `qname` when the tree has it (for looking it up: a name
    /// the tree does not have is on none of its nodes).
    #[must_use]
    pub fn find_name(&self, qname: &str) -> Option<Name> {
        self.lookup(qname.as_bytes()).map(Name)
    }

    /// A name as written (`a:xfrm`).
    #[must_use]
    pub fn qname(&self, name: Name) -> &str {
        if at(name.0) < self.names.len() {
            self.name_str(name.0)
        } else {
            ""
        }
    }

    /// The prefix of a name (`a` of `a:xfrm`; `""` for none).
    #[must_use]
    pub fn prefix(&self, name: Name) -> &str {
        if at(name.0) < self.names.len() {
            self.prefix_of(name.0)
        } else {
            ""
        }
    }

    /// The local name of a name (`xfrm` of `a:xfrm`).
    #[must_use]
    pub fn local(&self, name: Name) -> &str {
        if at(name.0) < self.names.len() {
            &self.name_str(name.0)[self.local_at(name.0)..]
        } else {
            ""
        }
    }

    /// The namespaces declared around where the tree was read.
    pub fn set_context(&mut self, context: Context) {
        self.context = context;
    }

    /// The namespaces declared around where the tree was read.
    #[must_use]
    pub fn context(&self) -> &Context {
        &self.context
    }

    // ---- reading ----

    /// Reads a document (or any XML whose top elements are balanced: a
    /// fragment of several elements and text is read under the root).
    ///
    /// # Errors
    ///
    /// When it is not XML, its elements do not end where they should, or it
    /// is 4 GB or more.
    pub fn parse(xml: &[u8]) -> Result<Self, TreeError> {
        Self::parse_with(xml, ReadOptions::default())
    }

    /// As [`Self::parse`], with options.
    ///
    /// # Errors
    ///
    /// When it is not XML, its elements do not end where they should, or it
    /// is 4 GB or more.
    pub fn parse_with(xml: &[u8], options: ReadOptions) -> Result<Self, TreeError> {
        // (What a tree holds is numbered in 32 bits; it holds no more nodes
        // or bytes of strings than the XML has bytes.)
        if u32::try_from(xml.len()).is_err() {
            return Err(TreeError::TooLarge);
        }
        let mut tree = Self::with_room(xml.len() / 16, xml.len() / 2);
        let mut reader = Reader::from_reader(xml);
        reader.config_mut().check_end_names = !options.lenient_br;
        tree.read_into(&mut Slice(reader), TOP, 0, false, options)?;
        tree.fit();
        Ok(tree)
    }

    /// A part read to be looked at (a drawing, a chart, VML, a theme, the
    /// relationships of a part): its elements are read by local name
    /// ([`Self::top`], [`Element`]). Elements nested deeper than
    /// [`MAX_DEPTH`] are left out, so that a reader may walk it
    /// recursively whatever the file. `None` when it is not well-formed or
    /// has no element.
    #[must_use]
    pub fn read(xml: &[u8]) -> Option<Self> {
        Self::parse_with(xml, ReadOptions::bounded())
            .ok()
            .filter(|t| t.document_element().is_some())
    }

    /// As [`Self::read`], as much of it as can be read: up to the first
    /// error, or the end with elements left open. `None` when no element
    /// was read.
    #[must_use]
    pub fn read_partial(xml: &[u8]) -> Option<Self> {
        let options = ReadOptions {
            partial: true,
            ..ReadOptions::bounded()
        };
        Self::parse_with(xml, options)
            .ok()
            .filter(|t| t.document_element().is_some())
    }

    /// As [`Self::read_partial`], with end tags not matched against their
    /// start (each end closes the innermost open element) and `<br>` read
    /// as empty: VML, which old writers do not always write well-formed.
    #[must_use]
    pub fn read_lenient(xml: &[u8]) -> Option<Self> {
        let options = ReadOptions {
            lenient_br: true,
            partial: true,
            ..ReadOptions::bounded()
        };
        Self::parse_with(xml, options)
            .ok()
            .filter(|t| t.document_element().is_some())
    }

    /// The element of the start tag `start` (or `<x/>`) alone, without what
    /// is in it: its name and attributes, for a reader that streams a part
    /// ([`Self::top`]). Attributes that cannot be read are left out.
    #[must_use]
    pub fn of_start(start: &BytesStart<'_>) -> Self {
        let mut tree = Self::new();
        // (What was read before an attribute that cannot be read is kept.)
        drop(tree.read_start(start, TOP));
        tree.fit();
        tree
    }

    /// The element `start` that `reader` (which streams a part) just read
    /// (`empty`: it was `<x/>`) and what is in it, to look at as
    /// [`Self::read_partial`] reads a part: what was read when the part
    /// ends before it does or is not well-formed.
    #[must_use]
    pub fn read_subtree<R: io::BufRead>(
        reader: &mut Reader<R>,
        start: &BytesStart<'_>,
        empty: bool,
    ) -> Self {
        let options = ReadOptions {
            partial: true,
            ..ReadOptions::bounded()
        };
        Self::read_element_with(reader, start, empty, &Context::default(), options)
            .unwrap_or_default()
    }

    /// Reads the element `start` that `reader` just read (`empty`: it was
    /// `<x/>`) and what is in it, to its end: a tree with that element under
    /// its root. `context`: the namespaces declared around it.
    ///
    /// # Errors
    ///
    /// When it is not XML, or the input ends before the element does.
    pub fn read_element<R: io::BufRead>(
        reader: &mut Reader<R>,
        start: &BytesStart<'_>,
        empty: bool,
        context: &Context,
    ) -> Result<Self, TreeError> {
        Self::read_element_with(reader, start, empty, context, ReadOptions::default())
    }

    /// As [`Self::read_element`], with `options` (VML's `<br>`).
    ///
    /// # Errors
    ///
    /// When it is not XML, or the input ends before the element does.
    pub fn read_element_with<R: io::BufRead>(
        reader: &mut Reader<R>,
        start: &BytesStart<'_>,
        empty: bool,
        context: &Context,
        options: ReadOptions,
    ) -> Result<Self, TreeError> {
        let mut tree = Self::new();
        tree.context = context.clone();
        let element = match tree.read_start(start, TOP) {
            Ok(element) => element,
            Err(e) if !options.partial => return Err(e),
            Err(_) => return Ok(tree),
        };
        if !empty {
            let mut source = Stream {
                reader,
                buf: Vec::new(),
            };
            tree.read_into(&mut source, element, 1, true, options)?;
        }
        tree.fit();
        Ok(tree)
    }

    /// Gives back the room reading left over: a workbook keeps thousands of
    /// small trees.
    fn fit(&mut self) {
        self.nodes.shrink_to_fit();
        self.attrs.shrink_to_fit();
        self.text.shrink_to_fit();
        self.names.shrink_to_fit();
    }

    /// Reads the children of `top` (`depth` deep: 0 for the root) until its
    /// end (`until`; or to the end of the input). Read `partial`ly, an
    /// error ends it as the end of the input would.
    fn read_into<S: Source>(
        &mut self,
        source: &mut S,
        top: u32,
        depth: usize,
        until: bool,
        options: ReadOptions,
    ) -> Result<(), TreeError> {
        match self.read_children(source, top, depth, until, options) {
            Err(_) if options.partial => Ok(()),
            out => out,
        }
    }

    fn read_children<S: Source>(
        &mut self,
        source: &mut S,
        top: u32,
        mut depth: usize,
        until: bool,
        options: ReadOptions,
    ) -> Result<(), TreeError> {
        let br = |name: &[u8]| options.lenient_br && name == b"br";
        let max = options.max_depth.unwrap_or(usize::MAX);
        let mut current = top;
        // Elements open below `max_depth`, left out.
        let mut skipped = 0usize;
        loop {
            let event = source.next()?;
            if skipped > 0 {
                match event {
                    Event::Start(e) if !br(e.name().into_inner()) => skipped += 1,
                    Event::End(e) if !br(e.name().into_inner()) => skipped -= 1,
                    Event::Eof => {
                        return if options.partial {
                            Ok(())
                        } else {
                            Err(TreeError::Unbalanced)
                        };
                    }
                    _ => {}
                }
                continue;
            }
            match event {
                Event::Start(e) if depth >= max && !br(e.name().into_inner()) => skipped = 1,
                Event::Start(e) | Event::Empty(e) if depth >= max => drop(e),
                Event::Start(e) => {
                    let node = self.read_start(&e, current)?;
                    if !br(e.name().into_inner()) {
                        current = node;
                        depth += 1;
                    }
                }
                Event::Empty(e) => {
                    self.read_start(&e, current)?;
                }
                Event::End(e) => {
                    // `</br>` of a `<br>` read as empty: left out.
                    if br(e.name().into_inner()) {
                        continue;
                    }
                    let d = &mut self.nodes[at(current)];
                    if d.first == 0 && d.tag < NAMES {
                        d.b |= END_TAG;
                    }
                    if current == top {
                        // (Not `until`: an end that closes no element.)
                        return if until {
                            Ok(())
                        } else {
                            Err(TreeError::Unbalanced)
                        };
                    }
                    current = d.parent;
                    depth -= 1;
                }
                Event::Text(t) => {
                    let bytes: &[u8] = &t;
                    if bytes.contains(&b'\r') {
                        let text = t.xml10_content().map_err(quick_xml::Error::from)?;
                        self.read_text(current, &text);
                    } else {
                        self.read_text(current, utf8(bytes)?);
                    }
                }
                Event::GeneralRef(g) => {
                    let mut one = [0; 4];
                    let text: &str = match g.resolve_char_ref() {
                        Ok(Some(c)) => c.encode_utf8(&mut one),
                        _ => match utf8(&g)? {
                            "amp" => "&",
                            "lt" => "<",
                            "gt" => ">",
                            "quot" => "\"",
                            "apos" => "'",
                            other => {
                                self.read_text(current, "&");
                                self.read_text(current, other);
                                ";"
                            }
                        },
                    };
                    self.read_text(current, text);
                }
                Event::CData(t) => self.read_leaf(current, CDATA, utf8(&t)?),
                Event::Comment(t) => self.read_leaf(current, COMMENT, utf8(&t)?),
                Event::PI(t) => self.read_leaf(current, PI, utf8(&t)?),
                // The declaration is written by whoever writes the part.
                Event::Decl(_) | Event::DocType(_) => {}
                Event::Eof => {
                    return if !until && current == top {
                        Ok(())
                    } else {
                        Err(TreeError::Unbalanced)
                    };
                }
            }
        }
    }

    /// The element of a start tag, as the last child of `parent`.
    fn read_start(&mut self, e: &BytesStart<'_>, parent: u32) -> Result<u32, TreeError> {
        let name = self.intern_bytes(e.name().into_inner())?;
        let node = self.push_node(name, 0, 0);
        self.link_last(parent, node);
        let mut last = 0;
        for a in e.attributes().with_checks(false) {
            let a = a?;
            let name = self.intern_bytes(a.key.into_inner())?;
            let raw: &[u8] = &a.value;
            let (off, len) = if raw
                .iter()
                .any(|b| matches!(b, b'&' | b'\t' | b'\n' | b'\r'))
            {
                let value = a.normalized_value(XmlVersion::Implicit1_0)?;
                self.put(&value)
            } else {
                self.put(utf8(raw)?)
            };
            let attr = self.new_attr(Attr {
                name,
                off,
                len,
                next: 0,
            });
            if last == 0 {
                self.nodes[at(node)].a = attr;
            } else {
                self.attrs[at(last)].next = attr;
            }
            last = attr;
        }
        Ok(node)
    }

    /// Text after the last child of `parent`: added to it when that is text.
    fn read_text(&mut self, parent: u32, text: &str) {
        if text.is_empty() {
            return;
        }
        let first = self.nodes[at(parent)].first;
        if first != 0 {
            let last = self.nodes[at(first)].prev;
            let d = self.nodes[at(last)];
            if d.tag == TEXT {
                if at(d.a) + at(d.b) != self.text.len() {
                    self.garbage += at(d.b);
                    self.nodes[at(last)].a = number(self.text.len());
                    self.text.extend_from_within(at(d.a)..at(d.a) + at(d.b));
                }
                self.text.push_str(text);
                self.nodes[at(last)].b = number(at(d.b) + text.len());
                return;
            }
        }
        self.read_leaf(parent, TEXT, text);
    }

    fn read_leaf(&mut self, parent: u32, tag: u32, s: &str) {
        let (off, len) = self.put(s);
        let node = self.push_node(tag, off, len);
        self.link_last(parent, node);
    }

    // ---- places ----

    /// A new node after all the others (reading: in the order of the
    /// document).
    fn push_node(&mut self, tag: u32, a: u32, b: u32) -> u32 {
        let n = number(self.nodes.len());
        self.nodes.push(NodeData {
            tag,
            a,
            b,
            ..NodeData::default()
        });
        n
    }

    /// A new node where there is room.
    fn new_node(&mut self, tag: u32, a: u32, b: u32) -> u32 {
        self.in_order = false;
        let n = self.free_node;
        if n == 0 {
            return self.push_node(tag, a, b);
        }
        let d = &mut self.nodes[at(n)];
        self.free_node = d.next;
        *d = NodeData {
            tag,
            a,
            b,
            generation: d.generation,
            ..NodeData::default()
        };
        n
    }

    fn new_attr(&mut self, attr: Attr) -> u32 {
        let n = self.free_attr;
        if n != 0 {
            self.free_attr = self.attrs[at(n)].next;
            self.attrs[at(n)] = attr;
            return n;
        }
        if self.attrs.is_empty() {
            self.attrs.push(Attr {
                name: FREE,
                off:  0,
                len:  0,
                next: 0,
            });
        }
        self.attrs.push(attr);
        number(self.attrs.len() - 1)
    }

    fn free_attr(&mut self, n: u32) {
        let a = &mut self.attrs[at(n)];
        self.garbage += at(a.len);
        *a = Attr {
            name: FREE,
            off:  0,
            len:  0,
            next: self.free_attr,
        };
        self.free_attr = n;
    }

    /// Frees the place of one node (and its attributes).
    fn free_node(&mut self, n: u32) {
        let d = self.nodes[at(n)];
        if d.tag < NAMES {
            let mut a = d.a;
            while a != 0 {
                let next = self.attrs[at(a)].next;
                self.free_attr(a);
                a = next;
            }
        } else if d.tag != ROOT {
            self.garbage += at(d.b);
        }
        self.nodes[at(n)] = NodeData {
            tag: FREE,
            next: self.free_node,
            generation: d.generation.wrapping_add(1),
            ..NodeData::default()
        };
        self.free_node = n;
    }

    /// Frees `top` (taken out of its place) and all below it.
    fn free_subtree(&mut self, top: u32) {
        let mut n = top;
        loop {
            while self.nodes[at(n)].first != 0 {
                n = self.nodes[at(n)].first;
            }
            // `n` has no children (left): it goes, and so does each parent
            // whose last child it was.
            loop {
                let d = self.nodes[at(n)];
                self.free_node(n);
                if n == top {
                    return;
                }
                if d.next != 0 {
                    n = d.next;
                    break;
                }
                n = d.parent;
            }
        }
    }

    /// Frees the children of `n`.
    fn clear(&mut self, n: u32) {
        loop {
            let first = self.nodes[at(n)].first;
            if first == 0 {
                return;
            }
            self.unlink(first);
            self.free_subtree(first);
        }
    }

    // ---- links (of nodes that are in no place: new, or unlinked) ----

    fn link_last(&mut self, parent: u32, node: u32) {
        let first = self.nodes[at(parent)].first;
        if first == 0 {
            self.nodes[at(parent)].first = node;
            self.nodes[at(node)].prev = node;
        } else {
            let last = self.nodes[at(first)].prev;
            self.nodes[at(last)].next = node;
            self.nodes[at(node)].prev = last;
            self.nodes[at(first)].prev = node;
        }
        self.nodes[at(node)].parent = parent;
        self.nodes[at(node)].next = 0;
    }

    fn link_first(&mut self, parent: u32, node: u32) {
        let first = self.nodes[at(parent)].first;
        if first == 0 {
            self.nodes[at(node)].prev = node;
        } else {
            self.nodes[at(node)].prev = self.nodes[at(first)].prev;
            self.nodes[at(first)].prev = node;
        }
        self.nodes[at(node)].next = first;
        self.nodes[at(node)].parent = parent;
        self.nodes[at(parent)].first = node;
    }

    fn link_before(&mut self, sibling: u32, node: u32) {
        let NodeData { parent, prev, .. } = self.nodes[at(sibling)];
        self.nodes[at(node)].prev = prev;
        self.nodes[at(node)].next = sibling;
        self.nodes[at(node)].parent = parent;
        self.nodes[at(sibling)].prev = node;
        if self.nodes[at(parent)].first == sibling {
            self.nodes[at(parent)].first = node;
        } else {
            self.nodes[at(prev)].next = node;
        }
    }

    fn link_after(&mut self, sibling: u32, node: u32) {
        let NodeData { parent, next, .. } = self.nodes[at(sibling)];
        self.nodes[at(node)].prev = sibling;
        self.nodes[at(node)].next = next;
        self.nodes[at(node)].parent = parent;
        self.nodes[at(sibling)].next = node;
        if next == 0 {
            let first = self.nodes[at(parent)].first;
            self.nodes[at(first)].prev = node;
        } else {
            self.nodes[at(next)].prev = node;
        }
    }

    fn unlink(&mut self, node: u32) {
        let d = self.nodes[at(node)];
        if d.parent == 0 {
            return;
        }
        let first = self.nodes[at(d.parent)].first;
        if first == node {
            self.nodes[at(d.parent)].first = d.next;
            if d.next != 0 {
                self.nodes[at(d.next)].prev = d.prev;
            }
        } else {
            self.nodes[at(d.prev)].next = d.next;
            if d.next == 0 {
                self.nodes[at(first)].prev = d.prev;
            } else {
                self.nodes[at(d.next)].prev = d.prev;
            }
        }
        let d = &mut self.nodes[at(node)];
        d.parent = 0;
        d.prev = 0;
        d.next = 0;
    }

    /// Whether `node` can be put in `parent`: an element or the root, that
    /// is not `node` itself nor in it.
    fn can_hold(&self, parent: u32, node: u32) -> bool {
        let p = &self.nodes[at(parent)];
        if (p.tag >= NAMES && p.tag != ROOT) || self.nodes[at(node)].tag == ROOT {
            return false;
        }
        let mut up = parent;
        while up != 0 {
            if up == node {
                return false;
            }
            if self.nodes[at(node)].first == 0 {
                break;
            }
            up = self.nodes[at(up)].parent;
        }
        true
    }

    // ---- nodes ----

    fn handle(&self, n: u32) -> Node {
        Node {
            index:      NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN),
            generation: self.nodes[at(n)].generation,
        }
    }

    /// The place of a node that is in the tree.
    fn live(&self, node: Node) -> Option<u32> {
        let n = node.index.get();
        let d = self.nodes.get(at(n))?;
        (d.generation == node.generation && d.tag != FREE).then_some(n)
    }

    /// The place of a node that is an element.
    fn el(&self, node: Node) -> Option<u32> {
        self.live(node).filter(|&n| self.nodes[at(n)].tag < NAMES)
    }

    fn children_of(&self, n: u32) -> Children<'_> {
        let first = self.nodes[at(n)].first;
        Children {
            nodes: &self.nodes,
            front: first,
            back:  self.nodes[at(first)].prev,
        }
    }

    fn walk(&self, top: u32) -> Walk<'_> {
        let end = if self.in_order {
            match following(&self.nodes, top, 0) {
                0 => number(self.nodes.len()),
                n => n,
            }
        } else {
            0
        };
        Walk {
            nodes: &self.nodes,
            top,
            cur: top,
            end,
        }
    }

    fn attrs_of(&self, n: u32) -> Attrs<'_> {
        let d = &self.nodes[at(n)];
        Attrs {
            attrs: &self.attrs,
            cur:   if d.tag < NAMES { d.a } else { 0 },
        }
    }

    /// The root, above the top elements.
    #[must_use]
    pub fn root(&self) -> Node {
        self.handle(TOP)
    }

    /// The first element under the root.
    #[must_use]
    pub fn document_element(&self) -> Option<Node> {
        self.children_of(TOP)
            .find(|&n| self.nodes[at(n)].tag < NAMES)
            .map(|n| self.handle(n))
    }

    /// What `node` is; `None` when it is no longer in the tree.
    #[must_use]
    pub fn kind(&self, node: Node) -> Option<Kind> {
        Some(match self.nodes[at(self.live(node)?)].tag {
            ROOT => Kind::Root,
            TEXT => Kind::Text,
            CDATA => Kind::CData,
            COMMENT => Kind::Comment,
            PI => Kind::ProcessingInstruction,
            _ => Kind::Element,
        })
    }

    #[must_use]
    pub fn is_element(&self, node: Node) -> bool {
        self.el(node).is_some()
    }

    /// The name of an element.
    #[must_use]
    pub fn node_name(&self, node: Node) -> Option<Name> {
        self.el(node).map(|n| Name(self.nodes[at(n)].tag))
    }

    /// The name of an element as written (`a:xfrm`).
    #[must_use]
    pub fn node_qname(&self, node: Node) -> Option<&str> {
        self.el(node).map(|n| self.name_str(self.nodes[at(n)].tag))
    }

    /// The local name of an element (`xfrm` of `a:xfrm`).
    #[must_use]
    pub fn local_name(&self, node: Node) -> Option<&str> {
        self.node_name(node).map(|n| self.local(n))
    }

    /// The namespace of an element (that of its prefix, where it is
    /// declared in the tree or the tree's context).
    #[must_use]
    pub fn node_namespace(&self, node: Node) -> Option<&str> {
        let mut n = self.el(node)?;
        let prefix = self.prefix_of(self.nodes[at(n)].tag);
        while n != 0 {
            for (_, a) in self.attrs_of(n) {
                if self.flags(a.name) & XMLNS != 0 && self.declared(a.name) == prefix {
                    return Some(self.str(a.off, a.len));
                }
            }
            n = self.nodes[at(n)].parent;
        }
        self.context.get(prefix)
    }

    /// Whether `node` is an element named `qname` (`a:xfrm`).
    #[must_use]
    pub fn is(&self, node: Node, qname: &str) -> bool {
        self.el(node)
            .is_some_and(|n| self.name_is(self.nodes[at(n)].tag, qname))
    }

    /// The node `node` is in (`None` for the root, and for a node taken
    /// out).
    #[must_use]
    pub fn parent(&self, node: Node) -> Option<Node> {
        match self.nodes[at(self.live(node)?)].parent {
            0 => None,
            p => Some(self.handle(p)),
        }
    }

    #[must_use]
    pub fn first_child(&self, node: Node) -> Option<Node> {
        match self.nodes[at(self.live(node)?)].first {
            0 => None,
            c => Some(self.handle(c)),
        }
    }

    #[must_use]
    pub fn last_child(&self, node: Node) -> Option<Node> {
        match self.nodes[at(self.live(node)?)].first {
            0 => None,
            c => Some(self.handle(self.nodes[at(c)].prev)),
        }
    }

    #[must_use]
    pub fn next_sibling(&self, node: Node) -> Option<Node> {
        match self.nodes[at(self.live(node)?)].next {
            0 => None,
            s => Some(self.handle(s)),
        }
    }

    #[must_use]
    pub fn previous_sibling(&self, node: Node) -> Option<Node> {
        let n = self.live(node)?;
        let d = &self.nodes[at(n)];
        (d.parent != 0 && self.nodes[at(d.parent)].first != n).then(|| self.handle(d.prev))
    }

    #[must_use]
    pub fn children(&self, node: Node) -> impl DoubleEndedIterator<Item = Node> + '_ {
        // (The first place has no children.)
        self.children_of(self.live(node).unwrap_or(0))
            .map(|n| self.handle(n))
    }

    /// The child elements of `node`.
    pub fn child_elements(&self, node: Node) -> impl Iterator<Item = Node> + '_ {
        self.children_of(self.live(node).unwrap_or(0))
            .filter(|&n| self.nodes[at(n)].tag < NAMES)
            .map(|n| self.handle(n))
    }

    /// The first child element of `node` named `qname`.
    #[must_use]
    pub fn child(&self, node: Node, qname: &str) -> Option<Node> {
        let name = self.lookup(qname.as_bytes())?;
        self.children_of(self.live(node)?)
            .find(|&n| self.nodes[at(n)].tag == name)
            .map(|n| self.handle(n))
    }

    /// `node` and all below it, in document order.
    pub fn descendants(&self, node: Node) -> impl Iterator<Item = Node> + '_ {
        self.live(node)
            .into_iter()
            .flat_map(|n| self.walk(n))
            .map(|n| self.handle(n))
    }

    /// The first element named `qname` at or below `node`, in document
    /// order.
    #[must_use]
    pub fn find(&self, node: Node, qname: &str) -> Option<Node> {
        let name = self.lookup(qname.as_bytes())?;
        self.walk(self.live(node)?)
            .find(|&n| self.nodes[at(n)].tag == name)
            .map(|n| self.handle(n))
    }

    /// The elements named `qname` at or below `node`, in document order.
    #[must_use]
    pub fn find_all(&self, node: Node, qname: &str) -> Vec<Node> {
        let (Some(top), Some(name)) = (self.live(node), self.lookup(qname.as_bytes())) else {
            return Vec::new();
        };
        self.walk(top)
            .filter(|&n| self.nodes[at(n)].tag == name)
            .map(|n| self.handle(n))
            .collect()
    }

    /// The first element at or below `node` whose local name is `local`,
    /// whatever its prefix.
    #[must_use]
    pub fn find_local(&self, node: Node, local: &str) -> Option<Node> {
        let top = self.live(node)?;
        // The names with that local name (one, but for a part that writes
        // an element under two prefixes).
        let mut names = (0..number(self.names.len())).filter(|&n| self.local(Name(n)) == local);
        let name = names.next()?;
        let others: Vec<u32> = names.collect();
        self.walk(top)
            .find(|&n| {
                let tag = self.nodes[at(n)].tag;
                tag == name || others.contains(&tag)
            })
            .map(|n| self.handle(n))
    }

    // ---- attributes ----

    /// The attributes of an element: (name, value), in order (without the
    /// declarations of namespaces: [`Self::declarations`]).
    pub fn attributes(&self, node: Node) -> impl Iterator<Item = (Name, &str)> {
        self.attrs_of(self.el(node).unwrap_or(0))
            .filter(|(_, a)| self.flags(a.name) & XMLNS == 0)
            .map(|(_, a)| (Name(a.name), self.str(a.off, a.len)))
    }

    /// The attribute `qname` of an element (unescaped).
    #[must_use]
    pub fn attribute(&self, node: Node, qname: &str) -> Option<&str> {
        let name = self.lookup(qname.as_bytes())?;
        self.attrs_of(self.el(node)?)
            .find(|(_, a)| a.name == name)
            .map(|(_, a)| self.str(a.off, a.len))
    }

    /// Sets the attribute `qname` of an element (where it was, or after the
    /// others). `xmlns:a` declares a namespace.
    pub fn set_attribute(&mut self, node: Node, qname: &str, value: impl AsRef<str>) {
        let Some(n) = self.el(node) else { return };
        let name = self.intern(qname);
        let value = value.as_ref();
        let mut last = 0;
        let mut cur = self.nodes[at(n)].a;
        while cur != 0 {
            let a = self.attrs[at(cur)];
            if a.name == name {
                let (off, len) = self.replace(a.off, a.len, value);
                self.attrs[at(cur)].off = off;
                self.attrs[at(cur)].len = len;
                self.tidy();
                return;
            }
            last = cur;
            cur = a.next;
        }
        let (off, len) = self.put(value);
        let attr = self.new_attr(Attr {
            name,
            off,
            len,
            next: 0,
        });
        if last == 0 {
            self.nodes[at(n)].a = attr;
        } else {
            self.attrs[at(last)].next = attr;
        }
    }

    /// Takes the attribute `qname` away; its value.
    pub fn remove_attribute(&mut self, node: Node, qname: &str) -> Option<String> {
        let name = self.lookup(qname.as_bytes())?;
        let n = self.el(node)?;
        let mut last = 0;
        let (cur, a) = self.attrs_of(n).find(|(cur, a)| {
            if a.name != name {
                last = *cur;
            }
            a.name == name
        })?;
        let value = self.str(a.off, a.len).to_string();
        if last == 0 {
            self.nodes[at(n)].a = a.next;
        } else {
            self.attrs[at(last)].next = a.next;
        }
        self.free_attr(cur);
        self.tidy();
        Some(value)
    }

    /// Changes the attributes of an element with `f`, which gets each
    /// qualified name and value and returns the new value, or `None` to
    /// leave it.
    pub fn rewrite_attributes(
        &mut self,
        node: Node,
        f: &mut dyn FnMut(&str, &str) -> Option<String>,
    ) {
        let Some(n) = self.el(node) else { return };
        let mut cur = self.nodes[at(n)].a;
        while cur != 0 {
            let a = self.attrs[at(cur)];
            if self.flags(a.name) & XMLNS == 0 {
                if let Some(new) = f(self.name_str(a.name), self.str(a.off, a.len)) {
                    let (off, len) = self.replace(a.off, a.len, &new);
                    self.attrs[at(cur)].off = off;
                    self.attrs[at(cur)].len = len;
                }
            }
            cur = a.next;
        }
        self.tidy();
    }

    /// The namespaces an element declares: (prefix, URI).
    pub fn declarations(&self, node: Node) -> impl Iterator<Item = (&str, &str)> {
        self.attrs_of(self.el(node).unwrap_or(0))
            .filter(|(_, a)| self.flags(a.name) & XMLNS != 0)
            .map(|(_, a)| (self.declared(a.name), self.str(a.off, a.len)))
    }

    // ---- text ----

    /// The text in `node` and below it.
    #[must_use]
    pub fn text(&self, node: Node) -> Cow<'_, str> {
        let mut out = Cow::Borrowed("");
        let Some(top) = self.live(node) else {
            return out;
        };
        for n in self.walk(top) {
            let d = &self.nodes[at(n)];
            if d.tag == TEXT || d.tag == CDATA {
                if out.is_empty() {
                    out = Cow::Borrowed(self.str(d.a, d.b));
                } else {
                    out.to_mut().push_str(self.str(d.a, d.b));
                }
            }
        }
        out
    }

    /// What a text, a `CDATA` section, a comment or a processing
    /// instruction holds.
    #[must_use]
    pub fn content(&self, node: Node) -> Option<&str> {
        let d = &self.nodes[at(self.live(node)?)];
        matches!(d.tag, TEXT | CDATA | COMMENT | PI).then(|| self.str(d.a, d.b))
    }

    /// Replaces what is in the element `node` with the text `text`; of a
    /// text, a `CDATA` section, a comment or a processing instruction, what
    /// it holds.
    pub fn set_text(&mut self, node: Node, text: impl AsRef<str>) {
        let Some(mut n) = self.live(node) else { return };
        let text = text.as_ref();
        let d = self.nodes[at(n)];
        if d.tag < NAMES {
            // An only child that is text stays, with the new text.
            let only = self.nodes[at(d.first)];
            if d.first == 0 || only.tag != TEXT || only.next != 0 || text.is_empty() {
                self.clear(n);
                if !text.is_empty() {
                    let (off, len) = self.put(text);
                    let child = self.new_node(TEXT, off, len);
                    self.link_last(n, child);
                }
                self.tidy();
                return;
            }
            n = d.first;
        } else if d.tag == ROOT {
            return;
        }
        let d = self.nodes[at(n)];
        let (off, len) = self.replace(d.a, d.b, text);
        self.nodes[at(n)].a = off;
        self.nodes[at(n)].b = len;
        self.tidy();
    }

    // ---- changing the tree ----

    /// A new element `qname`, not yet in its place.
    pub fn new_element(&mut self, qname: &str) -> Node {
        let name = self.intern(qname);
        let n = self.new_node(name, 0, 0);
        self.handle(n)
    }

    /// A new text node, not yet in its place.
    pub fn new_text(&mut self, text: impl AsRef<str>) -> Node {
        let (off, len) = self.put(text.as_ref());
        let n = self.new_node(TEXT, off, len);
        self.handle(n)
    }

    /// The places of `parent` and `node` when the one can be put in the
    /// other.
    fn movable(&self, parent: u32, node: Node) -> Option<u32> {
        self.live(node).filter(|&n| self.can_hold(parent, n))
    }

    /// Puts `node` (new, or taken out of its place) last in `parent` (an
    /// element or the root; not `node` itself or a node in it: then nothing
    /// is done).
    pub fn append(&mut self, parent: Node, node: Node) {
        let Some(p) = self.live(parent) else { return };
        if let Some(n) = self.movable(p, node) {
            self.in_order = false;
            self.unlink(n);
            self.link_last(p, n);
        }
    }

    /// Puts `node` first in `parent`.
    pub fn prepend(&mut self, parent: Node, node: Node) {
        let Some(p) = self.live(parent) else { return };
        if let Some(n) = self.movable(p, node) {
            self.in_order = false;
            self.unlink(n);
            self.link_first(p, n);
        }
    }

    /// Puts `node` just before `sibling` (which is in a place).
    pub fn insert_before(&mut self, sibling: Node, node: Node) {
        let Some(s) = self.live(sibling) else { return };
        let parent = self.nodes[at(s)].parent;
        if parent == 0 || sibling == node {
            return;
        }
        if let Some(n) = self.movable(parent, node) {
            self.in_order = false;
            self.unlink(n);
            self.link_before(s, n);
        }
    }

    /// Puts `node` just after `sibling` (which is in a place).
    pub fn insert_after(&mut self, sibling: Node, node: Node) {
        let Some(s) = self.live(sibling) else { return };
        let parent = self.nodes[at(s)].parent;
        if parent == 0 || sibling == node {
            return;
        }
        if let Some(n) = self.movable(parent, node) {
            self.in_order = false;
            self.unlink(n);
            self.link_after(s, n);
        }
    }

    /// Takes `node` out of its place, keeping it (to put it elsewhere).
    pub fn detach(&mut self, node: Node) {
        if let Some(n) = self.live(node) {
            self.in_order = false;
            self.unlink(n);
        }
    }

    /// Takes `node` and all below it away (of the root: all below it).
    pub fn remove(&mut self, node: Node) {
        let Some(n) = self.live(node) else { return };
        if n == TOP {
            self.clear(n);
        } else {
            self.unlink(n);
            self.free_subtree(n);
        }
        self.tidy();
    }

    /// Copies `node` of `other` and all below it into this tree (not yet in
    /// its place); the names are those of this tree. `None` for the root
    /// of `other`, or a node that is not in it.
    pub fn import(&mut self, other: &Self, node: Node) -> Option<Node> {
        let top = other
            .live(node)
            .filter(|&n| other.nodes[at(n)].tag != ROOT)?;
        // The names of `other` as names of this tree, once they are met.
        let mut names = vec![u32::MAX; other.names.len()];
        let copy = self.import_node(other, top, &mut names);
        let (mut from, mut to) = (top, copy);
        loop {
            let first = other.nodes[at(from)].first;
            if first != 0 {
                from = first;
                let child = self.import_node(other, from, &mut names);
                self.link_last(to, child);
                to = child;
                continue;
            }
            loop {
                if from == top {
                    return Some(self.handle(copy));
                }
                let next = other.nodes[at(from)].next;
                let parent = self.nodes[at(to)].parent;
                if next != 0 {
                    from = next;
                    to = self.import_node(other, from, &mut names);
                    self.link_last(parent, to);
                    break;
                }
                from = other.nodes[at(from)].parent;
                to = parent;
            }
        }
    }

    fn import_node(&mut self, other: &Self, from: u32, names: &mut [u32]) -> u32 {
        let d = other.nodes[at(from)];
        if d.tag >= NAMES {
            let (off, len) = self.put(other.str(d.a, d.b));
            return self.new_node(d.tag, off, len);
        }
        let mut name = |tree: &mut Self, n: u32| {
            if names[at(n)] == u32::MAX {
                names[at(n)] = tree.intern(other.name_str(n));
            }
            names[at(n)]
        };
        let tag = name(self, d.tag);
        let node = self.new_node(tag, 0, d.b);
        let mut last = 0;
        for (_, a) in other.attrs_of(from) {
            let key = name(self, a.name);
            let (off, len) = self.put(other.str(a.off, a.len));
            let attr = self.new_attr(Attr {
                name: key,
                off,
                len,
                next: 0,
            });
            if last == 0 {
                self.nodes[at(node)].a = attr;
            } else {
                self.attrs[at(last)].next = attr;
            }
            last = attr;
        }
        node
    }

    // ---- writing ----

    /// Writes what is under the root, piece by piece (to a writer that
    /// gathers them). The top elements declare the namespaces of the context
    /// they use and do not declare themselves.
    ///
    /// # Errors
    ///
    /// Those of the writer.
    pub fn write<W: io::Write>(&self, writer: &mut Writer<W>) -> io::Result<()> {
        self.write_within(writer, &Context::default())
    }

    /// As [`Self::write`], inside an element that declares the namespaces
    /// `declared`: the top elements declare the others they use.
    ///
    /// # Errors
    ///
    /// Those of the writer.
    pub fn write_within<W: io::Write>(
        &self,
        writer: &mut Writer<W>,
        declared: &Context,
    ) -> io::Result<()> {
        let mut out = Direct {
            writer: writer.get_mut(),
            result: Ok(()),
        };
        self.serialize_within(declared, &mut out);
        out.result
    }

    /// Writes `node` and what is below it; `standalone`: declaring the
    /// namespaces it uses that are declared above it.
    ///
    /// # Errors
    ///
    /// Those of the writer.
    pub fn write_node<W: io::Write>(
        &self,
        writer: &mut Writer<W>,
        node: Node,
        standalone: bool,
    ) -> io::Result<()> {
        let mut out = Direct {
            writer: writer.get_mut(),
            result: Ok(()),
        };
        if let Some(n) = self.live(node) {
            self.serialize_node(n, standalone, &mut out);
        }
        out.result
    }

    /// The XML under the root.
    #[must_use]
    pub fn to_xml(&self) -> String {
        self.to_xml_within(&Context::default())
    }

    /// The XML under the root, for inside an element that declares the
    /// namespaces `declared`: the top elements declare the others they use.
    #[must_use]
    pub fn to_xml_within(&self, declared: &Context) -> String {
        let mut out = String::new();
        self.serialize_within(declared, &mut out);
        out
    }

    /// The XML under the root in one form, for comparing trees read from
    /// different places: every namespace declared on the top element (those
    /// its elements declare and those of the context they use), by prefix.
    /// As [`Self::to_xml`] when a prefix stands for two namespaces in it.
    #[must_use]
    pub fn canonical_xml(&self) -> String {
        let mut out = String::new();
        for top in self.children_of(TOP) {
            let mut all = self.used_from_above(top);
            let mut hoist = true;
            for n in self.walk(top) {
                for (_, a) in self.attrs_of(n) {
                    if self.flags(a.name) & XMLNS == 0 {
                        continue;
                    }
                    let d = (self.declared(a.name), self.str(a.off, a.len));
                    match all.iter().find(|known| known.0 == d.0) {
                        Some(known) if known.1 != d.1 => hoist = false,
                        Some(_) => {}
                        None => all.push(d),
                    }
                }
            }
            if hoist {
                all.sort_unstable();
                self.serialize(top, &all, false, &mut out);
            } else {
                self.serialize_node(top, true, &mut out);
            }
        }
        out
    }

    /// The XML of `node` and what is below it.
    #[must_use]
    pub fn node_xml(&self, node: Node, standalone: bool) -> String {
        let mut out = String::new();
        if let Some(n) = self.live(node) {
            self.serialize_node(n, standalone, &mut out);
        }
        out
    }

    /// The namespaces declared above `top` (in the tree, then in its
    /// context) that are used at or below it (by an element, an attribute
    /// or the value of `mc:Ignorable` and `Requires`) and not declared on
    /// it.
    fn used_from_above(&self, top: u32) -> Vec<(&str, &str)> {
        let mut scope: Vec<(&str, &str)> = Vec::new();
        let mut above = self.nodes[at(top)].parent;
        while above != 0 {
            for (_, a) in self.attrs_of(above) {
                if self.flags(a.name) & XMLNS != 0 {
                    let prefix = self.declared(a.name);
                    if !scope.iter().any(|d| d.0 == prefix) {
                        scope.push((prefix, self.str(a.off, a.len)));
                    }
                }
            }
            above = self.nodes[at(above)].parent;
        }
        for d in self.context.iter() {
            if !scope.iter().any(|known| known.0 == d.0) {
                scope.push(d);
            }
        }
        if scope.is_empty() {
            return scope;
        }
        // The names used (an attribute without a prefix is in no
        // namespace), and the prefixes listed in values.
        let mut used = vec![false; self.names.len()];
        let mut listed: Vec<&str> = Vec::new();
        for n in self.walk(top) {
            let d = &self.nodes[at(n)];
            if d.tag >= NAMES {
                continue;
            }
            used[at(d.tag)] = true;
            for (_, a) in self.attrs_of(n) {
                let name = &self.names[at(a.name)];
                if name.bits & XMLNS != 0 {
                    continue;
                }
                if name.bits & PREFIXED != 0 {
                    used[at(a.name)] = true;
                }
                if name.bits & LISTS_PREFIXES != 0 {
                    let value = self.str(a.off, a.len);
                    listed.extend(
                        value
                            .split_whitespace()
                            .map(|v| v.split_once(':').map_or(v, |v| v.0)),
                    );
                }
            }
        }
        let prefixes: Vec<&str> = (0..self.names.len())
            .filter(|&n| used[n])
            .map(|n| self.prefix_of(number(n)))
            .collect();
        scope.retain(|(prefix, _)| {
            (prefixes.contains(prefix) || listed.contains(prefix))
                && !self.attrs_of(top).any(|(_, a)| {
                    self.flags(a.name) & XMLNS != 0 && self.declared(a.name) == *prefix
                })
        });
        scope
    }

    fn serialize_within<S: Sink>(&self, declared: &Context, out: &mut S) {
        for top in self.children_of(TOP) {
            let mut extra = self.used_from_above(top);
            if !declared.is_empty() {
                extra.retain(|(prefix, uri)| declared.get(prefix) != Some(uri));
            }
            self.serialize(top, &extra, true, out);
        }
    }

    fn serialize_node<S: Sink>(&self, node: u32, standalone: bool, out: &mut S) {
        let extra = if standalone {
            self.used_from_above(node)
        } else {
            Vec::new()
        };
        self.serialize(node, &extra, true, out);
    }

    /// Writes `top` and what is below it, declaring `extra` on it; `own`:
    /// and on each element the namespaces it declares. (It follows the
    /// links, so that deep trees cannot run out of stack.)
    fn serialize<S: Sink>(&self, top: u32, extra: &[(&str, &str)], own: bool, out: &mut S) {
        let mut n = top;
        loop {
            let d = &self.nodes[at(n)];
            let mut down = false;
            match d.tag {
                ROOT => down = d.first != 0,
                TEXT => escape_text(self.str(d.a, d.b), out),
                CDATA => {
                    out.put("<![CDATA[");
                    out.put(self.str(d.a, d.b));
                    out.put("]]>");
                }
                COMMENT => {
                    out.put("<!--");
                    out.put(self.str(d.a, d.b));
                    out.put("-->");
                }
                PI => {
                    out.put("<?");
                    out.put(self.str(d.a, d.b));
                    out.put("?>");
                }
                FREE => {}
                name => {
                    out.put("<");
                    out.put(self.name_str(name));
                    if n == top && !extra.is_empty() {
                        // Its own declarations, the others, its attributes.
                        if own {
                            self.put_attributes(n, Some(true), out);
                        }
                        for (prefix, uri) in extra {
                            if prefix.is_empty() {
                                out.put(" xmlns=\"");
                            } else {
                                out.put(" xmlns:");
                                out.put(prefix);
                                out.put("=\"");
                            }
                            escape_attribute(uri, out);
                            out.put("\"");
                        }
                        self.put_attributes(n, Some(false), out);
                    } else {
                        self.put_attributes(n, (!own).then_some(false), out);
                    }
                    if d.first != 0 {
                        out.put(">");
                        down = true;
                    } else if d.b & END_TAG != 0 {
                        out.put("></");
                        out.put(self.name_str(name));
                        out.put(">");
                    } else {
                        out.put("/>");
                    }
                }
            }
            if down {
                n = d.first;
                continue;
            }
            loop {
                if n == top {
                    return;
                }
                let d = &self.nodes[at(n)];
                if d.next != 0 {
                    n = d.next;
                    break;
                }
                n = d.parent;
                let parent = &self.nodes[at(n)];
                if parent.tag < NAMES {
                    out.put("</");
                    out.put(self.name_str(parent.tag));
                    out.put(">");
                }
            }
        }
    }

    /// Writes the attributes of an element; `declarations`: only those that
    /// declare namespaces, or only the others.
    fn put_attributes<S: Sink>(&self, n: u32, declarations: Option<bool>, out: &mut S) {
        for (_, a) in self.attrs_of(n) {
            if declarations.is_some_and(|d| d != (self.flags(a.name) & XMLNS != 0)) {
                continue;
            }
            out.put(" ");
            out.put(self.name_str(a.name));
            out.put("=\"");
            escape_attribute(self.str(a.off, a.len), out);
            out.put("\"");
        }
    }
}

/// Text as Excel writes it: `&`, `<` and `>` escaped (and `\r`, which a
/// reader would turn into `\n`).
fn escape_text<S: Sink>(s: &str, out: &mut S) {
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let rep = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'\r' => "&#13;",
            _ => continue,
        };
        out.put(&s[from..i]);
        out.put(rep);
        from = i + 1;
    }
    out.put(&s[from..]);
}

/// An attribute's value in double quotes: also `"`, and the white space a
/// reader would turn into spaces, as character references.
fn escape_attribute<S: Sink>(s: &str, out: &mut S) {
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let rep = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            b'\n' => "&#10;",
            b'\r' => "&#13;",
            b'\t' => "&#9;",
            _ => continue,
        };
        out.put(&s[from..i]);
        out.put(rep);
        from = i + 1;
    }
    out.put(&s[from..]);
}

mod element;
mod unknown;

pub use element::Element;
#[cfg(test)]
pub(crate) use element::{
    parse,
    parse_lenient,
};
pub use unknown::Unknown;
pub(crate) use unknown::{
    NamespaceScope,
    RelationshipIds,
    UnknownReader,
    WELL_KNOWN,
    WrittenScope,
    declarations,
    read_element as read_kept,
    write_tree,
};

#[cfg(test)]
mod tests;
