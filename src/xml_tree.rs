//! A small XML tree (local names only) for the parts of a workbook that are
//! read whole rather than into the structs of this crate: drawings, charts,
//! VML, themes, relationships (see [`crate::drawingml`]). Also the reading
//! of a subtree while the rest of a part is streamed with `quick_xml`.
//!
//! The files come from anywhere: elements nested deeper than [`MAX_DEPTH`]
//! are left out, so that walking the tree (recursively) cannot run out of
//! stack.

use quick_xml::{
    Reader,
    events::{
        BytesStart,
        Event,
    },
};

/// How deep elements are kept.
pub const MAX_DEPTH: usize = 256;

/// An element: its local name (without the prefix), its attributes (local
/// names too), its children and the text directly in it (all of it, also
/// that between its children). `tail`: the text after it in its parent's,
/// up to the next element (the end of `text` is the tails of the children,
/// in order; [`Node::text_before`] is the rest).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Node {
    pub name:     String,
    pub attrs:    Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text:     String,
    pub tail:     String,
}

impl Node {
    /// The attribute `name`.
    #[must_use]
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// A boolean attribute ("1" or "true"), `default` when missing.
    #[must_use]
    pub fn flag(&self, name: &str, default: bool) -> bool {
        match self.attr(name) {
            Some(v) => v == "1" || v == "true",
            None => default,
        }
    }

    /// The first child named `name`.
    #[must_use]
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    /// The children named `name`.
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// The same as [`Node::children`].
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children(name)
    }

    /// The "val" attribute of the child `name` (`DrawingML`'s
    /// `<c:x val="..."/>`).
    #[must_use]
    pub fn val(&self, name: &str) -> Option<&str> {
        self.child(name).and_then(|c| c.attr("val"))
    }

    /// The child `name` as a boolean: true unless its val is "0" or
    /// "false"; None without the child.
    #[must_use]
    pub fn val_flag(&self, name: &str) -> Option<bool> {
        self.child(name)
            .map(|c| !matches!(c.attr("val"), Some("0" | "false")))
    }

    /// The element down the path of child names.
    #[must_use]
    pub fn path(&self, names: &[&str]) -> Option<&Node> {
        names.iter().try_fold(self, |n, name| n.child(name))
    }

    /// The first element named `name`, this one or below.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Node> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }

    /// The elements named `name` below this one (not below those found).
    pub fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a Node>) {
        for c in &self.children {
            if c.name == name {
                out.push(c);
            } else {
                c.find_all(name, out);
            }
        }
    }

    /// The text directly in it before its first child.
    #[must_use]
    pub fn text_before(&self) -> &str {
        let tails: usize = self.children.iter().map(|c| c.tail.len()).sum();
        self.text
            .get(..self.text.len().saturating_sub(tails))
            .unwrap_or(&self.text)
    }

    /// The text of this element and of all below it, in order.
    #[must_use]
    pub fn all_text(&self) -> String {
        let mut s = self.text.clone();
        for c in &self.children {
            s.push_str(&c.all_text());
        }
        s
    }

    /// The text of the rich text below (`<rich><p>...<t>`), paragraphs on
    /// lines of their own.
    #[must_use]
    pub fn rich_text(&self) -> String {
        fn runs(n: &Node, out: &mut String) {
            if n.name == "t" {
                out.push_str(&n.text);
            }
            for c in &n.children {
                runs(c, out);
            }
        }
        let ps: Vec<String> = self
            .find("rich")
            .map(|r| {
                r.all("p")
                    .map(|p| {
                        let mut s = String::new();
                        runs(p, &mut s);
                        s
                    })
                    .collect()
            })
            .unwrap_or_default();
        ps.join("\n").trim().to_string()
    }
}

impl Node {
    /// The element `node` of `tree` as this tree has it: what [`parse`]
    /// reads of the element written (local names; texts, `CDATA` sections
    /// and tails; comments and processing instructions left out), without
    /// the declarations of namespaces. `lenient`: as [`parse_lenient`]
    /// reads it, where a `br` has nothing in it (what it holds follows it).
    /// `None` when `node` is not an element.
    pub(crate) fn of_tree(
        tree: &crate::tree::Tree,
        node: crate::tree::Node,
        lenient: bool,
    ) -> Option<Node> {
        let mut top = Self::start_of(tree, node)?;
        top.fill(tree, node, lenient, 1);
        Some(top)
    }

