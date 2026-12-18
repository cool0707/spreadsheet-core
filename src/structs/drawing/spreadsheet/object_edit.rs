//! Changing the objects of a drawing as Excel changes them: moved and sized
//! on the sheet (a shape turned sideways by its anchor turned too, an
//! object of a group in the group's coordinates, the groups made larger
//! where it goes out of them), given a text, a fill, a line, a rotation,
//! effects, the settings of its text box and its properties, put elsewhere
//! among the objects over one another, renamed, hidden, or deleted. See
//! [`WorksheetDrawing::edit_object`].
//!
//! The places are in pixels of the sheet as its columns and rows are sized
//! ([`Sizes`]), the anchors written in EMU (9525 a pixel).

use std::fmt;

use super::{
    ConnectionShape,
    DrawingAnchor,
    DrawingItem,
    EditAsValues,
    GroupItem,
    GroupShape,
    MarkerType,
    NonVisualDrawingProperties,
    Picture,
    Shape,
    ShapeProperties,
    TextBody,
    TwoCellAnchor,
    WorksheetDrawing,
};
use crate::{
    drawingml::sizes::Sizes,
    structs::{
        ObjectId,
        ShapeId,
        drawing::{
            BodyProperties,
            EffectList,
            Glow,
            NoFill,
            OuterShadow,
            Outline,
            Paragraph,
            ParagraphProperties,
            PercentageType,
            PresetColor,
            Reflection,
            RgbColorModelHex,
            Run,
            RunProperties,
            SchemeColor,
            SchemeColorValues,
            ShapeGuide,
            SolidFill,
            TextAlignmentTypeValues,
            TextFontType,
            TextWrappingValues,
            Transform2D,
        },
    },
    tree::{
        Node,
        Tree,
    },
};

mod add;
pub use self::add::{
    AddError,
    AddObject,
    CHART_SIZE,
    CONNECTORS,
    CopyOf,
    NewObject,
    ObjectName,
    picture_info,
    shape_size,
};
use crate::drawingml::EMU_PT;
pub use crate::drawingml::EMU_PX;

/// A box on the sheet in pixels: left, top, right, bottom.
pub(crate) type Bx = (f64, f64, f64, f64);

/// Where an object is put on its sheet (columns and rows from 0).
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectPlace {
    /// Over the cells from (`from_col`, `from_row`) to (`to_col`, `to_row`)
    /// (the last ones included).
    Cells {
        from_col: u32,
        from_row: u32,
        to_col:   u32,
        to_row:   u32,
    },
    /// At (`dx`, `dy`) pixels from the top left of the cell (`col`, `row`),
    /// `width` and `height` pixels large: one given, the other in proportion
    /// to the object's size; none, the object's size.
    At {
        col:    u32,
        row:    u32,
        dx:     f64,
        dy:     f64,
        width:  Option<f64>,
        height: Option<f64>,
    },
}

/// Where an object goes among the objects over one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Over all the others (最前面へ移動).
    Front,
    /// Over the next one (前面へ移動).
    Forward,
    /// Under the one under it (背面へ移動).
    Backward,
    /// Under all the others (最背面へ移動).
    Back,
}

/// An effect set (影, 光彩, 反射): what is given changed, the rest as the
/// object has it, or as Excel's first preset of its kind has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effect {
    /// The color (`RRGGBB`).
    pub color:        Option<String>,
    /// The transparency (%).
    pub transparency: Option<f64>,
    /// The size: of a glow, its radius (pt); of a reflection, how far it
    /// reaches (%).
    pub size:         Option<f64>,
    /// The blur (pt).
    pub blur:         Option<f64>,
    /// The angle (degrees).
    pub angle:        Option<f64>,
    /// The distance (pt).
    pub distance:     Option<f64>,
}

/// 塗りつぶし (グラデーション): its stops (where, in %, and the color
/// `RRGGBB`), from the first, and its kind: linear at `angle` (degrees,
/// clockwise from left to right), or spreading from the center (`path`:
/// `circle` 放射, `rect` 四角, `shape` パス).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gradient {
    pub stops: Vec<(f64, String)>,
    pub angle: f64,
    pub path:  Option<String>,
}

/// 3-D 書式 > 面取り: 上 (`a:bevelT`): its kind (`circle`, `relaxedInset`,
/// `cross`, `coolSlant`, `angle`, `softRound`, `convex`, `slope`, `divot`,
/// `riblet`, `hardEdge`, `artDeco`), its width and height (pt).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bevel3d {
    pub kind:   String,
    pub width:  f64,
    pub height: f64,
}

/// The characters of a shape's text, all of them (as Excel's ホーム > フォント
/// on a shape selected): what is given changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFont {
    /// The font (latin and East Asian).
    pub name:      Option<String>,
    /// The size (pt).
    pub size:      Option<f64>,
    pub bold:      Option<bool>,
    pub italic:    Option<bool>,
    pub underline: Option<bool>,
    /// `RRGGBB`.
    pub color:     Option<String>,
}

impl TextFont {
    fn is_empty(&self) -> bool {
        *self == TextFont::default()
    }
}

/// A segment of the path of a freeform, its points in EMU of the path's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathSegment {
    MoveTo(i64, i64),
    LineTo(i64, i64),
    /// A cubic Bézier curve: its two control points, then its end.
    CubicTo([(i64, i64); 3]),
    Close,
}

/// A path of a freeform (`a:path` of its `a:custGeom`): its box (`w`, `h`,
/// in EMU) and its segments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreeformPath {
    pub width:    i64,
    pub height:   i64,
    pub segments: Vec<PathSegment>,
}

/// What is changed of an object (`None`: as it is).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectEdit {
    /// Moved and sized.
    pub place:         Option<ObjectPlace>,
    /// Its text (a shape's), one paragraph a line.
    pub text:          Option<String>,
    /// Its fill: a color (`RRGGBB`) or none.
    pub fill:          Option<Option<String>>,
    /// Its fill a gradient (塗りつぶし (グラデーション)), in place of the one
    /// it has.
    pub gradient:      Option<Gradient>,
    /// The color of its line, or none.
    pub line:          Option<Option<String>>,
    /// 実線/点線 of its line (`a:prstDash`: `solid`, `sysDot`, `sysDash`,
    /// `dash`, `dashDot`, `lgDash`, `lgDashDot`, `lgDashDotDot`).
    pub line_dash:     Option<String>,
    /// The width of its line (pt).
    pub line_width:    Option<f64>,
    /// Its rotation (degrees, clockwise).
    pub rotation:      Option<f64>,
    pub flip_h:        Option<bool>,
    pub flip_v:        Option<bool>,
    /// The values of the adjustment handles of a preset shape, by name
    /// (`adj`, `adj1`…).
    pub adjust:        Option<Vec<(String, i64)>>,
    /// The paths of a freeform (`a:custGeom`), in place of those it has
    /// (頂点の編集): as many as it has, each keeping whether it is filled
    /// and stroked. Its guides, handles and connection sites go.
    pub path:          Option<Vec<FreeformPath>>,
    pub order:         Option<Order>,
    /// Deleted (the rest is not changed).
    pub delete:        bool,
    /// The vertical alignment of its text (`t`, `ctr`, `b`…).
    pub text_anchor:   Option<String>,
    /// The text wrapped in the shape.
    pub text_wrap:     Option<bool>,
    /// The margins of the text (pt): left, top, right, bottom.
    pub inset:         Option<[Option<f64>; 4]>,
    /// The text let out of the shape or not (`overflow`, `clip`).
    pub horz_overflow: Option<String>,
    pub vert_overflow: Option<String>,
    /// The shape sized to its text.
    pub text_auto_fit: Option<bool>,
    /// 影 (`outerShdw`): set, or (`Some(None)`) taken away.
    pub shadow:        Option<Option<Effect>>,
    /// 光彩 (`glow`).
    pub glow:          Option<Option<Effect>>,
    /// 反射 (`reflection`).
    pub reflection:    Option<Option<Effect>>,
    /// ぼかし (`softEdge`): its size (pt), or taken away.
    pub soft_edge:     Option<Option<f64>>,
    /// 3-D 書式: 面取り (上), or taken away (with the scene it is seen in).
    pub bevel:         Option<Option<Bevel3d>>,
    /// The characters of its text.
    pub font:          Option<TextFont>,
    /// オブジェクトの位置関係: how it moves and sizes with the cells.
    pub placement:     Option<EditAsValues>,
    /// オブジェクトを印刷する.
    pub print:         Option<bool>,
    /// ロック.
    pub locked:        Option<bool>,
    /// テキストをロックする (a shape's).
    pub lock_text:     Option<bool>,
    /// Its new name.
    pub rename:        Option<String>,
    pub hidden:        Option<bool>,
    /// The macro it runs when clicked (`Module1.run`; `Some(None)`: none).
    /// Written as Excel writes it (`[0]!Module1.run`).
    pub macro_name:    Option<Option<String>>,
}

impl ObjectEdit {
    fn styled(&self) -> bool {
        self.fill.is_some()
            || self.gradient.is_some()
            || self.line.is_some()
            || self.line_dash.is_some()
            || self.line_width.is_some()
            || self.rotation.is_some()
            || self.flip_h.is_some()
            || self.flip_v.is_some()
            || self.adjust.is_some()
            || self.path.is_some()
            || self.effects()
    }

    fn effects(&self) -> bool {
        self.shadow.is_some()
            || self.glow.is_some()
            || self.reflection.is_some()
            || self.soft_edge.is_some()
            || self.bevel.is_some()
    }

    fn text_boxed(&self) -> bool {
        self.text_anchor.is_some()
            || self.text_wrap.is_some()
            || self.inset.is_some()
            || self.horz_overflow.is_some()
            || self.vert_overflow.is_some()
            || self.text_auto_fit.is_some()
            || self.font.as_ref().is_some_and(|f| !f.is_empty())
    }
}

/// The object changed: by its name (as the name box shows it; the first so
/// named), or by its id (`cNvPr/@id`), which finds the objects of groups
/// too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which<'a> {
    Name(&'a str),
    Id(ObjectId),
}

