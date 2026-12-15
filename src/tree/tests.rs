use std::fmt::Write as _;

use super::*;

#[test]
fn reads_and_writes_as_it_was() {
    let xml = r#"<xdr:wsDr xmlns:xdr="http://x/d" xmlns:a="http://x/a"><xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>1</xdr:col></xdr:from><a:t>A &amp; B &lt;c&gt;</a:t><a:e/><a:f x="1"></a:f><!-- note --><![CDATA[x<y]]></xdr:twoCellAnchor></xdr:wsDr>"#;
    let tree = Tree::parse(xml.as_bytes()).unwrap();
    assert_eq!(tree.to_xml(), xml);
}

#[test]
fn values_read_unescaped_and_written_escaped() {
    let xml = "<a v=\"x &amp; &quot;y&quot; &#10;z\" w='it''s'>&#25968; &#x41;</a>"
        .replace("it''s", "it&apos;s");
    let tree = Tree::parse(xml.as_bytes()).unwrap();
    let a = tree.document_element().unwrap();
    assert_eq!(tree.attribute(a, "v"), Some("x & \"y\" \nz"));
    assert_eq!(tree.attribute(a, "w"), Some("it's"));
    assert_eq!(tree.text(a), "数 A");
    assert_eq!(
        tree.to_xml(),
        "<a v=\"x &amp; &quot;y&quot; &#10;z\" w=\"it's\">数 A</a>"
    );
}

#[test]
fn white_space_in_attributes_reads_as_spaces() {
    // As XML reads it (VML's style attributes are written over lines).
    let tree = Tree::parse(b"<v:shape style=\"a:1;\n b:2\"/>").unwrap();
    let shape = tree.document_element().unwrap();
    assert_eq!(tree.attribute(shape, "style"), Some("a:1;  b:2"));
}

#[test]
fn edits() {
    let mut tree = Tree::parse(b"<r><a x=\"1\"/><b>t</b></r>").unwrap();
    let r = tree.document_element().unwrap();
    let a = tree.child(r, "a").unwrap();
    let b = tree.child(r, "b").unwrap();
    tree.set_attribute(a, "x", "2");
    tree.set_attribute(a, "p:y", "3");
    tree.set_text(b, "u & v");
    let c = tree.new_element("c");
    tree.insert_before(a, c);
    tree.insert_after(b, a);
    assert_eq!(
        tree.to_xml(),
        "<r><c/><b>u &amp; v</b><a x=\"2\" p:y=\"3\"/></r>"
    );
    assert_eq!(tree.remove_attribute(a, "x").as_deref(), Some("2"));
    tree.remove(b);
    assert_eq!(tree.to_xml(), "<r><c/><a p:y=\"3\"/></r>");
    assert!(tree.find(r, "b").is_none());
}

#[test]
fn finds_by_name() {
    let tree = Tree::parse(b"<r xmlns:x=\"urn:x\"><x:a/><b><x:a n=\"2\"/></b></r>").unwrap();
    let r = tree.document_element().unwrap();
    assert_eq!(tree.find_all(r, "x:a").len(), 2);
    assert!(tree.find(r, "a").is_none());
    let second = tree.find_all(r, "x:a")[1];
    assert_eq!(tree.attribute(second, "n"), Some("2"));
    assert_eq!(tree.node_namespace(second), Some("urn:x"));
    assert_eq!(tree.find_local(r, "a"), tree.find(r, "x:a"));
}

