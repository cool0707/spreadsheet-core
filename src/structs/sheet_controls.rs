//! The controls of a sheet as its `<controls>` has them (Excel 2010 and
//! later): each control's number (that of its VML shape), its name, its
//! settings (`controlPr`: where it is, whether it is printed and locked, its
//! macro, the cell an `ActiveX` control is linked to...) and the part of its
//! properties (`xl/ctrlProps/ctrlProp<n>.xml` of a form control, typed:
//! [`FormControlProperties`]; `xl/activeX/activeX<n>.xml` and its data of an
//! `ActiveX` control). What the structs here do not know of them is kept and
//! written back.
//!
//! A control is also in the sheet's VML drawing (`Worksheet::vml_controls`)
//! and has a hidden mirror in its drawing (a kept anchor of the drawing).

use std::fmt::Write as _;

use quick_xml::escape::escape;

use crate::{
    helper::const_str::{
        MC_NS,
        REL_OFC_NS,
        SHEET_DRAWING_NS,
        SHEET_MAIN_NS,
        SHEET_MS_MAIN_NS,
    },
    structs::{
        ShapeId,
        WriterManager,
        XlsxError,
        kept_parts::KeptPart,
    },
    tree::{
        Context,
        Node,
        Tree,
    },
    writer::relationships::{
        MADE_ID,
        PartRelationships,
    },
};

/// The namespace of `formControlPr`.
const X14_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
/// The content type of the part of a form control's properties.
pub(crate) const CTRL_PROP_TYPE: &str = "application/vnd.ms-excel.controlproperties+xml";
/// The type of the relationship to it, and to an `ActiveX` control's part.
pub(crate) const CTRL_PROP_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/ctrlProp";
pub(crate) const CONTROL_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/control";

/// What an element has that the struct does not read: its other attributes
/// (as written, in the order read) and its other children.
#[derive(Clone, Debug, Default)]
struct Rest {
    attributes: Vec<(String, String)>,
    children:   Vec<Tree>,
}

impl Rest {
    fn read(tree: &Tree, node: Node, known: &[&str]) -> Self {
        let mut rest = Self::default();
        for (name, value) in tree.attributes(node) {
            let qname = tree.qname(name);
            if !known.contains(&qname) && !qname.starts_with("xmlns") {
                rest.attributes.push((qname.to_string(), value.to_string()));
            }
        }
        rest
    }

    fn keep(&mut self, tree: &Tree, node: Node) {
        let mut own = Tree::new();
        own.set_context(tree.context().clone());
        if let Some(copy) = own.import(tree, node) {
            let root = own.root();
            own.append(root, copy);
            self.children.push(own);
        }
    }

    /// Gives `node` the attributes kept.
    fn set_attributes(&self, tree: &mut Tree, node: Node) {
        for (k, v) in &self.attributes {
            tree.set_attribute(node, k, v);
        }
    }

    /// Puts the children kept last in `parent`.
    fn append_children(&self, tree: &mut Tree, parent: Node) {
        for t in &self.children {
            if let Some(child) = t.document_element().and_then(|e| tree.import(t, e)) {
                tree.append(parent, child);
            }
        }
    }

    fn write_attributes(&self, out: &mut String) {
        for (k, v) in &self.attributes {
            attr(out, k, v);
        }
    }

    fn write_children(&self, out: &mut String) {
        for t in &self.children {
            if let Some(e) = t.document_element() {
                out.push_str(&t.node_xml(e, false));
            }
        }
    }
}

fn attr(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, " {name}=\"{}\"", escape(value));
}

fn parse_bool(v: &str) -> bool {
    matches!(v, "1" | "true" | "on" | "t")
}

/// A new element `qname` put last in `parent`.
fn element(tree: &mut Tree, parent: Node, qname: &str) -> Node {
    let node = tree.new_element(qname);
    tree.append(parent, node);
    node
}