/// Why an object was not changed (nothing of it is then).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditError {
    /// The drawing has no such object.
    NotFound,
    /// A form or `ActiveX` control: changed with the controls of the sheet.
    Control,
    /// An object of a group the model keeps only as it was read (a chart
    /// or a `SmartArt` diagram in a group…): not changed alone.
    KeptOnly,
    /// Its position cannot be read.
    NoPosition,
    /// It cannot hold text (shapes and text boxes can).
    NoText,
    /// It has no text box settings (shapes and text boxes have them), nor
    /// text locking.
    NoTextBox,
    /// It is not a shape: no adjustment handles.
    NotShape,
    /// It is not a preset shape (`prstGeom`): no adjustment handles.
    NotPreset,
    /// It is not a freeform (`custGeom`): no points to edit.
    NotFreeform,
    /// The paths given are not as many as the freeform has, or one is
    /// empty or does not begin with a move.
    PathCount,
    /// A chart: its format and rotation are not changed.
    Chart,
    /// A group: its fill, line and effects are those of its objects.
    Group,
    /// A line: it has no fill.
    Line,
    /// Its format (shape properties) cannot be read.
    NoFormat,
    /// Its position and size (`xfrm`) cannot be read.
    NoTransform,
    /// Its effects are written as a combination (`effectDag`).
    EffectDag,
    /// Not a dash of a line (`prstDash`).
    Dash,
    /// A macro cannot be assigned to it (a group).
    NoMacro,
    /// In a group: its placement, printing and locking are the group's.
    InGroup,
    /// Another object of the drawing has the new name (whatever its case).
    NameTaken,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "no such object",
            Self::Control => "a control: changed with the controls of the sheet",
            Self::KeptOnly => {
                "an object kept as read: only moved, sized, ordered, renamed, hidden, its \
                 properties set or deleted"
            }
            Self::NoPosition => "cannot read its position",
            Self::NoText => "it cannot hold text (shapes and text boxes can)",
            Self::NoTextBox => "it has no text, so no text box settings",
            Self::NotShape => "it is not a shape, so it has no adjustment handles",
            Self::NotPreset => "it is not a preset shape, so it has no adjustment handles",
            Self::NotFreeform => "it is not a freeform, so it has no points to edit",
            Self::PathCount => {
                "the paths must be as many as the freeform has, each beginning with a move"
            }
            Self::Chart => "a chart: its format and rotation cannot be changed",
            Self::Group => "a group: its fill, line and effects are those of its objects",
            Self::Line => "a line has no fill",
            Self::NoFormat => "cannot read its format",
            Self::NoTransform => "cannot read its position and size (xfrm)",
            Self::EffectDag => "its effects are written as a combination (effectDag)",
            Self::Dash => {
                "not a dash of a line (solid, sysDot, sysDash, dash, dashDot, lgDash, lgDashDot, \
                 lgDashDotDot)"
            }
            Self::NoMacro => "a macro cannot be assigned to it",
            Self::InGroup => "in a group: its placement, printing and locking are the group's",
            Self::NameTaken => "another object has the name",
        })
    }
}

impl std::error::Error for EditError {}

// Boxes.

/// EMU of pixels.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn emu(px: f64) -> i64 {
    (px * EMU_PX).round() as i64
}

/// EMU of points.
#[allow(clippy::cast_possible_truncation)]
fn emu_pt(pt: f64) -> i64 {
    (pt * EMU_PT).round() as i64
}

/// An angle in 60000ths of a degree, in a turn.
#[allow(clippy::cast_possible_truncation)]
fn angle(deg: f64) -> i64 {
    ((deg * 60000.0).round() as i64).rem_euclid(21_600_000)
}

/// The box of a place on the sheet. `own`: the size of the object, where
/// the place gives none.
pub(crate) fn box_of(sizes: &Sizes, place: &ObjectPlace, own: (f64, f64)) -> Bx {
    match *place {
        ObjectPlace::Cells {
            from_col,
            from_row,
            to_col,
            to_row,
        } => (
            sizes.x(from_col),
            sizes.y(from_row),
            sizes.x(to_col + 1),
            sizes.y(to_row + 1),
        ),
        ObjectPlace::At {
            col,
            row,
            dx,
            dy,
            width,
            height,
        } => {
            let x = (sizes.x(col) + dx).max(0.0);
            let y = (sizes.y(row) + dy).max(0.0);
            let (w, h) = match (width, height) {
                (Some(w), Some(h)) => (w, h),
                (Some(w), None) if own.0 > 0.0 => (w, own.1 * w / own.0),
                (None, Some(h)) if own.1 > 0.0 => (own.0 * h / own.1, h),
                (Some(w), None) => (w, own.1),
                (None, Some(h)) => (own.0, h),
                (None, None) => own,
            };
            (x, y, x + w.max(0.0), y + h.max(0.0))
        }
    }
}

/// Turned sideways (its anchor is then its box turned a quarter).
fn sideways(rot: f64) -> bool {
    let r = rot.rem_euclid(360.0);
    (45.0..135.0).contains(&r) || (225.0..315.0).contains(&r)
}

/// A box turned a quarter around its center when `rot` turns it sideways:
/// an object's box from its anchor, and its anchor from its box.
fn turn_box(b: Bx, rot: f64) -> Bx {
    if !sideways(rot) {
        return b;
    }
    let (cx, cy) = (f64::midpoint(b.0, b.2), f64::midpoint(b.1, b.3));
    let (hw, hh) = ((b.2 - b.0) / 2.0, (b.3 - b.1) / 2.0);
    (cx - hh, cy - hw, cx + hh, cy + hw)
}

/// The point of a marker (its offset as it is, past its cell or not).
#[allow(clippy::cast_precision_loss)]
pub(crate) fn marker_point(
    sizes: &Sizes,
    col: u32,
    col_off: i64,
    row: u32,
    row_off: i64,
) -> (f64, f64) {
    (
        sizes.x(col) + col_off as f64 / EMU_PX,
        sizes.y(row) + row_off as f64 / EMU_PX,
    )
}

/// The point of a marker of the model.
fn marker_xy(sizes: &Sizes, m: &MarkerType) -> (f64, f64) {
    marker_point(
        sizes,
        m.col(),
        i64::from(m.col_off()),
        m.row(),
        i64::from(m.row_off()),
    )
}

/// The cell and offsets (EMU) of a point.
pub(crate) fn marker_at(sizes: &Sizes, px: f64, py: f64) -> (u32, i64, u32, i64) {
    let (col, dx, row, dy) = sizes.marker(px, py);
    (col, emu(dx), row, emu(dy))
}

#[allow(clippy::cast_possible_truncation)]
fn set_marker(m: &mut MarkerType, sizes: &Sizes, px: f64, py: f64) {
    let (col, dx, row, dy) = marker_at(sizes, px, py);
    m.set_col(col);
    m.set_col_off(dx as i32);
    m.set_row(row);
    m.set_row_off(dy as i32);
}

/// A box made no less than nothing, on the sheet.
pub(crate) fn on_sheet(b: Bx) -> Bx {
    let (x0, y0) = (b.0.max(0.0), b.1.max(0.0));
    (x0, y0, b.2.max(x0), b.3.max(y0))
}

// Objects.

/// What an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Shape,
    Connector,
    Group,
    Picture,
}

/// An object of the model.
enum Obj<'a> {
    Shape(&'a mut Shape),
    Connector(&'a mut ConnectionShape),
    Group(&'a mut GroupShape),
    Picture(&'a mut Picture),
}

impl Obj<'_> {
    fn kind(&self) -> Kind {
        match self {
            Self::Shape(_) => Kind::Shape,
            Self::Connector(_) => Kind::Connector,
            Self::Group(_) => Kind::Group,
            Self::Picture(_) => Kind::Picture,
        }
    }

    fn nv(&mut self) -> &mut NonVisualDrawingProperties {
        match self {
            Self::Shape(v) => v
                .non_visual_shape_properties_mut()
                .non_visual_drawing_properties_mut(),
            Self::Connector(v) => v
                .non_visual_connection_shape_properties_mut()
                .non_visual_drawing_properties_mut(),
            Self::Group(v) => v
                .non_visual_group_shape_properties_mut()
                .non_visual_drawing_properties_mut(),
            Self::Picture(v) => v
                .non_visual_picture_properties_mut()
                .non_visual_drawing_properties_mut(),
        }
    }

    /// Its shape properties (`spPr`; not a group's nor a frame's).
    fn sp_pr(&mut self) -> Option<&mut ShapeProperties> {
        match self {
            Self::Shape(v) => Some(v.shape_properties_mut()),
            Self::Connector(v) => Some(v.shape_properties_mut()),
            Self::Picture(v) => Some(v.shape_properties_mut()),
            Self::Group(_) => None,
        }
    }

    /// The transform of its shape properties (a frame's own is not written).
    fn xfrm(&mut self) -> Option<&mut Transform2D> {
        match self {
            Self::Group(v) => v.group_shape_properties_mut().transform2d_mut(),
            _ => self.sp_pr()?.transform2d_mut(),
        }
    }

    /// Its rotation (degrees).
    fn rot(&mut self) -> f64 {
        self.xfrm()
            .and_then(|x| x.rot())
            .and_then(|r| r.parse::<f64>().ok())
            .map_or(0.0, |r| r / 60000.0)
    }

    fn set_macro(&mut self, name: &str) {
        match self {
            Self::Shape(v) => {
                v.set_macro(name);
            }
            Self::Connector(v) => {
                v.set_macro(name);
            }
            Self::Picture(v) => {
                v.set_macro(name);
            }
            Self::Group(_) => {}
        }
    }
}

/// The object of an anchor (`None`: one the model does not read).
fn content_obj(c: &mut super::AnchorContent) -> Option<Obj<'_>> {
    if let Some(v) = c.shape.as_deref_mut() {
        return Some(Obj::Shape(v));
    }
    if let Some(v) = c.connection_shape.as_deref_mut() {
        return Some(Obj::Connector(v));
    }
    if let Some(v) = c.group_shape.as_deref_mut() {
        return Some(Obj::Group(v));
    }
    if let Some(v) = c.picture.as_deref_mut() {
        return Some(Obj::Picture(v));
    }
    None
}

/// The object of an item of a group (`None`: one not read).
fn item_obj(item: &mut GroupItem) -> Option<Obj<'_>> {
    match item {
        GroupItem::Shape(v) => Some(Obj::Shape(v)),
        GroupItem::Connector(v) => Some(Obj::Connector(v)),
        GroupItem::Group(v) => Some(Obj::Group(v)),
        GroupItem::Picture(v) => Some(Obj::Picture(v)),
        GroupItem::Other(_) => None,
    }
}

