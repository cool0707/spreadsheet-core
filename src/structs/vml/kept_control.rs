//! A shape of the VML drawing of a sheet that is neither the frame of a note
//! nor an embedded object: a form control (a button, a check box, a list...)
//! or an `ActiveX` control, kept as it was read (a [`Tree`]). Excel 2007 and
//! earlier and `LibreOffice` read the controls from there (Excel 2010 and
//! later from the sheet's `controls`, the parts of `xl/ctrlProps` and the
//! drawing, kept as read too), and Excel writes them there on every save.

use std::io::Cursor;

use quick_xml::Writer;

use crate::{
    structs::{
        MediaObject,
        kept_parts::Shift,
        raw::RawRelationships,
    },
    tree::{
        Node,
        ReadOptions,
        Tree,
    },
};

/// The elements of `x:ClientData` that hold a formula: the cell the control
/// is linked to, the range of its list, ...
const FORMULAS: [&str; 5] = [
    "x:FmlaLink",
    "x:FmlaRange",
    "x:FmlaGroup",
    "x:FmlaTxbx",
    "x:FmlaPict",
];

#[derive(Clone, Debug, Default)]
pub struct KeptVmlShape {
    /// The `v:shape` as it was read.
    tree:   Tree,
    /// Its number (`_x0000_s2049` → 2049).
    spid:   u32,
    /// The pictures it refers to (what Excel shows in place of an `ActiveX`
    /// control), each with the element whose `o:relid` names it.
    images: Vec<(Node, MediaObject)>,
}

impl KeptVmlShape {
    /// The shape `xml` (`<v:shape ...>...</v:shape>`) read from a VML drawing
    /// whose root declares `namespaces` (prefix, URI) and whose
    /// relationships are `rels`. `None` for one without a number (`o:spid`,
    /// or an `id` that is one), or that is not XML.
    pub(crate) fn new(
        xml: &str,
        namespaces: &[(String, String)],
        rels: Option<&RawRelationships>,
    ) -> Option<Self> {
        let mut tree = Tree::parse_with(xml.as_bytes(), ReadOptions { lenient_br: true }).ok()?;
        tree.set_context(namespaces.iter().map(|(p, u)| (p.as_str(), u.as_str())));
        let shape = tree.document_element()?;
        let spid = ["o:spid", "id"]
            .iter()
            .filter_map(|a| tree.attribute(shape, a))
            .find_map(|v| v.strip_prefix("_x0000_s").and_then(|n| n.parse().ok()))?;
        let mut images = Vec::new();
        for node in tree.descendants(shape).collect::<Vec<_>>() {
            let Some(id) = tree.attribute(node, "o:relid") else {
                continue;
            };
            if let Some(r) = rels.and_then(|r| r.find_relationship_by_rid(id)) {
                let mut image = MediaObject::default();
                image.set_image_name(r.raw_file().file_name());
                image.set_image_data(r.raw_file().file_data());
                images.push((node, image));
            }
        }
        Some(Self { tree, spid, images })
    }

    fn shape(&self) -> Option<Node> {
        self.tree.document_element()
    }

    /// Its number in the VML drawing (`_x0000_s2049` → 2049), which the
    /// sheet's `controls` and the drawing refer to as well.
    #[must_use]
    pub fn shape_id(&self) -> u32 {
        self.spid
    }

    /// The kind of control (`ObjectType` of its `x:ClientData`: `Button`,
    /// `Checkbox`, `Drop`, `Pict` for an `ActiveX` control...).
    #[must_use]
    pub fn object_type(&self) -> &str {
        self.shape()
            .and_then(|shape| self.tree.find(shape, "x:ClientData"))
            .and_then(|data| self.tree.attribute(data, "ObjectType"))
            .unwrap_or("")
    }

    /// The type of shape it is of (`#_x0000_t201`).
    pub(crate) fn shape_type(&self) -> Option<&str> {
        self.tree.attribute(self.shape()?, "type")
    }

