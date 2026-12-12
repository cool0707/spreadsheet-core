//! The links of a workbook to other workbooks (`xl/externalLinks/`): the
//! workbook each is to, its sheets and the values of its cells the link
//! keeps (what formulas such as `[1]Sheet1!A1` show until the link is
//! brought up to date). The model keeps the parts as it read them; they are
//! read and put here.

use super::Workbook;
use crate::structs::kept_parts::KeptPart;
use crate::tree::{
    Node,
    Tree,
};

const EXTERNAL_LINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLink";
const LINK_PATH: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath";
/// A link to a workbook that had never been saved when the link was made
/// (its target is the workbook's name, `Book2`).
const PATH_MISSING: &str = "http://schemas.microsoft.com/office/2006/relationships/xlExternalLinkPath/xlPathMissing";
const EXTERNAL_LINK_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A value of a cell of the other workbook, as the link keeps it.
#[derive(Clone, Debug, PartialEq)]
pub enum ExternalValue {
    Number(f64),
    Text(String),
    Bool(bool),
    /// `#REF!`, `#N/A`...
    Error(String),
}

/// A cell of the other workbook the link keeps the value of.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalCell {
    /// Its sheet's place among [`ExternalLink::sheets`].
    pub sheet: usize,
    /// From 1.
    pub col:   u32,
    pub row:   u32,
    pub value: ExternalValue,
}

/// A link of the workbook. Formulas name the links by their place:
/// `[1]Sheet1!A1` is the first of [`Workbook::external_links`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalLink {
    /// Of a link to a workbook (`externalBook`): the workbook, as written
    /// (relative to the workbook's folder, or a `file:///` URL). None for a
    /// link to another program (DDE, OLE).
    pub target:   Option<String>,
    /// The absolute path Excel 2021 writes beside it (`xxl21:alternateUrls`).
    pub absolute: Option<String>,
    /// The workbook had never been saved (`xlPathMissing`): `target` is its
    /// name.
    pub unsaved:  bool,
    /// The sheets of the workbook (`sheetNames`).
    pub sheets:   Vec<String>,
    /// The values of its cells (`sheetDataSet`).
    pub values:   Vec<ExternalCell>,
    /// Its values could not be read again (the workbook was not found:
    /// `refreshError` of every sheet).
    pub refresh_error: bool,
    /// The id of the part read (None: a link made since).
    read: Option<String>,
}

impl ExternalLink {
    /// A new link to the workbook `target` (`unsaved`: its name, as it has
    /// never been saved), with `absolute` beside it.
    #[must_use]
    pub fn new(target: &str, absolute: Option<&str>, unsaved: bool) -> Self {
        Self {
            target: Some(target.to_string()),
            absolute: absolute.map(str::to_string),
            unsaved,
            ..Self::default()
        }
    }
}

fn local<'a>(tree: &'a Tree, n: Node) -> &'a str {
    tree.local_name(n).unwrap_or_default()
}

fn child(tree: &Tree, n: Node, name: &str) -> Option<Node> {
    tree.child_elements(n).find(|&c| local(tree, c) == name)
}

fn attr_local<'a>(tree: &'a Tree, n: Node, name: &str) -> Option<&'a str> {
    tree.attributes(n)
        .find(|(a, _)| tree.local(*a) == name && !tree.qname(*a).starts_with("xmlns"))
        .map(|(_, v)| v)
}

fn book_of(tree: &Tree) -> Option<Node> {
    child(tree, tree.document_element()?, "externalBook")
}

/// The ids of the relationships of the workbook and of its absolute path.
fn ids_of(tree: &Tree) -> (Option<String>, Option<String>) {
    let Some(book) = book_of(tree) else { return (None, None) };
    let absolute = child(tree, book, "alternateUrls")
        .and_then(|a| child(tree, a, "absoluteUrl"))
        .and_then(|u| attr_local(tree, u, "id"))
        .map(str::to_string);
    (attr_local(tree, book, "id").map(str::to_string), absolute)
}

fn value_of(tree: &Tree, cell: Node) -> Option<ExternalValue> {
    let v = tree.text(child(tree, cell, "v")?).into_owned();
    Some(match attr_local(tree, cell, "t") {
        Some("str" | "s" | "inlineStr") => ExternalValue::Text(v),
        Some("b") => ExternalValue::Bool(v == "1" || v.eq_ignore_ascii_case("true")),
        Some("e") => ExternalValue::Error(v),
        _ => v.trim().parse::<f64>().map_or(ExternalValue::Text(v), ExternalValue::Number),
    })
}

