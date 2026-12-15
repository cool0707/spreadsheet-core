//! An element of a [`Tree`] looked at by local names (`xfrm` for `a:xfrm`,
//! `embed` for `r:embed`): what the readers of the parts of a workbook a
//! program draws need (drawings, charts, VML, themes, relationships), read
//! with [`Tree::read`] and its kin.

use std::{
    borrow::Cow,
    fmt,
};

use super::{
    CDATA,
    NAMES,
    Name,
    Node,
    TEXT,
    Tree,
    XMLNS,
    at,
    following,
};

/// An element of a [`Tree`], for reading: a place in the tree it borrows.
/// Names are local names (without the prefix), of elements and of
/// attributes alike.
#[derive(Clone, Copy)]
pub struct Element<'a> {
    tree: &'a Tree,
    /// Its place in the nodes of the tree.
    at:   u32,
}

impl fmt::Debug for Element<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.tree.node_xml(self.node(), false))
    }
}

/// Two elements are the same when they are the same element of the same
/// tree.
impl PartialEq for Element<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.tree, other.tree) && self.at == other.at
    }
}

impl Eq for Element<'_> {}

impl Tree {
    /// The element `node` (`None` when it is not one, or no longer in the
    /// tree).
    #[must_use]
    pub fn element(&self, node: Node) -> Option<Element<'_>> {
        self.el(node).map(|at| Element { tree: self, at })
    }

    /// The first element under the root: the document element.
    #[must_use]
    pub fn top(&self) -> Option<Element<'_>> {
        self.document_element().and_then(|n| self.element(n))
    }
}