/// A new element `qname` with the text `text` put last in `parent`.
fn text_element(tree: &mut Tree, parent: Node, qname: &str, text: &str) {
    let node = element(tree, parent, qname);
    let text = tree.new_text(text);
    tree.append(node, text);
}

fn set_bool(tree: &mut Tree, node: Node, name: &str, value: Option<bool>) {
    if let Some(v) = value {
        tree.set_attribute(node, name, if v { "1" } else { "0" });
    }
}

/// The local name of an element or attribute.
fn local(qname: &str) -> &str {
    qname.rsplit(':').next().unwrap_or(qname)
}

/// A corner of a control (`from`, `to` of its `anchor`): the column and row
/// (0-based) and the offsets in them (EMU).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlMarker {
    pub col:     u32,
    pub col_off: i64,
    pub row:     u32,
    pub row_off: i64,
}

/// Where a control is (`anchor` of its `controlPr`), and whether it moves
/// and is sized with the cells.
#[derive(Clone, Debug, Default)]
pub struct ControlAnchor {
    pub move_with_cells: bool,
    pub size_with_cells: bool,
    pub from:            ControlMarker,
    pub to:              ControlMarker,
    /// The prefix of the children of the markers (`xdr`).
    prefix:              String,
    rest:                Rest,
}

impl ControlAnchor {
    fn read(tree: &Tree, node: Node) -> Self {
        let mut a = Self {
            move_with_cells: tree.attribute(node, "moveWithCells").is_some_and(parse_bool),
            size_with_cells: tree.attribute(node, "sizeWithCells").is_some_and(parse_bool),
            rest: Rest::read(tree, node, &["moveWithCells", "sizeWithCells"]),
            ..Default::default()
        };
        for child in tree.child_elements(node).collect::<Vec<_>>() {
            let name = tree.node_qname(child).unwrap_or_default();
            let marker = match local(name) {
                "from" => &mut a.from,
                "to" => &mut a.to,
                _ => {
                    a.rest.keep(tree, child);
                    continue;
                }
            };
            for m in tree.child_elements(child).collect::<Vec<_>>() {
                let q = tree.node_qname(m).unwrap_or_default();
                if let Some((p, _)) = q.split_once(':') {
                    a.prefix = p.to_string();
                }
                let text = tree.text(m);
                let text = text.trim();
                match local(q) {
                    "col" => marker.col = text.parse().unwrap_or(0),
                    "colOff" => marker.col_off = text.parse().unwrap_or(0),
                    "row" => marker.row = text.parse().unwrap_or(0),
                    "rowOff" => marker.row_off = text.parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        a
    }

    /// Puts it last in `parent`.
    fn build(&self, tree: &mut Tree, parent: Node) {
        let node = element(tree, parent, "anchor");
        if self.move_with_cells {
            tree.set_attribute(node, "moveWithCells", "1");
        }
        if self.size_with_cells {
            tree.set_attribute(node, "sizeWithCells", "1");
        }
        self.rest.set_attributes(tree, node);
        let p = if self.prefix.is_empty() {
            "xdr"
        } else {
            self.prefix.as_str()
        };
        for (tag, m) in [("from", &self.from), ("to", &self.to)] {
            let marker = element(tree, node, tag);
            text_element(tree, marker, &format!("{p}:col"), &m.col.to_string());
            text_element(tree, marker, &format!("{p}:colOff"), &m.col_off.to_string());
            text_element(tree, marker, &format!("{p}:row"), &m.row.to_string());
            text_element(tree, marker, &format!("{p}:rowOff"), &m.row_off.to_string());
        }
        self.rest.append_children(tree, node);
    }
}

/// The settings of a control (`controlPr`), in the order of the schema.
#[derive(Clone, Debug, Default)]
pub struct ControlProperties {
    pub locked:          Option<bool>,
    pub default_size:    Option<bool>,
    pub print:           Option<bool>,
    pub disabled:        Option<bool>,
    pub recalc_always:   Option<bool>,
    pub ui_object:       Option<bool>,
    pub auto_fill:       Option<bool>,
    pub auto_line:       Option<bool>,
    pub auto_pict:       Option<bool>,
    /// The macro it runs (`[0]!Module1.go`).
    pub macro_name:      Option<String>,
    pub alt_text:        Option<String>,
    /// The cell an `ActiveX` control is linked to, and the cells of its
    /// list (formulas).
    pub linked_cell:     Option<String>,
    pub list_fill_range: Option<String>,
    pub cf:              Option<String>,
    /// The relationship to the picture shown in its place (`r:id`).
    picture:             Option<String>,
    pub anchor:          Option<ControlAnchor>,
    rest:                Rest,
}

const PR_BOOLS: [&str; 9] = [
    "locked",
    "defaultSize",
    "print",
    "disabled",
    "recalcAlways",
    "uiObject",
    "autoFill",
    "autoLine",
    "autoPict",
];

impl ControlProperties {
    fn bools(&mut self) -> [&mut Option<bool>; 9] {
        [
            &mut self.locked,
            &mut self.default_size,
            &mut self.print,
            &mut self.disabled,
            &mut self.recalc_always,
            &mut self.ui_object,
            &mut self.auto_fill,
            &mut self.auto_line,
            &mut self.auto_pict,
        ]
    }

    fn read(tree: &Tree, node: Node) -> Self {
        let mut known: Vec<&str> = PR_BOOLS.to_vec();
        known.extend(["macro", "altText", "linkedCell", "listFillRange", "cf", "r:id"]);
        let mut pr = Self {
            rest: Rest::read(tree, node, &known),
            ..Default::default()
        };
        for (name, value) in PR_BOOLS.iter().zip(pr.bools()) {
            *value = tree.attribute(node, name).map(parse_bool);
        }
        let text = |n: &str| tree.attribute(node, n).map(str::to_string);
        pr.macro_name = text("macro");
        pr.alt_text = text("altText");
        pr.linked_cell = text("linkedCell");
        pr.list_fill_range = text("listFillRange");
        pr.cf = text("cf");
        pr.picture = text("r:id");
        for child in tree.child_elements(node).collect::<Vec<_>>() {
            if tree.local_name(child) == Some("anchor") && pr.anchor.is_none() {
                pr.anchor = Some(ControlAnchor::read(tree, child));
            } else {
                pr.rest.keep(tree, child);
            }
        }
        pr
    }

    /// Puts it last in `parent`.
    fn build(&self, tree: &mut Tree, parent: Node) {
        let node = element(tree, parent, "controlPr");
        let mut me = self.clone();
        for (name, value) in PR_BOOLS.iter().zip(me.bools()) {
            set_bool(tree, node, name, *value);
        }
        for (name, value) in [
            ("macro", &self.macro_name),
            ("altText", &self.alt_text),
            ("linkedCell", &self.linked_cell),
            ("listFillRange", &self.list_fill_range),
            ("cf", &self.cf),
            ("r:id", &self.picture),
        ] {
            if let Some(v) = value {
                tree.set_attribute(node, name, v);
            }
        }
        self.rest.set_attributes(tree, node);
        if let Some(a) = &self.anchor {
            a.build(tree, node);
        }
        self.rest.append_children(tree, node);
    }

    /// The relationship to the picture shown in its place.
    #[must_use]
    pub fn picture(&self) -> Option<&str> {
        self.picture.as_deref()
    }

    fn rewrite_formulas(&mut self, f: &mut dyn FnMut(&str) -> Option<String>) {
        for v in [&mut self.linked_cell, &mut self.list_fill_range]
            .into_iter()
            .flatten()
        {
            if let Some(new) = f(v) {
                *v = new;
            }
        }
    }
}

/// The properties of a form control (`formControlPr` of its part in
/// `xl/ctrlProps`), as written (the attributes of the schema, in its order).
#[derive(Clone, Debug, Default)]
pub struct FormControlProperties {
    /// (local name, value) of the attributes of the schema it has.
    values:     Vec<(&'static str, String)>,
    /// The namespaces its root declares but the default one.
    namespaces: Vec<(String, String)>,
    rest:       Rest,
}

/// The attributes of `formControlPr`, in the order of the schema.
const FORM_ATTRIBUTES: [&str; 31] = [
    "objectType",
    "checked",
    "colored",
    "dropLines",
    "dropStyle",
    "dx",
    "firstButton",
    "fmlaGroup",
    "fmlaLink",
    "fmlaRange",
    "fmlaTxbx",
    "horiz",
    "inc",
    "justLastX",
    "lockText",
    "max",
    "min",
    "multiSel",
    "noThreeD",
    "noThreeD2",
    "page",
    "sel",
    "seltype",
    "textHAlign",
    "textVAlign",
    "val",
    "widthMin",
    "editVal",
    "multiLine",
    "verticalBar",
    "passwordEdit",
];

/// Those that hold a formula.
const FORM_FORMULAS: [&str; 4] = ["fmlaGroup", "fmlaLink", "fmlaRange", "fmlaTxbx"];

impl FormControlProperties {
    /// The properties of the part `data`; `None` when it is not one.
    #[must_use]
    pub fn parse(data: &[u8]) -> Option<Self> {
        let tree = Tree::parse(data).ok()?;
        let root = tree.document_element()?;
        if tree.local_name(root) != Some("formControlPr") {
            return None;
        }
        let mut out = Self::default();
        for (name, value) in tree.attributes(root) {
            let q = tree.qname(name);
            if let Some(p) = q.strip_prefix("xmlns:") {
                out.namespaces.push((p.to_string(), value.to_string()));
            } else if q == "xmlns" {
            } else if let Some(k) = FORM_ATTRIBUTES.iter().find(|k| **k == q) {
                out.values.push((k, value.to_string()));
            } else {
                out.rest.attributes.push((q.to_string(), value.to_string()));
            }
        }
        for child in tree.child_elements(root).collect::<Vec<_>>() {
            out.rest.keep(&tree, child);
        }
        Some(out)
    }

    /// Its attributes (local name, value): those of the schema in its
    /// order, then the others it was read with.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .chain(self.rest.attributes.iter().map(|(k, v)| (local(k), v.as_str())))
    }

    /// The part as written.
    #[must_use]
    pub fn to_xml(&self) -> String {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<formControlPr",
        );
        attr(&mut out, "xmlns", X14_NS);
        for (p, uri) in &self.namespaces {
            attr(&mut out, &format!("xmlns:{p}"), uri);
        }
        for k in FORM_ATTRIBUTES {
            if let Some(v) = self.get(k) {
                attr(&mut out, k, v);
            }
        }
        self.rest.write_attributes(&mut out);
        if self.rest.children.is_empty() {
            out.push_str("/>");
        } else {
            out.push('>');
            self.rest.write_children(&mut out);
            out.push_str("</formControlPr>");
        }
        out
    }

    /// The value of the attribute `name` (`objectType`, `fmlaLink`, `val`...).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Gives the attribute `name` of the schema the value `value` (`None`:
    /// takes it away). Not one of the schema: nothing.
    pub fn set(&mut self, name: &str, value: Option<&str>) {
        let Some(key) = FORM_ATTRIBUTES.iter().find(|k| **k == name) else {
            return;
        };
        match (self.values.iter().position(|(k, _)| k == key), value) {
            (Some(i), Some(v)) => self.values[i].1 = v.to_string(),
            (Some(i), None) => {
                self.values.remove(i);
            }
            (None, Some(v)) => self.values.push((key, v.to_string())),
            (None, None) => {}
        }
    }

    /// Its kind (`Button`, `CheckBox`, `Drop`...).
    #[must_use]
    pub fn object_type(&self) -> &str {
        self.get("objectType").unwrap_or("")
    }

    /// A number it has (`val`, `min`, `max`, `inc`, `page`, `sel`).
    #[must_use]
    pub fn number(&self, name: &str) -> Option<i64> {
        self.get(name)?.trim().parse().ok()
    }

    fn rewrite_formulas(&mut self, f: &mut dyn FnMut(&str) -> Option<String>) {
        for (k, v) in &mut self.values {
            if FORM_FORMULAS.contains(k) {
                if let Some(new) = f(v) {
                    *v = new;
                }
            }
        }
    }
}

/// The part a control's relationship goes to.
#[derive(Clone, Debug)]
pub enum ControlPart {
    /// A form control's properties, and the name of the part read.
    Form(FormControlProperties, String),
    /// An `ActiveX` control's part (`ax:ocx`) and its data, kept as read.
    ActiveX(ActiveXPart),
}

/// An `ActiveX` control's part (`xl/activeX/activeX<n>.xml`: its class and
/// how it keeps its properties) and the parts it refers to (its data,
/// `activeX<n>.bin`), kept as read.
#[derive(Clone, Debug)]
pub struct ActiveXPart(KeptPart);

/// The type of the relationship of an `ActiveX` control's part to its data.
const ACTIVEX_BINARY: &str = "activeXControlBinary";

impl ActiveXPart {
    /// The part (`ax:ocx`) as read.
    #[must_use]
    pub fn xml(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Owned(self.0.text())
    }

    /// The control's data (`activeX<n>.bin`, of `persistStream` or
    /// `persistStorage`), when it has it.
    #[must_use]
    pub fn data(&self) -> Option<&[u8]> {
        self.0.related(ACTIVEX_BINARY).and_then(KeptPart::bytes)
    }

    /// Gives the control's data `data` (it must have some).
    pub fn set_data(&mut self, data: Vec<u8>) -> bool {
        match self.0.related_mut(ACTIVEX_BINARY) {
            Some(p) => {
                p.set_data(data);
                true
            }
            None => false,
        }
    }

    pub(crate) fn kept(&self) -> &KeptPart {
        &self.0
    }

    /// The part (`ax:ocx`) as a tree; None when it was not read as XML.
    pub(crate) fn tree(&self) -> Option<&Tree> {
        self.0.tree()
    }

    /// The part `part` made here.
    pub(crate) fn made(part: KeptPart) -> Self {
        Self(part)
    }

    /// An attribute of its root (`ax:ocx`) by its local name.
    fn root_attribute(&self, local: &str) -> Option<String> {
        let tree = self.0.tree()?;
        let root = tree.document_element()?;
        let value = tree
            .attributes(root)
            .find(|(n, _)| tree.local(*n) == local && !tree.qname(*n).starts_with("xmlns"))
            .map(|(_, v)| v.to_string());
        value
    }

    /// A property kept in the part (`ax:ocxPr` of `persistPropertyBag`).
    #[must_use]
    pub fn bag_value(&self, name: &str) -> Option<String> {
        let tree = self.0.tree()?;
        let root = tree.document_element()?;
        let value = tree.child_elements(root).find_map(|c| {
            let attr = |k: &str| {
                tree.attributes(c)
                    .find(|(n, _)| tree.local(*n) == k)
                    .map(|(_, v)| v.to_string())
            };
            (tree.local_name(c) == Some("ocxPr") && attr("name").as_deref() == Some(name))
                .then(|| attr("value"))?
        });
        value
    }

    /// Properties kept in the part set (`ax:ocxPr`, after the others when
    /// it has none of the name). False when the part is not read.
    pub fn set_bag_values(&mut self, values: &[(&str, String)]) -> bool {
        let Some(tree) = self.0.tree_mut() else {
            return false;
        };
        let Some(root) = tree.document_element() else {
            return false;
        };
        let p = tree
            .node_qname(root)
            .and_then(|q| q.split_once(':'))
            .map_or(String::new(), |(p, _)| format!("{p}:"));
        for (name, v) in values {
            let found = tree.child_elements(root).find(|&c| {
                tree.local_name(c) == Some("ocxPr")
                    && tree
                        .attributes(c)
                        .any(|(n, val)| tree.local(n) == "name" && val == *name)
            });
            let item = tree.new_element(&format!("{p}ocxPr"));
            tree.set_attribute(item, &format!("{p}name"), name);
            tree.set_attribute(item, &format!("{p}value"), v);
            match found {
                Some(old) => {
                    tree.insert_before(old, item);
                    tree.remove(old);
                }
                None => tree.append(root, item),
            }
        }
        true
    }

    /// The control's class (`ax:classid`: `{8BD21D40-EC42-11CE-9E0D-00AA006002F3}`).
    #[must_use]
    pub fn class_id(&self) -> Option<String> {
        self.root_attribute("classid")
    }

    /// How it keeps its properties (`ax:persistence`: `persistStreamInit`,
    /// `persistStream`, `persistPropertyBag`, `persistStorage`).
    #[must_use]
    pub fn persistence(&self) -> Option<String> {
        self.root_attribute("persistence")
    }
}

/// A control of `<controls>`.
#[derive(Clone, Debug, Default)]
pub struct SheetControl {
    shape_id:   ShapeId,
    rel_id:     String,
    name:       Option<String>,
    properties: Option<ControlProperties>,
    /// In an `mc:AlternateContent`: its `mc:Choice`'s `Requires`, and
    /// whether it has a fallback (the control without its settings).
    alternate:  Option<(String, bool)>,
    rest:       Rest,
    part:       Option<ControlPart>,
}

impl SheetControl {
    /// Its number (that of its VML shape: 1025 of `_x0000_s1025`).
    #[must_use]
    pub fn shape_id(&self) -> ShapeId {
        self.shape_id
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = Some(name.into());
    }

    #[must_use]
    pub fn properties(&self) -> Option<&ControlProperties> {
        self.properties.as_ref()
    }

    pub fn properties_mut(&mut self) -> Option<&mut ControlProperties> {
        self.properties.as_mut()
    }

    #[must_use]
    pub fn part(&self) -> Option<&ControlPart> {
        self.part.as_ref()
    }

    pub fn part_mut(&mut self) -> Option<&mut ControlPart> {
        self.part.as_mut()
    }

    /// Whether it is an `ActiveX` control.
    #[must_use]
    pub fn is_activex(&self) -> bool {
        matches!(self.part, Some(ControlPart::ActiveX(_)))
    }

    /// The properties of a form control.
    #[must_use]
    pub fn form(&self) -> Option<&FormControlProperties> {
        match &self.part {
            Some(ControlPart::Form(f, _)) => Some(f),
            _ => None,
        }
    }

    pub fn form_mut(&mut self) -> Option<&mut FormControlProperties> {
        match &mut self.part {
            Some(ControlPart::Form(f, _)) => Some(f),
            _ => None,
        }
    }

    /// A control made here: the first of the `<controls>` `xml` (which
    /// declares the namespaces it uses), with its part.
    pub(crate) fn made(xml: &str, part: ControlPart) -> Option<Self> {
        let tree = Tree::parse(xml.as_bytes()).ok()?;
        let mut c = SheetControls::read(&tree).list.into_iter().next()?;
        // (An id of its own, as made here: written with a new one.)
        c.rel_id = format!("{MADE_ID}{}", c.shape_id);
        c.part = Some(part);
        Some(c)
    }

    fn read(tree: &Tree, node: Node, alternate: Option<(String, bool)>) -> Self {
        let mut c = Self {
            shape_id: ShapeId(
                tree.attribute(node, "shapeId")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0),
            ),
            rel_id: tree.attribute(node, "r:id").unwrap_or_default().to_string(),
            name: tree.attribute(node, "name").map(str::to_string),
            alternate,
            rest: Rest::read(tree, node, &["shapeId", "r:id", "name"]),
            ..Default::default()
        };
        for child in tree.child_elements(node).collect::<Vec<_>>() {
            if tree.local_name(child) == Some("controlPr") && c.properties.is_none() {
                c.properties = Some(ControlProperties::read(tree, child));
            } else {
                c.rest.keep(tree, child);
            }
        }
        c
    }

    /// Puts it last in `parent` (with its settings when `full`).
    fn build(&self, tree: &mut Tree, parent: Node, full: bool) {
        let node = element(tree, parent, "control");
        tree.set_attribute(node, "shapeId", self.shape_id.to_string());
        tree.set_attribute(node, "r:id", &self.rel_id);
        if let Some(n) = &self.name {
            tree.set_attribute(node, "name", n);
        }
        self.rest.set_attributes(tree, node);
        if full {
            if let Some(p) = &self.properties {
                p.build(tree, node);
            }
            self.rest.append_children(tree, node);
        }
    }
}

/// The controls of a sheet (its `<controls>`).
#[derive(Clone, Debug, Default)]
pub struct SheetControls {
    list:    Vec<SheetControl>,
    rest:    Rest,
    /// The namespaces of the sheet read (those of what is kept).
    context: Context,
}

impl SheetControls {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    #[must_use]
    pub fn list(&self) -> &[SheetControl] {
        &self.list
    }