/// What the part keeps of its workbook: sheets, values, refreshError.
fn cache_of(tree: &Tree) -> (Vec<String>, Vec<ExternalCell>, bool) {
    let Some(book) = book_of(tree) else { return Default::default() };
    let sheets = child(tree, book, "sheetNames")
        .map(|s| {
            tree.child_elements(s)
                .filter_map(|n| attr_local(tree, n, "val").map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut values = Vec::new();
    let mut error = false;
    if let Some(set) = child(tree, book, "sheetDataSet") {
        for data in tree.child_elements(set) {
            let Some(sheet) = attr_local(tree, data, "sheetId").and_then(|s| s.parse().ok()) else {
                continue;
            };
            error |= matches!(attr_local(tree, data, "refreshError"), Some("1" | "true"));
            for row in tree.child_elements(data) {
                for cell in tree.child_elements(row) {
                    let at = attr_local(tree, cell, "r").map(crate::helper::coordinate::index_from_coordinate);
                    if let (Some((Some(col), Some(row), ..)), Some(value)) = (at, value_of(tree, cell)) {
                        values.push(ExternalCell { sheet, col, row, value });
                    }
                }
            }
        }
    }
    (sheets, values, error)
}

/// Puts what the link keeps of its workbook in place of what the part has.
fn put_cache(tree: &mut Tree, link: &ExternalLink) {
    let Some(book) = book_of(tree) else { return };
    let qname = tree.node_qname(book).unwrap_or_default().to_string();
    let p = qname.rsplit_once(':').map_or(String::new(), |(p, _)| format!("{p}:"));
    for c in tree.child_elements(book).filter(|&c| matches!(local(tree, c), "sheetNames" | "sheetDataSet")).collect::<Vec<_>>() {
        tree.remove(c);
    }
    let names = tree.new_element(&format!("{p}sheetNames"));
    for s in &link.sheets {
        let n = tree.new_element(&format!("{p}sheetName"));
        tree.set_attribute(n, "val", s);
        tree.append(names, n);
    }
    match child(tree, book, "alternateUrls") {
        Some(a) => tree.insert_after(a, names),
        None => tree.prepend(book, names),
    }
    let set = tree.new_element(&format!("{p}sheetDataSet"));
    for sheet in 0..link.sheets.len() {
        let data = tree.new_element(&format!("{p}sheetData"));
        tree.set_attribute(data, "sheetId", sheet.to_string());
        if link.refresh_error {
            tree.set_attribute(data, "refreshError", "1");
            tree.append(set, data);
            continue;
        }
        let mut cells: Vec<&ExternalCell> = link.values.iter().filter(|c| c.sheet == sheet).collect();
        if cells.is_empty() {
            continue;
        }
        cells.sort_by_key(|c| (c.row, c.col));
        let mut row: Option<(u32, Node)> = None;
        for c in cells {
            if row.is_none_or(|(r, _)| r != c.row) {
                let r = tree.new_element(&format!("{p}row"));
                tree.set_attribute(r, "r", c.row.to_string());
                tree.append(data, r);
                row = Some((c.row, r));
            }
            let (t, text) = match &c.value {
                ExternalValue::Number(n) => (None, format!("{n}")),
                ExternalValue::Bool(b) => (Some("b"), if *b { "1".into() } else { "0".into() }),
                ExternalValue::Error(e) => (Some("e"), e.clone()),
                ExternalValue::Text(s) => (Some("str"), s.clone()),
            };
            let cell = tree.new_element(&format!("{p}cell"));
            tree.set_attribute(cell, "r", crate::helper::coordinate::coordinate_from_index(c.col, c.row));
            if let Some(t) = t {
                tree.set_attribute(cell, "t", t);
            }
            let v = tree.new_element(&format!("{p}v"));
            let text = tree.new_text(text);
            tree.append(v, text);
            tree.append(cell, v);
            if let Some((_, r)) = row {
                tree.append(r, cell);
            }
        }
        tree.append(set, data);
    }
    let after = ["definedNames", "sheetNames"].iter().find_map(|l| child(tree, book, l));
    match after {
        Some(a) => tree.insert_after(a, set),
        None => tree.append(book, set),
    }
}

impl Workbook {
    /// The links to other workbooks (and programs), in their order: `[1]`
    /// of a formula is the first.
    #[must_use]
    pub fn external_links(&self) -> Vec<ExternalLink> {
        let kept = self.kept_content();
        let Some(list) = kept.trees("externalReferences").next() else {
            return Vec::new();
        };
        let Some(root) = list.document_element() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for r in list.child_elements(root) {
            let Some(id) = attr_local(list, r, "id") else { continue };
            let mut link = ExternalLink {
                read: Some(id.to_string()),
                ..ExternalLink::default()
            };
            let part = kept
                .parts()
                .find(|(read, rel_type, _)| *read == id && rel_type.ends_with("/externalLink"))
                .map(|(_, _, p)| p);
            if let Some(tree) = part.and_then(KeptPart::tree) {
                if book_of(tree).is_some() {
                    let (book, absolute) = ids_of(tree);
                    let rel = |id: Option<String>| id.and_then(|id| part?.relationship(&id));
                    if let Some((rel_type, target)) = rel(book) {
                        link.unsaved = rel_type.eq_ignore_ascii_case(PATH_MISSING);
                        link.target = Some(target);
                    }
                    link.absolute = rel(absolute).map(|(_, t)| t);
                    (link.sheets, link.values, link.refresh_error) = cache_of(tree);
                }
            }
            out.push(link);
        }
        out
    }

    /// Puts the links `links` in place of those the workbook has, in their
    /// order. A link read ([`Workbook::external_links`]) keeps its part,
    /// changed where the link is (the workbook it is to, what it keeps of
    /// it); one left out goes. The formulas that name them by their place
    /// (`[1]`) are not changed here.
    pub fn set_external_links(&mut self, links: &[ExternalLink]) {
        let now = self.external_links();
        let kept = self.kept_content_mut();
        let mut parts: Vec<(String, KeptPart)> = Vec::new();
        for l in &now {
            let Some(id) = &l.read else { continue };
            if let Some((_, _, part)) = kept.parts().find(|(read, _, _)| read == id) {
                parts.push((id.clone(), part.clone()));
            }
            kept.remove(id);
        }
        kept.remove_trees("externalReferences");
        let mut ids = Vec::new();
        let mut fresh = 0;
        for link in links {
            let read = link.read.as_ref().and_then(|id| {
                let i = parts.iter().position(|(read, _)| read == id)?;
                Some(parts.remove(i))
            });
            let (id, part) = match read {
                Some((id, mut part)) => {
                    let was = now.iter().find(|l| l.read.as_ref() == Some(&id));
                    retarget(&mut part, link, was);
                    if was.is_none_or(|w| (&w.sheets, &w.values, w.refresh_error) != (&link.sheets, &link.values, link.refresh_error)) {
                        if let Some(tree) = part.tree_mut() {
                            put_cache(tree, link);
                        }
                    }
                    (id, part)
                }
                None => {
                    fresh += 1;
                    (format!("rIdLink{fresh}"), new_part(link))
                }
            };
            ids.push(id.clone());
            kept.push(&id, EXTERNAL_LINK, part);
        }
        if ids.is_empty() {
            return;
        }
        let items: String = ids
            .iter()
            .map(|id| format!("<externalReference r:id=\"{}\"/>", quick_xml::escape::escape(id.as_str())))
            .collect();
        kept.add_xml(
            "externalReferences",
            &format!("<externalReferences xmlns:r=\"{RELATIONSHIPS}\">{items}</externalReferences>"),
        );
    }
}

/// The relationships of a link's part made to name the workbook the link
/// is to now.
fn retarget(part: &mut KeptPart, link: &ExternalLink, was: Option<&ExternalLink>) {
    if was.is_some_and(|w| (&w.target, &w.absolute, w.unsaved) == (&link.target, &link.absolute, link.unsaved)) {
        return;
    }
    let Some(tree) = part.tree() else { return };
    let (book, absolute) = ids_of(tree);
    let path_type = if link.unsaved { PATH_MISSING } else { LINK_PATH };
    if let (Some(id), Some(target)) = (book, &link.target) {
        part.set_external_relationship(&id, path_type, target);
    }
    if let (Some(id), Some(target)) = (absolute, &link.absolute) {
        part.set_external_relationship(&id, LINK_PATH, target);
    }
}

/// The part of a new link, as Excel 2021 writes one.
fn new_part(link: &ExternalLink) -> KeptPart {
    let alternate = if link.absolute.is_some() {
        "<xxl21:alternateUrls><xxl21:absoluteUrl r:id=\"rId2\"/></xxl21:alternateUrls>"
    } else {
        ""
    };
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<externalLink xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"x14 xxl21\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xxl21=\"http://schemas.microsoft.com/office/spreadsheetml/2021/extlinks2021\"><externalBook xmlns:r=\"{RELATIONSHIPS}\" r:id=\"rId1\">{alternate}</externalBook></externalLink>"
    );
    let mut part = KeptPart::new("xl/externalLinks/externalLink1.xml", EXTERNAL_LINK_TYPE, doc.into_bytes());
    let path_type = if link.unsaved { PATH_MISSING } else { LINK_PATH };
    part.set_external_relationship("rId1", path_type, link.target.as_deref().unwrap_or_default());
    if let Some(absolute) = &link.absolute {
        part.set_external_relationship("rId2", LINK_PATH, absolute);
    }
    if let Some(tree) = part.tree_mut() {
        put_cache(tree, link);
    }
    part
}