/// The `cNvPr` of the object of an anchor (`None`: one the model does not
/// read).
fn content_nv(c: &super::AnchorContent) -> Option<&NonVisualDrawingProperties> {
    if let Some(v) = &c.shape {
        return Some(
            v.non_visual_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    if let Some(v) = &c.connection_shape {
        return Some(
            v.non_visual_connection_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    if let Some(v) = &c.group_shape {
        return Some(
            v.non_visual_group_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    if let Some(v) = &c.picture {
        return Some(
            v.non_visual_picture_properties()
                .non_visual_drawing_properties(),
        );
    }
    None
}

/// The `cNvPr` of an object kept as read (that of its non-visual
/// properties, the first).
fn tree_c_nv_pr(tree: &Tree) -> Option<Node> {
    tree.descendants(tree.root()).find(|&n| {
        tree.local_name(n) == Some("cNvPr")
            && tree
                .parent(n)
                .and_then(|p| tree.local_name(p))
                .is_some_and(|l| l.starts_with("nv"))
    })
}

/// The id and name of an object kept as read.
fn tree_id_name(tree: &Tree) -> Option<(u32, String)> {
    let pr = tree_c_nv_pr(tree)?;
    Some((
        tree.attribute(pr, "id")?.parse().ok()?,
        tree.attribute(pr, "name").unwrap_or("").to_string(),
    ))
}

/// The id and name of the object of an anchor.
fn content_id_name(c: &super::AnchorContent) -> Option<(u32, String)> {
    match content_nv(c) {
        Some(nv) => Some((nv.id(), nv.name().to_string())),
        None => tree_id_name(c.other.as_deref()?),
    }
}

// Anchors.

/// The anchors changed.
impl DrawingAnchor {
    fn obj(&mut self) -> Option<Obj<'_>> {
        content_obj(self.content_mut())
    }

    /// The `cNvPr` of an object the model does not read.
    fn other_c_nv_pr(&mut self) -> Option<(&mut Tree, Node)> {
        let tree = self.content_mut().other.as_deref_mut()?;
        let pr = tree_c_nv_pr(tree)?;
        Some((tree, pr))
    }
}

impl DrawingAnchor {
    /// What its object is.
    fn kind(&mut self) -> Option<Kind> {
        self.obj().map(|o| o.kind())
    }

    /// Its box on the sheet.
    fn bx(&mut self, sizes: &Sizes) -> Bx {
        match self {
            Self::Two(anchor) => {
                let start = marker_xy(sizes, anchor.from_marker());
                let end = marker_xy(sizes, anchor.to_marker());
                (start.0, start.1, end.0, end.1)
            }
            Self::One(anchor) => {
                let start = marker_xy(sizes, anchor.from_marker());
                #[allow(clippy::cast_precision_loss)]
                let (width, height) = (
                    anchor.extent().cx() as f64 / EMU_PX,
                    anchor.extent().cy() as f64 / EMU_PX,
                );
                (start.0, start.1, start.0 + width, start.1 + height)
            }
            Self::Absolute(anchor) => {
                let (x, y) = anchor.position();
                #[allow(clippy::cast_precision_loss)]
                let (x, y, width, height) = (
                    x as f64 / EMU_PX,
                    y as f64 / EMU_PX,
                    anchor.extent().cx() as f64 / EMU_PX,
                    anchor.extent().cy() as f64 / EMU_PX,
                );
                (x, y, x + width, y + height)
            }
        }
    }

    /// Its markers (or position and size) written for a box.
    fn set_bx(&mut self, sizes: &Sizes, b: Bx) {
        let b = on_sheet(b);
        match self {
            Self::Two(a) => {
                set_marker(a.from_marker_mut(), sizes, b.0, b.1);
                set_marker(a.to_marker_mut(), sizes, b.2, b.3);
            }
            Self::One(a) => {
                set_marker(a.from_marker_mut(), sizes, b.0, b.1);
                a.extent_mut().set_cx(emu(b.2 - b.0));
                a.extent_mut().set_cy(emu(b.3 - b.1));
            }
            Self::Absolute(a) => {
                a.set_position(emu(b.0), emu(b.1));
                a.extent_mut().set_cx(emu(b.2 - b.0));
                a.extent_mut().set_cy(emu(b.3 - b.1));
            }
        }
    }

    /// The rotation of its object (degrees).
    fn rot(&mut self) -> f64 {
        self.obj().map_or(0.0, |mut o| o.rot())
    }

    /// The offset and size of its object's transform written for a box.
    fn set_xfrm(&mut self, b: Bx) {
        let Some(mut obj) = self.obj() else { return };
        if let Some(x) = obj.xfrm() {
            write_xfrm(x, b);
        }
    }

    /// オブジェクトの位置関係 (an anchor of two cells').
    fn set_edit_as(&mut self, value: &EditAsValues) {
        if let Self::Two(a) = self {
            match value {
                EditAsValues::TwoCell => a.remove_edit_as(),
                v => a.set_edit_as(v.clone()),
            };
        }
    }

    /// オブジェクトを印刷する, ロック.
    fn set_client(&mut self, print: Option<bool>, locked: Option<bool>) {
        let data = &mut self.content_mut().client_data;
        if let Some(on) = print {
            data.set_prints_with_sheet(on);
        }
        if let Some(on) = locked {
            data.set_locks_with_sheet(on);
        }
    }

    fn set_hidden(&mut self, hidden: bool) {
        if let Some(mut o) = self.obj() {
            o.nv().set_hidden(hidden);
        } else if let Some((tree, pr)) = self.other_c_nv_pr() {
            if hidden {
                tree.set_attribute(pr, "hidden", "1");
            } else {
                tree.remove_attribute(pr, "hidden");
            }
        }
    }

    fn set_name(&mut self, name: &str) {
        if let Some(mut o) = self.obj() {
            o.nv().set_name(name);
        } else if let Some((tree, pr)) = self.other_c_nv_pr() {
            tree.set_attribute(pr, "name", name);
        }
    }

    fn set_macro(&mut self, name: &str) {
        if let Some(mut o) = self.obj() {
            o.set_macro(name);
        } else if let Some(tree) = self.content_mut().other.as_deref_mut() {
            // (A frame kept as read: a chart's, a diagram's.)
            let root = tree.root();
            let object = std::iter::once(root)
                .chain(tree.children(root))
                .find(|&n| tree.local_name(n).is_some_and(|l| OBJECTS.contains(&l)));
            if let Some(n) = object {
                tree.set_attribute(n, "macro", name);
            }
        }
    }

    fn set_locks_text(&mut self, on: bool) {
        if let Some(Obj::Shape(s)) = self.obj() {
            s.set_locks_text((!on).then_some(false));
        }
    }
}

/// The offset and size of a transform written for a box.
fn write_xfrm(x: &mut Transform2D, b: Bx) {
    x.offset_mut().set_x(emu(b.0));
    x.offset_mut().set_y(emu(b.1));
    x.extents_mut().set_cx(emu(b.2 - b.0));
    x.extents_mut().set_cy(emu(b.3 - b.1));
}

/// The objects an anchor holds.
const OBJECTS: [&str; 5] = ["sp", "cxnSp", "grpSp", "pic", "graphicFrame"];

/// The child of an element by its local name.
fn child(tree: &Tree, node: Node, local: &str) -> Option<Node> {
    tree.child_elements(node)
        .find(|&c| tree.local_name(c) == Some(local))
}

/// Moved and sized (the anchor of a shape turned sideways is its box
/// turned, as Excel has it); its transform says the same in EMU (a chart's
/// frame keeps its own).
fn place(a: &mut DrawingAnchor, sizes: &Sizes, place: &ObjectPlace) {
    let rot = a.rot();
    let now = turn_box(a.bx(sizes), rot);
    let new = box_of(sizes, place, (now.2 - now.0, now.3 - now.1));
    a.set_bx(sizes, turn_box(new, rot));
    // (A chart's frame keeps its own transform: Excel does not write it.)
    a.set_xfrm(new);
}

/// Its properties, as the anchor has them: オブジェクトの位置関係 (an anchor of
/// two cells'), 印刷, ロック, テキストのロック, its macro, 表示.
fn properties(a: &mut DrawingAnchor, edit: &ObjectEdit) -> Result<(), EditError> {
    let kind = a.kind();
    if edit.lock_text.is_some() && kind != Some(Kind::Shape) {
        return Err(EditError::NoTextBox);
    }
    if edit.macro_name.is_some() && kind == Some(Kind::Group) {
        return Err(EditError::NoMacro);
    }
    if let Some(p) = &edit.placement {
        a.set_edit_as(p);
    }
    if edit.print.is_some() || edit.locked.is_some() {
        a.set_client(edit.print, edit.locked);
    }
    if let Some(on) = edit.lock_text {
        a.set_locks_text(on);
    }
    if let Some(m) = &edit.macro_name {
        a.set_macro(
            &m.as_deref()
                .map(crate::structs::control_edit::macro_value)
                .unwrap_or_default(),
        );
    }
    if let Some(h) = edit.hidden {
        a.set_hidden(h);
    }
    Ok(())
}

/// An anchor of the model changed, but for its kind (made one of two cells
/// for `placement`), its order and its deletion.
fn edit_model(a: &mut DrawingAnchor, sizes: &Sizes, edit: &ObjectEdit) -> Result<(), EditError> {
    if let Some(p) = &edit.place {
        place(a, sizes, p);
    }
    let old_rot = a.rot();
    if let Some(mut obj) = a.obj() {
        if let Some(text) = &edit.text {
            let Obj::Shape(sp) = &mut obj else {
                return Err(EditError::NoText);
            };
            set_text(sp, text);
        }
        style(&mut obj, edit)?;
        text_box(&mut obj, edit)?;
    } else if add::frames_chart(a.content()) {
        // A chart's frame: placed, named and ordered only.
        if edit.text.is_some() {
            return Err(EditError::NoText);
        }
        if edit.styled() {
            return Err(if edit.adjust.is_some() || edit.path.is_some() {
                EditError::NotShape
            } else {
                EditError::Chart
            });
        }
        if edit.text_boxed() {
            return Err(EditError::NoTextBox);
        }
    } else if edit.text.is_some() || edit.styled() || edit.text_boxed() {
        return Err(EditError::NoFormat);
    }
    // Turned to or from sideways: the anchor turns with it.
    if let Some(deg) = edit.rotation {
        if sideways(old_rot) != sideways(deg) {
            let b = a.bx(sizes);
            a.set_bx(sizes, turn_box(turn_box(b, old_rot), deg));
        }
    }
    properties(a, edit)?;
    if let Some(name) = &edit.rename {
        a.set_name(name);
    }
    Ok(())
}

// Format.

/// The fill, line, rotation and flips, adjustment handles and effects of an
/// object changed.
fn style(obj: &mut Obj<'_>, edit: &ObjectEdit) -> Result<(), EditError> {
    if !edit.styled() {
        return Ok(());
    }
    let kind = obj.kind();
    let line = edit.line.is_some() || edit.line_width.is_some() || edit.line_dash.is_some();
    let fills = edit.fill.is_some() || edit.gradient.is_some();
    let turn = edit.rotation.is_some() || edit.flip_h.is_some() || edit.flip_v.is_some();
    if (edit.adjust.is_some() || edit.path.is_some())
        && !matches!(kind, Kind::Shape | Kind::Connector)
    {
        return Err(EditError::NotShape);
    }
    if kind == Kind::Group && (edit.effects() || fills || line) {
        return Err(EditError::Group);
    }
    if fills && kind == Kind::Connector {
        return Err(EditError::Line);
    }
    if turn {
        let x = obj.xfrm().ok_or(EditError::NoTransform)?;
        if let Some(deg) = edit.rotation {
            match angle(deg) {
                0 => x.remove_rot(),
                r => x.set_rot(r.to_string()),
            }
        }
        if let Some(on) = edit.flip_h {
            if on {
                x.set_flip_h("1");
            } else {
                x.remove_flip_h();
            }
        }
        if let Some(on) = edit.flip_v {
            if on {
                x.set_flip_v("1");
            } else {
                x.remove_flip_v();
            }
        }
    }
    if kind == Kind::Group {
        return Ok(());
    }
    let pr = obj.sp_pr().ok_or(EditError::NoFormat)?;
    if pr.unknown().child("a:effectDag").is_some() && edit.effects() {
        return Err(EditError::EffectDag);
    }
    if let Some(adjust) = &edit.adjust {
        if pr.unknown().child("a:custGeom").is_some() || pr.geometry().geometry().is_empty() {
            return Err(EditError::NotPreset);
        }
        let list = pr.geometry_mut().adjust_value_list_mut();
        for (name, value) in adjust {
            let fmla = format!("val {value}");
            if let Some(g) = list
                .shape_guide_collection_mut()
                .iter_mut()
                .find(|g| g.name() == name.as_str())
            {
                g.set_fmla(fmla);
            } else {
                let mut g = ShapeGuide::default();
                g.set_name(name.as_str());
                g.set_fmla(fmla);
                list.add_shape_guide_collection(g);
            }
        }
    }
    if let Some(paths) = &edit.path {
        let geom = freeform_geometry(pr.unknown().child("a:custGeom"), paths)?;
        pr.unknown_mut().remove_children("a:custGeom");
        pr.unknown_mut().add_child(geom);
    }
    if let Some(fill) = &edit.fill {
        pr.remove_fill();
        match fill {
            Some(c) => {
                pr.set_solid_fill(solid(c));
            }
            None => {
                pr.set_no_fill(NoFill::default());
            }
        }
    }
    if let Some(g) = &edit.gradient {
        pr.remove_fill();
        pr.set_gradient_fill(gradient_fill(g));
    }
    if line {
        if pr.outline().is_none() {
            pr.set_outline(Outline::default());
        }
        if let Some(ln) = pr.outline_mut() {
            if let Some(pt) = edit.line_width {
                ln.set_width(u32::try_from(emu_pt(pt).max(0)).unwrap_or(u32::MAX));
            }
            if let Some(d) = &edit.line_dash {
                let mut dash = super::super::PresetDash::default();
                dash.set_val(d.parse().map_err(|()| EditError::Dash)?);
                ln.set_preset_dash(dash);
            }
            if let Some(color) = &edit.line {
                ln.remove_fill();
                match color {
                    Some(c) => {
                        ln.set_solid_fill(solid(c));
                    }
                    None => {
                        ln.set_no_fill(NoFill::default());
                    }
                }
            }
        }
    }
    if edit.effects() {
        effects(pr, edit);
    }
    if let Some(b) = &edit.bevel {
        bevel(pr, b.as_ref());
    }
    Ok(())
}

/// A gradient fill as Excel writes one: its stops, linear at its angle or
/// spreading from the center along its path, turning with the shape.
#[allow(clippy::cast_possible_truncation)]
fn gradient_fill(g: &Gradient) -> super::super::GradientFill {
    use super::super::{
        GradientFill,
        GradientPath,
        GradientStop,
        LinearGradientFill,
    };
    let mut fill = GradientFill::default();
    fill.set_rotate_with_shape(true);
    for (pos, color) in &g.stops {
        let mut rgb = RgbColorModelHex::default();
        rgb.set_val(color.as_str());
        let mut stop = GradientStop::default();
        stop.set_position((pos.clamp(0.0, 100.0) * 1000.0).round() as i32);
        stop.set_rgb_color_model_hex(rgb);
        fill.gradient_stop_list_mut().add_gradient_stop(stop);
    }
    if let Some(p) = &g.path {
        fill.set_path(Some(GradientPath {
            path:         p.clone(),
            fill_to_rect: Some([50_000, 50_000, 50_000, 50_000]),
        }));
    } else {
        let mut lin = LinearGradientFill::default();
        lin.set_angle(angle(g.angle) as i32);
        lin.set_scaled(true);
        fill.set_linear_gradient_fill(lin);
    }
    fill
}

/// 面取り (上) set, with the scene Excel puts it in (when there is none), or
/// taken away; the rest of the shape's 3-D (its depth, contour, material)
/// stays, and the scene with it, or with a rotation of its own.
fn bevel(pr: &mut ShapeProperties, b: Option<&Bevel3d>) {
    let pt = |v: f64| emu_pt(v).max(0).to_string();
    // The `a:sp3d` kept without its top bevel, as written (without the
    // namespace declared).
    let rest = pr.unknown().child("a:sp3d").map(|t| {
        let mut xml = t.to_xml().replace(&format!(" xmlns:a=\"{A}\""), "");
        if let Some(s) = xml.find("<a:bevelT") {
            let end = xml[s..].find("/>").map_or(xml.len(), |e| s + e + 2).min(
                xml[s..]
                    .find("</a:bevelT>")
                    .map_or(usize::MAX, |e| s + e + 11),
            );
            xml.replace_range(s..end, "");
        }
        // (One element alone: opened, to take the bevel in.)
        if xml.ends_with("/>") && !xml.contains("</a:sp3d>") {
            xml.truncate(xml.len() - 2);
            xml.push_str("></a:sp3d>");
        }
        xml
    });
    let bare = |xml: &str| xml.starts_with("<a:sp3d/>") || xml.starts_with("<a:sp3d></a:sp3d>");
    pr.unknown_mut().remove_children("a:sp3d");
    let Some(b) = b else {
        if let Some(xml) = rest.filter(|x| !bare(x)) {
            if let Ok(t) = add::kept(&xml) {
                pr.unknown_mut().add_child(t);
            }
        } else {
            let rotated = pr
                .unknown()
                .child("a:scene3d")
                .is_some_and(|t| t.to_xml().contains("<a:rot"));
            if !rotated {
                pr.unknown_mut().remove_children("a:scene3d");
            }
        }
        return;
    };
    let top = format!(
        r#"<a:bevelT w="{}" h="{}"{}/>"#,
        pt(b.width),
        pt(b.height),
        if b.kind.is_empty() || b.kind == "circle" {
            String::new()
        } else {
            format!(r#" prst="{}""#, b.kind)
        }
    );
    let sp3d = match rest {
        Some(xml) if !bare(&xml) => match xml.find('>') {
            Some(s) => format!("{}{top}{}", &xml[..=s], &xml[s + 1..]),
            None => format!("<a:sp3d>{top}</a:sp3d>"),
        },
        _ => format!("<a:sp3d>{top}</a:sp3d>"),
    };
    if pr.unknown().child("a:scene3d").is_none() {
        if let Ok(t) = add::kept(
            r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#,
        ) {
            pr.unknown_mut().add_child(t);
        }
    }
    if let Ok(t) = add::kept(&sp3d) {
        pr.unknown_mut().add_child(t);
    }
}

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// A solid fill of a color (`RRGGBB`).
fn solid(color: &str) -> SolidFill {
    let mut rgb = RgbColorModelHex::default();
    rgb.set_val(color);
    let mut fill = SolidFill::default();
    fill.set_rgb_color_model_hex(rgb);
    fill
}

/// 影, 光彩, 反射 set or taken away in the effect list (made when there is
/// none), the other effects kept.
fn effects(pr: &mut ShapeProperties, edit: &ObjectEdit) {
    if pr.effect_list().is_none() {
        pr.set_effect_list(EffectList::default());
    }
    let Some(list) = pr.effect_list_mut() else {
        return;
    };
    match &edit.glow {
        Some(Some(e)) => {
            if list.glow().is_none() {
                list.set_glow(first_glow());
            }
            if let Some(glow) = list.glow_mut() {
                set_glow(glow, e);
            }
        }
        Some(None) => list.remove_glow(),
        None => {}
    }
    match &edit.shadow {
        Some(Some(e)) => {
            if list.outer_shadow().is_none() {
                list.set_outer_shadow(first_shadow());
            }
            if let Some(shadow) = list.outer_shadow_mut() {
                set_shadow(shadow, e);
            }
        }
        Some(None) => list.remove_outer_shadow(),
        None => {}
    }
    match &edit.reflection {
        Some(Some(e)) => {
            if list.reflection().is_none() {
                list.set_reflection(first_reflection());
            }
            if let Some(reflection) = list.reflection_mut() {
                set_reflection(reflection, e);
            }
        }
        Some(None) => list.remove_reflection(),
        None => {}
    }
    match edit.soft_edge {
        Some(Some(pt)) => {
            let mut soft = super::super::SoftEdge::default();
            soft.set_radius(emu_pt(pt).max(0));
            list.set_soft_edge(soft);
        }
        Some(None) => list.remove_soft_edge(),
        None => {}
    }
}

/// Excel's first preset of 影 (外側 オフセット: 右下).
fn first_shadow() -> OuterShadow {
    let mut black = PresetColor::default();
    black.set_val("black");
    black.set_alpha_last(Some("40000"));
    let mut shadow = OuterShadow::default();
    shadow
        .set_blur_radius("50800")
        .set_distance("38100")
        .set_direction("2700000")
        .set_alignment("tl")
        .set_rotate_with_shape("0")
        .set_preset_color(black);
    shadow
}

/// Excel's first preset of 光彩 (5 pt, アクセント 1).
fn first_glow() -> Glow {
    let mut saturation = PercentageType::default();
    saturation.set_val(175_000);
    let mut accent = SchemeColor::default();
    accent.set_val(SchemeColorValues::Accent1);
    accent.set_saturation_modulation(saturation);
    accent.set_alpha_last(Some(40_000));
    let mut glow = Glow::default();
    glow.set_radius(63_500).set_scheme_color(accent);
    glow
}

/// Excel's first preset of 反射 (弱 接触).
fn first_reflection() -> Reflection {
    let mut reflection = Reflection::default();
    reflection
        .set_blur_radius("6350")
        .set_start_opacity("52000")
        .set_end_opacity("300")
        .set_end_position("35000")
        .set_direction("5400000")
        .set_vertical_ratio("-100000")
        .set_alignment("bl")
        .set_rotate_with_shape("0");
    reflection
}

/// The alpha (`a:alpha/@val`) of a transparency (%): none when opaque.
#[allow(clippy::cast_possible_truncation)]
fn alpha_of(transparency: f64) -> Option<String> {
    let v = ((100.0 - transparency) * 1000.0).round() as i64;
    (v < 100_000).then(|| v.to_string())
}

/// The values given of a shadow set.
fn set_shadow(shadow: &mut OuterShadow, e: &Effect) {
    if let Some(b) = e.blur {
        shadow.set_blur_radius(emu_pt(b).to_string());
    }
    if let Some(d) = e.distance {
        shadow.set_distance(emu_pt(d).to_string());
    }
    if let Some(deg) = e.angle {
        shadow.set_direction(angle(deg).to_string());
    }
    if e.color.is_some() || e.transparency.is_some() {
        shadow
            .color_mut()
            .recolor(e.color.as_deref(), e.transparency.map(alpha_of));
    }
}

/// The values given of a glow set (it has no blur, angle or distance).
fn set_glow(glow: &mut Glow, e: &Effect) {
    if let Some(s) = e.size {
        glow.set_radius(emu_pt(s));
    }
    if e.color.is_some() || e.transparency.is_some() {
        glow.color_mut()
            .recolor(e.color.as_deref(), e.transparency.map(alpha_of));
    }
}

/// The values given of a reflection set (it has no color: its
/// transparency is that of its start, its size how far it reaches).
#[allow(clippy::cast_possible_truncation)]
fn set_reflection(reflection: &mut Reflection, e: &Effect) {
    if let Some(b) = e.blur {
        reflection.set_blur_radius(emu_pt(b).to_string());
    }
    if let Some(d) = e.distance {
        reflection.set_distance(emu_pt(d).to_string());
    }
    if let Some(deg) = e.angle {
        reflection.set_direction(angle(deg).to_string());
    }
    if let Some(t) = e.transparency {
        let start = ((100.0 - t) * 1000.0).round() as i64;
        reflection.set_start_opacity(start.to_string());
    }
    if let Some(s) = e.size {
        let end = (s * 1000.0).round() as i64;
        reflection.set_end_position(end.to_string());
    }
}

// Text.

/// The text body of a new shape (centered), without paragraphs.
fn new_text_body() -> TextBody {
    let mut pr = BodyProperties::default();
    pr.set_vert_overflow("clip")
        .set_horz_overflow("clip")
        .set_rtl_col("0")
        .set_anchor("ctr");
    let mut body = TextBody::default();
    body.set_body_properties(pr);
    body
}

/// The run properties of a new shape's text.
fn new_run_properties() -> RunProperties {
    let mut rpr = RunProperties::default();
    rpr.set_kumimoji("1")
        .set_language("ja-JP")
        .set_alternative_language("en-US")
        .set_sz("1100");
    rpr
}

/// A paragraph aligned so (`algn`).
fn aligned(algn: TextAlignmentTypeValues) -> Paragraph {
    let mut ppr = ParagraphProperties::default();
    ppr.set_alignment(algn);
    let mut p = Paragraph::default();
    p.set_paragraph_properties(ppr);
    p
}

/// The paragraphs of a text, one a line: each with the paragraph
/// properties of `like` (or centered, `centered`), its runs with `rpr`.
fn paragraphs(
    text: &str,
    like: Option<&Paragraph>,
    centered: bool,
    rpr: Option<&RunProperties>,
) -> Vec<Paragraph> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.split('\n')
        .map(|line| {
            let mut p = match like {
                Some(like) => {
                    let mut p = Paragraph::default();
                    p.set_paragraph_properties(like.paragraph_properties().clone());
                    p.set_has_properties(like.has_properties());
                    p
                }
                None if centered => aligned(TextAlignmentTypeValues::Center),
                None => Paragraph::default(),
            };
            if line.is_empty() {
                p.set_end_para_run_properties(new_run_properties());
            } else {
                let mut run = Run::default();
                run.set_text(line);
                run.set_run_properties(rpr.cloned().unwrap_or_else(new_run_properties));
                p.add_run(run);
            }
            p
        })
        .collect()
}

/// The text of a shape replaced: its paragraphs, one a line, keep the first
/// one's paragraph properties and the first run's properties (the font, the
/// alignment); the body's properties stay. A shape without a text body
/// gets one, centered as a new shape's.
fn set_text(sp: &mut Shape, text: &str) {
    let Some(body) = sp.text_body_mut() else {
        let mut body = new_text_body();
        *body.paragraph_mut() = paragraphs(text, None, true, None);
        sp.set_text_body(body);
        return;
    };
    let paras = body.paragraph();
    let like = paras.first().filter(|p| p.has_properties()).cloned();
    let rpr = paras
        .iter()
        .find_map(|p| p.run().first().map(|r| r.run_properties().clone()));
    *body.paragraph_mut() = paragraphs(text, like.as_ref(), false, rpr.as_ref());
}

/// The text box of a shape changed (its `bodyPr`): the vertical alignment,
/// the wrapping, the margins, the text let out of the shape or not, the
/// shape sized to its text or not. A shape without a text body gets one,
/// empty.
fn text_box(obj: &mut Obj<'_>, edit: &ObjectEdit) -> Result<(), EditError> {
    if !edit.text_boxed() {
        return Ok(());
    }
    let Obj::Shape(sp) = obj else {
        return Err(EditError::NoTextBox);
    };
    if sp.text_body().is_none() {
        let mut body = new_text_body();
        body.add_paragraph(aligned(TextAlignmentTypeValues::Center));
        sp.set_text_body(body);
    }
    let Some(body) = sp.text_body_mut() else {
        return Ok(());
    };
    if let Some(f) = &edit.font {
        set_font(body, f);
    }
    let pr = body.body_properties_mut();
    if let Some(a) = &edit.text_anchor {
        pr.set_anchor(a.as_str());
    }
    if let Some(w) = edit.text_wrap {
        pr.set_wrap(if w {
            TextWrappingValues::Square
        } else {
            TextWrappingValues::None
        });
    }
    if let Some(v) = &edit.vert_overflow {
        pr.set_vert_overflow(v.as_str());
    }
    if let Some(h) = &edit.horz_overflow {
        pr.set_horz_overflow(h.as_str());
    }
    if let Some([l, t, r, b]) = edit.inset {
        let ins = |pt: f64| i32::try_from(emu_pt(pt)).unwrap_or(i32::MAX);
        if let Some(v) = l {
            pr.set_left_inset(ins(v));
        }
        if let Some(v) = t {
            pr.set_top_inset(ins(v));
        }
        if let Some(v) = r {
            pr.set_right_inset(ins(v));
        }
        if let Some(v) = b {
            pr.set_bottom_inset(ins(v));
        }
    }
    if let Some(on) = edit.text_auto_fit {
        pr.set_sized_to_text(on);
    }
    Ok(())
}

/// The characters of a text body (its runs and the ends of its paragraphs)
/// given the font.
#[allow(clippy::cast_possible_truncation)]
fn set_font(body: &mut TextBody, f: &TextFont) {
    let flag = |on: bool| if on { "1" } else { "0" };
    let set = |rpr: &mut RunProperties| {
        if let Some(p) = f.size {
            rpr.set_sz(((p * 100.0).round() as i64).to_string());
        }
        if let Some(b) = f.bold {
            rpr.set_bold(flag(b));
        }
        if let Some(i) = f.italic {
            rpr.set_italic(flag(i));
        }
        if let Some(u) = f.underline {
            rpr.unknown_mut()
                .set_attribute("u", Some(if u { "sng" } else { "none" }));
        }
        if let Some(color) = &f.color {
            rpr.remove_fill();
            rpr.set_solid_fill(solid(color));
        }
        if let Some(face) = &f.name {
            let mut font = TextFontType::default();
            font.set_typeface(face.as_str());
            rpr.remove_fonts();
            rpr.set_latin_font(font.clone());
            rpr.set_east_asian_font(font);
        }
    };
    for p in body.paragraph_mut() {
        for r in p.run_mut() {
            set(r.run_properties_mut());
        }
        if p.end_para_run_properties().is_none() && p.run().is_empty() {
            p.set_end_para_run_properties(new_run_properties());
        }
        if let Some(end) = p.end_para_run_properties_mut() {
            set(end);
        }
    }
}

// Groups.

/// A rectangle of a transform: offset and size.
type Rect = ((f64, f64), (f64, f64));

/// A map of the coordinates of a group's objects onto the sheet
/// (px = t + c × s).
#[derive(Clone, Copy)]
struct Map {
    t: (f64, f64),
    s: (f64, f64),
}

impl Map {
    /// The map of the coordinates of the objects of the group whose own
    /// rectangle (in this map's coordinates) is `own` and the rectangle of
    /// its objects `ch`.
    fn into(self, own: Rect, ch: Rect) -> Map {
        let k = |e: f64, c: f64| if c > 0.0 { e / c } else { 1.0 };
        let (kx, ky) = (k(own.1.0, ch.1.0), k(own.1.1, ch.1.1));
        Map {
            t: (
                self.t.0 + (own.0.0 - ch.0.0 * kx) * self.s.0,
                self.t.1 + (own.0.1 - ch.0.1 * ky) * self.s.1,
            ),
            s: (self.s.0 * kx, self.s.1 * ky),
        }
    }

    fn bx(self, r: Rect) -> Bx {
        (
            self.t.0 + r.0.0 * self.s.0,
            self.t.1 + r.0.1 * self.s.1,
            self.t.0 + (r.0.0 + r.1.0) * self.s.0,
            self.t.1 + (r.0.1 + r.1.1) * self.s.1,
        )
    }
}

#[allow(clippy::cast_precision_loss)]
fn xfrm_rect(x: &Transform2D) -> Rect {
    (
        (x.offset().x() as f64, x.offset().y() as f64),
        (x.extents().cx() as f64, x.extents().cy() as f64),
    )
}

/// The group's own rectangle and that of its objects (a group without
/// `chOff`/`chExt` has its objects in its own coordinates).
#[allow(clippy::cast_precision_loss)]
fn group_rects(g: &GroupShape) -> Option<(Rect, Rect)> {
    let x = g.group_shape_properties().transform2d()?;
    let own = xfrm_rect(x);
    let ch = match (x.child_offset(), x.child_extents()) {
        (Some(o), Some(e)) if e.cx() > 0 && e.cy() > 0 => {
            ((o.x() as f64, o.y() as f64), (e.cx() as f64, e.cy() as f64))
        }
        _ => own,
    };
    Some((own, ch))
}

/// The rectangle of an item of a group (its transform's).
fn item_rect(item: &GroupItem) -> Option<Rect> {
    let x = match item {
        GroupItem::Shape(v) => v.shape_properties().transform2d(),
        GroupItem::Connector(v) => v.shape_properties().transform2d(),
        GroupItem::Picture(v) => v.shape_properties().transform2d(),
        GroupItem::Group(v) => v.group_shape_properties().transform2d(),
        GroupItem::Other(tree) => return other_rect(tree),
    }?;
    Some(xfrm_rect(x))
}

/// The rectangle of an item of a group the model does not read.
fn other_rect(tree: &Tree) -> Option<Rect> {
    let mut obj = tree.document_element()?;
    // (`mc:AlternateContent`: its choice's.)
    while !tree.local_name(obj).is_some_and(|l| OBJECTS.contains(&l)) {
        obj = tree.child_elements(obj).next()?;
    }
    let x = tree
        .child_elements(obj)
        .find(|&c| matches!(tree.local_name(c), Some("spPr" | "grpSpPr")))
        .and_then(|p| child(tree, p, "xfrm"))
        .or_else(|| child(tree, obj, "xfrm"))?;
    let n = |node: Node, a: &str| -> Option<f64> { tree.attribute(node, a)?.parse().ok() };
    let off = child(tree, x, "off")?;
    let ext = child(tree, x, "ext")?;
    Some(((n(off, "x")?, n(off, "y")?), (n(ext, "cx")?, n(ext, "cy")?)))
}

/// The id of an item of a group.
fn item_id(item: &GroupItem) -> Option<u32> {
    match item {
        GroupItem::Other(tree) => tree
            .descendants(tree.root())
            .find(|&n| tree.local_name(n) == Some("cNvPr"))
            .and_then(|n| tree.attribute(n, "id")?.parse().ok()),
        _ => item
            .non_visual_drawing_properties()
            .map(NonVisualDrawingProperties::id),
    }
}

/// Where the object `id` is in a group: the items of the groups down to the
/// one that holds it, and its item there.
fn member_path(g: &GroupShape, id: u32, path: &mut Vec<usize>) -> bool {
    for (i, item) in g.items().iter().enumerate() {
        path.push(i);
        if item_id(item) == Some(id) {
            return true;
        }
        if let GroupItem::Group(inner) = item {
            if member_path(inner, id, path) {
                return true;
            }
        }
        path.pop();
    }
    false
}

/// The name of the object `id` of a group (in it or in a group in it).
fn member_name(g: &GroupShape, id: u32) -> Option<String> {
    for item in g.items() {
        if item_id(item) == Some(id) {
            let mut names = Vec::new();
            match item {
                GroupItem::Group(inner) => group_names(inner, &mut names),
                GroupItem::Other(tree) => tree_names(tree, tree.root(), &mut names),
                _ => names.extend(
                    item.non_visual_drawing_properties()
                        .map(|nv| nv.name().to_string()),
                ),
            }
            return names.into_iter().next();
        }
        if let GroupItem::Group(inner) = item {
            if let Some(name) = member_name(inner, id) {
                return Some(name);
            }
        }
    }
    None
}

/// The group at the end of `path` (items of groups) from `top`.
fn group_at<'a>(top: &'a mut GroupShape, path: &[usize]) -> &'a mut GroupShape {
    let mut g = top;
    for &i in path {
        g = match &mut g.items_mut()[i] {
            GroupItem::Group(inner) => inner,
            _ => unreachable!("a path goes through groups"),
        };
    }
    g
}

fn group_at_ref<'a>(top: &'a GroupShape, path: &[usize]) -> &'a GroupShape {
    let mut g = top;
    for &i in path {
        g = match &g.items()[i] {
            GroupItem::Group(inner) => inner,
            _ => unreachable!("a path goes through groups"),
        };
    }
    g
}

#[allow(clippy::cast_possible_truncation)]
fn set_rect(x: &mut Transform2D, r: Rect, child_rect: bool) {
    if child_rect {
        if let Some(o) = x.child_offset_mut() {
            o.set_x(r.0.0 as i64);
            o.set_y(r.0.1 as i64);
        }
        if let Some(e) = x.child_extents_mut() {
            e.set_cx(r.1.0 as i64);
            e.set_cy(r.1.1 as i64);
        }
    } else {
        x.offset_mut().set_x(r.0.0 as i64);
        x.offset_mut().set_y(r.0.1 as i64);
        x.extents_mut().set_cx(r.1.0 as i64);
        x.extents_mut().set_cy(r.1.1 as i64);
    }
}

fn round(r: Rect) -> Rect {
    (
        (r.0.0.round(), r.0.1.round()),
        (r.1.0.round().max(0.0), r.1.1.round().max(0.0)),
    )
}

/// The object at `path` of the group of an anchor changed: moved and sized
/// (in the group's coordinates, the groups made larger where it goes out of
/// them, as Excel does), given a text, a format, a name… (deleted by the
/// caller).
fn edit_member(
    anchor: &mut DrawingAnchor,
    path: &[usize],
    sizes: &Sizes,
    edit: &ObjectEdit,
) -> Result<(), EditError> {
    let (groups, member) = path.split_at(path.len() - 1);
    let member = member[0];
    if let Some(p) = &edit.place {
        let top_box = anchor.bx(sizes);
        let Some(Obj::Group(top)) = anchor.obj() else {
            return Err(EditError::NotFound);
        };
        let (top_own, _) = group_rects(top).ok_or(EditError::NoPosition)?;
        let per = |e: f64, c: f64| if e > 0.0 { c / e } else { 1.0 / EMU_PX };
        let sheet_map = Map {
            t: (
                top_box.0 - top_own.0.0 * per(top_own.1.0, top_box.2 - top_box.0),
                top_box.1 - top_own.0.1 * per(top_own.1.1, top_box.3 - top_box.1),
            ),
            s: (
                per(top_own.1.0, top_box.2 - top_box.0),
                per(top_own.1.1, top_box.3 - top_box.1),
            ),
        };
        // The map of each group's objects onto the sheet, from the top one.
        let mut maps = vec![sheet_map];
        for level in 0..=groups.len() {
            let (own, ch) = group_rects(group_at_ref(top, &groups[..level])).unwrap_or_default();
            let last = maps[maps.len() - 1];
            maps.push(last.into(own, ch));
        }
        let inner = maps[maps.len() - 1];
        let holder = group_at(top, groups);
        let was = item_rect(&holder.items()[member]).ok_or(EditError::NoPosition)?;
        let now = inner.bx(was);
        let new_box = box_of(sizes, p, (now.2 - now.0, now.3 - now.1));
        let nonzero = |v: f64| if v == 0.0 { 1.0 } else { v };
        let rect = round((
            (
                (new_box.0 - inner.t.0) / nonzero(inner.s.0),
                (new_box.1 - inner.t.1) / nonzero(inner.s.1),
            ),
            (
                (new_box.2 - new_box.0) / nonzero(inner.s.0),
                (new_box.3 - new_box.1) / nonzero(inner.s.1),
            ),
        ));
        {
            let mut obj = item_obj(&mut holder.items_mut()[member]).ok_or(EditError::KeptOnly)?;
            let x = obj.xfrm().ok_or(EditError::NoPosition)?;
            set_rect(x, rect, false);
        }
        // The groups made larger where it goes out of them, from the one
        // that holds it up.
        let mut child_rect = (member, rect);
        let mut top_own_new = None;
        for level in (0..=groups.len()).rev() {
            let group = group_at(top, &groups[..level]);
            let Some((own, ch)) = group_rects(group) else {
                break;
            };
            let mut lo = ch.0;
            let mut hi = (ch.0.0 + ch.1.0, ch.0.1 + ch.1.1);
            for (i, item) in group.items().iter().enumerate() {
                let r = if i == child_rect.0 {
                    child_rect.1
                } else {
                    match item_rect(item) {
                        Some(r) => r,
                        None => continue,
                    }
                };
                lo = (lo.0.min(r.0.0), lo.1.min(r.0.1));
                hi = (hi.0.max(r.0.0 + r.1.0), hi.1.max(r.0.1 + r.1.1));
            }
            let new_ch: Rect = (lo, (hi.0 - lo.0, hi.1 - lo.1));
            if new_ch == ch {
                break;
            }
            let k = |e: f64, c: f64| if c > 0.0 { e / c } else { 1.0 };
            let (kx, ky) = (k(own.1.0, ch.1.0), k(own.1.1, ch.1.1));
            let new_own = round((
                (
                    own.0.0 + (new_ch.0.0 - ch.0.0) * kx,
                    own.0.1 + (new_ch.0.1 - ch.0.1) * ky,
                ),
                (new_ch.1.0 * kx, new_ch.1.1 * ky),
            ));
            let Some(gx) = group.group_shape_properties_mut().transform2d_mut() else {
                break;
            };
            set_rect(gx, new_own, false);
            set_rect(gx, round(new_ch), true);
            if level == 0 {
                top_own_new = Some(new_own);
            } else {
                child_rect = (groups[level - 1], new_own);
            }
        }
        // The top group's anchor: its new box on the sheet.
        if let Some(r) = top_own_new {
            anchor.set_bx(sizes, maps[0].bx(r));
        }
    }
    let Some(Obj::Group(top)) = anchor.obj() else {
        return Err(EditError::NotFound);
    };
    let holder = group_at(top, groups);
    let mut obj = item_obj(&mut holder.items_mut()[member]).ok_or(EditError::KeptOnly)?;
    if let Some(text) = &edit.text {
        let Obj::Shape(sp) = &mut obj else {
            return Err(EditError::NoText);
        };
        set_text(sp, text);
    }
    style(&mut obj, edit)?;
    text_box(&mut obj, edit)?;
    if let Some(on) = edit.lock_text {
        let Obj::Shape(sp) = &mut obj else {
            return Err(EditError::NoTextBox);
        };
        sp.set_locks_text((!on).then_some(false));
    }
    if let Some(m) = &edit.macro_name {
        if obj.kind() == Kind::Group {
            return Err(EditError::NoMacro);
        }
        obj.set_macro(
            &m.as_deref()
                .map(crate::structs::control_edit::macro_value)
                .unwrap_or_default(),
        );
    }
    if let Some(name) = &edit.rename {
        obj.nv().set_name(name.as_str());
    }
    if let Some(h) = edit.hidden {
        obj.nv().set_hidden(h);
    }
    Ok(())
}

// The drawing.

impl DrawingItem {
    /// The id and name of its object (its `cNvPr`'s).
    fn id_name(&self) -> Option<(u32, String)> {
        self.first().and_then(|a| content_id_name(a.content()))
    }

    /// Whether it is a form or `ActiveX` control (its mirror).
    fn is_control(&self) -> bool {
        match self {
            Self::Alternate(alternate) => {
                alternate.anchors().any(|a| a.content().mirrors_control())
            }
            Self::Anchor(_) => false,
        }
    }

    /// The control (or embedded object) it is the mirror of: the number of
    /// its VML shape.
    fn control(&self) -> Option<ShapeId> {
        match self {
            Self::Alternate(alternate) => alternate
                .anchors()
                .find_map(|a| a.content().control_shape_id()),
            Self::Anchor(_) => None,
        }
    }

    /// The group it is.
    fn group(&self) -> Option<&GroupShape> {
        self.first().and_then(DrawingAnchor::group_shape)
    }

    /// Its anchors: itself, or those of an `mc:AlternateContent` (of the
    /// choice and of the fallback).
    fn each_anchor_mut(
        &mut self,
        f: &mut dyn FnMut(&mut DrawingAnchor) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        match self {
            Self::Anchor(a) => f(a),
            Self::Alternate(alternate) => alternate.anchors_mut().try_for_each(f),
        }
    }
}

impl WorksheetDrawing {
    /// Where the `i`-th `mc:AlternateContent` is among the children of the
    /// drawing.
    fn alternate_index(&self, i: usize) -> Option<usize> {
        self.items()
            .iter()
            .enumerate()
            .filter(|(_, item)| item.alternate().is_some())
            .nth(i)
            .map(|(at, _)| at)
    }

    /// Where the object `id` is among the children of the drawing.
    pub(crate) fn index_of(&self, id: u32) -> Option<usize> {
        self.items()
            .iter()
            .position(|item| item.id_name().is_some_and(|n| n.0 == id))
    }

    /// The object `which` changed as Excel changes it (see [`ObjectEdit`]):
    /// moved and sized on the sheet whose columns and rows are `sizes`,
    /// given a text, a format, its properties, put elsewhere among the
    /// others, renamed, hidden, or deleted (`edit.delete`; the rest is then
    /// not changed). An object of a group (found by its id) is changed in
    /// the group, deleted with the groups it was the last object of.
    ///
    /// # Errors
    ///
    /// When there is no such object, or it cannot be changed so: nothing is
    /// changed then.
    pub fn edit_object(
        &mut self,
        sizes: &Sizes,
        which: Which<'_>,
        edit: &ObjectEdit,
    ) -> Result<(), EditError> {
        let is_it = |item: &DrawingItem| {
            item.id_name().is_some_and(|(id, name)| match which {
                Which::Id(n) => id == n.0,
                Which::Name(n) => name == n,
            })
        };
        // A name no other object has (Excel and VBA tell them apart by it,
        // whatever its case).
        if let Some(new) = &edit.rename {
            let own = match which {
                Which::Name(n) => Some(n.to_string()),
                Which::Id(id) => self.name_of(id.0),
            };
            let new = new.to_lowercase();
            let same = |n: &String| n.to_lowercase() == new;
            let taken = self.object_names().iter().filter(|n| same(n)).count();
            if taken > usize::from(own.as_ref().is_some_and(same)) {
                return Err(EditError::NameTaken);
            }
        }
        let Some(at) = self.items().iter().position(is_it) else {
            return match which {
                Which::Id(id) => self.edit_group_member(sizes, id.0, edit),
                Which::Name(_) => Err(EditError::NotFound),
            };
        };
        if self.items()[at].is_control() {
            return Err(EditError::Control);
        }
        if edit.delete {
            self.items_mut().remove(at);
            return Ok(());
        }
        // (Changed in a copy: nothing is changed when it cannot be.)
        let mut item = self.items()[at].clone();
        item.each_anchor_mut(&mut |anchor| {
            edit_model(anchor, sizes, edit)?;
            if let Some(p) = &edit.placement {
                // An object whose オブジェクトの位置関係 is set is saved with
                // an anchor of two cells, as Excel saves it (one at a point
                // of the sheet: over the cells it is over).
                make_two_cell(anchor, sizes);
                anchor.set_edit_as(p);
            }
            Ok(())
        })?;
        self.items_mut()[at] = item;
        if let Some(order) = edit.order {
            self.reorder(at, order);
        }
        Ok(())
    }

    /// The object at `at` put elsewhere among the others.
    fn reorder(&mut self, at: usize, order: Order) {
        reorder_items(self.items_mut(), at, order);
    }

    /// The object `id` of a group changed (see [`Self::edit_object`]).
    fn edit_group_member(
        &mut self,
        sizes: &Sizes,
        id: u32,
        edit: &ObjectEdit,
    ) -> Result<(), EditError> {
        let holds = |g: &GroupShape| member_path(g, id, &mut Vec::new());
        let Some(at) = self
            .items()
            .iter()
            .position(|item| item.group().is_some_and(holds))
        else {
            return Err(EditError::NotFound);
        };
        if edit.placement.is_some() || edit.print.is_some() || edit.locked.is_some() {
            return Err(EditError::InGroup);
        }
        // (In each of its anchors that has it; changed in a copy.)
        let mut item = self.items()[at].clone();
        let mut emptied = false;
        item.each_anchor_mut(&mut |anchor| {
            let mut path = Vec::new();
            if !anchor
                .group_shape()
                .is_some_and(|g| member_path(g, id, &mut path))
            {
                return Ok(());
            }
            if edit.delete {
                // (The groups it was the last object of go with it, the top
                // one with its anchor.)
                if let Some(top) = anchor.group_shape_mut() {
                    emptied |= remove_member(top, &path);
                }
                Ok(())
            } else {
                edit_member(anchor, &path, sizes, edit)?;
                // Put elsewhere among the objects of its group (as the
                // selection pane of Excel moves it).
                if let (Some(order), Some(Obj::Group(top))) = (edit.order, anchor.obj()) {
                    let (groups, member) = path.split_at(path.len() - 1);
                    reorder_items(group_at(top, groups).items_mut(), member[0], order);
                }
                Ok(())
            }
        })?;
        if emptied {
            self.items_mut().remove(at);
        } else {
            self.items_mut()[at] = item;
        }
        Ok(())
    }
}

/// The item at `at` of `items` (in drawing order: the last one on top) put
/// elsewhere among them.
fn reorder_items<T>(items: &mut Vec<T>, at: usize, order: Order) {
    let n = items.len();
    if at >= n {
        return;
    }
    let to = match order {
        Order::Front => n - 1,
        Order::Forward => (at + 1).min(n - 1),
        Order::Backward => at.saturating_sub(1),
        Order::Back => 0,
    };
    if to != at {
        let item = items.remove(at);
        items.insert(to, item);
    }
}

/// An anchor of two cells over the box `b` (on the sheet), made by `make`
/// from its markers.
fn two_cell_at(
    sizes: &Sizes,
    b: Bx,
    make: impl FnOnce(MarkerType, MarkerType) -> TwoCellAnchor,
) -> TwoCellAnchor {
    let b = on_sheet(b);
    let (mut from, mut to) = (MarkerType::default(), MarkerType::default());
    set_marker(&mut from, sizes, b.0, b.1);
    set_marker(&mut to, sizes, b.2, b.3);
    make(from, to)
}

/// An anchor of one cell or at a point of the sheet made one of two cells
/// over the same box.
fn make_two_cell(a: &mut DrawingAnchor, sizes: &Sizes) {
    let b = a.bx(sizes);
    let two = match a {
        DrawingAnchor::Two(_) => return,
        DrawingAnchor::One(one) => {
            let one = std::mem::take(one);
            two_cell_at(sizes, b, |from, to| one.into_two_cell(from, to))
        }
        DrawingAnchor::Absolute(abs) => {
            let abs = std::mem::take(abs);
            two_cell_at(sizes, b, |from, to| abs.into_two_cell(from, to))
        }
    };
    *a = DrawingAnchor::Two(two);
}

/// The object at `path` of the group `top` taken away, with the groups it
/// was the last object of; true when that is `top` itself.
fn remove_member(top: &mut GroupShape, path: &[usize]) -> bool {
    let mut cut = path.len() - 1;
    loop {
        if group_at_ref(top, &path[..cut]).items().len() > 1 {
            break;
        }
        if cut == 0 {
            return true;
        }
        cut -= 1;
    }
    group_at(top, &path[..cut]).items_mut().remove(path[cut]);
    false
}

// The mirrors of the controls.

/// The names of the objects (`cNvPr`) of an element as read.
fn tree_names(tree: &Tree, node: Node, out: &mut Vec<String>) {
    out.extend(
        tree.descendants(node)
            .filter(|&n| tree.local_name(n) == Some("cNvPr"))
            .filter_map(|n| tree.attribute(n, "name").map(str::to_string)),
    );
}

fn group_names(g: &GroupShape, out: &mut Vec<String>) {
    out.push(
        g.non_visual_group_shape_properties()
            .non_visual_drawing_properties()
            .name()
            .to_string(),
    );
    for item in g.items() {
        match item {
            GroupItem::Group(inner) => group_names(inner, out),
            GroupItem::Other(tree) => tree_names(tree, tree.root(), out),
            _ => out.extend(
                item.non_visual_drawing_properties()
                    .map(|nv| nv.name().to_string()),
            ),
        }
    }
}

/// The settings of a control's mirror changed: オブジェクトの位置関係 (an
/// anchor of two cells'), 印刷, ロック, テキストのロック.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MirrorSettings<'a> {
    pub(crate) placement: Option<&'a EditAsValues>,
    pub(crate) print:     Option<bool>,
    pub(crate) locked:    Option<bool>,
    pub(crate) lock_text: Option<bool>,
}