    pub fn list_mut(&mut self) -> &mut Vec<SheetControl> {
        &mut self.list
    }

    /// The control whose number is `shape_id`.
    #[must_use]
    pub fn get(&self, shape_id: ShapeId) -> Option<&SheetControl> {
        self.list.iter().find(|c| c.shape_id == shape_id)
    }

    pub fn get_mut(&mut self, shape_id: ShapeId) -> Option<&mut SheetControl> {
        self.list.iter_mut().find(|c| c.shape_id == shape_id)
    }

    /// Takes the control whose number is `shape_id` away (with its part).
    pub fn remove(&mut self, shape_id: ShapeId) -> Option<SheetControl> {
        let at = self.list.iter().position(|c| c.shape_id == shape_id)?;
        Some(self.list.remove(at))
    }

    /// Reads `<controls>` (`tree`'s element).
    pub(crate) fn read(tree: &Tree) -> Self {
        let mut out = Self {
            context: tree.context().clone(),
            ..Self::default()
        };
        let Some(root) = tree.document_element() else {
            return out;
        };
        out.rest = Rest::read(tree, root, &[]);
        for child in tree.child_elements(root).collect::<Vec<_>>() {
            match tree.local_name(child) {
                Some("control") => out.list.push(SheetControl::read(tree, child, None)),
                Some("AlternateContent") => {
                    let choice = tree
                        .child_elements(child)
                        .find(|c| tree.local_name(*c) == Some("Choice"));
                    let fallback = tree
                        .child_elements(child)
                        .any(|c| tree.local_name(c) == Some("Fallback"));
                    let control = choice.and_then(|ch| {
                        tree.child_elements(ch)
                            .find(|c| tree.local_name(*c) == Some("control"))
                    });
                    match (choice, control) {
                        (Some(ch), Some(c)) => {
                            let requires = tree.attribute(ch, "Requires").unwrap_or("x14");
                            out.list.push(SheetControl::read(
                                tree,
                                c,
                                Some((requires.to_string(), fallback)),
                            ));
                        }
                        _ => out.rest.keep(tree, child),
                    }
                }
                _ => out.rest.keep(tree, child),
            }
        }
        out
    }

