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

use std::{
    fmt,
    io::Cursor,
};

use quick_xml::{
    Reader,
    Writer,
    events::Event,
};

use super::{
    ConnectionShape,
    EditAsValues,
    GraphicFrame,
    GroupItem,
    GroupShape,
    MarkerType,
    NonVisualDrawingProperties,
    OneCellAnchor,
    Picture,
    Place,
    Shape,
    ShapeProperties,
    TextBody,
    TwoCellAnchor,
    WorksheetDrawing,
};
use crate::{
    drawingml::sizes::Sizes,
    structs::drawing::{
        BodyProperties,
        EffectList,
        NoFill,
        Outline,
        Paragraph,
        ParagraphProperties,
        RgbColorModelHex,
        Run,
        RunProperties,
        ShapeGuide,
        SolidFill,
        TextAlignmentTypeValues,
        TextWrappingValues,
        Transform2D,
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
    CopyOf,
    NewObject,
    ObjectName,
    picture_info,
    shape_size,
};

/// EMU in a pixel (at 96 dpi).
pub const EMU_PX: f64 = 9525.0;

/// EMU in a point.
const EMU_PT: f64 = 12700.0;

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

/// What is changed of an object (`None`: as it is).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectEdit {
    /// Moved and sized.
    pub place:         Option<ObjectPlace>,
    /// Its text (a shape's), one paragraph a line.
    pub text:          Option<String>,
    /// Its fill: a color (`RRGGBB`) or none.
    pub fill:          Option<Option<String>>,
    /// The color of its line, or none.
    pub line:          Option<Option<String>>,
    /// The width of its line (pt).
    pub line_width:    Option<f64>,
    /// Its rotation (degrees, clockwise).
    pub rotation:      Option<f64>,
    pub flip_h:        Option<bool>,
    pub flip_v:        Option<bool>,
    /// The values of the adjustment handles of a preset shape, by name
    /// (`adj`, `adj1`…).
    pub adjust:        Option<Vec<(String, i64)>>,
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
    /// The macro it runs when clicked (`Some(None)`: none).
    pub macro_name:    Option<Option<String>>,
}

impl ObjectEdit {
    fn styled(&self) -> bool {
        self.fill.is_some()
            || self.line.is_some()
            || self.line_width.is_some()
            || self.rotation.is_some()
            || self.flip_h.is_some()
            || self.flip_v.is_some()
            || self.adjust.is_some()
            || self.effects()
    }

    fn effects(&self) -> bool {
        self.shadow.is_some() || self.glow.is_some() || self.reflection.is_some()
    }

    fn text_boxed(&self) -> bool {
        self.text_anchor.is_some()
            || self.text_wrap.is_some()
            || self.inset.is_some()
            || self.horz_overflow.is_some()
            || self.vert_overflow.is_some()
            || self.text_auto_fit.is_some()
    }
}

/// The object changed: by its name (as the name box shows it; the first so
/// named), or by its id (`cNvPr/@id`), which finds the objects of groups
/// too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which<'a> {
    Name(&'a str),
    Id(u32),
}

/// Why an object was not changed (nothing of it is then).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditError {
    /// The drawing has no such object.
    NotFound,
    /// A form or `ActiveX` control: changed with the controls of the sheet.
    Control,
    /// An object the model keeps only as it was read (an absolute anchor,
    /// one in an `mc:AlternateContent`, a chart of a newer kind, a slicer…):
    /// moved, sized, put elsewhere among the others, renamed, hidden, its
    /// properties set and deleted; a shape's text and format changed, and an
    /// object of its group (of one that refers to a relationship, the text
    /// of a shape only).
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
    /// A macro cannot be assigned to it (a group).
    NoMacro,
    /// In a group: its placement, printing, locking and order are the
    /// group's.
    InGroup,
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
            Self::Chart => "a chart: its format and rotation cannot be changed",
            Self::Group => "a group: its fill, line and effects are those of its objects",
            Self::Line => "a line has no fill",
            Self::NoFormat => "cannot read its format",
            Self::NoTransform => "cannot read its position and size (xfrm)",
            Self::EffectDag => "its effects are written as a combination (effectDag)",
            Self::NoMacro => "a macro cannot be assigned to it",
            Self::InGroup => {
                "in a group: its placement, printing, locking and order are the group's"
            }
        })
    }
}

impl std::error::Error for EditError {}

// Boxes.

/// EMU of pixels.
#[allow(clippy::cast_possible_truncation)]
fn emu(px: f64) -> i64 {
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
    Frame,
}