    /// The element `node` without what is in it.
    fn start_of(tree: &crate::tree::Tree, node: crate::tree::Node) -> Option<Node> {
        Some(Node {
            name: tree.local_name(node)?.to_string(),
            attrs: tree
                .attributes(node)
                .map(|(name, value)| (tree.local(name).to_string(), value.to_string()))
                .collect(),
            ..Default::default()
        })
    }

    /// Takes what is in the element `from`. `depth`: how deep this element
    /// is (1 for the top).
    fn fill(
        &mut self,
        tree: &crate::tree::Tree,
        from: crate::tree::Node,
        lenient: bool,
        depth: usize,
    ) {
        use crate::tree::Kind;
        for child in tree.children(from) {
            match tree.kind(child) {
                Some(Kind::Text | Kind::CData) => {
                    let s = tree.content(child).unwrap_or("");
                    if let Some(last) = self.children.last_mut() {
                        last.tail.push_str(s);
                    }
                    self.text.push_str(s);
                }
                Some(Kind::Element) if depth < MAX_DEPTH => {
                    let Some(mut n) = Self::start_of(tree, child) else {
                        continue;
                    };
                    if lenient && n.name.eq_ignore_ascii_case("br") {
                        self.children.push(n);
                        self.fill(tree, child, lenient, depth);
                    } else {
                        n.fill(tree, child, lenient, depth + 1);
                        self.children.push(n);
                    }
                }
                _ => {}
            }
        }
    }
}

fn local(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    s.rsplit(':').next().unwrap_or("").to_string()
}

/// The element of a start (or empty) tag, without its children.
#[must_use]
pub fn element(e: &BytesStart) -> Node {
    #[allow(deprecated)]
    let attrs = e
        .attributes()
        .flatten()
        .map(|a| {
            (
                local(a.key.as_ref()),
                a.unescape_value()
                    .map(std::borrow::Cow::into_owned)
                    .unwrap_or_default(),
            )
        })
        .collect();
    Node {
        name: local(e.name().as_ref()),
        attrs,
        ..Default::default()
    }
}

fn text_of(ev: &Event) -> Option<String> {
    match ev {
        Event::Text(t) => t.xml10_content().ok().map(std::borrow::Cow::into_owned),
        Event::CData(t) => t.decode().ok().map(std::borrow::Cow::into_owned),
        Event::GeneralRef(g) => Some(match g.resolve_char_ref() {
            Ok(Some(c)) => c.to_string(),
            _ => match g.decode().as_deref() {
                Ok("amp") => "&".into(),
                Ok("lt") => "<".into(),
                Ok("gt") => ">".into(),
                Ok("quot") => "\"".into(),
                Ok("apos") => "'".into(),
                _ => String::new(),
            },
        }),
        _ => None,
    }
}