    /// The shape as it is written (the XML of `v:shape`, declaring the
    /// namespaces it uses; the ids of its pictures as they were read).
    #[must_use]
    pub fn xml(&self) -> String {
        self.tree.to_xml()
    }

    /// The shape as it was read, to read more of it.
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The shape, to change it. Its number, its `x:Anchor` and the ids of
    /// its pictures are the model's.
    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    pub(crate) fn images(&self) -> impl Iterator<Item = &MediaObject> {
        self.images.iter().map(|i| &i.1)
    }

    /// Where the control is: its `x:Anchor`, of 0-based columns and rows and
    /// the offsets in them (left column, offset, top row, offset, right
    /// column, offset, bottom row, offset).
    #[must_use]
    pub fn anchor(&self) -> Option<[u32; 8]> {
        let node = self.tree.find(self.shape()?, "x:Anchor")?;
        let text = self.tree.text(node);
        let mut values = [0u32; 8];
        let mut count = 0;
        for v in text.split(',') {
            *values.get_mut(count)? = v.trim().parse().ok()?;
            count += 1;
        }
        (count == 8).then_some(values)
    }

    /// Moves it with the rows and columns inserted or removed (its
    /// `x:Anchor`).
    pub(crate) fn move_position(&mut self, shift: &Shift) {
        let Some(was) = self.anchor() else {
            return;
        };
        let mut values = was;
        let lines = [
            (0, shift.root_col, shift.col),
            (2, shift.root_row, shift.row),
            (4, shift.root_col, shift.col),
            (6, shift.root_row, shift.row),
        ];
        for (at, root, offset) in lines {
            values[at] = shift.marker(was[at], root, offset);
            // Removed: from where they were removed, without the offset in
            // them.
            if shift.remove
                && offset > 0
                && root > 0
                && was[at] + 1 >= root
                && was[at] + 1 < root + offset
            {
                values[at + 1] = 0;
            }
        }
        if values == was {
            return;
        }
        let text = values.map(|v| v.to_string()).join(", ");
        if let Some(node) = self.shape().and_then(|s| self.tree.find(s, "x:Anchor")) {
            self.tree.set_text(node, format!("\n    {text}"));
        }
    }

    /// Rewrites the formulas of the control (the cell it is linked to, the
    /// range of its list, ...: `x:FmlaLink`, `x:FmlaRange`, `x:FmlaGroup`,
    /// `x:FmlaTxbx`, `x:FmlaPict`) with `f`, which gets a formula and returns
    /// the new one, or `None` to leave it as it is.
    pub(crate) fn rewrite_formulas(&mut self, f: &mut dyn FnMut(&str) -> Option<String>) {
        let Some(shape) = self.shape() else { return };
        for name in FORMULAS {
            for node in self.tree.find_all(shape, name) {
                let formula = self.tree.text(node);
                if let Some(new) = f(formula.trim()) {
                    self.tree.set_text(node, new);
                }
            }
        }
    }

    /// The formulas of the control: (element as written, formula).
    #[must_use]
    pub fn formulas(&self) -> Vec<(&'static str, String)> {
        let Some(shape) = self.shape() else {
            return Vec::new();
        };
        FORMULAS
            .iter()
            .flat_map(|name| {
                self.tree
                    .find_all(shape, name)
                    .into_iter()
                    .map(|node| (*name, self.tree.text(node).trim().to_string()))
            })
            .collect()
    }

    /// Writes the shape, adding its pictures to the relationships of the
    /// drawing.
    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rel_list: &mut Vec<(String, String)>,
    ) {
        if self.images.is_empty() {
            crate::tree::write_tree(&self.tree, writer);
            return;
        }
        let mut tree = self.tree.clone();
        for (node, image) in &self.images {
            tree.set_attribute(*node, "o:relid", format!("rId{}", image.rid(rel_list)));
        }
        crate::tree::write_tree(&tree, writer);
    }
}