    /// `<controls>` as written (with the ids of the relationships read, as
    /// what is kept as read: [`crate::tree::RelationshipIds`]), or `None`
    /// without controls.
    pub(crate) fn to_tree(&self) -> Option<Tree> {
        if self.list.is_empty() {
            return None;
        }
        let mut tree = Tree::new();
        tree.set_context(self.context.with([
            ("", SHEET_MAIN_NS),
            ("r", REL_OFC_NS),
            ("mc", MC_NS),
            ("x14", SHEET_MS_MAIN_NS),
            ("xdr", SHEET_DRAWING_NS),
        ]));
        let root = tree.root();
        let controls = element(&mut tree, root, "controls");
        self.rest.set_attributes(&mut tree, controls);
        for c in &self.list {
            match &c.alternate {
                Some((requires, fallback)) => {
                    let alternate = element(&mut tree, controls, "mc:AlternateContent");
                    let choice = element(&mut tree, alternate, "mc:Choice");
                    tree.set_attribute(choice, "Requires", requires);
                    c.build(&mut tree, choice, true);
                    if *fallback {
                        let fallback = element(&mut tree, alternate, "mc:Fallback");
                        c.build(&mut tree, fallback, false);
                    }
                }
                None => c.build(&mut tree, controls, true),
            }
        }
        self.rest.append_children(&mut tree, controls);
        Some(tree)
    }

