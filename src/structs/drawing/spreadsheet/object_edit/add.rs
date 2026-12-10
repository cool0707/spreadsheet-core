//! Objects put on a drawing as Excel 2021 puts them (挿入 > 図形, 画像,
//! グラフ), and duplicated as its 複製 duplicates them. See
//! [`WorksheetDrawing::add_object`] and [`WorksheetDrawing::duplicate_object`].

use std::collections::{
    HashMap,
    HashSet,
};

use quick_xml::escape::escape;

use super::{
    AnchorEdit,
    EditError,
    GroupShape,
    Model,
    NonVisualDrawingProperties,
    Obj,
    ObjectEdit,
    ObjectPlace,
    Slot,
    Which,
    WorksheetDrawing,
    box_of,
    content_obj,
    emu,
    item_obj,
    marker_at,
    one_obj,
    two_obj,
};
use crate::{
    drawingml::sizes::Sizes,
    helper::const_str::{
        DRAWINGML_MAIN_NS,
        SHEET_DRAWING_NS,
    },
    structs::{
        Image,
        drawing::spreadsheet::{
            DrawingAnchor,
            GroupItem,
            KeptAnchor,
            Place,
        },
        kept_parts::KeptPart,
        raw::{
            RawFile,
            RawRelationship,
            RawRelationships,
        },
    },
    tree::{
        Context,
        Node,
        Tree,
    },
};

const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const CHART_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const CHART_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// The size of a chart put without one (px): Excel's.
pub const CHART_SIZE: (f64, f64) = (480.0, 288.0);

/// The size of a shape of `kind` put without one (px), as Excel 2021 puts
/// it with a click: most in a square of 96, some as they are drawn best (a
/// triangle wider, an arrow long), a text box wide and low.
#[must_use]
pub fn shape_size(kind: &str) -> (f64, f64) {
    match kind {
        "textBox" => (144.0, 36.0),
        "triangle" => (111.36, 96.0),
        "rightArrow" | "leftArrow" => (102.72, 50.88),
        "upArrow" | "downArrow" => (50.88, 102.72),
        _ => (96.0, 96.0),
    }
}

/// A picture's format (its extension and content type) and size in pixels
/// of 96 dpi, from its first bytes: as Excel sizes a picture, by the
/// resolution it has (PNG's pHYs, JPEG's JFIF, BMP's; 96 dpi where it has
/// none, and for GIF). `None` for what Excel does not take as a picture of
/// its own (PNG, JPEG, GIF, BMP).
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn picture_info(data: &[u8]) -> Option<(&'static str, &'static str, (f64, f64))> {
    const INCH_M: f64 = 0.0254;
    let be16 = |i: usize| {
        Some(f64::from(u16::from_be_bytes([
            *data.get(i)?,
            *data.get(i + 1)?,
        ])))
    };
    let le16 = |i: usize| {
        Some(f64::from(u16::from_le_bytes([
            *data.get(i)?,
            *data.get(i + 1)?,
        ])))
    };
    let be32 = |i: usize| {
        Some(f64::from(u32::from_be_bytes(
            data.get(i..i + 4)?.try_into().ok()?,
        )))
    };
    let le32 = |i: usize| {
        Some(f64::from(
            i32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?).unsigned_abs(),
        ))
    };
    // Pixels of `dpi` (none or 0: 96) as pixels of 96 dpi.
    let at = |px: f64, dpi: Option<f64>| match dpi {
        Some(d) if d > 0.0 => px * 96.0 / d,
        _ => px,
    };
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let (w, h) = (be32(16)?, be32(20)?);
        // pHYs (pixels a metre) comes before the image data.
        let mut i = 8;
        let mut dpi = (None, None);
        while let (Some(len), Some(kind)) = (be32(i), data.get(i + 4..i + 8)) {
            match kind {
                b"pHYs" => {
                    if data.get(i + 16) == Some(&1) {
                        dpi = (
                            be32(i + 8).map(|x| x * INCH_M),
                            be32(i + 12).map(|y| y * INCH_M),
                        );
                    }
                    break;
                }
                b"IDAT" | b"IEND" => break,
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                _ => i += 12 + len as usize,
            }
        }
        return Some(("png", "image/png", (at(w, dpi.0), at(h, dpi.1))));
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return Some(("gif", "image/gif", (le16(6)?, le16(8)?)));
    }
    if data.starts_with(b"BM") && data.len() > 26 {
        let (w, h) = (le32(18)?, le32(22)?);
        // (BITMAPINFOHEADER and later; the core header of 12 bytes has no
        // resolution.)
        let (x, y) = if le32(14)? >= 40.0 {
            (le32(38).map(|x| x * INCH_M), le32(42).map(|y| y * INCH_M))
        } else {
            (None, None)
        };
        return Some(("bmp", "image/bmp", (at(w, x), at(h, y))));
    }
    if data.starts_with(&[0xFF, 0xD8]) {
        let mut dpi = (None, None);
        // The frame's header (SOFn) has the size; JFIF's (APP0), before it,
        // the resolution.
        let mut i = 2;
        while i + 9 < data.len() {
            if data[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = data[i + 1];
            if m == 0xFF {
                i += 1;
                continue;
            }
            if matches!(m, 0xD8 | 0x01 | 0xD0..=0xD7) {
                i += 2;
                continue;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let len = be16(i + 2)? as usize;
            if m == 0xE0 && data.get(i + 4..i + 9) == Some(b"JFIF\0") {
                // Units: 1 dots an inch, 2 a centimetre (0: only the aspect).
                let k = match data.get(i + 11) {
                    Some(1) => Some(1.0),
                    Some(2) => Some(2.54),
                    _ => None,
                };
                if let Some(k) = k {
                    dpi = (be16(i + 12).map(|x| x * k), be16(i + 14).map(|y| y * k));
                }
            }
            if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                let (w, h) = (be16(i + 7)?, be16(i + 5)?);
                return Some(("jpeg", "image/jpeg", (at(w, dpi.0), at(h, dpi.1))));
            }
            i += 2 + len;
        }
        return None;
    }
    None
}

