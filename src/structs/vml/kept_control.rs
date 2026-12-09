//! A shape of the VML drawing of a sheet that is neither the frame of a note
//! nor an embedded object: a form control (a button, a check box, a list...)
//! or an `ActiveX` control, kept as it was read. Excel 2007 and earlier and
//! `LibreOffice` read the controls from there (Excel 2010 and later from the
//! sheet's `controls`, the parts of `xl/ctrlProps` and the drawing, kept as
//! read too), and Excel writes them there on every save.

use std::io::Cursor;

use quick_xml::Writer;

use crate::structs::{
    MediaObject,
    kept_parts::Shift,
    raw::RawRelationships,
};

/// What stands for the `n`-th picture in the XML kept: replaced by the id
/// it is written with.
fn placeholder(n: usize) -> String {
    format!("\u{1}{n}\u{1}")
}

#[derive(Clone, Debug, Default)]
pub struct KeptVmlShape {
    /// The `v:shape` as it was read, declaring the namespaces it uses, with
    /// the ids of its pictures (`o:relid`) replaced by placeholders.
    xml:    String,
    /// Its number (`_x0000_s2049` → 2049).
    spid:   u32,
    /// The pictures it refers to, in the order of the placeholders: what
    /// Excel shows in place of an `ActiveX` control.
    images: Vec<MediaObject>,
}

impl KeptVmlShape {
    /// The shape `xml` (`<v:shape ...>...</v:shape>`, its namespaces
    /// declared) read from a VML drawing whose relationships are `rels`.
    /// `None` for one without a number (`o:spid`, or an `id` that is one).
    #[allow(clippy::items_after_statements)]
    pub(crate) fn new(xml: &str, rels: Option<&RawRelationships>) -> Option<Self> {
        let head = &xml[..xml.find('>').unwrap_or(xml.len())];
        let spid = ["o:spid", "id"]
            .iter()
            .filter_map(|a| attribute(head, a))
            .find_map(|v| v.strip_prefix("_x0000_s").and_then(|n| n.parse().ok()))?;
        let mut out = String::with_capacity(xml.len());
        let mut images = Vec::new();
        const ATTR: &str = "o:relid=\"";
        let mut rest = xml;
        while let Some(i) = rest.find(ATTR) {
            let start = i + ATTR.len();
            out.push_str(&rest[..start]);
            rest = &rest[start..];
            let end = rest.find('"').unwrap_or(rest.len());
            let id = &rest[..end];
            match rels.and_then(|r| r.find_relationship_by_rid(id)) {
                Some(r) => {
                    let mut image = MediaObject::default();
                    image.set_image_name(r.raw_file().file_name());
                    image.set_image_data(r.raw_file().file_data());
                    out.push_str(&placeholder(images.len()));
                    images.push(image);
                }
                None => out.push_str(id),
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        Some(Self {
            xml: out,
            spid,
            images,
        })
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
        let Some(i) = self.xml.find("ObjectType=\"") else {
            return "";
        };
        let rest = &self.xml[i + "ObjectType=\"".len()..];
        &rest[..rest.find('"').unwrap_or(0)]
    }

    /// The type of shape it is of (`#_x0000_t201`).
    pub(crate) fn shape_type(&self) -> Option<&str> {
        let head = &self.xml[..self.xml.find('>').unwrap_or(self.xml.len())];
        attribute(head, "type")
    }

    /// The shape as it is written (the XML of `v:shape`).
    #[must_use]
    pub fn xml(&self) -> &str {
        &self.xml
    }

    pub(crate) fn images(&self) -> &[MediaObject] {
        &self.images
    }

    /// Moves it with the rows and columns inserted or removed (its
    /// `x:Anchor`, of 0-based columns and rows).
    pub(crate) fn move_position(&mut self, shift: &Shift) {
        const OPEN: &str = "<x:Anchor>";
        let Some(i) = self.xml.find(OPEN) else {
            return;
        };
        let start = i + OPEN.len();
        let Some(len) = self.xml[start..].find("</x:Anchor>") else {
            return;
        };
        let text = &self.xml[start..start + len];
        let mut values: Vec<u32> = Vec::with_capacity(8);
        for v in text.split(',') {
            let Ok(v) = v.trim().parse() else {
                return;
            };
            values.push(v);
        }
        if values.len() != 8 {
            return;
        }
        let was = values.clone();
        for (at, col) in [(0, true), (2, false), (4, true), (6, false)] {
            let (root, offset) = if col {
                (shift.root_col, shift.col)
            } else {
                (shift.root_row, shift.row)
            };
            values[at] = shift.marker(values[at], root, offset);
        }
        // Removed: from where they were removed, without the offsets in them.
        for (at, (root, offset)) in [
            (0, (shift.root_col, shift.col)),
            (2, (shift.root_row, shift.row)),
            (4, (shift.root_col, shift.col)),
            (6, (shift.root_row, shift.row)),
        ] {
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
        let new = format!(
            "\n    {}</x:Anchor>",
            values
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        );
        self.xml
            .replace_range(start..start + len + "</x:Anchor>".len(), &new);
    }

    /// Rewrites the formulas of the control (the cell it is linked to, the
    /// range of its list, ...: `x:FmlaLink`, `x:FmlaRange`, `x:FmlaGroup`,
    /// `x:FmlaTxbx`, `x:FmlaPict`) with `f`, which gets a formula and returns
    /// the new one, or `None` to leave it as it is.
    pub(crate) fn rewrite_formulas(&mut self, f: &mut dyn FnMut(&str) -> Option<String>) {
        const NAMES: [&str; 5] = ["FmlaLink", "FmlaRange", "FmlaGroup", "FmlaTxbx", "FmlaPict"];
        let mut out = String::with_capacity(self.xml.len());
        let mut rest = self.xml.as_str();
        let mut changed = false;
        while let Some(i) = rest.find("<x:Fmla") {
            let head = &rest[i + 3..];
            let Some(close) = head.find('>') else {
                break;
            };
            let name = &head[..close];
            let open_end = i + 3 + close + 1;
            out.push_str(&rest[..open_end]);
            rest = &rest[open_end..];
            if !NAMES.contains(&name) {
                continue;
            }
            let end = rest.find('<').unwrap_or(rest.len());
            let text = &rest[..end];
            let formula = quick_xml::escape::unescape(text)
                .map_or_else(|_| text.to_string(), std::borrow::Cow::into_owned);
            match f(formula.trim()) {
                Some(new) => {
                    out.push_str(&quick_xml::escape::escape(new.as_str()));
                    changed = true;
                }
                None => out.push_str(text),
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        if changed {
            self.xml = out;
        }
    }

    /// Writes the shape, adding its pictures to the relationships of the
    /// drawing.
    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rel_list: &mut Vec<(String, String)>,
    ) {
        let mut xml = self.xml.clone();
        for (n, image) in self.images.iter().enumerate() {
            xml = xml.replace(&placeholder(n), &format!("rId{}", image.rid(rel_list)));
        }
        crate::writer::driver::write_text_node_no_escape(writer, xml);
    }
}

/// The value of the attribute `name` in the start tag `head`.
fn attribute<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let mut from = 0;
    while let Some(i) = head[from..].find(&key) {
        let at = from + i;
        if head[..at].ends_with(char::is_whitespace) {
            let rest = &head[at + key.len()..];
            return Some(&rest[..rest.find('"')?]);
        }
        from = at + key.len();
    }
    None
}