impl<'a> Element<'a> {
    /// The tree it is in.
    #[must_use]
    pub fn tree(self) -> &'a Tree {
        self.tree
    }

    /// The node of the tree it is.
    #[must_use]
    pub fn node(self) -> Node {
        self.tree.handle(self.at)
    }

    /// Its local name (`xfrm` of `a:xfrm`).
    #[must_use]
    pub fn name(self) -> &'a str {
        self.tree.local(Name(self.tree.nodes[at(self.at)].tag))
    }

    /// Its name as written (`a:xfrm`).
    #[must_use]
    pub fn qname(self) -> &'a str {
        self.tree.name_str(self.tree.nodes[at(self.at)].tag)
    }

    /// Whether it is named `name` (a local name).
    #[must_use]
    pub fn is(self, name: &str) -> bool {
        self.name() == name
    }

    /// Its attributes: (local name, value), in order (without the
    /// declarations of namespaces).
    pub fn attrs(self) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        let tree = self.tree;
        tree.attrs_of(self.at)
            .filter(move |(_, a)| tree.flags(a.name) & XMLNS == 0)
            .map(move |(_, a)| (tree.local(Name(a.name)), tree.str(a.off, a.len)))
    }

    /// The attribute whose local name is `name` (unescaped).
    #[must_use]
    pub fn attr(self, name: &str) -> Option<&'a str> {
        self.attrs().find(|(k, _)| *k == name).map(|(_, v)| v)
    }

    /// A boolean attribute ("1" or "true"), `default` when missing.
    #[must_use]
    pub fn flag(self, name: &str, default: bool) -> bool {
        match self.attr(name) {
            Some(v) => v == "1" || v == "true",
            None => default,
        }
    }

    /// The element it is in (`None` for the top one).
    #[must_use]
    pub fn parent(self) -> Option<Element<'a>> {
        let p = self.tree.nodes[at(self.at)].parent;
        (p != 0 && self.tree.nodes[at(p)].tag < NAMES).then_some(Element {
            tree: self.tree,
            at:   p,
        })
    }

    /// Its child elements, in order.
    #[must_use]
    pub fn elements(self) -> impl DoubleEndedIterator<Item = Element<'a>> + 'a {
        let tree = self.tree;
        tree.children_of(self.at)
            .filter(move |&n| tree.nodes[at(n)].tag < NAMES)
            .map(move |n| Element { tree, at: n })
    }

    /// Its child elements named `name`.
    #[must_use]
    pub fn children(self, name: &'a str) -> impl DoubleEndedIterator<Item = Element<'a>> + 'a {
        self.elements().filter(move |c| c.name() == name)
    }

    /// Its first child element named `name`.
    #[must_use]
    pub fn child(self, name: &str) -> Option<Element<'a>> {
        self.elements().find(|c| c.name() == name)
    }

    /// The "val" attribute of the child `name` (`DrawingML`'s
    /// `<c:x val="..."/>`).
    #[must_use]
    pub fn val(self, name: &str) -> Option<&'a str> {
        self.child(name).and_then(|c| c.attr("val"))
    }

    /// The child `name` as a boolean: true unless its val is "0" or
    /// "false"; None without the child.
    #[must_use]
    pub fn val_flag(self, name: &str) -> Option<bool> {
        self.child(name)
            .map(|c| !matches!(c.attr("val"), Some("0" | "false")))
    }

    /// The element down the path of child names.
    #[must_use]
    pub fn path(self, names: &[&str]) -> Option<Element<'a>> {
        names.iter().try_fold(self, |n, name| n.child(name))
    }

    /// The first element named `name`, this one or below, in document
    /// order.
    #[must_use]
    pub fn find(self, name: &str) -> Option<Element<'a>> {
        let tree = self.tree;
        tree.walk(self.at)
            .find(|&n| {
                tree.nodes[at(n)].tag < NAMES && tree.local(Name(tree.nodes[at(n)].tag)) == name
            })
            .map(|n| Element { tree, at: n })
    }

    /// The elements named `name` below this one (not below those found), in
    /// document order.
    #[must_use]
    pub fn find_all(self, name: &str) -> Vec<Element<'a>> {
        let tree = self.tree;
        let nodes = &tree.nodes;
        let mut out = Vec::new();
        let mut n = nodes[at(self.at)].first;
        while n != 0 {
            let d = &nodes[at(n)];
            if d.tag < NAMES && tree.local(Name(d.tag)) == name {
                out.push(Element { tree, at: n });
                n = following(nodes, n, self.at);
            } else if d.first != 0 {
                n = d.first;
            } else {
                n = following(nodes, n, self.at);
            }
        }
        out
    }

    /// The text directly in it (texts and `CDATA` sections, also those
    /// between its child elements), in order.
    #[must_use]
    pub fn text(self) -> Cow<'a, str> {
        texts(self.tree, self.tree.children_of(self.at))
    }

    /// The text directly in it before its first child element.
    #[must_use]
    pub fn text_before(self) -> Cow<'a, str> {
        let tree = self.tree;
        texts(
            tree,
            tree.children_of(self.at)
                .take_while(|&n| tree.nodes[at(n)].tag >= NAMES),
        )
    }

    /// The text after it in the element it is in, up to the next element.
    #[must_use]
    pub fn tail(self) -> Cow<'a, str> {
        let tree = self.tree;
        let nodes = &tree.nodes;
        let after =
            std::iter::successors(Some(nodes[at(self.at)].next), |&n| Some(nodes[at(n)].next))
                .take_while(|&n| n != 0 && nodes[at(n)].tag >= NAMES);
        texts(tree, after)
    }

    /// The text of this element and of all below it, in order.
    #[must_use]
    pub fn all_text(self) -> String {
        self.tree.text(self.node()).into_owned()
    }

    /// The text of the rich text below (`<rich><p>...<t>`), paragraphs on
    /// lines of their own.
    #[must_use]
    pub fn rich_text(self) -> String {
        let ps: Vec<String> = self
            .find("rich")
            .map(|r| {
                r.children("p")
                    .map(|p| {
                        let mut s = String::new();
                        let tree = self.tree;
                        for n in tree.walk(p.at) {
                            let tag = tree.nodes[at(n)].tag;
                            if tag < NAMES && tree.local(Name(tag)) == "t" {
                                s.push_str(&Element { tree, at: n }.text());
                            }
                        }
                        s
                    })
                    .collect()
            })
            .unwrap_or_default();
        ps.join("\n").trim().to_string()
    }
}

/// The texts and `CDATA` sections among `nodes`, one after another.
fn texts(tree: &Tree, nodes: impl Iterator<Item = u32>) -> Cow<'_, str> {
    let mut out = Cow::Borrowed("");
    for n in nodes {
        let d = &tree.nodes[at(n)];
        if d.tag == TEXT || d.tag == CDATA {
            let s = tree.str(d.a, d.b);
            if out.is_empty() {
                out = Cow::Borrowed(s);
            } else {
                out.to_mut().push_str(s);
            }
        }
    }
    out
}

/// The document element of `xml`, read as [`Tree::read`] reads it, for
/// tests: the tree is never dropped.
#[cfg(test)]
pub(crate) fn parse(xml: &[u8]) -> Option<Element<'static>> {
    let tree: &'static Tree = Box::leak(Box::new(Tree::read(xml)?));
    tree.top()
}

/// As [`parse`], read as [`Tree::read_lenient`] reads it.
#[cfg(test)]
pub(crate) fn parse_lenient(xml: &[u8]) -> Option<Element<'static>> {
    let tree: &'static Tree = Box::leak(Box::new(Tree::read_lenient(xml)?));
    tree.top()
}