/// Whether the object of an anchor is the mirror of the control `id`.
fn mirrors_id(c: &super::AnchorContent, id: ShapeId) -> bool {
    c.shape.as_ref().is_some_and(|s| {
        s.non_visual_shape_properties()
            .non_visual_drawing_properties()
            .control_shape_id()
            == Some(id)
    })
}

impl WorksheetDrawing {
    /// Where the mirror of the control whose shape is `id` (1025 of
    /// `_x0000_s1025`) is: the `mc:AlternateContent` (of
    /// `alternate_content_collection`) Excel 2010 and later write it in
    /// (those written without one are read into one).
    pub(crate) fn control_mirror(&self, id: ShapeId) -> Option<usize> {
        self.alternate_content_collection()
            .iter()
            .position(|k| k.anchors().any(|a| mirrors_id(a.content(), id)))
    }

    /// The name of the mirror of the control (or embedded object) whose
    /// shape is `id`.
    pub(crate) fn mirror_name(&self, id: ShapeId) -> Option<String> {
        self.alternate_content_collection()
            .iter()
            .flat_map(|k| k.anchors())
            .map(DrawingAnchor::content)
            .find(|c| mirrors_id(c, id))
            .and_then(|c| c.shape.as_ref())
            .map(|s| {
                s.non_visual_shape_properties()
                    .non_visual_drawing_properties()
                    .name()
                    .to_string()
            })
            .filter(|name| !name.is_empty())
    }