/// An object of the model.
enum Obj<'a> {
    Shape(&'a mut Shape),
    Connector(&'a mut ConnectionShape),
    Group(&'a mut GroupShape),
    Picture(&'a mut Picture),
    Frame(&'a mut GraphicFrame),
}

impl Obj<'_> {
    fn kind(&self) -> Kind {
        match self {
            Self::Shape(_) => Kind::Shape,
            Self::Connector(_) => Kind::Connector,
            Self::Group(_) => Kind::Group,
            Self::Picture(_) => Kind::Picture,
            Self::Frame(_) => Kind::Frame,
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
            Self::Frame(v) => v
                .non_visual_graphic_frame_properties_mut()
                .non_visual_drawing_properties_mut(),
        }
    }

    /// Its shape properties (`spPr`; not a group's nor a frame's).
    fn sp_pr(&mut self) -> Option<&mut ShapeProperties> {
        match self {
            Self::Shape(v) => Some(v.shape_properties_mut()),
            Self::Connector(v) => Some(v.shape_properties_mut()),
            Self::Picture(v) => Some(v.shape_properties_mut()),
            Self::Group(_) | Self::Frame(_) => None,
        }
    }

    /// The transform of its shape properties (a frame's own is not written).
    fn xfrm(&mut self) -> Option<&mut Transform2D> {
        match self {
            Self::Group(v) => v.group_shape_properties_mut().transform2d_mut(),
            Self::Frame(_) => None,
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
            Self::Frame(v) => {
                v.set_macro(name);
            }
            Self::Group(_) => {}
        }
    }
}

/// The object of an anchor of two cells.
fn two_obj(a: &mut TwoCellAnchor) -> Option<Obj<'_>> {
    if a.shape().is_some() {
        return a.shape_mut().map(Obj::Shape);
    }
    if a.connection_shape().is_some() {
        return a.connection_shape_mut().map(Obj::Connector);
    }
    if a.group_shape().is_some() {
        return a.group_shape_mut().map(Obj::Group);
    }
    if a.picture().is_some() {
        return a.picture_mut().map(Obj::Picture);
    }
    a.graphic_frame_mut().map(Obj::Frame)
}

/// The object of an anchor of one cell.
fn one_obj(a: &mut OneCellAnchor) -> Option<Obj<'_>> {
    if a.shape().is_some() {
        return a.shape_mut().map(Obj::Shape);
    }
    if a.group_shape().is_some() {
        return a.group_shape_mut().map(Obj::Group);
    }
    a.picture_mut().map(Obj::Picture)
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

/// The id and name of a `cNvPr`.
fn id_name(nv: &NonVisualDrawingProperties) -> (u32, &str) {
    (nv.id(), nv.name())
}

fn two_nv(a: &TwoCellAnchor) -> Option<&NonVisualDrawingProperties> {
    if let Some(v) = a.shape() {
        return Some(
            v.non_visual_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    if let Some(v) = a.connection_shape() {
        return Some(
            v.non_visual_connection_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    if let Some(v) = a.group_shape() {
        return Some(
            v.non_visual_group_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    if let Some(v) = a.picture() {
        return Some(
            v.non_visual_picture_properties()
                .non_visual_drawing_properties(),
        );
    }
    a.graphic_frame().map(|v| {
        v.non_visual_graphic_frame_properties()
            .non_visual_drawing_properties()
    })
}

fn one_nv(a: &OneCellAnchor) -> Option<&NonVisualDrawingProperties> {
    if let Some(v) = a.shape() {
        return Some(
            v.non_visual_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    if let Some(v) = a.group_shape() {
        return Some(
            v.non_visual_group_shape_properties()
                .non_visual_drawing_properties(),
        );
    }
    a.picture().map(|v| {
        v.non_visual_picture_properties()
            .non_visual_drawing_properties()
    })
}

// Anchors.

/// An anchor, of the model or as read, as an edit changes it.
trait AnchorEdit {
    /// What its object is.
    fn kind(&mut self) -> Option<Kind>;
    /// Its box on the sheet.
    fn bx(&mut self, sizes: &Sizes) -> Option<Bx>;
    /// Its markers (or position and size) written for a box.
    fn set_bx(&mut self, sizes: &Sizes, b: Bx);
    /// The rotation of its object (degrees).
    fn rot(&mut self) -> f64;
    /// The offset and size of its object's transform written for a box.
    fn set_xfrm(&mut self, b: Bx);
    /// オブジェクトの位置関係 (an anchor of two cells').
    fn set_edit_as(&mut self, value: &EditAsValues);
    /// オブジェクトを印刷する, ロック.
    fn set_client(&mut self, print: Option<bool>, locked: Option<bool>);
    fn set_hidden(&mut self, hidden: bool);
    fn set_name(&mut self, name: &str);
    fn set_macro(&mut self, name: &str);
    fn set_locks_text(&mut self, on: bool);
    /// Whether it is an anchor of two cells.
    fn is_two_cell(&mut self) -> bool;
}

/// An anchor of the model.
enum Model<'a> {
    Two(&'a mut TwoCellAnchor),
    One(&'a mut OneCellAnchor),
}

impl Model<'_> {
    fn obj(&mut self) -> Option<Obj<'_>> {
        match self {
            Self::Two(a) => two_obj(a),
            Self::One(a) => one_obj(a),
        }
    }
}

impl AnchorEdit for Model<'_> {
    fn kind(&mut self) -> Option<Kind> {
        self.obj().map(|o| o.kind())
    }

    fn bx(&mut self, sizes: &Sizes) -> Option<Bx> {
        Some(match self {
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
        })
    }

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
        }
    }

    fn rot(&mut self) -> f64 {
        self.obj().map_or(0.0, |mut o| o.rot())
    }

    fn set_xfrm(&mut self, b: Bx) {
        let Some(mut obj) = self.obj() else { return };
        if let Some(x) = obj.xfrm() {
            write_xfrm(x, b);
        }
    }

    fn set_edit_as(&mut self, value: &EditAsValues) {
        if let Self::Two(a) = self {
            match value {
                EditAsValues::TwoCell => a.remove_edit_as(),
                v => a.set_edit_as(v.clone()),
            };
        }
    }

    fn set_client(&mut self, print: Option<bool>, locked: Option<bool>) {
        let data = match self {
            Self::Two(a) => a.client_data_mut(),
            Self::One(a) => a.client_data_mut(),
        };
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
        }
    }

    fn set_name(&mut self, name: &str) {
        if let Some(mut o) = self.obj() {
            o.nv().set_name(name);
        }
    }

    fn set_macro(&mut self, name: &str) {
        if let Some(mut o) = self.obj() {
            o.set_macro(name);
        }
    }

    fn set_locks_text(&mut self, on: bool) {
        if let Some(Obj::Shape(s)) = self.obj() {
            s.set_locks_text((!on).then_some(false));
        }
    }

    fn is_two_cell(&mut self) -> bool {
        matches!(self, Self::Two(_))
    }
}

/// The offset and size of a transform written for a box.
fn write_xfrm(x: &mut Transform2D, b: Bx) {
    x.offset_mut().set_x(emu(b.0));
    x.offset_mut().set_y(emu(b.1));
    x.extents_mut().set_cx(emu(b.2 - b.0));
    x.extents_mut().set_cy(emu(b.3 - b.1));
}

/// An anchor as it was read (one of those of an `mc:AlternateContent`).
struct Read<'a> {
    tree:   &'a mut Tree,
    anchor: Node,
}

/// The objects an anchor holds.
const OBJECTS: [&str; 5] = ["sp", "cxnSp", "grpSp", "pic", "graphicFrame"];

/// The child of an element by its local name.
fn child(tree: &Tree, node: Node, local: &str) -> Option<Node> {
    tree.child_elements(node)
        .find(|&c| tree.local_name(c) == Some(local))
}

/// The anchors of an anchor as read: itself, or those of the choice and
/// the fallback of an `mc:AlternateContent`.
fn read_anchors(tree: &Tree) -> Vec<Node> {
    let Some(root) = tree.document_element() else {
        return Vec::new();
    };
    let anchor = |n: Node| tree.local_name(n).is_some_and(|l| l.ends_with("Anchor"));
    if anchor(root) {
        return vec![root];
    }
    tree.child_elements(root)
        .flat_map(|alt| tree.child_elements(alt).filter(|&a| anchor(a)))
        .collect()
}

impl Read<'_> {
    fn object(&self) -> Option<Node> {
        self.tree.child_elements(self.anchor).find(|&c| {
            self.tree
                .local_name(c)
                .is_some_and(|l| OBJECTS.contains(&l))
        })
    }

    fn c_nv_pr(&self) -> Option<Node> {
        let obj = self.object()?;
        let nv = self
            .tree
            .child_elements(obj)
            .find(|&c| self.tree.local_name(c).is_some_and(|l| l.starts_with("nv")))?;
        child(self.tree, nv, "cNvPr")
    }

    fn xfrm(&self) -> Option<Node> {
        let obj = self.object()?;
        let pr = self
            .tree
            .child_elements(obj)
            .find(|&c| matches!(self.tree.local_name(c), Some("spPr" | "grpSpPr")))?;
        child(self.tree, pr, "xfrm")
    }

    fn number(&self, node: Node, local: &str) -> Option<i64> {
        self.tree
            .text(child(self.tree, node, local)?)
            .trim()
            .parse()
            .ok()
    }

    fn attr(&self, node: Node, name: &str) -> Option<f64> {
        self.tree.attribute(node, name)?.parse().ok()
    }

    fn marker(&self, sizes: &Sizes, m: Node) -> Option<(f64, f64)> {
        Some(marker_point(
            sizes,
            u32::try_from(self.number(m, "col")?).ok()?,
            self.number(m, "colOff")?,
            u32::try_from(self.number(m, "row")?).ok()?,
            self.number(m, "rowOff")?,
        ))
    }

    fn set_number(&mut self, node: Node, local: &str, value: i64) {
        if let Some(c) = child(self.tree, node, local) {
            self.tree.set_text(c, value.to_string());
        }
    }

    /// The `cNvPr`'s that `hidden` is set on: the first of the anchor.
    fn first_c_nv_pr(&self) -> Option<Node> {
        self.tree
            .descendants(self.anchor)
            .find(|&n| self.tree.local_name(n) == Some("cNvPr"))
    }
}

impl AnchorEdit for Read<'_> {
    fn kind(&mut self) -> Option<Kind> {
        Some(match self.tree.local_name(self.object()?)? {
            "sp" => Kind::Shape,
            "cxnSp" => Kind::Connector,
            "grpSp" => Kind::Group,
            "pic" => Kind::Picture,
            _ => Kind::Frame,
        })
    }

    fn bx(&mut self, sizes: &Sizes) -> Option<Bx> {
        let t = &*self.tree;
        let (x, y) = match (child(t, self.anchor, "from"), child(t, self.anchor, "pos")) {
            (Some(f), _) => self.marker(sizes, f)?,
            (None, Some(p)) => (self.attr(p, "x")? / EMU_PX, self.attr(p, "y")? / EMU_PX),
            _ => return None,
        };
        let (x2, y2) = match (child(t, self.anchor, "to"), child(t, self.anchor, "ext")) {
            (Some(to), _) => self.marker(sizes, to)?,
            (None, Some(e)) => (
                x + self.attr(e, "cx")? / EMU_PX,
                y + self.attr(e, "cy")? / EMU_PX,
            ),
            _ => return None,
        };
        Some((x, y, x2, y2))
    }

    fn set_bx(&mut self, sizes: &Sizes, b: Bx) {
        let b = on_sheet(b);
        for (tag, px, py) in [("from", b.0, b.1), ("to", b.2, b.3)] {
            if let Some(m) = child(self.tree, self.anchor, tag) {
                let (col, dx, row, dy) = marker_at(sizes, px, py);
                self.set_number(m, "col", i64::from(col));
                self.set_number(m, "colOff", dx);
                self.set_number(m, "row", i64::from(row));
                self.set_number(m, "rowOff", dy);
            }
        }
        if let Some(p) = child(self.tree, self.anchor, "pos") {
            self.tree.set_attribute(p, "x", emu(b.0).to_string());
            self.tree.set_attribute(p, "y", emu(b.1).to_string());
        }
        if let Some(e) = child(self.tree, self.anchor, "ext") {
            self.tree.set_attribute(e, "cx", emu(b.2 - b.0).to_string());
            self.tree.set_attribute(e, "cy", emu(b.3 - b.1).to_string());
        }
    }

    fn rot(&mut self) -> f64 {
        self.xfrm()
            .and_then(|x| self.attr(x, "rot"))
            .map_or(0.0, |r| r / 60000.0)
    }

    fn set_xfrm(&mut self, b: Bx) {
        let Some(x) = self.xfrm() else { return };
        if let Some(off) = child(self.tree, x, "off") {
            self.tree.set_attribute(off, "x", emu(b.0).to_string());
            self.tree.set_attribute(off, "y", emu(b.1).to_string());
        }
        if let Some(ext) = child(self.tree, x, "ext") {
            self.tree
                .set_attribute(ext, "cx", emu(b.2 - b.0).to_string());
            self.tree
                .set_attribute(ext, "cy", emu(b.3 - b.1).to_string());
        }
    }

    fn set_edit_as(&mut self, value: &EditAsValues) {
        use crate::structs::EnumTrait;
        match value {
            EditAsValues::TwoCell => {
                self.tree.remove_attribute(self.anchor, "editAs");
            }
            v => self
                .tree
                .set_attribute(self.anchor, "editAs", v.value_string()),
        }
    }

    fn set_client(&mut self, print: Option<bool>, locked: Option<bool>) {
        let data = if let Some(d) = child(self.tree, self.anchor, "clientData") {
            d
        } else {
            let name = self.tree.node_name(self.anchor);
            let prefix = name
                .map(|n| self.tree.prefix(n).to_string())
                .unwrap_or_default();
            let qname = if prefix.is_empty() {
                "clientData".to_string()
            } else {
                format!("{prefix}:clientData")
            };
            let d = self.tree.new_element(&qname);
            self.tree.append(self.anchor, d);
            d
        };
        for (name, on) in [("fPrintsWithSheet", print), ("fLocksWithSheet", locked)] {
            match on {
                Some(true) => {
                    self.tree.remove_attribute(data, name);
                }
                Some(false) => self.tree.set_attribute(data, name, "0"),
                None => {}
            }
        }
    }

    fn set_hidden(&mut self, hidden: bool) {
        let Some(pr) = self.first_c_nv_pr() else {
            return;
        };
        if hidden {
            self.tree.set_attribute(pr, "hidden", "1");
        } else {
            self.tree.remove_attribute(pr, "hidden");
        }
    }

    fn set_name(&mut self, name: &str) {
        if let Some(pr) = self.c_nv_pr() {
            self.tree.set_attribute(pr, "name", name);
        }
    }

    fn set_macro(&mut self, name: &str) {
        if let Some(obj) = self.object() {
            self.tree.set_attribute(obj, "macro", name);
        }
    }

    fn set_locks_text(&mut self, on: bool) {
        let Some(obj) = self.object() else { return };
        if on {
            self.tree.remove_attribute(obj, "fLocksText");
        } else {
            self.tree.set_attribute(obj, "fLocksText", "0");
        }
    }

    fn is_two_cell(&mut self) -> bool {
        self.tree.local_name(self.anchor) == Some("twoCellAnchor")
    }
}

/// Moved and sized (the anchor of a shape turned sideways is its box
/// turned, as Excel has it); its transform says the same in EMU (a chart's
/// frame keeps its own).
fn place(a: &mut dyn AnchorEdit, sizes: &Sizes, place: &ObjectPlace) -> Result<(), EditError> {
    let rot = a.rot();
    let now = a
        .bx(sizes)
        .map(|b| turn_box(b, rot))
        .ok_or(EditError::NoPosition)?;
    let new = box_of(sizes, place, (now.2 - now.0, now.3 - now.1));
    a.set_bx(sizes, turn_box(new, rot));
    if a.kind() != Some(Kind::Frame) {
        a.set_xfrm(new);
    }
    Ok(())
}

/// Its properties, as the anchor has them: オブジェクトの位置関係 (an anchor of
/// two cells'), 印刷, ロック, テキストのロック, its macro, 表示.
fn properties(a: &mut dyn AnchorEdit, edit: &ObjectEdit) -> Result<(), EditError> {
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
        a.set_macro(m.as_deref().unwrap_or(""));
    }
    if let Some(h) = edit.hidden {
        a.set_hidden(h);
    }
    Ok(())
}

/// What an anchor kept as read is changed in alone (the rest is refused).
fn anchor_only(edit: &ObjectEdit) -> bool {
    edit.text.is_none() && !edit.styled() && !edit.text_boxed()
}

/// An anchor as read changed (each of an `mc:AlternateContent`). `used`:
/// the nodes its relationships are in (a shape holding one is changed in
/// its anchor alone).
fn edit_read(
    tree: &mut Tree,
    sizes: &Sizes,
    edit: &ObjectEdit,
    used: &[Node],
) -> Result<(), EditError> {
    for anchor in read_anchors(tree) {
        let mut a = Read { tree, anchor };
        if edit.placement.is_some() && a.tree.local_name(anchor) != Some("twoCellAnchor") {
            return Err(EditError::KeptOnly);
        }
        if let Some(p) = &edit.place {
            place(&mut a, sizes, p)?;
        }
        if !anchor_only(edit) {
            let old_rot = a.rot();
            edit_read_object(a.tree, anchor, used, edit)?;
            // Turned to or from sideways: the anchor turns with it.
            if let Some(deg) = edit.rotation {
                if sideways(old_rot) != sideways(deg) {
                    if let Some(b) = a.bx(sizes) {
                        a.set_bx(sizes, turn_box(turn_box(b, old_rot), deg));
                    }
                }
            }
        }
        properties(&mut a, edit)?;
        if let Some(name) = &edit.rename {
            a.set_name(name);
        }
    }
    Ok(())
}

/// The text and format of the shape or connector of an anchor as read
/// changed as the model changes them: it is read into the model, changed,
/// and written back in its place.
fn edit_read_object(
    tree: &mut Tree,
    anchor: Node,
    used: &[Node],
    edit: &ObjectEdit,
) -> Result<(), EditError> {
    use crate::helper::const_str::{
        DRAWINGML_MAIN_NS,
        SHEET_DRAWING_NS,
    };
    let obj = (Read { tree, anchor })
        .object()
        .ok_or(EditError::NoFormat)?;
    let local = tree.local_name(obj).unwrap_or_default().to_string();
    if !matches!(local.as_str(), "sp" | "cxnSp") {
        return Err(match local.as_str() {
            _ if edit.text.is_some() => EditError::NoText,
            "grpSp" => EditError::Group,
            "graphicFrame" => EditError::Chart,
            _ => EditError::KeptOnly,
        });
    }
    // (What refers to a relationship of the anchor stays as read: its text
    // is changed in the tree, the rest is refused.)
    if tree.descendants(obj).any(|n| used.contains(&n)) {
        return match &edit.text {
            Some(text) if !edit.styled() && !edit.text_boxed() && local == "sp" => {
                if set_tree_text(tree, obj, text) {
                    Ok(())
                } else {
                    Err(EditError::KeptOnly)
                }
            }
            _ => Err(EditError::KeptOnly),
        };
    }
    let marker = |tag: &str| {
        format!(
            "<xdr:{tag}><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:\
             rowOff>0</xdr:rowOff></xdr:{tag}>"
        )
    };
    let xml = format!(
        "<xdr:twoCellAnchor \
         xmlns:xdr=\"{SHEET_DRAWING_NS}\">{}{}{}<xdr:clientData/></xdr:twoCellAnchor>",
        marker("from"),
        marker("to"),
        tree.node_xml(obj, true)
    );
    let read = Tree::parse(xml.as_bytes()).map_err(|_| EditError::KeptOnly)?;
    let Ok(super::ShapeAnchor::Two(mut a)) = super::KeptAnchor::made(read).into_model_shape(None)
    else {
        return Err(EditError::KeptOnly);
    };
    let mut o = two_obj(&mut a).ok_or(EditError::KeptOnly)?;
    if let Some(text) = &edit.text {
        let Obj::Shape(sp) = &mut o else {
            return Err(EditError::NoText);
        };
        set_text(sp, text);
    }
    style(&mut o, edit)?;
    text_box(&mut o, edit)?;
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    {
        let _declared = crate::tree::WrittenScope::enter(&[
            ("xdr", SHEET_DRAWING_NS),
            ("a", DRAWINGML_MAIN_NS),
        ]);
        let mut rels = crate::writer::relationships::PartRelationships::new();
        match &o {
            Obj::Shape(sp) => sp.write_to(&mut writer, &mut rels, 0),
            Obj::Connector(c) => c.write_to(&mut writer, &mut rels),
            _ => return Err(EditError::KeptOnly),
        }
    }
    let out = writer.into_inner().into_inner();
    let mut written = Tree::parse(&out).map_err(|_| EditError::KeptOnly)?;
    written.set_context(crate::tree::Context::new([
        ("xdr", SHEET_DRAWING_NS),
        ("a", DRAWINGML_MAIN_NS),
    ]));
    let top = written.document_element().ok_or(EditError::KeptOnly)?;
    let node = tree.import(&written, top).ok_or(EditError::KeptOnly)?;
    tree.insert_before(obj, node);
    tree.remove(obj);
    Ok(())
}

/// The object `id` of a group of an anchor kept as read changed as one of
/// the model's groups is (see [`edit_member`]): the group is read into the
/// model, changed and written back in its place, the anchor given the
/// group's new box. One whose group refers to a relationship of the anchor
/// gets its text alone (in the tree). Returns whether the anchor goes (the
/// last object of its group deleted).
fn edit_kept_member(
    tree: &mut Tree,
    sizes: &Sizes,
    id: u32,
    edit: &ObjectEdit,
    used: &[Node],
) -> Result<bool, EditError> {
    use crate::helper::const_str::{
        DRAWINGML_MAIN_NS,
        SHEET_DRAWING_NS,
    };
    let is_member = |tree: &Tree, n: Node| {
        tree.local_name(n) == Some("cNvPr")
            && tree.attribute(n, "id").and_then(|v| v.parse::<u32>().ok()) == Some(id)
    };
    let mut found = false;
    for anchor in read_anchors(tree) {
        let Some(obj) = (Read { tree, anchor }).object() else {
            continue;
        };
        let Some(pr) = tree.descendants(obj).find(|&n| is_member(tree, n)) else {
            continue;
        };
        found = true;
        if tree.local_name(obj) != Some("grpSp") {
            return Err(EditError::NotFound);
        }
        // (What refers to a relationship of the anchor stays as read: the
        // text of a shape of the group is changed in the tree.)
        if tree.descendants(obj).any(|n| used.contains(&n)) {
            let only_text = ObjectEdit {
                text: edit.text.clone(),
                ..ObjectEdit::default()
            };
            let sp = tree
                .parent(pr)
                .and_then(|nv| tree.parent(nv))
                .filter(|&sp| tree.local_name(sp) == Some("sp"));
            match (&edit.text, sp) {
                (Some(text), Some(sp)) if *edit == only_text => {
                    if !set_tree_text(tree, sp, text) {
                        return Err(EditError::KeptOnly);
                    }
                    continue;
                }
                (Some(_), None) if *edit == only_text => return Err(EditError::NoText),
                _ => return Err(EditError::KeptOnly),
            }
        }
        let b = (Read { tree, anchor })
            .bx(sizes)
            .ok_or(EditError::NoPosition)?;
        let marker = |tag: &str| {
            format!(
                "<xdr:{tag}><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:\
                 row><xdr:rowOff>0</xdr:rowOff></xdr:{tag}>"
            )
        };
        let xml = format!(
            "<xdr:twoCellAnchor \
             xmlns:xdr=\"{SHEET_DRAWING_NS}\">{}{}{}<xdr:clientData/></xdr:twoCellAnchor>",
            marker("from"),
            marker("to"),
            tree.node_xml(obj, true)
        );
        let read = Tree::parse(xml.as_bytes()).map_err(|_| EditError::KeptOnly)?;
        let Ok(super::ShapeAnchor::Two(mut a)) =
            super::KeptAnchor::made(read).into_model_shape(None)
        else {
            return Err(EditError::KeptOnly);
        };
        Model::Two(&mut a).set_bx(sizes, b);
        let Some(top) = a.group_shape() else {
            return Err(EditError::KeptOnly);
        };
        let mut path = Vec::new();
        if !member_path(top, id, &mut path) {
            return Err(EditError::NotFound);
        }
        if edit.delete {
            // (The groups it was the last object of go with it, the top one
            // with its anchor.)
            let mut cut = path.len() - 1;
            loop {
                if group_at_ref(top, &path[..cut]).items().len() > 1 {
                    break;
                }
                if cut == 0 {
                    return Ok(true);
                }
                cut -= 1;
            }
            let (groups, item) = (&path[..cut], path[cut]);
            let top = a.group_shape_mut().ok_or(EditError::NotFound)?;
            group_at(top, groups).items_mut().remove(item);
        } else {
            edit_member(&mut Model::Two(&mut a), &path, sizes, edit)?;
        }
        let new_box = Model::Two(&mut a)
            .bx(sizes)
            .filter(|_| edit.place.is_some());
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        {
            let _declared = crate::tree::WrittenScope::enter(&[
                ("xdr", SHEET_DRAWING_NS),
                ("a", DRAWINGML_MAIN_NS),
            ]);
            let mut rels = crate::writer::relationships::PartRelationships::new();
            a.group_shape()
                .ok_or(EditError::KeptOnly)?
                .write_to(&mut writer, &mut rels);
        }
        let out = writer.into_inner().into_inner();
        let mut written = Tree::parse(&out).map_err(|_| EditError::KeptOnly)?;
        written.set_context(crate::tree::Context::new([
            ("xdr", SHEET_DRAWING_NS),
            ("a", DRAWINGML_MAIN_NS),
        ]));
        let top = written.document_element().ok_or(EditError::KeptOnly)?;
        let node = tree.import(&written, top).ok_or(EditError::KeptOnly)?;
        tree.insert_before(obj, node);
        tree.remove(obj);
        // The anchor where the group now is (it grows with what goes out of
        // it).
        if let Some(nb) = new_box {
            let mut r = Read { tree, anchor };
            r.set_bx(sizes, nb);
        }
    }
    if found {
        Ok(false)
    } else {
        Err(EditError::NotFound)
    }
}

/// An anchor of the model changed, but for its kind (made one of two cells
/// for `placement`), its order and its deletion.
fn edit_model(a: &mut Model<'_>, sizes: &Sizes, edit: &ObjectEdit) -> Result<(), EditError> {
    if let Some(p) = &edit.place {
        place(a, sizes, p)?;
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
    } else if edit.text.is_some() || edit.styled() || edit.text_boxed() {
        return Err(EditError::NoFormat);
    }
    // Turned to or from sideways: the anchor turns with it.
    if let Some(deg) = edit.rotation {
        if sideways(old_rot) != sideways(deg) {
            if let Some(b) = a.bx(sizes) {
                a.set_bx(sizes, turn_box(turn_box(b, old_rot), deg));
            }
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
    let line = edit.line.is_some() || edit.line_width.is_some();
    let turn = edit.rotation.is_some() || edit.flip_h.is_some() || edit.flip_v.is_some();
    if edit.adjust.is_some() && !matches!(kind, Kind::Shape | Kind::Connector) {
        return Err(EditError::NotShape);
    }
    if kind == Kind::Frame {
        return Err(EditError::Chart);
    }
    if kind == Kind::Group && (edit.effects() || edit.fill.is_some() || line) {
        return Err(EditError::Group);
    }
    if edit.fill.is_some() && kind == Kind::Connector {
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
    if line {
        if pr.outline().is_none() {
            pr.set_outline(Outline::default());
        }
        if let Some(ln) = pr.outline_mut() {
            if let Some(pt) = edit.line_width {
                ln.set_width(u32::try_from(emu_pt(pt).max(0)).unwrap_or(u32::MAX));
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
        effects(pr, edit)?;
    }
    Ok(())
}

/// A solid fill of a color (`RRGGBB`).
fn solid(color: &str) -> SolidFill {
    let mut rgb = RgbColorModelHex::default();
    rgb.set_val(color);
    let mut fill = SolidFill::default();
    fill.set_rgb_color_model_hex(rgb);
    fill
}

/// The effects of an effect list in the schema's order.
const EFFECTS: [&str; 8] = [
    "blur",
    "fillOverlay",
    "glow",
    "innerShdw",
    "outerShdw",
    "prstShdw",
    "reflection",
    "softEdge",
];

/// 影, 光彩, 反射 set or taken away in the effect list (made when there is
/// none), the other effects kept: on the list as written, read again.
fn effects(pr: &mut ShapeProperties, edit: &ObjectEdit) -> Result<(), EditError> {
    let xml = match pr.effect_list() {
        Some(list) => {
            let mut writer = Writer::new(Cursor::new(Vec::new()));
            list.write_to(&mut writer);
            String::from_utf8(writer.into_inner().into_inner()).unwrap_or_default()
        }
        None => "<a:effectLst/>".to_string(),
    };
    let mut tree = Tree::parse(xml.as_bytes()).map_err(|_| EditError::NoFormat)?;
    let list = tree.document_element().ok_or(EditError::NoFormat)?;
    for (kind, effect) in [
        ("glow", &edit.glow),
        ("outerShdw", &edit.shadow),
        ("reflection", &edit.reflection),
    ] {
        let Some(effect) = effect else { continue };
        let old = child(&tree, list, kind);
        match (effect, old) {
            (None, Some(old)) => tree.remove(old),
            (None, None) => {}
            (Some(e), old) => {
                let node = if let Some(n) = old {
                    n
                } else {
                    let preset =
                        Tree::parse(preset(kind).as_bytes()).map_err(|_| EditError::NoFormat)?;
                    let top = preset.document_element().ok_or(EditError::NoFormat)?;
                    let n = tree.import(&preset, top).ok_or(EditError::NoFormat)?;
                    tree.append(list, n);
                    n
                };
                set_effect(&mut tree, node, kind, e);
            }
        }
    }
    // (In the order of the schema.)
    let mut kids: Vec<Node> = tree.child_elements(list).collect();
    kids.sort_by_key(|&k| {
        let local = tree.local_name(k).unwrap_or("");
        EFFECTS
            .iter()
            .position(|e| *e == local)
            .unwrap_or(EFFECTS.len())
    });
    for k in kids {
        tree.detach(k);
        tree.append(list, k);
    }
    let xml = tree.to_xml();
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(true);
    let mut read = EffectList::default();
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                read.set_attributes(&mut reader, e, false);
                break;
            }
            Ok(Event::Empty(ref e)) => {
                read.set_attributes(&mut reader, e, true);
                break;
            }
            Ok(Event::Eof) | Err(_) => return Err(EditError::NoFormat),
            _ => {}
        }
    }
    pr.set_effect_list(read);
    Ok(())
}

/// Excel's first preset of an effect (影: 外側 オフセット: 右下; 光彩: 5 pt,
/// アクセント 1; 反射: 弱 接触).
fn preset(kind: &str) -> &'static str {
    match kind {
        "outerShdw" => {
            r#"<a:outerShdw blurRad="50800" dist="38100" dir="2700000" algn="tl" rotWithShape="0"><a:prstClr val="black"><a:alpha val="40000"/></a:prstClr></a:outerShdw>"#
        }
        "glow" => {
            r#"<a:glow rad="63500"><a:schemeClr val="accent1"><a:satMod val="175000"/><a:alpha val="40000"/></a:schemeClr></a:glow>"#
        }
        _ => {
            r#"<a:reflection blurRad="6350" stA="52000" endA="300" endPos="35000" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/>"#
        }
    }
}

/// The values given of an effect set.
#[allow(clippy::cast_possible_truncation)]
fn set_effect(tree: &mut Tree, node: Node, kind: &str, e: &Effect) {
    let pt = |v: f64| emu_pt(v).to_string();
    if let Some(b) = e.blur {
        tree.set_attribute(node, "blurRad", pt(b));
    }
    if let Some(d) = e.distance {
        tree.set_attribute(node, "dist", pt(d));
    }
    if let Some(deg) = e.angle {
        tree.set_attribute(node, "dir", angle(deg).to_string());
    }
    match kind {
        "glow" => {
            if let Some(s) = e.size {
                tree.set_attribute(node, "rad", pt(s));
            }
        }
        "reflection" => {
            if let Some(t) = e.transparency {
                let st = ((100.0 - t) * 1000.0).round() as i64;
                tree.set_attribute(node, "stA", st.to_string());
            }
            if let Some(s) = e.size {
                let end = (s * 1000.0).round() as i64;
                tree.set_attribute(node, "endPos", end.to_string());
            }
        }
        _ => {}
    }
    if kind == "reflection" || (e.color.is_none() && e.transparency.is_none()) {
        return;
    }
    // The color: the one given, else the one it has with its changes (but
    // its alpha); then the alpha of the transparency given, else of what it
    // had.
    let old = tree.child_elements(node).next();
    let old_alpha = old.and_then(|c| child(tree, c, "alpha"));
    let alpha = match e.transparency {
        Some(t) => {
            let v = ((100.0 - t) * 1000.0).round() as i64;
            (v < 100_000).then(|| {
                let a = tree.new_element("a:alpha");
                tree.set_attribute(a, "val", v.to_string());
                a
            })
        }
        None => old_alpha,
    };
    let color = match (&e.color, old) {
        (Some(c), old) => {
            let new = tree.new_element("a:srgbClr");
            tree.set_attribute(new, "val", c.as_str());
            tree.prepend(node, new);
            if let Some(old) = old {
                // (The alpha kept goes to the new color.)
                if let Some(a) = old_alpha.filter(|a| Some(*a) == alpha) {
                    tree.detach(a);
                }
                tree.remove(old);
            }
            new
        }
        (None, Some(old)) => {
            let alphas: Vec<Node> = tree
                .child_elements(old)
                .filter(|&a| tree.local_name(a) == Some("alpha"))
                .collect();
            for a in alphas {
                if Some(a) == alpha {
                    tree.detach(a);
                } else {
                    tree.remove(a);
                }
            }
            old
        }
        (None, None) => {
            let new = tree.new_element("a:prstClr");
            tree.set_attribute(new, "val", "black");
            tree.prepend(node, new);
            new
        }
    };
    if let Some(a) = alpha {
        tree.append(color, a);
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
    anchor: &mut Model<'_>,
    path: &[usize],
    sizes: &Sizes,
    edit: &ObjectEdit,
) -> Result<(), EditError> {
    let (groups, member) = path.split_at(path.len() - 1);
    let member = member[0];
    if let Some(p) = &edit.place {
        let top_box = anchor.bx(sizes).ok_or(EditError::NoPosition)?;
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
        obj.set_macro(m.as_deref().unwrap_or(""));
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

/// An object of the drawing (an anchor of it), by its collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Chart(usize),
    Kept(usize),
    Image(usize),
    Two(usize),
    One(usize),
}

impl WorksheetDrawing {
    /// The place of an object among the others.
    fn place_of(&self, slot: Slot) -> Place {
        match slot {
            Slot::Chart(i) => self.chart_collection()[i].two_cell_anchor().place,
            Slot::Kept(i) => self.kept_anchor_collection()[i].place,
            Slot::Image(i) => {
                let image = &self.image_collection()[i];
                image
                    .two_cell_anchor()
                    .map(|a| a.place)
                    .or_else(|| image.one_cell_anchor().map(|a| a.place))
                    .unwrap_or_default()
            }
            Slot::Two(i) => self.two_cell_anchor_collection()[i].place,
            Slot::One(i) => self.one_cell_anchor_collection()[i].place,
        }
    }

    fn set_place(&mut self, slot: Slot, place: Place) {
        match slot {
            Slot::Chart(i) => self.chart_collection_mut()[i].two_cell_anchor_mut().place = place,
            Slot::Kept(i) => self.kept_anchor_collection_mut()[i].place = place,
            Slot::Image(i) => {
                let image = &mut self.image_collection_mut()[i];
                if let Some(a) = image.two_cell_anchor_mut() {
                    a.place = place;
                } else if let Some(a) = image.one_cell_anchor_mut() {
                    a.place = place;
                }
            }
            Slot::Two(i) => self.two_cell_anchor_collection_mut()[i].place = place,
            Slot::One(i) => self.one_cell_anchor_collection_mut()[i].place = place,
        }
    }

    /// The objects of the drawing in the order they are drawn (the last on
    /// top): by their places, those without one after them.
    pub(crate) fn slots(&self) -> Vec<Slot> {
        let mut list: Vec<Slot> = Vec::new();
        list.extend((0..self.chart_collection().len()).map(Slot::Chart));
        list.extend((0..self.kept_anchor_collection().len()).map(Slot::Kept));
        list.extend((0..self.image_collection().len()).map(Slot::Image));
        list.extend((0..self.two_cell_anchor_collection().len()).map(Slot::Two));
        list.extend((0..self.one_cell_anchor_collection().len()).map(Slot::One));
        // (Stable: those of no place in the order above.)
        list.sort_by_key(|&s| self.place_of(s).0.unwrap_or(u32::MAX));
        list
    }

    /// The id and name of an object (its `cNvPr`'s).
    fn id_name(&self, slot: Slot) -> Option<(u32, String)> {
        let nv = match slot {
            Slot::Chart(i) => two_nv(self.chart_collection()[i].two_cell_anchor()),
            Slot::Image(i) => {
                let image = &self.image_collection()[i];
                image
                    .two_cell_anchor()
                    .and_then(two_nv)
                    .or_else(|| image.one_cell_anchor().and_then(one_nv))
            }
            Slot::Two(i) => two_nv(&self.two_cell_anchor_collection()[i]),
            Slot::One(i) => one_nv(&self.one_cell_anchor_collection()[i]),
            Slot::Kept(i) => {
                let tree = self.kept_anchor_collection()[i].tree();
                let pr = tree.descendants(tree.root()).find(|&n| {
                    tree.local_name(n) == Some("cNvPr")
                        && tree
                            .parent(n)
                            .and_then(|p| tree.local_name(p))
                            .is_some_and(|l| l.starts_with("nv"))
                })?;
                return Some((
                    tree.attribute(pr, "id")?.parse().ok()?,
                    tree.attribute(pr, "name").unwrap_or("").to_string(),
                ));
            }
        }?;
        let (id, name) = id_name(nv);
        Some((id, name.to_string()))
    }

    /// Whether an object is a form or `ActiveX` control.
    fn is_control(&self, slot: Slot) -> bool {
        match slot {
            Slot::Two(i) => {
                let a = &self.two_cell_anchor_collection()[i];
                a.is_alternate_content()
                    || a.shape().is_some_and(|s| {
                        s.non_visual_shape_properties()
                            .non_visual_drawing_properties()
                            .control_shape_id()
                            != 0
                    })
            }
            Slot::Kept(i) => {
                let tree = self.kept_anchor_collection()[i].tree();
                tree.descendants(tree.root())
                    .any(|n| tree.local_name(n) == Some("compatExt"))
            }
            _ => false,
        }
    }

    fn remove_slot(&mut self, slot: Slot) {
        match slot {
            Slot::Chart(i) => {
                self.chart_collection_mut().remove(i);
            }
            Slot::Kept(i) => {
                self.kept_anchor_collection_mut().remove(i);
            }
            Slot::Image(i) => {
                self.image_collection_mut().remove(i);
            }
            Slot::Two(i) => {
                self.two_cell_anchor_collection_mut().remove(i);
            }
            Slot::One(i) => {
                self.one_cell_anchor_collection_mut().remove(i);
            }
        }
    }

    /// Every object given its place in the order they are drawn, for an
    /// object to be put elsewhere among them.
    fn number_places(&mut self) {
        for (n, slot) in self.slots().into_iter().enumerate() {
            self.set_place(slot, Place(u32::try_from(n).ok()));
        }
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
        let slots = self.slots();
        let is_it = |slot: Slot| {
            self.id_name(slot).is_some_and(|(id, name)| match which {
                Which::Id(n) => id == n,
                Which::Name(n) => name == n,
            })
        };
        let Some(at) = slots.iter().position(|&s| is_it(s)) else {
            return match which {
                Which::Id(id) => self.edit_group_member(sizes, id, edit),
                Which::Name(_) => Err(EditError::NotFound),
            };
        };
        let slot = slots[at];
        if self.is_control(slot) {
            return Err(EditError::Control);
        }
        if edit.delete {
            self.remove_slot(slot);
            return Ok(());
        }
        match slot {
            Slot::Kept(i) => {
                let mut kept = self.kept_anchor_collection()[i].clone();
                let used = kept.used_nodes();
                edit_read(kept.tree_mut(), sizes, edit, &used)?;
                self.kept_anchor_collection_mut()[i] = kept;
            }
            Slot::Chart(i) => {
                if edit.text.is_some() {
                    return Err(EditError::NoText);
                }
                if edit.text_boxed() || edit.lock_text.is_some() {
                    return Err(EditError::NoTextBox);
                }
                if edit.adjust.is_some() {
                    return Err(EditError::NotShape);
                }
                if edit.styled() {
                    return Err(EditError::Chart);
                }
                let mut chart = self.chart_collection()[i].clone();
                let result = std::cell::RefCell::new(Ok(()));
                chart.adjust_both(
                    |a| *result.borrow_mut() = edit_model(&mut Model::Two(a), sizes, edit),
                    |k| {
                        let mut r = result.borrow_mut();
                        if r.is_ok() {
                            *r = edit_read(k.tree_mut(), sizes, edit, &[]);
                        }
                    },
                );
                result.into_inner()?;
                self.chart_collection_mut()[i] = chart;
            }
            Slot::Image(i) => {
                let mut image = self.image_collection()[i].clone();
                if let Some(a) = image.two_cell_anchor_mut() {
                    edit_model(&mut Model::Two(a), sizes, edit)?;
                } else if let Some(a) = image.one_cell_anchor_mut() {
                    edit_model(&mut Model::One(a), sizes, edit)?;
                    if edit.placement.is_some() {
                        let one = image.take_one_cell_anchor().unwrap_or_default();
                        let mut two = to_two_cell(one, sizes)?;
                        if let Some(p) = &edit.placement {
                            Model::Two(&mut two).set_edit_as(p);
                        }
                        image.set_two_cell_anchor(two);
                    }
                }
                self.image_collection_mut()[i] = image;
            }
            Slot::Two(i) => {
                let mut a = self.two_cell_anchor_collection()[i].clone();
                edit_model(&mut Model::Two(&mut a), sizes, edit)?;
                self.two_cell_anchor_collection_mut()[i] = a;
            }
            Slot::One(i) => {
                let mut a = self.one_cell_anchor_collection()[i].clone();
                edit_model(&mut Model::One(&mut a), sizes, edit)?;
                if edit.placement.is_some() {
                    // An object whose オブジェクトの位置関係 is set is saved
                    // with an anchor of two cells, as Excel saves it.
                    let mut two = to_two_cell(a, sizes)?;
                    if let Some(p) = &edit.placement {
                        Model::Two(&mut two).set_edit_as(p);
                    }
                    self.one_cell_anchor_collection_mut().remove(i);
                    self.two_cell_anchor_collection_mut().push(two);
                } else {
                    self.one_cell_anchor_collection_mut()[i] = a;
                }
            }
        }
        if let Some(order) = edit.order {
            self.reorder(slots.len(), at, order);
        }
        Ok(())
    }

    /// The object at `at` (of `n`) put elsewhere among the others.
    fn reorder(&mut self, n: usize, at: usize, order: Order) {
        let to = match order {
            Order::Front => n - 1,
            Order::Forward => (at + 1).min(n - 1),
            Order::Backward => at.saturating_sub(1),
            Order::Back => 0,
        };
        if to == at {
            return;
        }
        self.number_places();
        let mut slots = self.slots();
        let slot = slots.remove(at);
        slots.insert(to, slot);
        for (k, s) in slots.into_iter().enumerate() {
            self.set_place(s, Place(u32::try_from(k).ok()));
        }
    }

    /// The object `id` of a group changed (see [`Self::edit_object`]).
    fn edit_group_member(
        &mut self,
        sizes: &Sizes,
        id: u32,
        edit: &ObjectEdit,
    ) -> Result<(), EditError> {
        let mut found = None;
        for slot in self.slots() {
            let group = match slot {
                Slot::Kept(i) => {
                    let tree = self.kept_anchor_collection()[i].tree();
                    let held = tree.descendants(tree.root()).find(|&n| {
                        tree.local_name(n) == Some("cNvPr")
                            && tree.attribute(n, "id").and_then(|v| v.parse::<u32>().ok())
                                == Some(id)
                    });
                    if held.is_some() {
                        if edit.placement.is_some()
                            || edit.print.is_some()
                            || edit.locked.is_some()
                            || edit.order.is_some()
                        {
                            return Err(EditError::InGroup);
                        }
                        let mut kept = self.kept_anchor_collection()[i].clone();
                        let used = kept.used_nodes();
                        let gone = edit_kept_member(kept.tree_mut(), sizes, id, edit, &used)?;
                        if gone {
                            self.remove_slot(slot);
                        } else {
                            self.kept_anchor_collection_mut()[i] = kept;
                        }
                        return Ok(());
                    }
                    None
                }
                _ => self.slot_group(slot),
            };
            let mut path = Vec::new();
            if group.is_some_and(|g| member_path(g, id, &mut path)) {
                found = Some((slot, path));
                break;
            }
        }
        let Some((slot, path)) = found else {
            return Err(EditError::NotFound);
        };
        if edit.placement.is_some()
            || edit.print.is_some()
            || edit.locked.is_some()
            || edit.order.is_some()
        {
            return Err(EditError::InGroup);
        }
        if edit.delete {
            // (The groups it was the last object of go with it, the top one
            // with its anchor.)
            let top = self.slot_group(slot).ok_or(EditError::NotFound)?;
            let mut cut = path.len() - 1;
            loop {
                if group_at_ref(top, &path[..cut]).items().len() > 1 {
                    break;
                }
                if cut == 0 {
                    self.remove_slot(slot);
                    return Ok(());
                }
                cut -= 1;
            }
            let (groups, item) = (&path[..cut], path[cut]);
            let top = self.slot_group_mut(slot).ok_or(EditError::NotFound)?;
            group_at(top, groups).items_mut().remove(item);
            return Ok(());
        }
        match slot {
            Slot::Two(i) => {
                let mut a = self.two_cell_anchor_collection()[i].clone();
                edit_member(&mut Model::Two(&mut a), &path, sizes, edit)?;
                self.two_cell_anchor_collection_mut()[i] = a;
            }
            Slot::One(i) => {
                let mut a = self.one_cell_anchor_collection()[i].clone();
                edit_member(&mut Model::One(&mut a), &path, sizes, edit)?;
                self.one_cell_anchor_collection_mut()[i] = a;
            }
            Slot::Image(i) => {
                let mut image = self.image_collection()[i].clone();
                if let Some(a) = image.two_cell_anchor_mut() {
                    edit_member(&mut Model::Two(a), &path, sizes, edit)?;
                } else if let Some(a) = image.one_cell_anchor_mut() {
                    edit_member(&mut Model::One(a), &path, sizes, edit)?;
                }
                self.image_collection_mut()[i] = image;
            }
            _ => return Err(EditError::NotFound),
        }
        Ok(())
    }

    /// The group an object is (the model keeps groups with pictures).
    fn slot_group(&self, slot: Slot) -> Option<&GroupShape> {
        match slot {
            Slot::Two(i) => self.two_cell_anchor_collection()[i].group_shape(),
            Slot::One(i) => self.one_cell_anchor_collection()[i].group_shape(),
            Slot::Image(i) => {
                let image = &self.image_collection()[i];
                image
                    .two_cell_anchor()
                    .and_then(TwoCellAnchor::group_shape)
                    .or_else(|| image.one_cell_anchor().and_then(OneCellAnchor::group_shape))
            }
            _ => None,
        }
    }

    fn slot_group_mut(&mut self, slot: Slot) -> Option<&mut GroupShape> {
        match slot {
            Slot::Two(i) => self.two_cell_anchor_collection_mut()[i].group_shape_mut(),
            Slot::One(i) => self.one_cell_anchor_collection_mut()[i].group_shape_mut(),
            Slot::Image(i) => {
                let image = &mut self.image_collection_mut()[i];
                if image.two_cell_anchor().is_some() {
                    image.two_cell_anchor_mut()?.group_shape_mut()
                } else {
                    image.one_cell_anchor_mut()?.group_shape_mut()
                }
            }
            _ => None,
        }
    }
}

/// An anchor of one cell made one of two cells over the same box.
fn to_two_cell(one: OneCellAnchor, sizes: &Sizes) -> Result<TwoCellAnchor, EditError> {
    let mut one = one;
    let b = on_sheet(
        Model::One(&mut one)
            .bx(sizes)
            .ok_or(EditError::NoPosition)?,
    );
    let (mut from, mut to) = (MarkerType::default(), MarkerType::default());
    set_marker(&mut from, sizes, b.0, b.1);
    set_marker(&mut to, sizes, b.2, b.3);
    Ok(one.into_two_cell(from, to))
}

// The mirrors of the controls.

/// Whether an element as read is the mirror of the control `spid`
/// (`_x0000_s1025`): it has its `a14:compatExt`.
fn mirrors(tree: &Tree, node: Node, spid: &str) -> bool {
    tree.descendants(node)
        .any(|n| tree.local_name(n) == Some("compatExt") && tree.attribute(n, "spid") == Some(spid))
}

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

/// Paragraphs of a text, one a line, with the paragraph and run
/// properties `ppr` and `rpr` (of `src`; `None`: a run's of 11pt), or
/// aligned `algn`.
fn mirror_paragraphs(
    tree: &mut Tree,
    src: &Tree,
    text: &str,
    algn: &str,
    ppr: Option<Node>,
    rpr: Option<Node>,
) -> Vec<Node> {
    let run_attrs = |tree: &mut Tree, n: Node| {
        for (k, v) in [
            ("kumimoji", "1"),
            ("lang", "ja-JP"),
            ("altLang", "en-US"),
            ("sz", "1100"),
        ] {
            tree.set_attribute(n, k, v);
        }
    };
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    for line in text.split('\n') {
        let p = tree.new_element("a:p");
        match ppr.and_then(|n| tree.import(src, n)) {
            Some(n) => tree.append(p, n),
            None if !algn.is_empty() => {
                let n = tree.new_element("a:pPr");
                tree.set_attribute(n, "algn", algn);
                tree.append(p, n);
            }
            None => {}
        }
        if line.is_empty() {
            let end = tree.new_element("a:endParaRPr");
            run_attrs(tree, end);
            tree.append(p, end);
        } else {
            let r = tree.new_element("a:r");
            let pr = if let Some(n) = rpr.and_then(|n| tree.import(src, n)) {
                n
            } else {
                let n = tree.new_element("a:rPr");
                run_attrs(tree, n);
                n
            };
            tree.append(r, pr);
            let t = tree.new_element("a:t");
            let s = tree.new_text(line);
            tree.append(t, s);
            tree.append(r, t);
            tree.append(p, r);
        }
        out.push(p);
    }
    out
}

/// The text of a shape as read replaced: its paragraphs, one a line, keep
/// the first one's paragraph and run properties; a shape without a text
/// body gets one, centered as a new shape's. False when its paragraphs are
/// not of the prefix `a`.
fn set_tree_text(tree: &mut Tree, sp: Node, text: &str) -> bool {
    let src = tree.clone();
    let Some(body) = child(tree, sp, "txBody") else {
        let x = tree
            .node_name(sp)
            .map(|n| tree.prefix(n).to_string())
            .unwrap_or_default();
        let qname = if x.is_empty() {
            "txBody".to_string()
        } else {
            format!("{x}:txBody")
        };
        let body = tree.new_element(&qname);
        let pr = tree.new_element("a:bodyPr");
        for (k, v) in [
            ("vertOverflow", "clip"),
            ("horzOverflow", "clip"),
            ("rtlCol", "0"),
            ("anchor", "ctr"),
        ] {
            tree.set_attribute(pr, k, v);
        }
        tree.append(body, pr);
        let ls = tree.new_element("a:lstStyle");
        tree.append(body, ls);
        for p in mirror_paragraphs(tree, &src, text, "ctr", None, None) {
            tree.append(body, p);
        }
        match tree.child_elements(sp).last() {
            Some(last) => tree.insert_after(last, body),
            None => tree.append(sp, body),
        }
        return true;
    };
    let paras: Vec<Node> = tree
        .child_elements(body)
        .filter(|&c| tree.local_name(c) == Some("p"))
        .collect();
    if paras
        .first()
        .and_then(|&p| tree.node_name(p))
        .is_some_and(|n| tree.prefix(n) != "a")
    {
        return false;
    }
    let ppr = paras.first().and_then(|&p| child(tree, p, "pPr"));
    let rpr = paras.iter().find_map(|&p| {
        let r = child(tree, p, "r")?;
        child(tree, r, "rPr")
    });
    let new = mirror_paragraphs(tree, &src, text, "", ppr, rpr);
    if let (Some(&first), Some(&last)) = (paras.first(), paras.last()) {
        let mut gone = vec![first];
        let mut n = first;
        while n != last {
            match tree.next_sibling(n) {
                Some(next) => {
                    gone.push(next);
                    n = next;
                }
                None => break,
            }
        }
        for p in new {
            tree.insert_before(first, p);
        }
        for n in gone {
            tree.remove(n);
        }
    } else {
        let last = tree.child_elements(body).last();
        for p in new.into_iter().rev() {
            match last {
                Some(l) => tree.insert_after(l, p),
                None => tree.append(body, p),
            }
        }
    }
    true
}

/// Where the mirror of a control is in a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ControlMirror {
    /// It has none.
    None,
    /// An anchor kept as read (of `kept_anchor_collection`).
    Kept(usize),
    /// An anchor of the model (of `two_cell_anchor_collection`).
    Model(usize),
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

impl WorksheetDrawing {
    /// The mirror of the control whose shape is `id` (1025 of
    /// `_x0000_s1025`).
    pub(crate) fn control_mirror(&self, id: u32) -> ControlMirror {
        let spid = format!("_x0000_s{id}");
        if let Some(i) = self
            .kept_anchor_collection()
            .iter()
            .position(|k| mirrors(k.tree(), k.tree().root(), &spid))
        {
            return ControlMirror::Kept(i);
        }
        self.two_cell_anchor_collection()
            .iter()
            .position(|a| {
                a.shape().is_some_and(|s| {
                    s.non_visual_shape_properties()
                        .non_visual_drawing_properties()
                        .control_shape_id()
                        == id
                })
            })
            .map_or(ControlMirror::None, ControlMirror::Model)
    }

    /// The number of the shape of the control whose mirror in the drawing
    /// is named `name` (1025 of `_x0000_s1025`).
    pub(crate) fn mirror_named(&self, name: &str) -> Option<u32> {
        for kept in self.kept_anchor_collection() {
            let tree = kept.tree();
            for anchor in read_anchors(tree) {
                let named = tree
                    .descendants(anchor)
                    .find(|&n| tree.local_name(n) == Some("cNvPr"))
                    .and_then(|n| tree.attribute(n, "name"))
                    == Some(name);
                if !named {
                    continue;
                }
                let spid = tree
                    .descendants(anchor)
                    .find(|&n| tree.local_name(n) == Some("compatExt"))
                    .and_then(|n| tree.attribute(n, "spid"));
                if let Some(id) = spid
                    .and_then(|s| s.strip_prefix("_x0000_s"))
                    .and_then(|n| n.parse().ok())
                {
                    return Some(id);
                }
            }
        }
        self.two_cell_anchor_collection().iter().find_map(|a| {
            let nv = a
                .shape()?
                .non_visual_shape_properties()
                .non_visual_drawing_properties();
            (nv.control_shape_id() != 0 && nv.name() == name).then(|| nv.control_shape_id())
        })
    }

    /// The names of the objects of the drawing (and of those in groups).
    pub(crate) fn object_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for slot in self.slots() {
            match slot {
                Slot::Kept(i) => {
                    let tree = self.kept_anchor_collection()[i].tree();
                    tree_names(tree, tree.root(), &mut out);
                }
                Slot::Two(i) => match self.two_cell_anchor_collection()[i].group_shape() {
                    Some(g) => group_names(g, &mut out),
                    None => out.extend(self.id_name(slot).map(|n| n.1)),
                },
                Slot::One(i) => match self.one_cell_anchor_collection()[i].group_shape() {
                    Some(g) => group_names(g, &mut out),
                    None => out.extend(self.id_name(slot).map(|n| n.1)),
                },
                _ => out.extend(self.id_name(slot).map(|n| n.1)),
            }
        }
        out
    }

    /// Each anchor of the mirror `m` of the control `id` changed with `f`
    /// (given the anchor and, of a shape as read, the tree and the shape;
    /// of the model, its shape).
    fn each_mirror_anchor(
        &mut self,
        m: ControlMirror,
        id: u32,
        f: &mut dyn FnMut(&mut dyn AnchorEdit),
    ) {
        match m {
            ControlMirror::None => {}
            ControlMirror::Kept(i) => {
                let spid = format!("_x0000_s{id}");
                let Some(kept) = self.kept_anchor_collection_mut().get_mut(i) else {
                    return;
                };
                let tree = kept.tree_mut();
                for anchor in read_anchors(tree) {
                    if !mirrors(tree, anchor, &spid) {
                        continue;
                    }
                    f(&mut Read { tree, anchor });
                }
            }
            ControlMirror::Model(i) => {
                let Some(a) = self.two_cell_anchor_collection_mut().get_mut(i) else {
                    return;
                };
                f(&mut Model::Two(a));
            }
        }
    }

    /// The mirror `m` moved and sized to the box `b` (px): every anchor of
    /// it, and the transforms of their objects.
    pub(crate) fn place_mirror(&mut self, m: ControlMirror, sizes: &Sizes, b: Bx) {
        match m {
            ControlMirror::None => {}
            ControlMirror::Kept(i) => {
                let Some(kept) = self.kept_anchor_collection_mut().get_mut(i) else {
                    return;
                };
                let tree = kept.tree_mut();
                for anchor in read_anchors(tree) {
                    let mut a = Read { tree, anchor };
                    a.set_bx(sizes, b);
                    a.set_xfrm(b);
                }
            }
            ControlMirror::Model(i) => {
                if let Some(a) = self.two_cell_anchor_collection_mut().get_mut(i) {
                    let mut a = Model::Two(a);
                    a.set_bx(sizes, b);
                    a.set_xfrm(b);
                }
            }
        }
    }

    /// The names the mirror `m` of the control `id` has.
    pub(crate) fn mirror_names(&self, m: ControlMirror, id: u32) -> Vec<String> {
        match m {
            ControlMirror::None => Vec::new(),
            ControlMirror::Kept(i) => {
                let spid = format!("_x0000_s{id}");
                let Some(kept) = self.kept_anchor_collection().get(i) else {
                    return Vec::new();
                };
                let tree = kept.tree();
                let mut copy = tree.clone();
                let mut out = Vec::new();
                for anchor in read_anchors(tree) {
                    if !mirrors(tree, anchor, &spid) {
                        continue;
                    }
                    let a = Read {
                        tree: &mut copy,
                        anchor,
                    };
                    if let Some(pr) = a.c_nv_pr() {
                        out.extend(a.tree.attribute(pr, "name").map(str::to_string));
                    }
                }
                out
            }
            ControlMirror::Model(i) => self
                .two_cell_anchor_collection()
                .get(i)
                .and_then(two_nv)
                .map(|nv| nv.name().to_string())
                .into_iter()
                .collect(),
        }
    }

    /// The mirror `m` of the control `id` named `name`.
    pub(crate) fn rename_mirror(&mut self, m: ControlMirror, id: u32, name: &str) {
        self.each_mirror_anchor(m, id, &mut |a| a.set_name(name));
    }

    /// The text of the mirror `m` of the control `id` replaced (its
    /// shapes'). False when it cannot be.
    pub(crate) fn mirror_text(&mut self, m: ControlMirror, id: u32, text: &str) -> bool {
        match m {
            ControlMirror::None => true,
            ControlMirror::Model(i) => {
                if let Some(a) = self.two_cell_anchor_collection_mut().get_mut(i) {
                    if let Some(sp) = a.shape_mut() {
                        set_text(sp, text);
                    }
                }
                true
            }
            ControlMirror::Kept(i) => {
                let spid = format!("_x0000_s{id}");
                let Some(kept) = self.kept_anchor_collection_mut().get_mut(i) else {
                    return true;
                };
                let tree = kept.tree_mut();
                let mut done = true;
                for anchor in read_anchors(tree) {
                    if !mirrors(tree, anchor, &spid) {
                        continue;
                    }
                    let sp = {
                        let a = Read {
                            tree: &mut *tree,
                            anchor,
                        };
                        a.object().filter(|&o| a.tree.local_name(o) == Some("sp"))
                    };
                    if let Some(sp) = sp {
                        done &= set_tree_text(tree, sp, text);
                    }
                }
                done
            }
        }
    }

    /// The settings of the mirror `m` of the control `id` changed: its
    /// anchor's `editAs` (of two cells), its `clientData`'s
    /// `fPrintsWithSheet` and `fLocksWithSheet`, its shape's `fLocksText`
    /// ("0" when off).
    pub(crate) fn mirror_settings(&mut self, m: ControlMirror, id: u32, s: MirrorSettings<'_>) {
        self.each_mirror_anchor(m, id, &mut |a| {
            if let Some(p) = s.placement {
                if a.is_two_cell() {
                    a.set_edit_as(p);
                }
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

    /// The mirror `m` of a control kept as read (a mirror of the model
    /// written and read as a tree, in its place).
    fn mirror_kept(&mut self, m: ControlMirror) -> ControlMirror {
        use crate::helper::const_str::{
            DRAWING_MAIN_NS,
            DRAWINGML_MAIN_NS,
            MC_NS,
            SHEET_DRAWING_NS,
        };
        let ControlMirror::Model(i) = m else {
            return m;
        };
        let Some(a) = self.two_cell_anchor_collection().get(i) else {
            return ControlMirror::None;
        };
        let names = [
            ("xdr", SHEET_DRAWING_NS),
            ("a", DRAWINGML_MAIN_NS),
            ("mc", MC_NS),
            ("a14", DRAWING_MAIN_NS),
        ];
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        {
            let _declared = crate::tree::WrittenScope::enter(&names);
            let mut rels = crate::writer::relationships::PartRelationships::new();
            a.write_to(&mut writer, &mut rels, 0);
        }
        let out = writer.into_inner().into_inner();
        let Ok(mut tree) = Tree::parse(&out) else {
            return m;
        };
        tree.set_context(crate::tree::Context::new(names));
        let mut kept = super::KeptAnchor::made(tree);
        kept.place = a.place;
        self.two_cell_anchor_collection_mut().remove(i);
        self.kept_anchor_collection_mut().push(kept);
        ControlMirror::Kept(self.kept_anchor_collection().len() - 1)
    }

    /// The text of the mirror `m` of the form button `id` formatted as its
    /// VML text box: its runs' font, its paragraphs' alignment, its body's
    /// vertical anchor and insets.
    pub(crate) fn mirror_format(&mut self, m: ControlMirror, id: u32, f: &MirrorFormat<'_>) {
        let m = self.mirror_kept(m);
        let ControlMirror::Kept(i) = m else {
            return;
        };
        let spid = format!("_x0000_s{id}");
        let Some(kept) = self.kept_anchor_collection_mut().get_mut(i) else {
            return;
        };
        let tree = kept.tree_mut();
        for anchor in read_anchors(tree) {
            if !mirrors(tree, anchor, &spid) {
                continue;
            }
            let sp = {
                let a = Read {
                    tree: &mut *tree,
                    anchor,
                };
                a.object().filter(|&o| a.tree.local_name(o) == Some("sp"))
            };
            if let Some(sp) = sp {
                format_tree_text(tree, sp, f);
            }
        }
    }

    /// The mirror `m` taken away.
    pub(crate) fn remove_mirror(&mut self, m: ControlMirror) {
        match m {
            ControlMirror::None => {}
            ControlMirror::Kept(i) => {
                if i < self.kept_anchor_collection().len() {
                    self.kept_anchor_collection_mut().remove(i);
                }
            }
            ControlMirror::Model(i) => {
                if i < self.two_cell_anchor_collection().len() {
                    self.two_cell_anchor_collection_mut().remove(i);
                }
            }
        }
    }

    /// The mirror `m` put elsewhere among the objects drawn over one
    /// another.
    pub(crate) fn reorder_mirror(&mut self, m: ControlMirror, order: Order) {
        let slot = match m {
            ControlMirror::None => return,
            ControlMirror::Kept(i) => Slot::Kept(i),
            ControlMirror::Model(i) => Slot::Two(i),
        };
        let slots = self.slots();
        if let Some(at) = slots.iter().position(|&s| s == slot) {
            self.reorder(slots.len(), at, order);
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

/// An element's attributes set (`None`: taken away).
fn set_attrs(tree: &mut Tree, node: Node, attrs: &[(&str, Option<String>)]) {
    for (k, v) in attrs {
        match v {
            Some(v) => tree.set_attribute(node, k, v),
            None => {
                tree.remove_attribute(node, k);
            }
        }
    }
}

/// The text of a shape (`sp`, as read) formatted as `f` says.
#[allow(clippy::cast_possible_truncation)]
fn format_tree_text(tree: &mut Tree, sp: Node, f: &MirrorFormat<'_>) {
    const FILLS: &[&str] = &[
        "noFill",
        "solidFill",
        "gradFill",
        "blipFill",
        "pattFill",
        "grpFill",
    ];
    let Some(body) = child(tree, sp, "txBody") else {
        return;
    };
    let paragraphs: Vec<Node> = tree
        .child_elements(body)
        .filter(|&c| tree.local_name(c) == Some("p"))
        .collect();
    let a = paragraphs
        .first()
        .and_then(|&p| tree.node_qname(p))
        .and_then(|q| q.split_once(':'))
        .map_or("a:".to_string(), |(p, _)| format!("{p}:"));
    if let Some(bp) = child(tree, body, "bodyPr") {
        let mut attrs: Vec<(&str, Option<String>)> = Vec::new();
        if let Some(v) = f.valign {
            let anchor = match v {
                "top" => "t",
                "bottom" => "b",
                "justify" => "just",
                "distributed" => "dist",
                _ => "ctr",
            };
            attrs.push(("anchor", Some(anchor.to_string())));
        }
        if f.inset.is_some() || f.inset_auto.is_some() {
            let auto = f.inset_auto.unwrap_or(false) && f.inset.is_none();
            let four = f.inset.unwrap_or([None; 4]);
            for (i, k) in ["lIns", "tIns", "rIns", "bIns"].into_iter().enumerate() {
                let v = if auto {
                    Some(27432)
                } else {
                    four[i].map(|pt| (pt * 12700.0).round() as i64)
                };
                if let Some(v) = v {
                    attrs.push((k, Some(v.to_string())));
                }
            }
        }
        set_attrs(tree, bp, &attrs);
    }
    let Some(st) = f.style else {
        return;
    };
    let algn = st.align.as_deref().map(|v| {
        match v {
            "center" => "ctr",
            "right" => "r",
            "justify" => "just",
            "distributed" => "dist",
            _ => "l",
        }
        .to_string()
    });
    let flag = |on: Option<bool>| on.map(|b| if b { "1" } else { "0" }.to_string());
    let rattrs: Vec<(&str, Option<String>)> = [
        (
            "sz",
            st.size.map(|p| ((p * 100.0).round() as i64).to_string()),
        ),
        ("b", flag(st.bold)),
        ("i", flag(st.italic)),
        (
            "u",
            st.underline
                .map(|u| if u { "sng" } else { "none" }.to_string()),
        ),
        (
            "strike",
            st.strike
                .map(|u| if u { "sngStrike" } else { "noStrike" }.to_string()),
        ),
    ]
    .into_iter()
    .filter(|v| v.1.is_some())
    .collect();
    let fill = st
        .color
        .as_ref()
        .map(|c| c.clone().unwrap_or_else(|| "000000".to_string()));
    let face = st.face.clone();
    let fonted = !rattrs.is_empty() || fill.is_some() || face.is_some();
    let run_props = |tree: &mut Tree, rpr: Node| {
        set_attrs(tree, rpr, &rattrs);
        let kids: Vec<Node> = tree.child_elements(rpr).collect();
        for c in kids {
            let l = tree.local_name(c).unwrap_or_default();
            if (fill.is_some() && FILLS.contains(&l))
                || (face.is_some() && matches!(l, "latin" | "ea" | "cs"))
            {
                tree.remove(c);
            }
        }
        if let Some(color) = &fill {
            let sf = tree.new_element(&format!("{a}solidFill"));
            let clr = tree.new_element(&format!("{a}srgbClr"));
            tree.set_attribute(clr, "val", color);
            tree.append(sf, clr);
            // (After its line, else first.)
            let ln = tree
                .child_elements(rpr)
                .filter(|&c| tree.local_name(c) == Some("ln"))
                .last();
            match ln {
                Some(ln) => tree.insert_after(ln, sf),
                None => tree.prepend(rpr, sf),
            }
        }
        if let Some(face) = &face {
            let late = tree.child_elements(rpr).find(|&c| {
                matches!(
                    tree.local_name(c),
                    Some("sym" | "hlinkClick" | "hlinkMouseOver" | "rtl" | "extLst")
                )
            });
            for tag in ["latin", "ea"] {
                let n = tree.new_element(&format!("{a}{tag}"));
                tree.set_attribute(n, "typeface", face);
                match late {
                    Some(l) => tree.insert_before(l, n),
                    None => tree.append(rpr, n),
                }
            }
        }
    };
    for p in paragraphs {
        if let Some(al) = &algn {
            if let Some(ppr) = child(tree, p, "pPr") {
                tree.set_attribute(ppr, "algn", al);
            } else {
                let n = tree.new_element(&format!("{a}pPr"));
                tree.set_attribute(n, "algn", al);
                tree.prepend(p, n);
            }
        }
        if !fonted {
            continue;
        }
        let runs: Vec<Node> = tree
            .child_elements(p)
            .filter(|&c| tree.local_name(c) == Some("r"))
            .collect();
        for r in runs {
            let rpr = child(tree, r, "rPr").unwrap_or_else(|| {
                let n = tree.new_element(&format!("{a}rPr"));
                tree.set_attribute(n, "lang", "ja-JP");
                tree.set_attribute(n, "altLang", "en-US");
                tree.prepend(r, n);
                n
            });
            run_props(tree, rpr);
        }
        if let Some(end) = child(tree, p, "endParaRPr") {
            run_props(tree, end);
        }
    }
}

/// An object of the drawing as it is found by what it shows (see
/// [`WorksheetDrawing::listed_objects`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedObject {
    /// Its id (`cNvPr/@id`; a control's mirror's, its shape's number).
    pub id:      u32,
    /// Its name (`cNvPr/@name`).
    pub name:    String,
    /// The text of a shape (its paragraphs a line each); empty for the
    /// others.
    pub text:    String,
    /// The cell its top left corner is in (column, row; from 0), of an
    /// anchor of cells.
    pub from:    Option<(u32, u32)>,
    /// The mirror of a form or `ActiveX` control.
    pub control: bool,
}

impl WorksheetDrawing {
    /// The objects of the drawing in their order (the one in front last),
    /// as Excel lists them in `Shapes`: those of its top (not those in a
    /// group), the mirrors of the controls with them.
    #[must_use]
    pub fn listed_objects(&self) -> Vec<ListedObject> {
        let mut out = Vec::new();
        for slot in self.slots() {
            let Some((id, name)) = self.id_name(slot) else {
                continue;
            };
            let control = self.is_control(slot);
            let model = |shape: Option<&Shape>| {
                shape
                    .and_then(Shape::text_body)
                    .map(|b| {
                        b.paragraph()
                            .iter()
                            .map(Paragraph::plain_text)
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default()
            };
            let two = |a: &TwoCellAnchor| {
                (
                    Some((a.from_marker().col(), a.from_marker().row())),
                    model(a.shape()),
                )
            };
            let one = |a: &OneCellAnchor| {
                (
                    Some((a.from_marker().col(), a.from_marker().row())),
                    model(a.shape()),
                )
            };
            let (from, text) = match slot {
                Slot::Chart(i) => (
                    two(self.chart_collection()[i].two_cell_anchor()).0,
                    String::new(),
                ),
                Slot::Image(i) => {
                    let image = &self.image_collection()[i];
                    image
                        .two_cell_anchor()
                        .map(two)
                        .or_else(|| image.one_cell_anchor().map(one))
                        .unwrap_or_default()
                }
                Slot::Two(i) => two(&self.two_cell_anchor_collection()[i]),
                Slot::One(i) => one(&self.one_cell_anchor_collection()[i]),
                Slot::Kept(i) => kept_listed(self.kept_anchor_collection()[i].tree()),
            };
            out.push(ListedObject {
                id,
                name,
                text: if control { String::new() } else { text },
                from,
                control,
            });
        }
        out
    }
}

/// The mirror of an embedded object (written after the objects of the
/// drawing) as it is listed.
pub(crate) fn listed_mirror(a: &TwoCellAnchor) -> Option<ListedObject> {
    let (id, name) = id_name(two_nv(a)?);
    Some(ListedObject {
        id,
        name: name.to_string(),
        text: String::new(),
        from: Some((a.from_marker().col(), a.from_marker().row())),
        control: true,
    })
}

/// The cell of the top left corner and the text of an anchor kept as read
/// (the last of an `mc:AlternateContent`: the one every reader reads).
fn kept_listed(tree: &Tree) -> (Option<(u32, u32)>, String) {
    let Some(&anchor) = read_anchors(tree).last() else {
        return (None, String::new());
    };
    let child = |n: Node, local: &str| {
        tree.child_elements(n)
            .find(|&c| tree.local_name(c) == Some(local))
    };
    let from = child(anchor, "from").and_then(|f| {
        let num = |l: &str| child(f, l).and_then(|n| tree.text(n).trim().parse::<u32>().ok());
        Some((num("col")?, num("row")?))
    });
    let text = child(anchor, "sp")
        .and_then(|sp| child(sp, "txBody"))
        .map(|body| {
            tree.child_elements(body)
                .filter(|&p| tree.local_name(p) == Some("p"))
                .map(|p| {
                    let mut line = String::new();
                    for r in tree.child_elements(p) {
                        match tree.local_name(r) {
                            Some("r" | "fld") => {
                                if let Some(t) = child(r, "t") {
                                    line.push_str(&tree.text(t));
                                }
                            }
                            Some("br") => line.push('\n'),
                            _ => {}
                        }
                    }
                    line
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    (from, text)
}
