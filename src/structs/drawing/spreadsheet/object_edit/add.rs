//! Objects put on a drawing as Excel 2021 puts them (挿入 > 図形, 画像,
//! グラフ), and duplicated as its 複製 duplicates them. See
//! [`WorksheetDrawing::add_object`] and [`WorksheetDrawing::duplicate_object`].

use std::{
    collections::{
        HashMap,
        HashSet,
    },
    fmt::Write as _,
};

use super::{
    Bx,
    ConnectionShape,
    EditAsValues,
    EditError,
    GroupShape,
    MarkerType,
    NonVisualDrawingProperties,
    Obj,
    ObjectEdit,
    ObjectPlace,
    Picture,
    Shape,
    ShapeProperties,
    TwoCellAnchor,
    Which,
    WorksheetDrawing,
    aligned,
    box_of,
    emu,
    item_obj,
    new_text_body,
    paragraphs,
    set_marker,
};
use crate::{
    drawingml::sizes::Sizes,
    helper::const_str::{
        DRAWINGML_MAIN_NS,
        SHEET_DRAWING_NS,
    },
    structs::{
        MediaObject,
        ObjectId,
        drawing::{
            FillRectangle,
            NoFill,
            Outline,
            PictureLocks,
            PositiveFixedPercentageType,
            SchemeColor,
            SchemeColorValues,
            SolidFill,
            StyleMatrixReferenceType,
            TailEnd,
            TextAlignmentTypeValues,
            TextWrappingValues,
            Transform2D,
            spreadsheet::{
                AnchorParts,
                DrawingItem,
                GroupItem,
                ShapeStyle,
            },
        },
        kept_parts::KeptPart,
    },
    tree::{
        Context,
        Node,
        Tree,
    },
};

const CHART_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const CHART_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

/// The frame of a chart Excel puts (its part named by the relationship
/// `rId1`), without its id and name.
const CHART_FRAME: &str = concat!(
    r#"<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="" name=""/>"#,
    r#"<xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>"#,
    r#"<xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm>"#,
    r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
    r#"<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame>"#
);

/// The color of a text box's style references (none: the box is drawn by
/// its own fill and line).
const NO_COLOR: &str = r#"<a:scrgbClr r="0" g="0" b="0"/>"#;

/// The size of a chart put without one (px): Excel's.
pub const CHART_SIZE: (f64, f64) = (480.0, 288.0);