    /// The number of the shape of the control whose mirror in the drawing
    /// is named `name` (1025 of `_x0000_s1025`).
    pub(crate) fn mirror_named(&self, name: &str) -> Option<ShapeId> {
        self.alternate_content_collection()
            .iter()
            .flat_map(|k| k.anchors())
            .map(DrawingAnchor::content)
            .find_map(|c| {
                let nv = c
                    .shape
                    .as_ref()?
                    .non_visual_shape_properties()
                    .non_visual_drawing_properties();
                nv.control_shape_id().filter(|_| nv.name() == name)
            })
    }

    /// The name of the object `id` (one of a group too).
    fn name_of(&self, id: u32) -> Option<String> {
        for item in self.items() {
            if let Some((i, name)) = item.id_name() {
                if i == id {
                    return Some(name);
                }
            }
            if let Some(g) = item.group() {
                if let Some(name) = member_name(g, id) {
                    return Some(name);
                }
            }
        }
        None
    }

    /// The names of the objects of the drawing (and of those in groups).
    pub(crate) fn object_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for item in self.items() {
            match item.group() {
                Some(g) => group_names(g, &mut out),
                None => out.extend(item.id_name().map(|n| n.1)),
            }
        }
        out
    }

    /// Each anchor of the mirror `m` of the control `id` changed with `f`.
    fn each_mirror_anchor(
        &mut self,
        m: Option<usize>,
        id: ShapeId,
        f: &mut dyn FnMut(&mut DrawingAnchor),
    ) {
        match m {
            None => {}
            Some(i) => {
                let Some(alternate) = self.alternate_content_collection_mut().into_iter().nth(i)
                else {
                    return;
                };
                for anchor in alternate.anchors_mut() {
                    if mirrors_id(anchor.content(), id) {
                        f(anchor);
                    }
                }
            }
        }
    }

    /// The mirror `m` of the control `id` moved and sized to the box `b`
    /// (px): every anchor of it, and the transforms of their objects.
    pub(crate) fn place_mirror(&mut self, m: Option<usize>, id: ShapeId, sizes: &Sizes, b: Bx) {
        self.each_mirror_anchor(m, id, &mut |a| {
            a.set_bx(sizes, b);
            a.set_xfrm(b);
        });
    }

    /// The names the mirror `m` of the control `id` has.
    pub(crate) fn mirror_names(&mut self, m: Option<usize>, id: ShapeId) -> Vec<String> {
        let mut out = Vec::new();
        self.each_mirror_anchor(m, id, &mut |a| {
            if let Some(mut o) = a.obj() {
                out.push(o.nv().name().to_string());
            }
        });
        out
    }

    /// The mirror `m` of the control `id` named `name`.
    pub(crate) fn rename_mirror(&mut self, m: Option<usize>, id: ShapeId, name: &str) {
        self.each_mirror_anchor(m, id, &mut |a| a.set_name(name));
    }

    /// The text of the mirror `m` of the control `id` replaced (its
    /// shapes').
    pub(crate) fn mirror_text(&mut self, m: Option<usize>, id: ShapeId, text: &str) {
        self.each_mirror_anchor(m, id, &mut |a| {
            if let Some(Obj::Shape(sp)) = a.obj() {
                set_text(sp, text);
            }
        });
    }

    /// The settings of the mirror `m` of the control `id` changed: its
    /// anchor's `editAs` (of two cells), its `clientData`'s
    /// `fPrintsWithSheet` and `fLocksWithSheet`, its shape's `fLocksText`
    /// ("0" when off).
    pub(crate) fn mirror_settings(&mut self, m: Option<usize>, id: ShapeId, s: MirrorSettings<'_>) {
        self.each_mirror_anchor(m, id, &mut |a| {
            if let Some(p) = s.placement {
                a.set_edit_as(p);
            }
            if s.print.is_some() || s.locked.is_some() {
                a.set_client(s.print, s.locked);
            }
            if let Some(on) = s.lock_text {
                if a.kind() == Some(Kind::Shape) {
                    a.set_locks_text(on);
                }
            }
        });
    }

    /// The text of the mirror `m` of the form button `id` formatted as its
    /// VML text box: its runs' font, its paragraphs' alignment, its body's
    /// vertical anchor and insets.
    pub(crate) fn mirror_format(&mut self, m: Option<usize>, id: ShapeId, f: &MirrorFormat<'_>) {
        self.each_mirror_anchor(m, id, &mut |a| {
            if let Some(Obj::Shape(sp)) = a.obj() {
                if let Some(body) = sp.text_body_mut() {
                    format_text(body, f);
                }
            }
        });
    }

    /// The mirror `m` taken away.
    pub(crate) fn remove_mirror(&mut self, m: Option<usize>) {
        match m {
            None => {}
            Some(i) => {
                if let Some(at) = self.alternate_index(i) {
                    self.items_mut().remove(at);
                }
            }
        }
    }

    /// The mirror `m` put elsewhere among the objects drawn over one
    /// another.
    pub(crate) fn reorder_mirror(&mut self, m: Option<usize>, order: Order) {
        if let Some(at) = m.and_then(|i| self.alternate_index(i)) {
            self.reorder(at, order);
        }
    }
}