/// The name of an object put on a drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectName {
    /// This one.
    Given(String),
    /// This one followed by the object's number (its id less 1), as Excel
    /// names a new object (`正方形/長方形 1`).
    Numbered(String),
}

/// What is put on a drawing.
#[derive(Clone, Debug, PartialEq)]
pub enum NewObject {
    /// A shape: `kind` one of the preset geometries (`rect`, `ellipse`, …),
    /// `textBox` (a rectangle that is a text box), `line` or `arrow` (a
    /// straight connector, with an arrowhead at its end); saying `text`.
    /// `flip`: a line drawn right to left, bottom to top.
    Shape {
        kind: String,
        text: String,
        flip: (bool, bool),
    },
    /// A picture (PNG, JPEG, GIF, BMP), saved as `xl/media/{media}` (a name
    /// no other picture of the workbook has: see
    /// [`crate::Spreadsheet::free_media_name`]).
    Picture { data: Vec<u8>, media: String },
    /// The frame of a chart whose part (`xl/charts/chart1.xml`) is `xml`.
    Chart { xml: Vec<u8> },
}

/// An object put on a drawing: where, named so, and with the id `id` when no
/// object has it (else the smallest from 2 that none has, as Excel 2021
/// numbers the objects it adds).
#[derive(Clone, Debug, PartialEq)]
pub struct AddObject {
    pub object: NewObject,
    /// Where (`None`: at the top left of the sheet, of its own size).
    pub place:  Option<ObjectPlace>,
    pub name:   ObjectName,
    pub id:     Option<u32>,
}

/// Why an object was not put on a drawing, or duplicated (nothing is changed
/// then).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AddError {
    /// The picture is not one of the formats Excel takes (PNG, JPEG, GIF,
    /// BMP).
    PictureFormat,
    /// Its size cannot be read.
    PictureSize,
    /// The name of a new chart is empty, or another object's.
    NameTaken,
    /// The object to duplicate is not there.
    NotFound,
    /// A control, a chart, a `SmartArt` diagram or one in an
    /// `mc:AlternateContent`: not duplicated.
    NotCopied,
    /// Placing it failed.
    Place(EditError),
    /// What it is made of cannot be read.
    Xml,
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PictureFormat => f.write_str("not a picture of PNG, JPEG, GIF or BMP"),
            Self::PictureSize => f.write_str("cannot read the size of the picture"),
            Self::NameTaken => f.write_str("the name is empty or another object's"),
            Self::NotFound => f.write_str("no such object"),
            Self::NotCopied => {
                f.write_str("a control, a chart, SmartArt or the like is not duplicated")
            }
            Self::Place(e) => write!(f, "cannot place it: {e}"),
            Self::Xml => f.write_str("cannot read what it is made of"),
        }
    }
}

impl std::error::Error for AddError {}

/// What an object of a copy is, for the name Excel gives it.
#[derive(Clone, Copy, Debug)]
pub struct CopyOf<'a> {
    /// Its element (`sp`, `cxnSp`, `grpSp`, `pic`, `graphicFrame`).
    pub element:  &'a str,
    /// The preset geometry of a shape (`rect`…; empty: none).
    pub preset:   &'a str,
    /// A text box.
    pub text_box: bool,
    /// The id and name of the object copied.
    pub id:       u32,
    pub name:     &'a str,
}

/// A marker of an anchor at a point of the sheet.
fn marker_xml(tag: &str, sizes: &Sizes, px: f64, py: f64) -> String {
    let (col, dx, row, dy) = marker_at(sizes, px, py);
    format!(
        "<xdr:{tag}><xdr:col>{col}</xdr:col><xdr:colOff>{dx}</xdr:colOff><xdr:row>{row}</xdr:\
         row><xdr:rowOff>{dy}</xdr:rowOff></xdr:{tag}>"
    )
}