    /// Adds the relationships of the controls to their parts to those of
    /// the sheet being written (`rels`), writing the parts.
    pub(crate) fn add_relationships<W: std::io::Seek + std::io::Write>(
        &self,
        rels: &mut PartRelationships,
        writer_mng: &mut WriterManager<W>,
    ) -> Result<(), XlsxError> {
        for c in &self.list {
            let (rel_type, path) = match &c.part {
                None => continue,
                Some(ControlPart::Form(props, path)) => (
                    CTRL_PROP_REL,
                    KeptPart::new(path, CTRL_PROP_TYPE, props.to_xml().into_bytes())
                        .write(writer_mng)?,
                ),
                Some(ControlPart::ActiveX(activex)) => (CONTROL_REL, activex.kept().write(writer_mng)?),
            };
            rels.add_read(&c.rel_id, rel_type, &format!("/{path}"), false);
        }
        Ok(())
    }

    /// Gives the control whose relationship read is `id` its part; whether
    /// one has that relationship.
    pub(crate) fn attach(&mut self, id: &str, rel_type: &str, part: KeptPart) -> bool {
        let Some(c) = self.list.iter_mut().find(|c| c.rel_id == id && c.part.is_none()) else {
            return false;
        };
        c.part = Some(if rel_type.ends_with("/ctrlProp") {
            match FormControlProperties::parse(&part.data()) {
                Some(f) => ControlPart::Form(f, part.path().to_string()),
                None => return false,
            }
        } else {
            ControlPart::ActiveX(ActiveXPart(part))
        });
        true
    }