/// How the text of a control's mirror is formatted (`None`: as it is): its
/// font and alignment, its vertical anchor, its insets (pt; `inset_auto`:
/// Excel's).
#[derive(Clone, Debug, Default)]
pub(crate) struct MirrorFormat<'a> {
    pub(crate) style:      Option<&'a crate::structs::control_edit::BoxStyle>,
    pub(crate) valign:     Option<&'a str>,
    pub(crate) inset:      Option<[Option<f64>; 4]>,
    pub(crate) inset_auto: Option<bool>,
}

/// A text body formatted as `f` says: its body's vertical anchor and
/// insets, its paragraphs' alignment, its runs' (and the ends of its
/// paragraphs') font.
#[allow(clippy::cast_possible_truncation)]
fn format_text(body: &mut TextBody, f: &MirrorFormat<'_>) {
    let pr = body.body_properties_mut();
    if let Some(v) = f.valign {
        pr.set_anchor(match v {
            "top" => "t",
            "bottom" => "b",
            "justify" => "just",
            "distributed" => "dist",
            _ => "ctr",
        });
    }
    if f.inset.is_some() || f.inset_auto.is_some() {
        let auto = f.inset_auto.unwrap_or(false) && f.inset.is_none();
        let four = f.inset.unwrap_or([None; 4]);
        let inset = |i: usize| {
            if auto {
                Some(27432)
            } else {
                four[i].map(|pt| (pt * 12700.0).round() as i32)
            }
        };
        if let Some(v) = inset(0) {
            pr.set_left_inset(v);
        }
        if let Some(v) = inset(1) {
            pr.set_top_inset(v);
        }
        if let Some(v) = inset(2) {
            pr.set_right_inset(v);
        }
        if let Some(v) = inset(3) {
            pr.set_bottom_inset(v);
        }
    }
    let Some(st) = f.style else {
        return;
    };
    let algn = st.align.as_deref().map(|v| match v {
        "center" => TextAlignmentTypeValues::Center,
        "right" => TextAlignmentTypeValues::Right,
        "justify" => TextAlignmentTypeValues::Justified,
        "distributed" => TextAlignmentTypeValues::Distributed,
        _ => TextAlignmentTypeValues::Left,
    });
    let fill = st
        .color
        .as_ref()
        .map(|c| c.clone().unwrap_or_else(|| "000000".to_string()));
    let fonted = st.size.is_some()
        || st.bold.is_some()
        || st.italic.is_some()
        || st.underline.is_some()
        || st.strike.is_some()
        || fill.is_some()
        || st.face.is_some();
    let flag = |on: bool| if on { "1" } else { "0" };
    let run_props = |rpr: &mut RunProperties| {
        if let Some(p) = st.size {
            rpr.set_sz(((p * 100.0).round() as i64).to_string());
        }
        if let Some(b) = st.bold {
            rpr.set_bold(flag(b));
        }
        if let Some(i) = st.italic {
            rpr.set_italic(flag(i));
        }
        if let Some(u) = st.underline {
            rpr.unknown_mut()
                .set_attribute("u", Some(if u { "sng" } else { "none" }));
        }
        if let Some(k) = st.strike {
            rpr.set_strike(if k { "sngStrike" } else { "noStrike" });
        }
        if let Some(color) = &fill {
            rpr.remove_fill();
            rpr.set_solid_fill(solid(color));
        }
        if let Some(face) = &st.face {
            let mut font = TextFontType::default();
            font.set_typeface(face.as_str());
            rpr.remove_fonts();
            rpr.set_latin_font(font.clone());
            rpr.set_east_asian_font(font);
        }
    };
    for p in body.paragraph_mut() {
        if let Some(al) = &algn {
            p.paragraph_properties_mut().set_alignment(al.clone());
            p.set_has_properties(true);
        }
        if !fonted {
            continue;
        }
        for r in p.run_mut() {
            run_props(r.run_properties_mut());
        }
        if let Some(end) = p.end_para_run_properties_mut() {
            run_props(end);
        }
    }
}

