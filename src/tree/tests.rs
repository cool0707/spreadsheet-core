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
    let mut context = Vec::new();
    let mut found = None;
    loop {
        match reader.read_event_into(&mut buf).unwrap() {
            Event::Start(e) if e.name().as_ref() == b"root" => {
                for a in e.attributes().flatten() {
                    let key = String::from_utf8_lossy(a.key.as_ref()).to_string();
                    if let Some(p) = key.strip_prefix("xmlns:") {
                        context
                            .push((p.to_string(), String::from_utf8_lossy(&a.value).to_string()));
                    }
                }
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
    let tree = Tree::parse_with(xml, ReadOptions { lenient_br: true }).unwrap();
    assert_eq!(
        tree.to_xml(),
        "<v:textbox><div>one<br/>two<br/>three</div></v:textbox>"
    );
    // `<br></br>` and `<br/>` too; an empty element with its end stays so.
    let tree = Tree::parse_with(
        b"<div>a<br></br>b<br/>c</div>",
        ReadOptions { lenient_br: true },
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
    let copy = to.import(&from, from.document_element().unwrap());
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
    let t = Instant::now();
    let out = tree.to_xml();
    println!("write: {:?}", t.elapsed());
    assert_eq!(out, xml);
    let root = tree.document_element().unwrap();
    let rows: Vec<NodeId> = tree.child_elements(root).collect();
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