/// The size of a shape of `kind` put without one (px), as Excel 2021 puts
/// it with a click: most in a square of 96, some as they are drawn best (a
/// triangle wider, an arrow long), a text box wide and low.
#[must_use]
pub fn shape_size(kind: &str) -> (f64, f64) {
    match kind {
        "textBox" => (144.0, 36.0),
        "verticalTextBox" => (36.0, 144.0),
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
    /// A freeform (`a:custGeom`), as Excel's 曲線, フリーフォーム and
    /// フリーハンド draw one: through `points` (px from the top left of the
    /// box they were drawn in), with straight lines or (`smooth`) a curve;
    /// `closed`, back to the first point and filled (else a line, not
    /// filled). The path is drawn in the object's place.
    Freeform {
        points: Vec<(f64, f64)>,
        closed: bool,
        smooth: bool,
    },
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
    pub id:     Option<ObjectId>,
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
    pub id:       ObjectId,
    pub name:     &'a str,
}

/// What the model keeps as read of an object made here (`xml`), its
/// prefixes those of the root of the drawing the crate writes.
pub(super) fn kept(xml: &str) -> Result<Tree, AddError> {
    let mut tree = Tree::parse(xml.as_bytes()).map_err(|_| AddError::Xml)?;
    tree.set_context(Context::new([
        ("xdr", SHEET_DRAWING_NS),
        ("a", DRAWINGML_MAIN_NS),
    ]));
    Ok(tree)
}

/// A color of the theme, shaded (`a:shade`) when `shade` is given.
fn theme_color(val: SchemeColorValues, shade: Option<i32>) -> SchemeColor {
    let mut color = SchemeColor::default();
    color.set_val(val);
    if let Some(v) = shade {
        let mut s = PositiveFixedPercentageType::default();
        s.set_val(v);
        color.set_shade(s);
    }
    color
}

/// A reference of a shape's style to the theme's `idx`, in `color`.
fn style_reference(idx: &str, color: SchemeColor) -> StyleMatrixReferenceType {
    let mut r = StyleMatrixReferenceType::default();
    r.set_index(idx);
    r.set_scheme_color(color);
    r
}

/// The style of a new object: its line, fill and effect of the theme's
/// `line`, `fill` and 0 in `color` (the line's color `shade`d), its font
/// the theme's minor one in `font`.
fn style(
    line: &str,
    fill: &str,
    color: SchemeColorValues,
    shade: Option<i32>,
    font: SchemeColorValues,
) -> ShapeStyle {
    let mut style = ShapeStyle::default();
    style.set_line_reference(style_reference(line, theme_color(color.clone(), shade)));
    style.set_fill_reference(style_reference(fill, theme_color(color.clone(), None)));
    style.set_effect_reference(style_reference("0", theme_color(color, None)));
    style.set_font_reference(style_reference("minor", theme_color(font, None)));
    style
}

/// The style of a new text box: no line, fill or effect of the theme, its
/// font the theme's minor one in the dark color.
fn text_box_style() -> Result<ShapeStyle, AddError> {
    let none = || -> Result<StyleMatrixReferenceType, AddError> {
        let mut r = StyleMatrixReferenceType::default();
        r.set_index("0");
        r.unknown_mut().add_child(kept(NO_COLOR)?);
        Ok(r)
    };
    let mut style = ShapeStyle::default();
    style.set_line_reference(none()?);
    style.set_fill_reference(none()?);
    style.set_effect_reference(none()?);
    style.set_font_reference(style_reference(
        "minor",
        theme_color(SchemeColorValues::Dark1, None),
    ));
    Ok(style)
}

/// The properties of a new object over the box `b`: the preset geometry
/// `prst`, flipped so.
fn properties(b: Bx, prst: &str, flip: (bool, bool)) -> ShapeProperties {
    let mut xfrm = Transform2D::default();
    xfrm.offset_mut().set_x(emu(b.0));
    xfrm.offset_mut().set_y(emu(b.1));
    xfrm.extents_mut().set_cx(emu(b.2 - b.0));
    xfrm.extents_mut().set_cy(emu(b.3 - b.1));
    if flip.0 {
        xfrm.set_flip_h("1");
    }
    if flip.1 {
        xfrm.set_flip_v("1");
    }
    let mut pr = ShapeProperties::default();
    pr.set_transform2d(xfrm);
    pr.geometry_mut().set_geometry(prst);
    pr
}

/// A solid fill of a color of the theme.
fn theme_fill(color: SchemeColor) -> SolidFill {
    let mut fill = SolidFill::default();
    fill.set_scheme_color(color);
    fill
}

/// The id and name of a new object.
fn named(nv: &mut NonVisualDrawingProperties, id: u32, name: &str) {
    nv.set_id(id).set_name(name);
}

/// A shape of the preset geometry `prst` as Excel puts it, saying `text`
/// (centered).
fn new_shape(b: Bx, id: u32, name: &str, prst: &str, text: &str) -> Shape {
    let mut sp = Shape::default();
    named(
        sp.non_visual_shape_properties_mut()
            .non_visual_drawing_properties_mut(),
        id,
        name,
    );
    sp.set_shape_properties(properties(b, prst, (false, false)));
    sp.set_shape_style(style(
        "2",
        "1",
        SchemeColorValues::Accent1,
        Some(15000),
        SchemeColorValues::Light1,
    ));
    let mut body = new_text_body();
    *body.paragraph_mut() = paragraphs(text, None, true, None);
    sp.set_text_body(body);
    sp
}

/// A text box as Excel puts it, saying `text`; `vertical`: its text written
/// down the box (縦書きテキスト ボックス, `vert="eaVert"`).
fn new_text_box(b: Bx, id: u32, name: &str, text: &str, vertical: bool) -> Result<Shape, AddError> {
    let mut sp = Shape::default();
    let nv = sp.non_visual_shape_properties_mut();
    nv.set_text_box(true);
    named(nv.non_visual_drawing_properties_mut(), id, name);
    let mut pr = properties(b, "rect", (false, false));
    pr.set_solid_fill(theme_fill(theme_color(SchemeColorValues::Light1, None)));
    let mut ln = Outline::default();
    ln.set_width(9525)
        .set_compound_line_type("sng")
        .set_solid_fill(theme_fill(theme_color(
            SchemeColorValues::Light1,
            Some(50000),
        )));
    pr.set_outline(ln);
    sp.set_shape_properties(pr);
    sp.set_shape_style(text_box_style()?);
    let mut body = new_text_body();
    body.body_properties_mut()
        .set_wrap(TextWrappingValues::Square)
        .set_anchor("t");
    if vertical {
        body.body_properties_mut()
            .unknown_mut()
            .set_attribute("vert", Some("eaVert"));
    }
    let left = aligned(TextAlignmentTypeValues::Left);
    *body.paragraph_mut() = paragraphs(text, Some(&left), false, None);
    sp.set_text_body(body);
    Ok(sp)
}

/// The width and height of the box of `points` from (0, 0).
fn extent(points: &[(f64, f64)]) -> (f64, f64) {
    points
        .iter()
        .fold((0.0_f64, 0.0_f64), |(w, h), &(x, y)| (w.max(x), h.max(y)))
}

/// A freeform as Excel draws one (see [`NewObject::Freeform`]): a shape of
/// the path (`a:custGeom`, in EMU of the box the points were drawn in),
/// with a new shape's style; a line (`a:noFill`) when it is not closed.
fn new_freeform(
    b: Bx,
    id: u32,
    name: &str,
    points: &[(f64, f64)],
    closed: bool,
    smooth: bool,
) -> Result<Shape, AddError> {
    let mut sp = new_shape(b, id, name, "rect", "");
    let (w, h) = extent(points);
    let pt = |(x, y): (f64, f64)| format!(r#"<a:pt x="{}" y="{}"/>"#, emu(x), emu(y));
    let mut path = format!(
        r#"<a:path w="{}" h="{}"><a:moveTo>{}</a:moveTo>"#,
        emu(w).max(1),
        emu(h).max(1),
        pt(points[0])
    );
    let n = points.len();
    if smooth {
        // A curve through the points (Catmull-Rom, as cubic Béziers); a
        // closed one goes round. (`at(i, d)`: the point `d` after the `i`th,
        // `d` from -1 to 2.)
        let at = |i: usize, d: usize| -> (f64, f64) {
            if closed {
                points[(i + n + d - 1) % n]
            } else {
                points[(i + d).saturating_sub(1).min(n - 1)]
            }
        };
        let segments = if closed { n } else { n - 1 };
        for i in 0..segments {
            let (p0, p1, p2, p3) = (at(i, 0), at(i, 1), at(i, 2), at(i, 3));
            let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
            let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
            let _ = write!(
                path,
                "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                pt(c1),
                pt(c2),
                pt(p2)
            );
        }
    } else {
        for &p in &points[1..] {
            let _ = write!(path, "<a:lnTo>{}</a:lnTo>", pt(p));
        }
    }
    if closed {
        path.push_str("<a:close/>");
    }
    path.push_str("</a:path>");
    let geom = kept(&format!(
        r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="l" t="t" r="r" b="b"/><a:pathLst>{path}</a:pathLst></a:custGeom>"#
    ))?;
    let pr = sp.shape_properties_mut();
    pr.unknown_mut().add_child(geom);
    if !closed {
        pr.set_no_fill(NoFill::default());
    }
    Ok(sp)
}

/// The connectors Excel's 挿入 > 図形 > 線 puts, by the kind an edit names:
/// their preset geometry and whether they have an arrowhead at their start
/// and at their end.
pub const CONNECTORS: [(&str, &str, bool, bool); 9] = [
    ("line", "line", false, false),
    ("arrow", "straightConnector1", false, true),
    ("doubleArrow", "straightConnector1", true, true),
    ("elbowConnector", "bentConnector3", false, false),
    ("elbowArrow", "bentConnector3", false, true),
    ("elbowDoubleArrow", "bentConnector3", true, true),
    ("curvedConnector", "curvedConnector3", false, false),
    ("curvedArrow", "curvedConnector3", false, true),
    ("curvedDoubleArrow", "curvedConnector3", true, true),
];

/// A connector as Excel puts it: one of [`CONNECTORS`] (`prst`, with
/// arrowheads at its start and end as `head` and `tail` say).
fn new_connector(
    b: Bx,
    id: u32,
    name: &str,
    (prst, head, tail): (&str, bool, bool),
    flip: (bool, bool),
) -> ConnectionShape {
    let mut cxn = ConnectionShape::default();
    named(
        cxn.non_visual_connection_shape_properties_mut()
            .non_visual_drawing_properties_mut(),
        id,
        name,
    );
    let mut pr = properties(b, prst, flip);
    if head || tail {
        let triangle = || {
            let mut end = TailEnd::default();
            end.set_type("triangle");
            end
        };
        let mut ln = Outline::default();
        if head {
            ln.set_head_end(triangle());
        }
        if tail {
            ln.set_tail_end(triangle());
        }
        pr.set_outline(ln);
    }
    cxn.set_shape_properties(pr);
    cxn.set_shape_style(style(
        "1",
        "0",
        SchemeColorValues::Accent1,
        None,
        SchemeColorValues::Text1,
    ));
    cxn
}

/// A picture as Excel puts it: `data`, saved as `xl/media/{media}`.
fn new_picture(b: Bx, id: u32, name: &str, data: &[u8], media: &str) -> Picture {
    let mut pic = Picture::default();
    let nv = pic.non_visual_picture_properties_mut();
    named(nv.non_visual_drawing_properties_mut(), id, name);
    let mut locks = PictureLocks::default();
    locks.set_no_change_aspect(true);
    nv.non_visual_picture_drawing_properties_mut()
        .set_picture_locks(locks);
    let mut image = MediaObject::default();
    image.set_image_name(media).set_image_data(data);
    let fill = pic.blip_fill_mut();
    fill.blip_mut().set_image(image).set_plain();
    fill.stretch_mut()
        .set_fill_rectangle(FillRectangle::default());
    pic.set_shape_properties(properties(b, "rect", (false, false)));
    pic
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
        let id = self.fresh.get(self.next).copied().unwrap_or(of.id.0);
        let first = self.next == 0;
        self.next += 1;
        self.map.insert(of.id.0, id);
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
            id: ObjectId(nv.id()),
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
                id: ObjectId(old_id),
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
pub(super) fn frames_chart(c: &super::super::AnchorContent) -> bool {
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
    pub fn object_ids(&self) -> HashSet<ObjectId> {
        self.ids().into_iter().map(ObjectId).collect()
    }

    /// [`Self::object_ids`] as numbers.
    pub(crate) fn ids(&self) -> HashSet<u32> {
        let mut out = HashSet::new();
        for item in self.items() {
            match item.group() {
                Some(g) => group_ids(g, &mut out),
                None => out.extend(item.id_name().map(|n| n.0)),
            }
        }
        out
    }

    /// The charts of the drawing (the frames of a `c:chart`, or of a
    /// chart of the newer kinds): their ids and names, in the order they are
    /// drawn.
    #[must_use]
    pub fn chart_frames(&self) -> Vec<(ObjectId, String)> {
        self.items()
            .iter()
            .filter(|item| item.first().is_some_and(|a| frames_chart(a.content())))
            .filter_map(DrawingItem::id_name)
            .map(|(id, name)| (ObjectId(id), name))
            .collect()
    }

    /// The part of the chart `id` (its XML as it will be written), of a
    /// chart read or put with [`Self::add_object`].
    #[must_use]
    pub fn chart_xml(&self, id: ObjectId) -> Option<String> {
        let kept = self.items()[self.index_of(id.0)?].parts()?;
        Some(kept.chart_part()?.text())
    }

    /// The part of the chart `id` replaced by `xml` (the relationships of
    /// the part, its style and colors, stay).
    ///
    /// # Errors
    ///
    /// When there is no such chart.
    pub fn set_chart_xml(&mut self, id: ObjectId, xml: Vec<u8>) -> Result<(), EditError> {
        let at = self.index_of(id.0).ok_or(EditError::NotFound)?;
        self.items_mut()[at]
            .parts_mut()
            .and_then(AnchorParts::chart_part_mut)
            .ok_or(EditError::NotFound)?
            .set_data(xml);
        Ok(())
    }

    /// The names of the parts the anchors as read refer to.
    pub(crate) fn each_kept_path(&self, f: &mut dyn FnMut(&str)) {
        for kept in self.items().iter().filter_map(DrawingItem::parts) {
            kept.each_part_path(f);
        }
    }

    /// The `n` smallest ids from 2 that no object of the drawing has.
    fn free_ids(&self, n: usize) -> Vec<u32> {
        let taken = self.ids();
        (2..).filter(|i| !taken.contains(i)).take(n).collect()
    }

    /// An object put on the drawing as Excel 2021 puts it (see
    /// [`AddObject`]), over the others; its id is returned. A shape and a
    /// chart are placed in an anchor of two cells, a picture in one of two
    /// cells that moves with its cells and is not sized with them; a shape
    /// or picture without a size of the place is of its own size.
    ///
    /// # Errors
    ///
    /// When the picture is not one Excel takes, or a new chart's name is
    /// taken: nothing is changed then.
    pub fn add_object(&mut self, sizes: &Sizes, add: &AddObject) -> Result<ObjectId, AddError> {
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
            NewObject::Freeform { points, .. } => {
                let (w, h) = extent(points);
                (w.max(1.0), h.max(1.0))
            }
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
        let taken = self.ids();
        let id = add
            .id
            .map(|i| i.0)
            .filter(|i| !taken.contains(i))
            .unwrap_or_else(|| (2..=u32::MAX).find(|i| !taken.contains(i)).unwrap_or(2));
        let name = match &add.name {
            ObjectName::Given(n) => n.clone(),
            ObjectName::Numbered(base) => format!("{base} {}", id.saturating_sub(1)),
        };
        if matches!(add.object, NewObject::Chart { .. }) {
            let named = self
                .items()
                .iter()
                .any(|item| item.id_name().is_some_and(|n| n.1 == name));
            if name.trim().is_empty() || named {
                return Err(AddError::NameTaken);
            }
        }
        let b = (x0, y0, x1, y1);
        let mut anchor = TwoCellAnchor::default();
        let (mut from, mut to) = (MarkerType::default(), MarkerType::default());
        set_marker(&mut from, sizes, x0, y0);
        set_marker(&mut to, sizes, x1, y1);
        anchor.set_from_marker(from).set_to_marker(to);
        match &add.object {
            NewObject::Shape { kind, text, flip } => match kind.as_str() {
                k if CONNECTORS.iter().any(|c| c.0 == k) => {
                    let &(_, prst, head, tail) =
                        CONNECTORS.iter().find(|c| c.0 == k).ok_or(AddError::Xml)?;
                    anchor.set_connection_shape(new_connector(
                        b,
                        id,
                        &name,
                        (prst, head, tail),
                        *flip,
                    ));
                }
                "textBox" | "verticalTextBox" => {
                    let vertical = kind == "verticalTextBox";
                    anchor.set_shape(new_text_box(b, id, &name, text, vertical)?);
                }
                prst => {
                    anchor.set_shape(new_shape(b, id, &name, prst, text));
                }
            },
            NewObject::Freeform {
                points,
                closed,
                smooth,
            } => {
                if points.len() < 2 {
                    return Err(AddError::Xml);
                }
                anchor.set_shape(new_freeform(b, id, &name, points, *closed, *smooth)?);
            }
            NewObject::Picture { data, media } => {
                anchor.set_edit_as(EditAsValues::OneCell);
                anchor.set_picture(new_picture(b, id, &name, data, media));
            }
            NewObject::Chart { xml: part } => {
                // (The model keeps a chart's frame as read.)
                let mut frame = kept(CHART_FRAME)?;
                let pr = frame
                    .descendants(frame.root())
                    .find(|&n| frame.local_name(n) == Some("cNvPr"))
                    .ok_or(AddError::Xml)?;
                frame.set_attribute(pr, "id", id.to_string());
                frame.set_attribute(pr, "name", &name);
                anchor.content.other = Some(Box::new(frame));
                let part = KeptPart::new("xl/charts/chart1.xml", CHART_TYPE, part.clone());
                anchor.set_parts(Some(Box::new(AnchorParts::of_part(
                    "rId1", CHART_REL, part,
                ))));
            }
        }
        self.add_two_cell_anchor_collection(anchor);
        Ok(ObjectId(id))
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
    ) -> Result<ObjectId, AddError> {
        let at = self
            .items()
            .iter()
            .position(|item| {
                item.id_name().is_some_and(|(id, name)| match which {
                    Which::Id(n) => id == n.0,
                    Which::Name(n) => name == n,
                })
            })
            .ok_or(AddError::NotFound)?;
        // (Nor what is in an `mc:AlternateContent`.)
        let item = &self.items()[at];
        let chart = item.first().is_some_and(|a| frames_chart(a.content()));
        let DrawingItem::Anchor(anchor) = item else {
            return Err(AddError::NotCopied);
        };
        if chart {
            return Err(AddError::NotCopied);
        }
        // The objects and their new ids.
        let count = {
            let mut ids = HashSet::new();
            match anchor.group_shape() {
                Some(g) => group_ids(g, &mut ids),
                None => ids.extend(item.id_name().map(|n| n.0)),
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
        let mut copy = anchor.clone();
        // The box of the original, for the place of the copy.
        let b = Some(copy.bx(sizes));
        copy_objects(copy.obj(), &mut renumber)?;
        if let Some(o) = copy.obj() {
            renumber.joins(o);
        }
        self.add_anchor(copy);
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
        if let Err(e) = self.edit_object(sizes, Which::Id(ObjectId(new_id)), &edit) {
            self.take_back(new_id);
            return Err(AddError::Place(e));
        }
        Ok(ObjectId(new_id))
    }

    /// The object `id` (a copy that could not be placed) taken away.
    fn take_back(&mut self, id: u32) {
        if let Some(at) = self.index_of(id) {
            self.items_mut().remove(at);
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