/// An object of the drawing as it is found by what it shows (see
/// [`WorksheetDrawing::listed_objects`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedObject {
    /// Its id (`cNvPr/@id`).
    pub id:      ObjectId,
    /// Its name (`cNvPr/@name`).
    pub name:    String,
    /// The text of a shape (its paragraphs a line each); empty for the
    /// others.
    pub text:    String,
    /// The cell its top left corner is in (column, row; from 0), of an
    /// anchor of cells.
    pub from:    Option<(u32, u32)>,
    /// The control (form or `ActiveX`) it is the mirror of: the number of
    /// its VML shape (the same as `id`, as Excel writes the mirrors).
    pub control: Option<ShapeId>,
}

impl WorksheetDrawing {
    /// The objects of the drawing in their order (the one in front last),
    /// as Excel lists them in `Shapes`: those of its top (not those in a
    /// group), the mirrors of the controls with them.
    #[must_use]
    pub fn listed_objects(&self) -> Vec<ListedObject> {
        let mut out = Vec::new();
        for item in self.items() {
            let Some((id, name)) = item.id_name() else {
                continue;
            };
            let control = item.control();
            let first = item.first();
            let from = first
                .and_then(DrawingAnchor::from_marker)
                .map(|m| (m.col(), m.row()));
            let text = first
                .and_then(DrawingAnchor::shape)
                .and_then(Shape::text_body)
                .map(|b| {
                    b.paragraph()
                        .iter()
                        .map(Paragraph::plain_text)
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            out.push(ListedObject {
                id: ObjectId(id),
                name,
                text: if control.is_some() {
                    String::new()
                } else {
                    text
                },
                from,
                control,
            });
        }
        out
    }
}

impl WorksheetDrawing {
    /// Its objects placed again after rows or columns changed their sizes
    /// (from `was` to `now`) as Excel places them: one that neither moves
    /// nor sizes with the cells (`editAs="absolute"`) stays where it was on
    /// the sheet; one that moves but does not size (`editAs="oneCell"`)
    /// keeps its size from where its cell now is; the others stretch with
    /// their cells (their markers stay). Returns whether it has one that
    /// does not size with the cells.
    pub fn keep_placed(&mut self, was: &Sizes, now: &Sizes) -> bool {
        let mut moved = false;
        for a in self.anchors_mut() {
            let DrawingAnchor::Two(two) = a else { continue };
            let b = match two.edit_as() {
                EditAsValues::Absolute => a.bx(was),
                EditAsValues::OneCell => {
                    let (x0, y0, x1, y1) = a.bx(was);
                    let DrawingAnchor::Two(two) = &*a else {
                        continue;
                    };
                    let (x, y) = marker_xy(now, two.from_marker());
                    (x, y, x + (x1 - x0), y + (y1 - y0))
                }
                EditAsValues::TwoCell => continue,
            };
            // (Written again even where its box reads the same: an offset past
            // the end of a column made narrower goes into the next.)
            a.set_bx(now, b);
            moved = true;
        }
        moved
    }
}

/// The geometry of a freeform (`custGeom`, as it is: `old`) with the paths
/// `paths` in place of its own, each with the fill and stroke of the one it
/// takes the place of.
fn freeform_geometry(old: Option<&Tree>, paths: &[FreeformPath]) -> Result<Tree, EditError> {
    use std::fmt::Write as _;
    let old = old.ok_or(EditError::NotFreeform)?;
    let olds: Vec<_> = old
        .top()
        .and_then(|g| g.child("pathLst"))
        .map(|l| l.children("path").collect())
        .unwrap_or_default();
    if olds.len() != paths.len()
        || paths
            .iter()
            .any(|p| !matches!(p.segments.first(), Some(PathSegment::MoveTo(..))))
    {
        return Err(EditError::PathCount);
    }
    let pt = |(x, y): (i64, i64)| format!(r#"<a:pt x="{x}" y="{y}"/>"#);
    let mut list = String::new();
    for (path, was) in paths.iter().zip(olds) {
        let _ = write!(
            list,
            r#"<a:path w="{}" h="{}""#,
            path.width.max(1),
            path.height.max(1)
        );
        for name in ["fill", "stroke", "extrusionOk"] {
            if let Some(v) = was
                .attr(name)
                .filter(|v| v.chars().all(|c| c.is_ascii_alphanumeric()))
            {
                let _ = write!(list, r#" {name}="{v}""#);
            }
        }
        list.push('>');
        for s in &path.segments {
            match *s {
                PathSegment::MoveTo(x, y) => {
                    let _ = write!(list, "<a:moveTo>{}</a:moveTo>", pt((x, y)));
                }
                PathSegment::LineTo(x, y) => {
                    let _ = write!(list, "<a:lnTo>{}</a:lnTo>", pt((x, y)));
                }
                PathSegment::CubicTo([a, b, c]) => {
                    let _ = write!(
                        list,
                        "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                        pt(a),
                        pt(b),
                        pt(c)
                    );
                }
                PathSegment::Close => list.push_str("<a:close/>"),
            }
        }
        list.push_str("</a:path>");
    }
    add::kept(&format!(
        r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="l" t="t" r="r" b="b"/><a:pathLst>{list}</a:pathLst></a:custGeom>"#
    ))
    .map_err(|_| EditError::NotFreeform)
}