    /// Whether a control's settings refer to the relationship `id` (the
    /// picture shown in place of an `ActiveX` control).
    pub(crate) fn refers_to(&self, id: &str) -> bool {
        self.list.iter().any(|c| {
            c.rel_id == id || c.properties.as_ref().and_then(|p| p.picture.as_deref()) == Some(id)
        })
    }

    /// Moves the anchors with rows or columns inserted or removed, as the
    /// drawing's are.
    pub(crate) fn move_anchors(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        for c in &mut self.list {
            let Some(a) = c.properties.as_mut().and_then(|p| p.anchor.as_mut()) else {
                continue;
            };
            for m in [&mut a.from, &mut a.to] {
                m.col = edit.marker_col(m.col);
                m.row = edit.marker_row(m.row);
            }
        }
    }

    /// Rewrites the formulas of the controls (the cell an `ActiveX` control
    /// is linked to, those of the properties of form controls) with `f`,
    /// which returns the new one, or `None` to leave it as it is.
    pub(crate) fn rewrite_formulas(&mut self, f: &mut dyn FnMut(&str) -> Option<String>) {
        for c in &mut self.list {
            if let Some(p) = &mut c.properties {
                p.rewrite_formulas(f);
            }
            if let Some(ControlPart::Form(form, _)) = &mut c.part {
                form.rewrite_formulas(f);
            }
        }
    }

    /// Rewrites the XML of the `ActiveX` controls' parts.
    pub(crate) fn rewrite_xml(&mut self, rw: &mut dyn crate::helper::rewrite::XmlRewrite) {
        for c in &mut self.list {
            if let Some(ControlPart::ActiveX(part)) = &mut c.part {
                part.0.rewrite_xml(rw);
            }
        }
    }
}