/// The paragraphs of a text, one a line, as Excel writes those typed into a
/// shape.
fn paragraphs(text: &str, algn: &str) -> String {
    let end_rpr = "<a:endParaRPr kumimoji=\"1\" lang=\"ja-JP\" altLang=\"en-US\" sz=\"1100\"/>";
    let rpr = "<a:rPr kumimoji=\"1\" lang=\"ja-JP\" altLang=\"en-US\" sz=\"1100\"/>";
    let ppr = format!("<a:pPr algn=\"{algn}\"/>");
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.split('\n')
        .map(|line| {
            if line.is_empty() {
                format!("<a:p>{ppr}{end_rpr}</a:p>")
            } else {
                format!(
                    "<a:p>{ppr}<a:r>{rpr}<a:t>{}</a:t></a:r></a:p>",
                    escape(line)
                )
            }
        })
        .collect()
}

/// The tree of an anchor written here (its prefixes those of the root of
/// the drawing the crate writes).
fn anchor_tree(xml: &str) -> Result<Tree, AddError> {
    let mut tree = Tree::parse(xml.as_bytes()).map_err(|_| AddError::Xml)?;
    tree.set_context(Context::new([
        ("xdr", SHEET_DRAWING_NS),
        ("a", DRAWINGML_MAIN_NS),
    ]));
    Ok(tree)
}

/// The ids of the objects of a group (its own, and its objects').
fn group_ids(g: &GroupShape, out: &mut HashSet<u32>) {
    out.insert(
        g.non_visual_group_shape_properties()
            .non_visual_drawing_properties()
            .id(),
    );
    for item in g.items() {
        match item {
            GroupItem::Group(inner) => group_ids(inner, out),
            GroupItem::Other(tree) => tree_ids(tree, out),
            _ => out.extend(
                item.non_visual_drawing_properties()
                    .map(NonVisualDrawingProperties::id),
            ),
        }
    }
}

fn tree_ids(tree: &Tree, out: &mut HashSet<u32>) {
    out.extend(
        tree.descendants(tree.root())
            .filter(|&n| tree.local_name(n) == Some("cNvPr"))
            .filter_map(|n| tree.attribute(n, "id")?.parse::<u32>().ok()),
    );
}

/// The ids of an object and those it holds, and its connectors' joins, given
/// new ones.
struct Renumber<'a> {
    fresh:  Vec<u32>,
    next:   usize,
    map:    HashMap<u32, u32>,
    rename: Option<&'a str>,
    base:   &'a dyn Fn(&CopyOf<'_>) -> Option<String>,
}