#[test]
fn an_element_of_a_stream_declares_the_namespaces_it_uses() {
    let xml = br#"<root xmlns:a="urn:a" xmlns:b="urn:b" xmlns:mc="urn:mc" xmlns:x14="urn:x14"><a:one mc:Ignorable="x14"><a:two b:v="1"/></a:one><a:three/></root>"#;
    let mut reader = Reader::from_reader(&xml[..]);
    let mut buf = Vec::new();
    let mut context = Context::default();
    let mut found = None;
    loop {
        match reader.read_event_into(&mut buf).unwrap() {
            Event::Start(e) if e.name().as_ref() == b"root" => {
                context = declarations(&e);
            }
            Event::Start(e) if e.name().as_ref() == b"a:one" => {
                let e = e.into_owned();
                found = Some(Tree::read_element(&mut reader, &e, false, &context).unwrap());
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    let tree = found.unwrap();
    assert_eq!(
        tree.to_xml(),
        r#"<a:one xmlns:a="urn:a" xmlns:b="urn:b" xmlns:mc="urn:mc" xmlns:x14="urn:x14" mc:Ignorable="x14"><a:two b:v="1"/></a:one>"#
    );
    // Written inside a part that declares them: as read.
    let one = tree.document_element().unwrap();
    assert_eq!(
        tree.node_xml(one, false),
        r#"<a:one mc:Ignorable="x14"><a:two b:v="1"/></a:one>"#
    );
    // The reader goes on after it.
    assert_eq!(tree.node_namespace(one), Some("urn:a"));
}

#[test]
fn vml_line_breaks() {
    let xml = b"<v:textbox><div>one<br>two<br>three</div></v:textbox>";
    assert!(Tree::parse(xml).is_err());
    let tree = Tree::parse_with(
        xml,
        ReadOptions {
            lenient_br: true,
            ..ReadOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        tree.to_xml(),
        "<v:textbox><div>one<br/>two<br/>three</div></v:textbox>"
    );
    // `<br></br>` and `<br/>` too; an empty element with its end stays so.
    let tree = Tree::parse_with(
        b"<div>a<br></br>b<br/>c</div>",
        ReadOptions {
            lenient_br: true,
            ..ReadOptions::default()
        },
    )
    .unwrap();
    assert_eq!(tree.to_xml(), "<div>a<br/>b<br/>c</div>");
}

#[test]
fn unbalanced() {
    assert!(Tree::parse(b"<a><b></a>").is_err());
    assert!(Tree::parse(b"<a>").is_err());
    assert!(Tree::parse(b"</a>").is_err());
}

#[test]
fn imports_from_another_tree() {
    let from = Tree::parse(b"<p:x xmlns:p=\"urn:p\" a=\"1\"><p:y>t</p:y></p:x>").unwrap();
    let mut to = Tree::parse(b"<r/>").unwrap();
    let r = to.document_element().unwrap();
    let copy = to.import(&from, from.document_element().unwrap()).unwrap();
    to.append(r, copy);
    assert_eq!(
        to.to_xml(),
        "<r><p:x xmlns:p=\"urn:p\" a=\"1\"><p:y>t</p:y></p:x></r>"
    );
}

#[test]
fn deep_trees_are_written() {
    let depth = 100_000;
    let xml = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
    let tree = Tree::parse(xml.as_bytes()).unwrap();
    assert_eq!(tree.to_xml(), xml);
}

/// The speed of reading, writing and editing: `cargo test --release --lib
/// tree::tests::speed -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn speed() {
    use std::time::Instant;
    // A small tree, of which a workbook has many: the anchor of a picture.
    let anchor = concat!(
        r#"<xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>1</xdr:col>"#,
        r#"<xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>"#,
        r#"<xdr:to><xdr:col>4</xdr:col><xdr:colOff>304800</xdr:colOff><xdr:row>9</xdr:row>"#,
        r#"<xdr:rowOff>152400</xdr:rowOff></xdr:to><xdr:pic><xdr:nvPicPr>"#,
        r#"<xdr:cNvPr id="2" name="Picture 1" descr="a &amp; b"/><xdr:cNvPicPr>"#,
        r#"<a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill>"#,
        r#"<a:blip xmlns:r="urn:r" r:embed="rId1"><a:extLst><a:ext uri="{28A0092B}">"#,
        r#"<a14:useLocalDpi xmlns:a14="urn:a14" val="0"/></a:ext></a:extLst></a:blip>"#,
        r#"<a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm>"#,
        r#"<a:off x="609600" y="381000"/><a:ext cx="1828800" cy="1371600"/></a:xfrm>"#,
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"#,
        r#"<xdr:clientData/></xdr:twoCellAnchor>"#
    );
    let context = Context::new([("xdr", "urn:xdr"), ("a", "urn:a")]);
    let t = Instant::now();
    let mut trees = Vec::new();
    for _ in 0..20_000 {
        let mut tree = Tree::parse(anchor.as_bytes()).unwrap();
        tree.set_context(context.clone());
        trees.push(tree);
    }
    println!(
        "read 20,000 anchors of {} bytes: {:?}",
        anchor.len(),
        t.elapsed()
    );
    let one = &trees[0];
    println!(
        "each held in {} bytes: {} nodes, {} attributes, {} names, {} bytes of strings",
        one.nodes.capacity() * 32
            + one.attrs.capacity() * 16
            + one.names.capacity() * 24
            + one.index.capacity() * 4
            + one.text.capacity(),
        one.nodes.len(),
        one.attrs.len(),
        one.names.len(),
        one.text.len()
    );
    let t = Instant::now();
    let copies = trees.clone();
    println!("clone them: {:?}", t.elapsed());
    let t = Instant::now();
    let n: usize = copies.iter().map(|t| t.to_xml().len()).sum();
    println!("write them ({} MB): {:?}", n / 1_000_000, t.elapsed());
    let t = Instant::now();
    let mut n = 0;
    for tree in &mut trees {
        let blip = tree.find(tree.root(), "a:blip").unwrap();
        tree.set_attribute(blip, "r:embed", "rId27");
        let col = tree.find(tree.root(), "xdr:col").unwrap();
        n += tree.text(col).parse::<usize>().unwrap();
        tree.set_text(col, "12");
    }
    println!(
        "find and change two places in each ({n}): {:?}",
        t.elapsed()
    );
    drop((trees, copies));
    let mut xml = String::from("<sheetData xmlns:x=\"urn:x\">");
    for r in 1..=60_000 {
        let _ = write!(xml, "<row r=\"{r}\">");
        for c in 0..10 {
            let _ = write!(
                xml,
                "<c r=\"{}{r}\" s=\"1\"><v>{}</v></c>",
                (b'A' + c) as char,
                r * 10
            );
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData>");
    let t = Instant::now();
    let mut tree = Tree::parse(xml.as_bytes()).unwrap();
    println!("read {} MB: {:?}", xml.len() / 1_000_000, t.elapsed());
    println!(
        "held in {} MB: {} nodes, {} attributes, {} MB of strings",
        (tree.nodes.len() * 32 + tree.attrs.len() * 16 + tree.text.len()) / 1_000_000,
        tree.nodes.len(),
        tree.attrs.len(),
        tree.text.len() / 1_000_000
    );
    let t = Instant::now();
    let out = tree.to_xml();
    println!("write: {:?}", t.elapsed());
    assert_eq!(out, xml);
    let root = tree.document_element().unwrap();
    let t = Instant::now();
    let n = tree.find_all(root, "v").len();
    println!("find {n} elements by name, as read: {:?}", t.elapsed());
    let t = Instant::now();
    let copy = tree.clone();
    println!("clone: {:?}", t.elapsed());
    drop(copy);
    let t = Instant::now();
    let n: usize = tree
        .find_all(root, "c")
        .iter()
        .map(|c| tree.attribute(*c, "r").map_or(0, str::len))
        .sum();
    println!(
        "read an attribute of 600,000 elements ({n} bytes): {:?}",
        t.elapsed()
    );
    let rows: Vec<Node> = tree.child_elements(root).collect();
    let t = Instant::now();
    for &row in &rows {
        tree.set_attribute(row, "spans", "1:10");
    }
    println!("set an attribute of 60,000 elements: {:?}", t.elapsed());
    let t = Instant::now();
    for &row in &rows {
        let c = tree.new_element("c");
        tree.append(row, c);
    }
    println!("add 60,000 elements: {:?}", t.elapsed());
    let t = Instant::now();
    for &row in rows.iter().step_by(2) {
        tree.remove(row);
    }
    println!("remove 30,000 elements: {:?}", t.elapsed());
    let t = Instant::now();
    for w in rows.chunks(2).skip(1).filter(|w| w.len() == 2) {
        tree.insert_before(rows[1], w[1]);
    }
    println!("move 30,000 elements: {:?}", t.elapsed());
    let t = Instant::now();
    let n = tree.find_all(root, "v").len();
    println!("find {n} elements by name: {:?}", t.elapsed());
}

#[test]
fn a_removed_node_names_nothing() {
    let mut tree = Tree::parse(b"<r><a x=\"1\"><b/></a><c/></r>").unwrap();
    let r = tree.document_element().unwrap();
    let a = tree.child(r, "a").unwrap();
    let b = tree.child(a, "b").unwrap();
    tree.remove(a);
    for gone in [a, b] {
        assert_eq!(tree.kind(gone), None);
        assert_eq!(tree.attribute(gone, "x"), None);
        assert_eq!(tree.children(gone).count(), 0);
        assert_eq!(tree.descendants(gone).count(), 0);
        assert_eq!(tree.text(gone), "");
    }
    // A new node takes the place of the old one, which the old name does
    // not reach.
    let new = tree.new_element("n");
    tree.append(r, new);
    tree.set_attribute(a, "x", "2");
    tree.set_text(b, "t");
    tree.append(a, new);
    tree.remove(b);
    assert_eq!(tree.to_xml(), "<r><c/><n/></r>");
}

#[test]
fn a_node_is_not_put_in_itself() {
    let mut tree = Tree::parse(b"<r><a><b/></a>t</r>").unwrap();
    let r = tree.document_element().unwrap();
    let a = tree.child(r, "a").unwrap();
    let b = tree.child(a, "b").unwrap();
    let t = tree.last_child(r).unwrap();
    tree.append(a, a);
    tree.append(b, a);
    tree.insert_before(b, a);
    tree.insert_after(a, a);
    tree.append(t, b);
    tree.append(b, tree.root());
    assert_eq!(tree.to_xml(), "<r><a><b/></a>t</r>");
    tree.append(b, t);
    assert_eq!(tree.to_xml(), "<r><a><b>t</b></a></r>");
}

#[test]
fn declarations_stay_among_the_attributes() {
    let xml = r#"<a:r x="1" xmlns:a="urn:a" y="2"><b xmlns="urn:b"/></a:r>"#;
    let mut tree = Tree::parse(xml.as_bytes()).unwrap();
    assert_eq!(tree.to_xml(), xml);
    let r = tree.document_element().unwrap();
    let names: Vec<&str> = tree.attributes(r).map(|a| tree.qname(a.0)).collect();
    assert_eq!(names, ["x", "y"]);
    assert_eq!(tree.declarations(r).collect::<Vec<_>>(), [("a", "urn:a")]);
    let b = tree.find(r, "b").unwrap();
    assert_eq!(tree.node_namespace(b), Some("urn:b"));
    assert_eq!(tree.declarations(b).collect::<Vec<_>>(), [("", "urn:b")]);
    tree.set_attribute(b, "xmlns:c", "urn:c");
    let c = tree.new_element("c:d");
    tree.append(b, c);
    assert_eq!(tree.node_namespace(c), Some("urn:c"));
    assert_eq!(tree.node_xml(c, true), r#"<c:d xmlns:c="urn:c"/>"#);
    // In one form: all declared on the top element, by prefix.
    assert_eq!(
        tree.canonical_xml(),
        r#"<a:r xmlns="urn:b" xmlns:a="urn:a" xmlns:c="urn:c" x="1" y="2"><b><c:d/></b></a:r>"#
    );
}

#[test]
fn the_context_is_declared_where_it_is_used() {
    let context = Context::new([
        ("a", "urn:a"),
        ("b", "urn:b"),
        ("", "urn:d"),
        ("a", "urn:a2"),
    ]);
    assert_eq!(context.get("a"), Some("urn:a2"));
    let mut tree = Tree::parse(b"<a:x><y b:z=\"1\"/></a:x><plain/>").unwrap();
    tree.set_context(context.clone());
    assert_eq!(
        tree.to_xml(),
        r#"<a:x xmlns:a="urn:a2" xmlns:b="urn:b" xmlns="urn:d"><y b:z="1"/></a:x><plain xmlns="urn:d"/>"#
    );
    assert_eq!(
        tree.to_xml_within(&Context::new([("a", "urn:a2"), ("", "urn:other")])),
        r#"<a:x xmlns:b="urn:b" xmlns="urn:d"><y b:z="1"/></a:x><plain xmlns="urn:d"/>"#
    );
    let y = tree.find(tree.root(), "y").unwrap();
    assert_eq!(tree.node_namespace(y), Some("urn:d"));
    assert_eq!(context.with([("c", "urn:c")]).iter().count(), 4);
}

#[test]
fn text_is_kept_where_it_fits() {
    let mut tree = Tree::parse(b"<r><a>12345</a><b>t</b><!--c--></r>").unwrap();
    let r = tree.document_element().unwrap();
    let a = tree.child(r, "a").unwrap();
    let text = tree.first_child(a).unwrap();
    tree.set_text(a, "678");
    // The text node stays: the tree is as it was read.
    assert_eq!(tree.first_child(a), Some(text));
    assert_eq!(tree.content(text), Some("678"));
    tree.set_text(a, "日本語のテキスト");
    assert_eq!(tree.first_child(a), Some(text));
    tree.set_text(text, "x");
    let comment = tree.last_child(r).unwrap();
    assert_eq!(tree.kind(comment), Some(Kind::Comment));
    tree.set_text(comment, "d");
    assert_eq!(tree.to_xml(), "<r><a>x</a><b>t</b><!--d--></r>");
    tree.set_text(a, "");
    assert_eq!(tree.kind(text), None);
    assert_eq!(tree.to_xml(), "<r><a/><b>t</b><!--d--></r>");
    assert_eq!(tree.text(r), "t");
}

/// A tree the plain way, to check the other against.
#[derive(Default)]
struct Plain {
    /// `None`: text (and the root, the first).
    name:       Option<String>,
    text:       String,
    attributes: Vec<(String, String)>,
    children:   Vec<usize>,
    parent:     usize,
    gone:       bool,
}

struct Model {
    nodes:   Vec<Plain>,
    /// The node of the tree each one is.
    handles: Vec<Node>,
}

impl Model {
    fn xml(&self, n: usize, out: &mut String) {
        let p = &self.nodes[n];
        let Some(name) = &p.name else {
            for c in &p.children {
                self.xml(*c, out);
            }
            let text = p.text.replace('&', "&amp;");
            let text = text.replace('<', "&lt;").replace('>', "&gt;");
            out.push_str(&text.replace('\r', "&#13;"));
            return;
        };
        let _ = write!(out, "<{name}");
        for (k, v) in &p.attributes {
            let v = v.replace('&', "&amp;").replace('<', "&lt;");
            let v = v.replace('>', "&gt;").replace('"', "&quot;");
            let v = v.replace('\n', "&#10;").replace('\r', "&#13;");
            let _ = write!(out, " {k}=\"{}\"", v.replace('\t', "&#9;"));
        }
        if p.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for c in &p.children {
            self.xml(*c, out);
        }
        let _ = write!(out, "</{name}>");
    }

    fn below(&self, n: usize, out: &mut Vec<usize>) {
        out.push(n);
        for c in &self.nodes[n].children {
            self.below(*c, out);
        }
    }

    fn add(&mut self, name: Option<&str>, text: &str, handle: Node) -> usize {
        self.nodes.push(Plain {
            name: name.map(str::to_string),
            text: text.to_string(),
            ..Plain::default()
        });
        self.handles.push(handle);
        self.nodes.len() - 1
    }

    fn take_out(&mut self, n: usize) {
        let parent = self.nodes[n].parent;
        self.nodes[parent].children.retain(|c| *c != n);
    }

    fn forget(&mut self, n: usize) {
        let mut all = Vec::new();
        self.below(n, &mut all);
        for g in all {
            self.nodes[g].gone = true;
        }
        self.take_out(n);
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap()
    }

    fn below(&mut self, n: usize) -> usize {
        self.next() % n
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }

    fn string(&mut self) -> String {
        let pieces = [
            "a", "b", "1", " ", "&", "<", ">", "\"", "'", "\n", "\r", "\t", "é", "日本", "]]>",
        ];
        (0..self.below(7)).map(|_| self.pick(&pieces)).collect()
    }
}

/// Puts `n` (in no place) at a place under `parent` in both; `false` when
/// the tree must refuse (the model is then left as it was).
fn place(tree: &mut Tree, model: &mut Model, random: &mut Random, parent: usize, n: usize) -> bool {
    let mut within = Vec::new();
    model.below(n, &mut within);
    let (hp, hn) = (model.handles[parent], model.handles[n]);
    let siblings = model.nodes[parent].children.clone();
    let how = random.below(4);
    let at = if siblings.is_empty() {
        0
    } else {
        random.below(siblings.len())
    };
    let ok = !within.contains(&parent) && (model.nodes[parent].name.is_some() || parent == 0);
    let by = siblings.get(at).copied().filter(|_| how >= 2);
    match (how, by) {
        (2, Some(s)) => tree.insert_before(model.handles[s], hn),
        (3, Some(s)) => tree.insert_after(model.handles[s], hn),
        (1, _) => tree.prepend(hp, hn),
        _ => tree.append(hp, hn),
    }
    if !ok || by == Some(n) {
        return false;
    }
    model.take_out(n);
    let list = &mut model.nodes[parent].children;
    let to = match (how, by) {
        (2, Some(s)) => list.iter().position(|c| *c == s).unwrap(),
        (3, Some(s)) => list.iter().position(|c| *c == s).unwrap() + 1,
        (1, _) => 0,
        _ => list.len(),
    };
    list.insert(to, n);
    model.nodes[n].parent = parent;
    true
}

fn same(tree: &Tree, model: &Model) {
    let mut xml = String::new();
    model.xml(0, &mut xml);
    assert_eq!(tree.to_xml(), xml);
    let again = Tree::parse(xml.as_bytes()).unwrap();
    assert_eq!(again.to_xml(), xml);
    let mut all = Vec::new();
    model.below(0, &mut all);
    let walked: Vec<Node> = tree.descendants(tree.root()).collect();
    assert_eq!(
        walked,
        all.iter().map(|n| model.handles[*n]).collect::<Vec<_>>()
    );
    for &n in &all {
        let (p, h) = (&model.nodes[n], model.handles[n]);
        let children: Vec<Node> = p.children.iter().map(|c| model.handles[*c]).collect();
        assert_eq!(tree.children(h).collect::<Vec<_>>(), children);
        assert_eq!(tree.children(h).rev().collect::<Vec<_>>(), {
            let mut back = children.clone();
            back.reverse();
            back
        });
        assert_eq!(tree.first_child(h), children.first().copied());
        assert_eq!(tree.last_child(h), children.last().copied());
        if n != 0 {
            assert_eq!(tree.parent(h), Some(model.handles[p.parent]));
            let siblings = &model.nodes[p.parent].children;
            let i = siblings.iter().position(|c| *c == n).unwrap();
            let next = siblings.get(i + 1).map(|c| model.handles[*c]);
            assert_eq!(tree.next_sibling(h), next);
            let before = i.checked_sub(1).map(|i| model.handles[siblings[i]]);
            assert_eq!(tree.previous_sibling(h), before);
        }
        let Some(name) = &p.name else {
            if n != 0 {
                assert_eq!(tree.content(h), Some(p.text.as_str()));
            }
            continue;
        };
        assert_eq!(tree.node_qname(h), Some(name.as_str()));
        assert!(tree.is(h, name));
        let mut below = Vec::new();
        model.below(n, &mut below);
        let text: String = below
            .iter()
            .map(|b| model.nodes[*b].text.as_str())
            .collect();
        assert_eq!(tree.text(h), text);
        let named: Vec<Node> = below
            .iter()
            .filter(|b| model.nodes[**b].name.as_ref() == Some(name))
            .map(|b| model.handles[*b])
            .collect();
        assert_eq!(tree.find_all(h, name), named);
        assert_eq!(tree.find(h, name), Some(h));
        let attributes: Vec<(&str, &str)> = tree
            .attributes(h)
            .map(|(k, v)| (tree.qname(k), v))
            .chain(tree.declarations(h).map(|(_, v)| ("xmlns:q", v)))
            .collect();
        let mut expected: Vec<(&str, &str)> = p
            .attributes
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        expected.sort_by_key(|a| a.0 == "xmlns:q");
        assert_eq!(attributes, expected);
        for (k, v) in &p.attributes {
            assert_eq!(tree.attribute(h, k), Some(v.as_str()));
        }
    }
}

/// Random changes, each made to a plain tree as well: the two stay the
/// same.
#[test]
fn random_changes() {
    let mut names: Vec<String> = ["a", "b", "p:c", "d"].map(str::to_string).into();
    names.extend((0..20).map(|n| format!("n{n}")));
    let keys = ["x", "y", "r:id", "xmlns:q", "zz"];
    for seed in 1..=40u64 {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut tree = Tree::new();
        let mut model = Model {
            nodes:   vec![Plain::default()],
            handles: vec![tree.root()],
        };
        for step in 0..300 {
            let live: Vec<usize> = (0..model.nodes.len())
                .filter(|n| !model.nodes[*n].gone)
                .collect();
            let elements: Vec<usize> = live
                .iter()
                .copied()
                .filter(|n| model.nodes[*n].name.is_some())
                .collect();
            let any = live[random.below(live.len())];
            let parent = if elements.is_empty() || random.below(8) == 0 {
                0
            } else {
                elements[random.below(elements.len())]
            };
            match random.below(13) {
                0..=2 => {
                    // (Few names at first, then enough for them to be
                    // looked up by hash.)
                    let name = &names[random.below(if seed % 2 == 0 { 4 } else { names.len() })];
                    let n = model.add(Some(name), "", tree.new_element(name));
                    assert!(place(&mut tree, &mut model, &mut random, parent, n));
                }
                3 => {
                    let text = format!("t{}", random.string());
                    let n = model.add(None, &text, tree.new_text(&text));
                    assert!(place(&mut tree, &mut model, &mut random, parent, n));
                }
                4 | 5 if parent != 0 => {
                    let (key, value) = (random.pick(&keys), random.string());
                    tree.set_attribute(model.handles[parent], key, &value);
                    let list = &mut model.nodes[parent].attributes;
                    match list.iter_mut().find(|a| a.0 == key) {
                        Some(a) => a.1 = value,
                        None => list.push((key.to_string(), value)),
                    }
                }
                6 if parent != 0 => {
                    let key = random.pick(&keys);
                    let list = &mut model.nodes[parent].attributes;
                    let was = list
                        .iter()
                        .position(|a| a.0 == key)
                        .map(|i| list.remove(i).1);
                    assert_eq!(tree.remove_attribute(model.handles[parent], key), was);
                }
                7 if parent != 0 => {
                    let text = random.string();
                    tree.set_text(model.handles[parent], &text);
                    for c in model.nodes[parent].children.clone() {
                        model.forget(c);
                    }
                    if !text.is_empty() {
                        let child = tree.first_child(model.handles[parent]).unwrap();
                        let n = model.add(None, &text, child);
                        model.nodes[parent].children.push(n);
                        model.nodes[n].parent = parent;
                    }
                }
                8 if any != 0 => {
                    let mut gone = Vec::new();
                    model.below(any, &mut gone);
                    tree.remove(model.handles[any]);
                    model.forget(any);
                    for g in gone {
                        assert_eq!(tree.kind(model.handles[g]), None);
                    }
                }
                9 | 10 if any != 0 => {
                    // To another place, or one it cannot be put in.
                    let to = live[random.below(live.len())];
                    place(&mut tree, &mut model, &mut random, to, any);
                }
                11 if parent != 0 => {
                    let h = model.handles[parent];
                    tree.rewrite_attributes(h, &mut |k, v| (k != "y").then(|| format!("{v}{v}!")));
                    for a in &mut model.nodes[parent].attributes {
                        if a.0 != "y" && a.0 != "xmlns:q" {
                            a.1 = format!("{0}{0}!", a.1);
                        }
                    }
                }
                12 if any != 0 && model.nodes[any].name.is_none() => {
                    let text = format!("s{}", random.string());
                    tree.set_text(model.handles[any], &text);
                    model.nodes[any].text = text;
                }
                _ => tree = tree.clone(),
            }
            if step % 7 == 0 || step == 299 {
                same(&tree, &model);
            }
        }
        // As read again: the nodes in order, which finding by name relies
        // on until the shape changes; removing leaves it so.
        let mut read = Tree::parse(tree.to_xml().as_bytes()).unwrap();
        for _ in 0..20 {
            let all: Vec<Node> = read.descendants(read.root()).collect();
            let mut by_links = Vec::new();
            let mut stack = vec![read.root()];
            while let Some(n) = stack.pop() {
                by_links.push(n);
                stack.extend(read.children(n).rev());
            }
            assert_eq!(all, by_links);
            for &n in all.iter().step_by(5) {
                let below: Vec<Node> = read.descendants(n).collect();
                let mut by_links = Vec::new();
                let mut stack = vec![n];
                while let Some(n) = stack.pop() {
                    by_links.push(n);
                    stack.extend(read.children(n).rev());
                }
                assert_eq!(below, by_links);
                if let Some(name) = read.node_qname(n) {
                    let named: Vec<Node> = below
                        .iter()
                        .copied()
                        .filter(|b| read.is(*b, name))
                        .collect();
                    assert_eq!(read.find_all(n, name), named);
                }
            }
            if all.len() < 2 {
                break;
            }
            let n = all[1 + random.below(all.len() - 1)];
            if random.below(2) == 0 {
                read.remove(n);
            } else {
                read.set_text(n, random.string());
            }
            let xml = read.to_xml();
            assert_eq!(Tree::parse(xml.as_bytes()).unwrap().to_xml(), xml);
        }
    }
}

// ---- reading by local name (`Element`) ----

#[test]
fn elements_by_local_name() {
    let tree = Tree::read(
        br#"<?xml version="1.0"?><a:r xmlns:a="a" xmlns:x="x" x:k="v &amp; w"><b val="0"/><c>t&lt;<d>u</d>!</c></a:r>"#,
    )
    .unwrap();
    let n = tree.top().unwrap();
    assert_eq!(
        (n.name(), n.qname(), n.attr("k")),
        ("r", "a:r", Some("v & w"))
    );
    // (The declarations of namespaces are not attributes.)
    assert_eq!(n.attrs().collect::<Vec<_>>(), [("k", "v & w")]);
    assert_eq!(n.val_flag("b"), Some(false));
    assert_eq!(n.val_flag("c"), Some(true));
    assert_eq!(n.val_flag("x"), None);
    assert_eq!(n.val("b"), Some("0"));
    let c = n.child("c").unwrap();
    assert_eq!(c.all_text(), "t<u!");
    assert_eq!((c.text().as_ref(), c.text_before().as_ref()), ("t<!", "t<"));
    assert_eq!(n.find("d").map(|d| d.text().into_owned()), Some("u".into()));
    assert_eq!(n.path(&["c", "d"]).unwrap().tail(), "!");
    assert_eq!(n.path(&["c", "d"]).unwrap().parent(), Some(c));
    assert_eq!(n.parent(), None);
    assert!(!n.flag("k", true) && n.flag("none", true));
    assert_eq!(
        n.elements().map(Element::name).collect::<Vec<_>>(),
        ["b", "c"]
    );
    let t = Tree::read(b"<a><t>1</t><b><t>2<t>3</t></t></b></a>").unwrap();
    assert_eq!(
        t.top().unwrap().find_all("t").len(),
        2,
        "not below those found"
    );
    let n = Tree::read(b"<tx><rich><bodyPr/><p><r><t>A</t></r><r><t>B</t></r></p><p><r><t> C </t></r></p></rich></tx>").unwrap();
    assert_eq!(n.top().unwrap().rich_text(), "AB\n C");
}

#[test]
fn what_is_read_of_parts_not_well_formed() {
    assert!(Tree::read(b"<a><b></a>").is_none());
    assert!(Tree::read(b"").is_none());
    let p = Tree::read_partial(b"<a><b>x").unwrap();
    assert_eq!(p.top().unwrap().child("b").unwrap().text(), "x");
    // An end that does not match: where a partial read stops, and what a
    // lenient one closes.
    let xml = b"<a><p>x<br>y</p><q/></a>";
    assert!(Tree::read(xml).is_none());
    let p = Tree::read_partial(xml).unwrap();
    assert!(p.top().unwrap().child("q").is_none());
    let tree = Tree::read_lenient(xml).unwrap();
    let l = tree.top().unwrap();
    // `<br>` without an end is a line break.
    assert!(l.path(&["p", "br"]).unwrap().text().is_empty());
    assert_eq!(l.child("p").unwrap().all_text(), "xy");
    assert!(l.child("q").is_some());
    // Another element without an end: each end closes the innermost one.
    let tree = Tree::read_lenient(b"<a><p>x<b>y</p><q/></a>").unwrap();
    let l = tree.top().unwrap();
    assert_eq!(l.path(&["p", "b"]).unwrap().text(), "y");
    assert!(l.path(&["p", "q"]).is_some());
    // A `<br></br>` stays one.
    let tree = Tree::read_lenient(b"<a><p>x<br></br>y</p><q/></a>").unwrap();
    let l = tree.top().unwrap();
    assert_eq!(l.child("p").unwrap().elements().count(), 1);
    assert!(l.child("q").is_some());
}

#[test]
fn subtrees_of_a_stream() {
    let xml = b"<doc><skip>1</skip><keep k=\"v\"><x>2</x></keep><after/><cut><y>3";
    let mut r = Reader::from_reader(&xml[..]);
    let mut buf = Vec::new();
    let mut got = Vec::new();
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if matches!(e.local_name().as_ref(), b"keep" | b"cut") => {
                let e = e.into_owned();
                got.push(Tree::read_subtree(&mut r, &e, false));
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    let [keep, cut] = got.as_slice() else {
        panic!("{got:?}")
    };
    let keep = keep.top().unwrap();
    assert_eq!((keep.attr("k"), keep.all_text().as_str()), (Some("v"), "2"));
    // (What there is of one the part ends in.)
    assert_eq!(cut.top().unwrap().path(&["y"]).unwrap().text(), "3");
}

#[test]
fn deep_nesting_is_cut() {
    let n = 100_000;
    let xml = format!("<r>{}x{}<after/></r>", "<e>".repeat(n), "</e>".repeat(n));
    let tree = Tree::read(xml.as_bytes()).unwrap();
    let root = tree.top().unwrap();
    let mut depth = 0;
    let mut cur = root;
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
    // Read whole otherwise.
    let tree = Tree::parse(xml.as_bytes()).unwrap();
    assert_eq!(tree.text(tree.root()), "x");
}