/// Reads the rest of the element `top` (its start just read). An error or
/// the end of the file: what was read, or None when `strict`.
fn build(r: &mut Reader<&[u8]>, top: Node, strict: bool) -> Option<Node> {
    let mut stack = vec![top];
    // Elements open below MAX_DEPTH, left out.
    let mut skipped = 0usize;
    // Read leniently (ends not matched against starts): `<br>` is a line
    // break of HTML without an end (VML's text boxes), read as `<br/>`; the
    // ends of those that have one are left out.
    let lenient = !r.config().check_end_names;
    let mut breaks = 0usize;
    let mut buf = Vec::new();
    loop {
        let ev = r.read_event_into(&mut buf);
        match ev {
            Ok(Event::Start(ref e))
                if lenient && e.local_name().as_ref().eq_ignore_ascii_case(b"br") =>
            {
                if skipped == 0 && stack.len() < MAX_DEPTH {
                    let n = element(e);
                    stack.last_mut()?.children.push(n);
                }
                breaks += 1;
            }
            Ok(Event::End(ref e))
                if breaks > 0 && e.local_name().as_ref().eq_ignore_ascii_case(b"br") =>
            {
                breaks -= 1;
            }
            Ok(Event::Start(ref e)) => {
                if skipped > 0 || stack.len() >= MAX_DEPTH {
                    skipped += 1;
                } else {
                    stack.push(element(e));
                }
            }
            Ok(Event::Empty(ref e)) => {
                if skipped == 0 && stack.len() < MAX_DEPTH {
                    let n = element(e);
                    stack.last_mut()?.children.push(n);
                }
            }
            Ok(Event::End(_)) => {
                if skipped > 0 {
                    skipped -= 1;
                } else {
                    let n = stack.pop()?;
                    match stack.last_mut() {
                        Some(p) => p.children.push(n),
                        None => return Some(n),
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => {
                if strict {
                    return None;
                }
                // Unclosed: what was read.
                while stack.len() > 1 {
                    let n = stack.pop()?;
                    stack.last_mut()?.children.push(n);
                }
                return stack.pop();
            }
            Ok(ref other) => {
                if skipped == 0 {
                    if let Some(s) = text_of(other) {
                        let n = stack.last_mut()?;
                        if let Some(c) = n.children.last_mut() {
                            c.tail.push_str(&s);
                        }
                        n.text.push_str(&s);
                    }
                }
            }
        }
        buf.clear();
    }
}

/// Reads the rest of the element `top` (its start just read by the caller,
/// which streams the file); unclosed elements end where the file does.
pub fn subtree(r: &mut Reader<&[u8]>, top: Node) -> Node {
    let name = top.name.clone();
    build(r, top, false).unwrap_or(Node {
        name,
        ..Default::default()
    })
}

fn root(xml: &[u8], strict: bool, check_end_names: bool) -> Option<Node> {
    let mut r = Reader::from_reader(xml);
    r.config_mut().check_end_names = check_end_names;
    let mut buf = Vec::new();
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let top = element(&e);
                drop(e);
                return build(&mut r, top, strict);
            }
            Ok(Event::Empty(e)) => return Some(element(&e)),
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
        buf.clear();
    }
}

/// The root element of a document; None when it is not well-formed.
#[must_use]
pub fn parse(xml: &[u8]) -> Option<Node> {
    root(xml, true, true)
}

/// The root element of a document, as much of it as can be read (up to
/// the first error, or the end of the file with elements left open).
#[must_use]
pub fn parse_partial(xml: &[u8]) -> Option<Node> {
    root(xml, false, true)
}

/// The root element of a document as [`parse_partial`] reads it, with end
/// tags not matched against their start: each end closes the innermost
/// open element. For VML, which old writers do not always write
/// well-formed (`<br>` and the like without an end).
#[must_use]
pub fn parse_lenient(xml: &[u8]) -> Option<Node> {
    root(xml, false, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees() {
        let n = parse(
            br#"<?xml version="1.0"?><a:r x:k="v &amp; w"><b val="0"/><c>t&lt;<d>u</d></c></a:r>"#,
        )
        .unwrap();
        assert_eq!((n.name.as_str(), n.attr("k")), ("r", Some("v & w")));
        assert_eq!(n.val_flag("b"), Some(false));
        assert_eq!(n.val_flag("c"), Some(true));
        assert_eq!(n.val_flag("x"), None);
        assert_eq!(n.val("b"), Some("0"));
        assert_eq!(n.child("c").unwrap().all_text(), "t<u");
        assert_eq!(n.find("d").map(|d| d.text.as_str()), Some("u"));
        assert_eq!(n.path(&["c", "d"]).map(|d| d.text.as_str()), Some("u"));
        assert!(!n.flag("k", true) && n.flag("none", true));
        assert!(parse(b"<a><b></a>").is_none());
        let p = parse_partial(b"<a><b>x").unwrap();
        assert_eq!(p.child("b").unwrap().text, "x");
        let mut found = Vec::new();
        let t = parse(b"<a><t>1</t><b><t>2<t>3</t></t></b></a>").unwrap();
        t.find_all("t", &mut found);
        assert_eq!(found.len(), 2, "not below those found");
    }

    #[test]
    fn of_trees() {
        use crate::tree::{
            ReadOptions,
            Tree,
        };
        /// The element without the attributes named `declared`, in all of
        /// it (the declarations of namespaces are not taken).
        fn undeclared(n: &mut Node, declared: &[&str]) {
            n.attrs.retain(|(k, _)| !declared.contains(&k.as_str()));
            for c in &mut n.children {
                undeclared(c, declared);
            }
        }
        // The element of a tree is the element read of what the tree
        // writes.
        for xml in [
            r#"<v:shape xmlns:v="v" xmlns:o="o" id="s" o:spid="_x0000_s1025" style="a:b"><v:textbox><div style='text-align:left'><font face="F" size="180">a&amp;b<br/>  c<![CDATA[<d>]]><!-- no -->e<span> f</span> g</font></div></v:textbox><x:ClientData xmlns:x="x" ObjectType="Drop"><x:Anchor>
  1, 2, 3, 4, 5, 6, 7, 8</x:Anchor><x:Sel>&#13;3</x:Sel><x:Empty></x:Empty></x:ClientData></v:shape>"#,
            "<a>t<br>u<b>v</b>w</br>x<BR>y</BR>z<c/>tail</a>",
            "<a/>",
        ] {
            let tree = Tree::parse_with(xml.as_bytes(), ReadOptions { lenient_br: true }).unwrap();
            let top = tree.document_element().unwrap();
            let written = tree.to_xml();
            let mut read = parse_lenient(written.as_bytes()).unwrap();
            undeclared(&mut read, &["v", "o", "x"]);
            assert_eq!(Node::of_tree(&tree, top, true).unwrap(), read, "{xml}");
        }
        let tree = Tree::parse(b"<a><b>x</b><?pi?>y</a>").unwrap();
        let top = tree.document_element().unwrap();
        assert_eq!(
            Node::of_tree(&tree, top, false),
            parse(tree.to_xml().as_bytes())
        );
        assert!(Node::of_tree(&tree, tree.root(), false).is_none());
    }

    #[test]
    fn mismatched_ends() {
        // An end that does not match: where a partial read stops, and
        // what a lenient one closes.
        let xml = b"<a><p>x<br>y</p><q/></a>";
        assert!(parse(xml).is_none());
        let p = parse_partial(xml).unwrap();
        assert!(p.child("q").is_none());
        let l = parse_lenient(xml).unwrap();
        // `<br>` without an end is a line break.
        assert!(l.path(&["p", "br"]).unwrap().text.is_empty());
        assert_eq!(l.child("p").unwrap().all_text(), "xy");
        assert!(l.child("q").is_some());
        // Another element without an end: each end closes the innermost one.
        let l = parse_lenient(b"<a><p>x<b>y</p><q/></a>").unwrap();
        assert_eq!(l.path(&["p", "b"]).unwrap().text, "y");
        assert!(l.path(&["p", "q"]).is_some());
        // A `<br></br>` stays one.
        let l = parse_lenient(b"<a><p>x<br></br>y</p><q/></a>").unwrap();
        assert_eq!(l.child("p").unwrap().children.len(), 1);
        assert!(l.child("q").is_some());
    }

    #[test]
    fn rich_text_lines() {
        let n = parse(b"<tx><rich><bodyPr/><p><r><t>A</t></r><r><t>B</t></r></p><p><r><t> C </t></r></p></rich></tx>").unwrap();
        assert_eq!(n.rich_text(), "AB\n C");
    }

    #[test]
    fn subtrees_of_a_stream() {
        let xml = b"<doc><skip>1</skip><keep k=\"v\"><x>2</x></keep><after/></doc>";
        let mut r = Reader::from_reader(&xml[..]);
        let mut buf = Vec::new();
        let mut got = None;
        loop {
            match r.read_event_into(&mut buf) {
                Ok(Event::Start(e)) if e.local_name().as_ref() == b"keep" => {
                    let top = element(&e);
                    drop(e);
                    got = Some(subtree(&mut r, top));
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
        let got = got.unwrap();
        assert_eq!((got.attr("k"), got.all_text().as_str()), (Some("v"), "2"));
    }

    #[test]
    fn deep_nesting_is_cut() {
        let n = 100_000;
        let xml = format!("<r>{}x{}<after/></r>", "<e>".repeat(n), "</e>".repeat(n));
        let root = parse(xml.as_bytes()).unwrap();
        let mut depth = 0;
        let mut cur = &root;
        while let Some(c) = cur.child("e") {
            cur = c;
            depth += 1;
        }
        assert_eq!(depth, MAX_DEPTH - 1);
        assert!(
            root.child("after").is_some(),
            "what follows the deep part is kept"
        );
        assert_eq!(root.all_text(), "");
    }
}