impl Renumber<'_> {
    /// The id and name of the next object of the copy.
    fn next(&mut self, of: &CopyOf<'_>) -> (u32, String) {
        let id = self.fresh.get(self.next).copied().unwrap_or(of.id);
        let first = self.next == 0;
        self.next += 1;
        self.map.insert(of.id, id);
        if let (true, Some(r)) = (first, self.rename) {
            return (id, r.to_string());
        }
        match (self.base)(of) {
            Some(b) => (id, format!("{b} {}", id.saturating_sub(1))),
            None => (id, of.name.to_string()),
        }
    }

    fn nv(
        &mut self,
        nv: &mut NonVisualDrawingProperties,
        element: &str,
        preset: &str,
        text_box: bool,
    ) {
        let name = nv.name().to_string();
        let (id, new_name) = self.next(&CopyOf {
            element,
            preset,
            text_box,
            id: nv.id(),
            name: &name,
        });
        nv.set_id(id);
        if new_name != name {
            nv.set_name(new_name);
        }
    }

    fn obj(&mut self, obj: Obj<'_>) {
        match obj {
            Obj::Shape(sp) => {
                let preset = sp.shape_properties().geometry().geometry().to_string();
                let text_box = sp.non_visual_shape_properties().is_text_box();
                self.nv(
                    sp.non_visual_shape_properties_mut()
                        .non_visual_drawing_properties_mut(),
                    "sp",
                    &preset,
                    text_box,
                );
            }
            Obj::Connector(c) => {
                let preset = c.shape_properties().geometry().geometry().to_string();
                self.nv(
                    c.non_visual_connection_shape_properties_mut()
                        .non_visual_drawing_properties_mut(),
                    "cxnSp",
                    &preset,
                    false,
                );
            }
            Obj::Picture(p) => {
                self.nv(
                    p.non_visual_picture_properties_mut()
                        .non_visual_drawing_properties_mut(),
                    "pic",
                    "",
                    false,
                );
            }
            Obj::Frame(f) => {
                self.nv(
                    f.non_visual_graphic_frame_properties_mut()
                        .non_visual_drawing_properties_mut(),
                    "graphicFrame",
                    "",
                    false,
                );
            }
            Obj::Group(g) => {
                self.nv(
                    g.non_visual_group_shape_properties_mut()
                        .non_visual_drawing_properties_mut(),
                    "grpSp",
                    "",
                    false,
                );
                for item in g.items_mut() {
                    match item {
                        GroupItem::Other(tree) => self.tree(tree, tree.root()),
                        _ => {
                            if let Some(o) = item_obj(item) {
                                self.obj(o);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The objects of a tree as read under `top`.
    fn tree(&mut self, tree: &mut Tree, top: Node) {
        let prs: Vec<Node> = tree
            .descendants(top)
            .filter(|&n| tree.local_name(n) == Some("cNvPr"))
            .collect();
        for pr in prs {
            let holder = tree.parent(pr).and_then(|nv| tree.parent(nv));
            let element = holder
                .and_then(|h| tree.local_name(h))
                .unwrap_or("sp")
                .to_string();
            let preset = holder
                .and_then(|h| {
                    tree.descendants(h)
                        .find(|&n| tree.local_name(n) == Some("prstGeom"))
                })
                .and_then(|g| tree.attribute(g, "prst"))
                .unwrap_or("")
                .to_string();
            let text_box = holder
                .and_then(|h| {
                    tree.descendants(h)
                        .find(|&n| tree.local_name(n) == Some("cNvSpPr"))
                })
                .and_then(|c| tree.attribute(c, "txBox"))
                .is_some_and(|v| v == "1" || v == "true");
            let old_id = tree
                .attribute(pr, "id")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            let name = tree.attribute(pr, "name").unwrap_or("").to_string();
            let (id, new_name) = self.next(&CopyOf {
                element: &element,
                preset: &preset,
                text_box,
                id: old_id,
                name: &name,
            });
            tree.set_attribute(pr, "id", id.to_string());
            if new_name != name {
                tree.set_attribute(pr, "name", new_name);
            }
        }
    }

    /// The connectors joined to objects of the copy joined to their copies.
    fn joins(&self, obj: Obj<'_>) {
        match obj {
            Obj::Connector(c) => {
                let d = c
                    .non_visual_connection_shape_properties_mut()
                    .non_visual_connector_shape_drawing_properties_mut();
                if let Some(new) = d.start_connection().and_then(|s| self.map.get(&s.id())) {
                    let mut s = d.start_connection().cloned().unwrap_or_default();
                    s.set_id(*new);
                    d.set_start_connection(s);
                }
                if let Some(new) = d.end_connection().and_then(|s| self.map.get(&s.id())) {
                    let mut s = d.end_connection().cloned().unwrap_or_default();
                    s.set_id(*new);
                    d.set_end_connection(s);
                }
            }
            Obj::Group(g) => {
                for item in g.items_mut() {
                    match item {
                        GroupItem::Other(tree) => self.tree_joins(tree, tree.root()),
                        _ => {
                            if let Some(o) = item_obj(item) {
                                self.joins(o);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn tree_joins(&self, tree: &mut Tree, top: Node) {
        let joins: Vec<Node> = tree
            .descendants(top)
            .filter(|&n| matches!(tree.local_name(n), Some("stCxn" | "endCxn")))
            .collect();
        for j in joins {
            if let Some(new) = tree
                .attribute(j, "id")
                .and_then(|v| v.parse::<u32>().ok())
                .and_then(|v| self.map.get(&v))
            {
                tree.set_attribute(j, "id", new.to_string());
            }
        }
    }
}

/// Whether an object (a group's objects too) is or holds a frame (a chart,
/// a `SmartArt` diagram…).
fn holds_frame(obj: &mut Obj<'_>) -> bool {
    match obj {
        Obj::Frame(_) => true,
        Obj::Group(g) => g.items_mut().iter_mut().any(|item| match item {
            GroupItem::Other(tree) => tree
                .descendants(tree.root())
                .any(|n| tree.local_name(n) == Some("graphicFrame")),
            _ => item_obj(item).is_some_and(|mut o| holds_frame(&mut o)),
        }),
        _ => false,
    }
}

/// Whether the object of an anchor is the frame of a chart the model keeps
/// as read (one written so, or of the newer kinds: `cx:chart`).
fn frames_chart(c: &super::super::AnchorContent) -> bool {
    c.other.as_deref().is_some_and(|tree| {
        tree.descendants(tree.root()).any(|n| {
            tree.local_name(n) == Some("chart")
                && tree.parent(n).and_then(|p| tree.local_name(p)) == Some("graphicData")
        })
    })
}

impl WorksheetDrawing {
    /// The ids of the objects of the drawing (and of those in groups).
    #[must_use]
    pub fn object_ids(&self) -> HashSet<u32> {
        let mut out = HashSet::new();
        for slot in self.slots() {
            match self.slot_group(slot) {
                Some(g) => group_ids(g, &mut out),
                None => out.extend(self.id_name(slot).map(|n| n.0)),
            }
        }
        out
    }

    /// The charts of the drawing (the frames of a `c:chart`, or of a
    /// chart of the newer kinds): their ids and names, in the order they are
    /// drawn.
    #[must_use]
    pub fn chart_frames(&self) -> Vec<(u32, String)> {
        self.slots()
            .into_iter()
            .filter(|&s| match s {
                Slot::Chart(_) => true,
                Slot::Two(i) => {
                    let a = &self.two_cell_anchor_collection()[i];
                    frames_chart(&a.content)
                        || (a.graphic_frame().is_some()
                            && a.kept().and_then(KeptAnchor::chart_part).is_some())
                }
                Slot::One(i) => frames_chart(&self.one_cell_anchor_collection()[i].content),
                Slot::Absolute(i) => frames_chart(&self.absolute_anchor_collection()[i].content),
                Slot::Alternate(i) => self.alternate_content_collection()[i]
                    .first()
                    .is_some_and(|a| frames_chart(a.content())),
                Slot::Image(_) => false,
            })
            .filter_map(|s| self.id_name(s))
            .collect()
    }

    /// The part of the chart `id` (its XML as it will be written), of a
    /// chart read or put with [`Self::add_object`].
    #[must_use]
    pub fn chart_xml(&self, id: u32) -> Option<String> {
        let kept = self.slot_kept(self.slot_of(id)?)?;
        Some(kept.chart_part()?.text())
    }

    /// The part of the chart `id` replaced by `xml` (the relationships of
    /// the part, its style and colors, stay). The chart is then kept as
    /// written, the model's no longer: moved, sized, ordered, renamed,
    /// hidden, its properties set and deleted only.
    ///
    /// # Errors
    ///
    /// When there is no such chart, or the chart of the model was changed
    /// (not only its place and properties: [`Self::edit_object`]).
    pub fn set_chart_xml(&mut self, id: u32, xml: Vec<u8>) -> Result<(), EditError> {
        match self.slot_of(id).ok_or(EditError::NotFound)? {
            Slot::Chart(i) => {
                // (Its part as read written, the chart of the model no
                // longer: an anchor of a frame.)
                let mut anchor = self.chart_collection()[i]
                    .clone()
                    .into_kept_frame()
                    .ok_or(EditError::Chart)?;
                anchor
                    .kept_mut()
                    .and_then(KeptAnchor::chart_part_mut)
                    .ok_or(EditError::NotFound)?
                    .set_data(xml);
                let place = anchor.place;
                self.chart_collection_mut().remove(i);
                self.add_shape_anchor(DrawingAnchor::Two(anchor), place);
                Ok(())
            }
            slot => {
                self.slot_kept_mut(slot)
                    .and_then(KeptAnchor::chart_part_mut)
                    .ok_or(EditError::NotFound)?
                    .set_data(xml);
                Ok(())
            }
        }
    }

    /// The anchor as read an object keeps (with the parts it refers to).
    fn slot_kept(&self, slot: Slot) -> Option<&KeptAnchor> {
        match slot {
            // (While its part is written as read.)
            Slot::Chart(i) => self.chart_collection()[i].kept_part(),
            Slot::Image(_) => None,
            Slot::Two(i) => self.two_cell_anchor_collection()[i].kept(),
            Slot::One(i) => self.one_cell_anchor_collection()[i].kept(),
            Slot::Absolute(i) => self.absolute_anchor_collection()[i].kept(),
            Slot::Alternate(i) => self.alternate_content_collection()[i].kept(),
        }
    }

    fn slot_kept_mut(&mut self, slot: Slot) -> Option<&mut KeptAnchor> {
        match slot {
            Slot::Chart(i) => self.chart_collection_mut()[i]
                .two_cell_anchor_mut()
                .kept_mut(),
            Slot::Image(_) => None,
            Slot::Two(i) => self.two_cell_anchor_collection_mut()[i].kept_mut(),
            Slot::One(i) => self.one_cell_anchor_collection_mut()[i].kept_mut(),
            Slot::Absolute(i) => self.absolute_anchor_collection_mut()[i].kept_mut(),
            Slot::Alternate(i) => self.alternate_content_collection_mut()[i].kept_mut(),
        }
    }

    /// The object of the drawing (not of a group) whose id is `id`.
    fn slot_of(&self, id: u32) -> Option<Slot> {
        self.slots()
            .into_iter()
            .find(|&s| self.id_name(s).is_some_and(|n| n.0 == id))
    }

    /// The names of the parts the anchors as read refer to.
    pub(crate) fn each_kept_path(&self, f: &mut dyn FnMut(&str)) {
        for kept in self.to_write().into_iter().filter_map(|w| w.kept()) {
            kept.each_part_path(f);
        }
    }

    /// The `n` smallest ids from 2 that no object of the drawing has.
    fn free_ids(&self, n: usize) -> Vec<u32> {
        let taken = self.object_ids();
        (2..).filter(|i| !taken.contains(i)).take(n).collect()
    }

    /// The place a new object gets: over all the others.
    fn top_place(&mut self) -> Place {
        self.number_places();
        Place(u32::try_from(self.slots().len()).ok())
    }

    /// An object put on the drawing as Excel 2021 puts it (see
    /// [`AddObject`]), over the others; its id is returned. A shape and a
    /// chart are placed in an anchor of two cells, a picture in one of two
    /// cells that moves with its cells and is not sized with them; a shape
    /// or picture without a size of the place is of its own size.
    ///
    /// # Errors
    ///
    /// When the picture is not one Excel takes, a new chart's name is
    /// taken, or what is written cannot be read: nothing is changed then.
    pub fn add_object(&mut self, sizes: &Sizes, add: &AddObject) -> Result<u32, AddError> {
        let own = match &add.object {
            NewObject::Shape { kind, .. } => shape_size(kind),
            NewObject::Picture { data, .. } => {
                let (.., own) = picture_info(data).ok_or(AddError::PictureFormat)?;
                if own.0 <= 0.0 || own.1 <= 0.0 {
                    return Err(AddError::PictureSize);
                }
                own
            }
            NewObject::Chart { .. } => CHART_SIZE,
        };
        let place = add.place.clone().unwrap_or(ObjectPlace::At {
            col:    0,
            row:    0,
            dx:     0.0,
            dy:     0.0,
            width:  None,
            height: None,
        });
        let (x0, y0, x1, y1) = box_of(sizes, &place, own);
        let taken = self.object_ids();
        let id = add
            .id
            .filter(|i| !taken.contains(i))
            .unwrap_or_else(|| (2..=u32::MAX).find(|i| !taken.contains(i)).unwrap_or(2));
        let name = match &add.name {
            ObjectName::Given(n) => n.clone(),
            ObjectName::Numbered(base) => format!("{base} {}", id.saturating_sub(1)),
        };
        if matches!(add.object, NewObject::Chart { .. }) {
            let named = self
                .slots()
                .into_iter()
                .any(|s| self.id_name(s).is_some_and(|n| n.1 == name));
            if name.trim().is_empty() || named {
                return Err(AddError::NameTaken);
            }
        }
        let markers = format!(
            "{}{}",
            marker_xml("from", sizes, x0, y0),
            marker_xml("to", sizes, x1, y1)
        );
        let xfrm = |flips: &str| {
            format!(
                "<a:xfrm{flips}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
                emu(x0),
                emu(y0),
                emu(x1 - x0),
                emu(y1 - y0)
            )
        };
        let name = escape(name.as_str()).into_owned();
        let at = self.top_place();
        match &add.object {
            NewObject::Shape { kind, text, flip } => {
                let object = match kind.as_str() {
                    "line" | "arrow" => {
                        let (prst, ln) = if kind == "arrow" {
                            (
                                "straightConnector1",
                                "<a:ln><a:tailEnd type=\"triangle\"/></a:ln>",
                            )
                        } else {
                            ("line", "")
                        };
                        let flips = format!(
                            "{}{}",
                            if flip.0 { " flipH=\"1\"" } else { "" },
                            if flip.1 { " flipV=\"1\"" } else { "" }
                        );
                        format!(
                            "<xdr:cxnSp macro=\"\"><xdr:nvCxnSpPr><xdr:cNvPr id=\"{id}\" \
                             name=\"{name}\"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr>{}<a:\
                             prstGeom prst=\"{prst}\"><a:avLst/></a:prstGeom>{ln}</xdr:spPr><xdr:\
                             style><a:lnRef idx=\"1\"><a:schemeClr \
                             val=\"accent1\"/></a:lnRef><a:fillRef idx=\"0\"><a:schemeClr \
                             val=\"accent1\"/></a:fillRef><a:effectRef idx=\"0\"><a:schemeClr \
                             val=\"accent1\"/></a:effectRef><a:fontRef idx=\"minor\"><a:schemeClr \
                             val=\"tx1\"/></a:fontRef></xdr:style></xdr:cxnSp>",
                            xfrm(&flips)
                        )
                    }
                    "textBox" => format!(
                        "<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" \
                         name=\"{name}\"/><xdr:cNvSpPr \
                         txBox=\"1\"/></xdr:nvSpPr><xdr:spPr>{}<a:prstGeom \
                         prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr \
                         val=\"lt1\"/></a:solidFill><a:ln w=\"9525\" \
                         cmpd=\"sng\"><a:solidFill><a:schemeClr val=\"lt1\"><a:shade \
                         val=\"50000\"/></a:schemeClr></a:solidFill></a:ln></xdr:spPr><xdr:\
                         style><a:lnRef idx=\"0\"><a:scrgbClr r=\"0\" g=\"0\" \
                         b=\"0\"/></a:lnRef><a:fillRef idx=\"0\"><a:scrgbClr r=\"0\" g=\"0\" \
                         b=\"0\"/></a:fillRef><a:effectRef idx=\"0\"><a:scrgbClr r=\"0\" g=\"0\" \
                         b=\"0\"/></a:effectRef><a:fontRef idx=\"minor\"><a:schemeClr \
                         val=\"dk1\"/></a:fontRef></xdr:style><xdr:txBody><a:bodyPr \
                         vertOverflow=\"clip\" horzOverflow=\"clip\" wrap=\"square\" rtlCol=\"0\" \
                         anchor=\"t\"/><a:lstStyle/>{}</xdr:txBody></xdr:sp>",
                        xfrm(""),
                        paragraphs(text, "l")
                    ),
                    prst => format!(
                        "<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" \
                         name=\"{name}\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr>{}<a:prstGeom \
                         prst=\"{}\"><a:avLst/></a:prstGeom></xdr:spPr><xdr:style><a:lnRef \
                         idx=\"2\"><a:schemeClr val=\"accent1\"><a:shade \
                         val=\"15000\"/></a:schemeClr></a:lnRef><a:fillRef idx=\"1\"><a:schemeClr \
                         val=\"accent1\"/></a:fillRef><a:effectRef idx=\"0\"><a:schemeClr \
                         val=\"accent1\"/></a:effectRef><a:fontRef idx=\"minor\"><a:schemeClr \
                         val=\"lt1\"/></a:fontRef></xdr:style><xdr:txBody><a:bodyPr \
                         vertOverflow=\"clip\" horzOverflow=\"clip\" rtlCol=\"0\" \
                         anchor=\"ctr\"/><a:lstStyle/>{}</xdr:txBody></xdr:sp>",
                        xfrm(""),
                        escape(prst),
                        paragraphs(text, "ctr")
                    ),
                };
                let xml = format!(
                    "<xdr:twoCellAnchor>{markers}{object}<xdr:clientData/></xdr:twoCellAnchor>"
                );
                let kept = KeptAnchor::made(anchor_tree(&xml)?);
                let Ok(DrawingAnchor::Two(mut anchor)) = kept.into_model_shape(None) else {
                    return Err(AddError::Xml);
                };
                anchor.place = at;
                self.add_two_cell_anchor_collection(anchor);
            }
            NewObject::Picture { data, media } => {
                let xml = format!(
                    "<xdr:twoCellAnchor \
                     editAs=\"oneCell\">{markers}<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{id}\" \
                     name=\"{name}\"/><xdr:cNvPicPr><a:picLocks \
                     noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip \
                     xmlns:r=\"{REL_NS}\" \
                     r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:\
                     spPr>{}<a:prstGeom \
                     prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></\
                     xdr:twoCellAnchor>",
                    xfrm("")
                );
                let mut file = RawFile::default();
                file.set_file_target(format!("xl/media/{media}"));
                file.set_file_data(data);
                let mut rel = RawRelationship::default();
                rel.set_id("rId1");
                rel.set_type(IMAGE_REL);
                rel.set_target(format!("../media/{media}"));
                rel.set_raw_file(file);
                let mut rels = RawRelationships::default();
                rels.add_relationship_list(rel);
                let kept = KeptAnchor::made(anchor_tree(&xml)?);
                let Ok(DrawingAnchor::Two(mut anchor)) = kept.into_model_shape(Some(&rels)) else {
                    return Err(AddError::Xml);
                };
                // (Written by the model, with the relationship of its picture.)
                anchor.forget_kept();
                anchor.place = at;
                let mut image = Image::default();
                image.set_two_cell_anchor(anchor);
                self.add_image(image);
            }
            NewObject::Chart { xml: part } => {
                let xml = format!(
                    "<xdr:twoCellAnchor>{markers}<xdr:graphicFrame \
                     macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" \
                     name=\"{name}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:\
                     off x=\"0\" y=\"0\"/><a:ext cx=\"0\" \
                     cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{C_NS}\"><c:chart \
                     xmlns:c=\"{C_NS}\" xmlns:r=\"{REL_NS}\" \
                     r:id=\"rId1\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:\
                     clientData/></xdr:twoCellAnchor>"
                );
                let tree = anchor_tree(&xml)?;
                let chart = tree
                    .descendants(tree.root())
                    .find(|&n| tree.local_name(n) == Some("chart"))
                    .ok_or(AddError::Xml)?;
                let part = KeptPart::new("xl/charts/chart1.xml", CHART_TYPE, part.clone());
                let kept = KeptAnchor::made_with_part(tree, chart, "r:id", CHART_REL, part);
                let anchor = kept.into_model_frame(at).ok_or(AddError::Xml)?;
                self.add_shape_anchor(anchor, at);
            }
        }
        Ok(id)
    }

    /// The object `which` (one of the drawing's own, not of a group)
    /// duplicated as Excel's 複製 makes it: the copy over the others, its
    /// objects with the smallest free ids; each named `base` of it followed
    /// by its number when `base` gives a name (Excel's name of such an
    /// object, where the object has one of Excel's names), else as the
    /// object copied (the copy itself `rename` when given); at `place`, else
    /// 12 points right of and below the original. Its id is returned.
    ///
    /// # Errors
    ///
    /// When there is no such object, or it is a control, a chart, a
    /// `SmartArt` diagram or the like (not duplicated): nothing is changed
    /// then.
    pub fn duplicate_object(
        &mut self,
        sizes: &Sizes,
        which: Which<'_>,
        place: Option<&ObjectPlace>,
        rename: Option<&str>,
        base: &dyn Fn(&CopyOf<'_>) -> Option<String>,
    ) -> Result<u32, AddError> {
        let slot = self
            .slots()
            .into_iter()
            .find(|&s| {
                self.id_name(s).is_some_and(|(id, name)| match which {
                    Which::Id(n) => id == n,
                    Which::Name(n) => name == n,
                })
            })
            .ok_or(AddError::NotFound)?;
        // (Nor what is in an `mc:AlternateContent`.)
        if self.is_control(slot) || matches!(slot, Slot::Chart(_) | Slot::Alternate(_)) {
            return Err(AddError::NotCopied);
        }
        // The objects and their new ids.
        let count = {
            let mut ids = HashSet::new();
            match self.slot_group(slot) {
                Some(g) => group_ids(g, &mut ids),
                None => ids.extend(self.id_name(slot).map(|n| n.0)),
            }
            ids.len().max(1)
        };
        let mut renumber = Renumber {
            fresh: self.free_ids(count),
            next: 0,
            map: HashMap::new(),
            rename,
            base,
        };
        let new_id = renumber.fresh[0];
        let at = self.top_place();
        // The box of the original, for the place of the copy.
        let mut b = None;
        match slot {
            Slot::Image(i) => {
                let mut image = self.image_collection()[i].clone();
                if let Some(a) = image.two_cell_anchor_mut() {
                    b = Model::Two(a).bx(sizes);
                    copy_objects(two_obj(a), &mut renumber)?;
                    if let Some(o) = two_obj(a) {
                        renumber.joins(o);
                    }
                    a.place = at;
                } else if let Some(a) = image.one_cell_anchor_mut() {
                    b = Model::One(a).bx(sizes);
                    copy_objects(one_obj(a), &mut renumber)?;
                    if let Some(o) = one_obj(a) {
                        renumber.joins(o);
                    }
                    a.place = at;
                }
                self.add_image(image);
            }
            Slot::Two(i) => {
                let mut a = self.two_cell_anchor_collection()[i].clone();
                b = Model::Two(&mut a).bx(sizes);
                copy_objects(two_obj(&mut a), &mut renumber)?;
                if let Some(o) = two_obj(&mut a) {
                    renumber.joins(o);
                }
                a.place = at;
                self.add_two_cell_anchor_collection(a);
            }
            Slot::One(i) => {
                let mut a = self.one_cell_anchor_collection()[i].clone();
                b = Model::One(&mut a).bx(sizes);
                copy_objects(one_obj(&mut a), &mut renumber)?;
                if let Some(o) = one_obj(&mut a) {
                    renumber.joins(o);
                }
                a.place = at;
                self.add_one_cell_anchor_collection(a);
            }
            Slot::Absolute(i) => {
                let mut a = self.absolute_anchor_collection()[i].clone();
                b = Model::Absolute(&mut a).bx(sizes);
                copy_objects(content_obj(&mut a.content), &mut renumber)?;
                if let Some(o) = content_obj(&mut a.content) {
                    renumber.joins(o);
                }
                a.place = at;
                self.absolute_anchor_collection_mut().push(a);
            }
            Slot::Chart(_) | Slot::Alternate(_) => return Err(AddError::NotCopied),
        }
        let place = if let Some(p) = place {
            p.clone()
        } else {
            let Some((x, y, x2, y2)) = b else {
                self.take_back(new_id);
                return Err(AddError::Place(EditError::NoPosition));
            };
            // 12 points (16 pixels) right and down, from the cell the corner
            // is then in.
            let (col, dx, row, dy) = sizes.marker(x + 16.0, y + 16.0);
            ObjectPlace::At {
                col,
                row,
                dx,
                dy,
                width: Some(x2 - x),
                height: Some(y2 - y),
            }
        };
        let edit = ObjectEdit {
            place: Some(place),
            ..ObjectEdit::default()
        };
        if let Err(e) = self.edit_object(sizes, Which::Id(new_id), &edit) {
            self.take_back(new_id);
            return Err(AddError::Place(e));
        }
        Ok(new_id)
    }

    /// The object `id` (a copy that could not be placed) taken away.
    fn take_back(&mut self, id: u32) {
        if let Some(slot) = self.slot_of(id) {
            self.remove_slot(slot);
        }
    }
}

/// The objects of a copy given their new ids and names (a chart or the
/// like is not copied).
fn copy_objects(obj: Option<Obj<'_>>, renumber: &mut Renumber<'_>) -> Result<(), AddError> {
    let mut obj = obj.ok_or(AddError::NotCopied)?;
    if holds_frame(&mut obj) {
        return Err(AddError::NotCopied);
    }
    renumber.obj(obj);
    Ok(())
}
