//! Changing the controls of a sheet as Excel changes them (see
//! [`Worksheet::edit_control`]).
//!
//! A form control is kept in up to four places, which must agree: its shape
//! in the sheet's VML drawing (`x:ClientData`: its kind, anchor, macro,
//! linked cell...: what Excel 2007 and `LibreOffice` read), and, as Excel
//! 2010 and later save it, an entry of the sheet's `<controls>` (its name,
//! settings and anchor), its properties (`xl/ctrlProps/ctrlProp<n>.xml`) and
//! a hidden mirror in the sheet's drawing (`a14:compatExt`). An `ActiveX`
//! control is kept in its part and data, an entry of `<controls>`, a VML
//! shape (`ObjectType="Pict"`) and a mirror too. A control is changed in all
//! the places it is in, each written as Excel writes it there.

use std::fmt;

use crate::{
    drawingml::sizes::Sizes,
    structs::{
        ShapeId,
        Worksheet,
        activex_stream::{
            AUTO_SIZE,
            BACK_STYLE,
            BOLD,
            ENABLED,
            ITALIC,
            STRIKE,
            Stream,
            UNDERLINE,
            WORD_WRAP,
            default_colors,
            forms_type,
            ole_of,
        },
        drawing::spreadsheet::{
            Bx,
            EditAsValues,
            ListedObject,
            MirrorFormat,
            MirrorSettings,
            ObjectPlace,
            Order,
            WorksheetDrawing,
            box_of,
            marker_at,
            marker_point,
            on_sheet,
        },
        sheet_controls::{
            ControlMarker,
            ControlPart,
            SheetControl,
            SheetControls,
        },
        vml::VmlControlShape,
    },
};

/// A macro as Excel writes it where an object or a control runs it: one of
/// the workbook (`Module1.run`) as `[0]!Module1.run`; one named with its
/// workbook (`'Book2.xlsm'!run`) as it is.
pub(crate) fn macro_value(name: &str) -> String {
    if name.contains('!') {
        name.to_string()
    } else {
        format!("[0]!{name}")
    }
}

/// What is changed of a control (`None`: as it is).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlEdit {
    /// Moved and sized.
    pub place:       Option<ObjectPlace>,
    /// Deleted, with its parts (the rest is not changed).
    pub delete:      bool,
    /// Its text (a button's, a check box's...: one paragraph a line); an
    /// `ActiveX` control's caption, or the value of a text, list or combo
    /// box.
    pub text:        Option<String>,
    /// The cell it is linked to (`$B$2`, `Sheet2!$B$2`; `Some(None)`: none).
    pub link:        Option<Option<String>>,
    /// The cells of the items of a list or combo box.
    pub items:       Option<Option<String>>,
    /// A check box or option button checked.
    pub checked:     Option<bool>,
    /// The item selected in a list or combo box (1 for the first; 0: none).
    pub selected:    Option<i64>,
    /// A spin button's or scroll bar's value, least and greatest, step and
    /// page (0 to 30000).
    pub value:       Option<i64>,
    pub min:         Option<i64>,
    pub max:         Option<i64>,
    pub step:        Option<i64>,
    pub page:        Option<i64>,
    /// オブジェクトの位置関係: how it moves and sizes with the cells.
    pub placement:   Option<EditAsValues>,
    /// オブジェクトを印刷する.
    pub print:       Option<bool>,
    /// ロック.
    pub locked:      Option<bool>,
    /// 文字列のロック (of a control with a text).
    pub lock_text:   Option<bool>,
    /// 代替テキスト (empty: none).
    pub alt_text:    Option<String>,
    /// Its new name: one no other object of the sheet has (an `ActiveX`
    /// control's is the name VBA knows it by, so an identifier).
    pub rename:      Option<String>,
    pub hidden:      Option<bool>,
    /// The macro it runs when clicked (a form control's, `Module1.run`;
    /// `Some(None)`: none). Written as Excel writes it (`[0]!Module1.run`).
    pub macro_name:  Option<Option<String>>,
    /// Its place among the objects drawn over one another (its mirror's).
    pub order:       Option<Order>,
    /// 文字の配置 of a form button: across (`left`, `center`, `right`,
    /// `justify`, `distributed`) and down (`top`, `center`, `bottom`,
    /// `justify`, `distributed`).
    pub text_align:  Option<String>,
    pub text_valign: Option<String>,
    /// 余白 of a form button (pt: left, top, right, bottom; `None`: as it
    /// is), and 自動 (the margins Excel gives).
    pub inset:       Option<[Option<f64>; 4]>,
    pub inset_auto:  Option<bool>,
    /// コントロールの書式設定: a form button's font, an `ActiveX` control's
    /// font, colors and properties.
    pub format:      Option<ControlFormat>,
    /// What is written where a control has nothing (by the language of the
    /// workbook).
    pub defaults:    ControlDefaults,
}

/// The font of a control's text, and the properties of an `ActiveX`
/// control (`None`: as it is). Colors: `RRGGBB` (`Some(None)`: the kind's
/// own).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlFormat {
    pub font_name:  Option<String>,
    /// Points.
    pub font_size:  Option<f64>,
    pub bold:       Option<bool>,
    pub italic:     Option<bool>,
    pub underline:  Option<bool>,
    pub strike:     Option<bool>,
    pub fore_color: Option<Option<String>>,
    /// `BackColor`, `BackStyle` (opaque), `Enabled`, `WordWrap`, `AutoSize`
    /// of an `ActiveX` control.
    pub back_color: Option<Option<String>>,
    pub opaque:     Option<bool>,
    pub enabled:    Option<bool>,
    pub word_wrap:  Option<bool>,
    pub auto_size:  Option<bool>,
}

impl ControlFormat {
    fn font_asked(&self) -> bool {
        self.font_name.is_some()
            || self.font_size.is_some()
            || self.bold.is_some()
            || self.italic.is_some()
            || self.underline.is_some()
            || self.strike.is_some()
    }

    /// What only `ActiveX` controls have.
    fn activex_only(&self) -> bool {
        self.back_color.is_some()
            || self.opaque.is_some()
            || self.enabled.is_some()
            || self.word_wrap.is_some()
            || self.auto_size.is_some()
    }
}

/// What is written where a control has nothing, by the language of the
/// workbook (empty: Excel's in English).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlDefaults {
    /// The face a form control's text is shown in when its text box names
    /// none (Excel's: ＭＳ Ｐゴシック in Japanese, Calibri; 11pt).
    pub text_face:   String,
    /// The font of a text box put on a form control that has none (face,
    /// points: the system UI font at 10pt).
    pub ui_font:     (String, f64),
    /// The font an `ActiveX` control without one is given when its font is
    /// changed, as the VBA editor stores it (face, height in twips,
    /// character set, pitch and family).
    pub stored_font: (String, i64, i64, i64),
}

impl ControlDefaults {
    fn text_face(&self) -> &str {
        if self.text_face.is_empty() {
            "Calibri"
        } else {
            &self.text_face
        }
    }

    fn ui_font(&self) -> (String, f64) {
        if self.ui_font.0.is_empty() {
            ("Segoe UI".into(), 10.0)
        } else {
            self.ui_font.clone()
        }
    }

    fn stored_font(&self) -> (&str, i64, i64, i64) {
        if self.stored_font.0.is_empty() {
            ("Tahoma", 160, 0, 2)
        } else {
            let f = &self.stored_font;
            (f.0.as_str(), f.1, f.2, f.3)
        }
    }
}

/// The font and alignment a form button's text is given (`None`: as it
/// is).
#[derive(Clone, Debug, Default)]
pub(crate) struct BoxStyle {
    pub(crate) face:      Option<String>,
    pub(crate) size:      Option<f64>,
    #[allow(clippy::option_option)]
    pub(crate) color:     Option<Option<String>>,
    pub(crate) bold:      Option<bool>,
    pub(crate) italic:    Option<bool>,
    pub(crate) underline: Option<bool>,
    pub(crate) strike:    Option<bool>,
    pub(crate) align:     Option<String>,
}

impl BoxStyle {
    pub(crate) fn any(&self) -> bool {
        self.face.is_some()
            || self.size.is_some()
            || self.color.is_some()
            || self.bold.is_some()
            || self.italic.is_some()
            || self.underline.is_some()
            || self.strike.is_some()
            || self.align.is_some()
    }
}

impl ControlEdit {
    /// Its settings: those of the form controls'.
    fn control_only(&self) -> bool {
        self.link.is_some()
            || self.items.is_some()
            || self.checked.is_some()
            || self.selected.is_some()
            || self.value.is_some()
            || self.min.is_some()
            || self.max.is_some()
            || self.step.is_some()
            || self.page.is_some()
    }

    fn formatted(&self) -> bool {
        self.text_align.is_some()
            || self.text_valign.is_some()
            || self.inset.is_some()
            || self.inset_auto.is_some()
            || self.format.is_some()
            || self.placement.is_some()
            || self.print.is_some()
            || self.locked.is_some()
            || self.lock_text.is_some()
            || self.alt_text.is_some()
    }

    fn numbers(&self) -> bool {
        self.value.is_some() || self.min.is_some() || self.max.is_some() || self.step.is_some()
    }
}

/// Why a control was not changed (nothing of it is then).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ControlError {
    /// The sheet has no such control.
    NotFound,
    /// A note, an embedded object or a picture: not a control.
    NotControl,
    /// The sheet has form controls kept in its VML drawing alone (as Excel
    /// 2007 writes them): Excel writes them all in full when it saves a
    /// change of one.
    VmlAlone,
    /// An `ActiveX` control that is not of Microsoft Forms 2.0.
    NotForms,
    /// Its kind does not have this (its text, linked cell, items, checked
    /// state, selected item, value, page...).
    Lacks(&'static str),
    /// A number out of its range (0 to 30000; the least no greater than the
    /// greatest, the value between them, a step and a page of 1 or more, an
    /// item of the items).
    OutOfRange(&'static str),
    /// The least (`.0`) is greater than the greatest (`.1`).
    MinAboveMax(i64, i64),
    /// The value (`.0`) is not between the least (`.1`) and the greatest
    /// (`.2`).
    ValueOutside(i64, i64, i64),
    /// The item selected is past its items (`items`: how many it has; 0
    /// is none selected).
    ItemOutOfRange(usize),
    /// Its position cannot be read.
    NoPosition,
    /// It has no settings in `<controls>` (`controlPr`).
    NoSettings,
    /// An `ActiveX` control's name must be an identifier.
    BadName,
    /// It has no name saved to change.
    NoName,
    /// Another object of the sheet has the name.
    NameTaken,
    /// Its data (of an `ActiveX` control) cannot be read or is kept
    /// otherwise.
    Data,
    /// Its text cannot be written as it is kept (no text box with a
    /// paragraph to take its font from).
    Text,
    /// Its `x:ClientData` has nothing in it.
    Vml,
    /// There is no such kind of control.
    Kind,
    /// The sheet's VML drawing has no more numbers for shapes.
    Full,
    /// What was made of it is not XML.
    Xml,
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("no such control"),
            Self::NotControl => f.write_str("not a form or ActiveX control"),
            Self::VmlAlone => f.write_str("the sheet has form controls kept in VML alone"),
            Self::NotForms => f.write_str("not a control of Microsoft Forms 2.0"),
            Self::Lacks(what) => write!(f, "its kind has no {what}"),
            Self::OutOfRange(what) => write!(f, "{what} out of its range"),
            Self::MinAboveMax(min, max) => {
                write!(f, "the minimum ({min}) greater than the maximum ({max})")
            }
            Self::ValueOutside(value, min, max) => {
                write!(f, "the value ({value}) not between {min} and {max}")
            }
            Self::ItemOutOfRange(items) => {
                write!(f, "the item selected out of its range (0 to {items})")
            }
            Self::NoPosition => f.write_str("cannot read its position"),
            Self::NoSettings => f.write_str("it has no settings (controlPr)"),
            Self::BadName => f.write_str("an ActiveX control's name must be an identifier"),
            Self::NoName => f.write_str("it has no name saved"),
            Self::NameTaken => f.write_str("another object of the sheet has the name"),
            Self::Data => f.write_str("cannot read or change its data"),
            Self::Text => f.write_str("cannot write its text as it is kept"),
            Self::Vml => f.write_str("its x:ClientData has nothing in it"),
            Self::Kind => f.write_str("no such kind of control"),
            Self::Full => f.write_str("the sheet's VML drawing has no more numbers for shapes"),
            Self::Xml => f.write_str("what was made of it is not XML"),
        }
    }
}

impl std::error::Error for ControlError {}

/// The kinds of form controls (VML's `ObjectType`).
pub(crate) const FORM_KINDS: [&str; 9] = [
    "Button", "Checkbox", "Radio", "Label", "GBox", "List", "Drop", "Spin", "Scroll",
];

/// What each kind of form control (its VML `ObjectType`) has of the
/// settings an edit changes.
fn has(object: &str, what: &str) -> bool {
    match what {
        "text" => matches!(object, "Button" | "Checkbox" | "Radio" | "Label" | "GBox"),
        "link" => matches!(
            object,
            "Checkbox" | "Radio" | "List" | "Drop" | "Spin" | "Scroll"
        ),
        "items" | "selected" => matches!(object, "List" | "Drop"),
        "checked" => matches!(object, "Checkbox" | "Radio"),
        "value" => matches!(object, "Spin" | "Scroll"),
        "page" => object == "Scroll",
        _ => false,
    }
}

/// What each Microsoft Forms type of `ActiveX` control has.
fn activex_has(forms: &str, what: &str) -> bool {
    match what {
        "text" => !matches!(forms, "SpinButton" | "ScrollBar" | ""),
        "checked" => matches!(forms, "CheckBox" | "OptionButton" | "ToggleButton"),
        "link" => !matches!(forms, "CommandButton" | "Label" | ""),
        "items" => matches!(forms, "ListBox" | "ComboBox"),
        "value" => matches!(forms, "SpinButton" | "ScrollBar"),
        "page" => forms == "ScrollBar",
        _ => false,
    }
}

/// Whether an `ActiveX` control keeps its data as its CLSID and a stream.
fn is_stream(persistence: &str) -> bool {
    matches!(persistence, "persistStream" | "persistStreamInit")
}

/// The number of cells of a range (`$A$1:$A$3`, `Sheet2!A1:B2`; 0: none).
fn cells_of(range: &str) -> i64 {
    let cells = range.rsplit_once('!').map_or(range, |(_, c)| c);
    let cells = cells.replace('$', "").to_ascii_uppercase();
    let (a, b) = cells.split_once(':').unwrap_or((&cells, &cells));
    let point = |s: &str| crate::helper::coordinate::index_from_coordinate(s);
    let (pa, pb) = (point(a), point(b));
    let span = |x: Option<u32>, y: Option<u32>, whole: u32| match (x, y) {
        (Some(x), Some(y)) => Some(i64::from(x.abs_diff(y)) + 1),
        (None, None) => Some(i64::from(whole)),
        _ => None,
    };
    match (span(pa.0, pb.0, 16_384), span(pa.1, pb.1, 1_048_576)) {
        (Some(w), Some(h)) if pa.0.is_some() || pa.1.is_some() => w * h,
        _ => 0,
    }
}

/// A text box put on a control that has none: `text` in `face` at `pt`
/// points, a paragraph a line (left aligned).
fn new_textbox(text: &str, face: &str, pt: f64) -> String {
    #[allow(clippy::cast_possible_truncation)]
    let size = (pt * 20.0).round() as i64;
    let face = quick_xml::escape::escape(face);
    let lines = text
        .replace("\r\n", "\n")
        .split('\n')
        .map(|l| {
            format!(
                "<div style=\"text-align:left\"><font face=\"{face}\" size=\"{size}\" \
                 color=\"#000000\">{}</font></div>",
                crate::structs::vml::text::line_xml(l)
            )
        })
        .collect::<Vec<_>>()
        .concat();
    format!("<v:textbox style=\"mso-direction-alt:auto\" o:singleclick=\"f\">{lines}</v:textbox>")
}

/// A VML anchor: the columns and rows with the offsets in pixels.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn vml_anchor(sizes: &Sizes, b: Bx) -> String {
    let (c1, dx1, r1, dy1) = sizes.marker(b.0, b.1);
    let (c2, dx2, r2, dy2) = sizes.marker(b.2, b.3);
    let r = |v: f64| v.round() as i64;
    format!(
        "{c1}, {}, {r1}, {}, {c2}, {}, {r2}, {}",
        r(dx1),
        r(dy1),
        r(dx2),
        r(dy2)
    )
}

/// A VML style with the position and size of a box (pt) written in it:
/// in place of those it has, else after what it has.
pub(super) fn vml_style(style: &str, b: Bx) -> String {
    let pt = |px: f64| format!("{}pt", (px * 0.75 * 100.0).round() / 100.0);
    let set = [
        ("margin-left", pt(b.0)),
        ("margin-top", pt(b.1)),
        ("width", pt(b.2 - b.0)),
        ("height", pt(b.3 - b.1)),
    ];
    let mut parts: Vec<String> = style
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    for (key, value) in set {
        let item = format!("{key}:{value}");
        match parts
            .iter()
            .position(|p| p.split(':').next().is_some_and(|k| k.trim() == key))
        {
            Some(i) => parts[i] = item,
            None => parts.push(item),
        }
    }
    parts.join(";")
}

/// A VML style hidden (`visibility:hidden`) or shown.
fn styled_visibility(style: &str, hidden: bool) -> String {
    let mut parts: Vec<String> = style
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty() && p.split(':').next().map(str::trim) != Some("visibility"))
        .map(str::to_string)
        .collect();
    if hidden {
        parts.push("visibility:hidden".into());
    }
    parts.join(";")
}

/// The controls of a sheet as an edit changes them (written back to the
/// sheet when it is made whole).
struct Controls {
    list:     SheetControls,
    vml:      Vec<VmlControlShape>,
    drawing:  WorksheetDrawing,
    /// The relationships of the pictures of the controls deleted.
    pictures: Vec<String>,
}

/// A cell a control is linked to (as written: `$B$2`, `Sheet2!$B$2`) and
/// what goes in it (as typed: `TRUE`, `3`, `'text`).
pub type LinkedValue = (String, String);

impl Controls {
    fn shape(&self, id: ShapeId) -> Option<usize> {
        self.vml.iter().position(|s| s.shape_id() == id)
    }

    fn mirror(&self, id: ShapeId) -> Option<usize> {
        self.drawing.control_mirror(id)
    }

    /// Whether the sheet has form controls kept in VML alone.
    fn vml_alone(&self) -> bool {
        self.vml
            .iter()
            .any(|s| FORM_KINDS.contains(&s.object_type()) && self.list.get(s.shape_id()).is_none())
    }

    /// Moved and sized, or deleted.
    fn change(
        &mut self,
        sizes: &Sizes,
        id: ShapeId,
        edit: &ControlEdit,
    ) -> Result<(), ControlError> {
        let entry = self.list.get(id);
        let activex = entry.is_some_and(SheetControl::is_activex);
        let shape = self.shape(id);
        if entry.is_none() && shape.is_none() {
            return Err(ControlError::NotFound);
        }
        if let Some(i) = shape {
            let t = self.vml[i].object_type();
            if t == "Note" || (t == "Pict" && !activex) {
                return Err(ControlError::NotControl);
            }
        }
        let mirror = self.mirror(id);
        if edit.delete {
            if let Some(i) = shape {
                self.vml.remove(i);
            }
            if let Some(gone) = self.list.remove(id) {
                self.pictures.extend(
                    gone.properties()
                        .and_then(|p| p.picture())
                        .map(str::to_string),
                );
            }
            self.drawing.remove_mirror(mirror);
            return Ok(());
        }
        let Some(place) = &edit.place else {
            return Ok(());
        };
        // Where it is now: the sheet's anchor (EMU), else VML's (pixels).
        let point = |m: &ControlMarker| marker_point(sizes, m.col, m.col_off, m.row, m.row_off);
        let now = entry
            .and_then(|e| e.properties()?.anchor.as_ref())
            .map(|a| {
                let (f, t) = (point(&a.from), point(&a.to));
                (f.0, f.1, t.0, t.1)
            })
            .or_else(|| {
                let v = self.vml[shape?].anchor()?;
                Some((
                    sizes.x(v[0]) + f64::from(v[1]),
                    sizes.y(v[2]) + f64::from(v[3]),
                    sizes.x(v[4]) + f64::from(v[5]),
                    sizes.y(v[6]) + f64::from(v[7]),
                ))
            })
            .ok_or(ControlError::NoPosition)?;
        let b = on_sheet(box_of(sizes, place, (now.2 - now.0, now.3 - now.1)));
        if let Some(i) = shape {
            let s = &mut self.vml[i];
            s.set_anchor_text(&vml_anchor(sizes, b));
            let style = vml_style(s.style(), b);
            s.set_style(&style);
        }
        if let Some(e) = self.list.get_mut(id) {
            if let Some(a) = e.properties_mut().and_then(|p| p.anchor.as_mut()) {
                for (m, x, y) in [(&mut a.from, b.0, b.1), (&mut a.to, b.2, b.3)] {
                    let (col, col_off, row, row_off) = marker_at(sizes, x, y);
                    *m = ControlMarker {
                        col,
                        col_off,
                        row,
                        row_off,
                    };
                }
            }
            // An `ActiveX` control's own size (HIMETRIC), in its data.
            #[allow(clippy::cast_possible_truncation)]
            let himetric = |px: f64| (px * 2540.0 / 96.0).round() as i32;
            if let Some(ControlPart::ActiveX(part)) = e.part_mut() {
                let (class, _) =
                    crate::drawingml::controls::class_of(&part.class_id().unwrap_or_default());
                let stream = part
                    .data()
                    .filter(|_| is_stream(&part.persistence().unwrap_or_default()))
                    .and_then(|d| Stream::read(class, d));
                if let Some(mut st) = stream {
                    st.set_size(himetric(b.2 - b.0), himetric(b.3 - b.1));
                    part.set_data(st.write());
                }
            }
        }
        self.drawing.place_mirror(mirror, id, sizes, b);
        Ok(())
    }

    /// Its text and settings changed: in its VML shape, its properties, its
    /// mirror, its entry of `<controls>`. Returns the cell it is linked to
    /// and what goes in it, when its state or value changed (Excel writes
    /// the cell then).
    fn configure(
        &mut self,
        id: ShapeId,
        edit: &ControlEdit,
    ) -> Result<Option<LinkedValue>, ControlError> {
        if self.list.get(id).is_some_and(SheetControl::is_activex) {
            return self.configure_activex(id, edit);
        }
        let shape = self.shape(id);
        let form = self.list.get(id).and_then(SheetControl::form).cloned();
        let prop = |name: &str| form.as_ref().and_then(|f| f.get(name)).map(str::to_string);
        let vml = &self.vml;
        let client = |name: &str| shape.and_then(|i| vml[i].client_value(name));
        let object = match shape {
            Some(i) => self.vml[i].object_type().to_string(),
            None => match prop("objectType").as_deref() {
                Some("CheckBox") => "Checkbox".to_string(),
                Some(t) => t.to_string(),
                None => String::new(),
            },
        };
        if object.is_empty() {
            return Err(ControlError::NotFound);
        }
        if matches!(object.as_str(), "Pict" | "Note") {
            return Err(ControlError::NotControl);
        }
        for n in [
            edit.selected,
            edit.value,
            edit.min,
            edit.max,
            edit.step,
            edit.page,
        ] {
            if n.is_some_and(|n| !(0..=30000).contains(&n)) {
                return Err(ControlError::OutOfRange("a number"));
            }
        }
        for (what, on) in [
            ("text", edit.text.is_some()),
            ("link", edit.link.is_some()),
            ("items", edit.items.is_some()),
            ("checked", edit.checked.is_some()),
            ("selected", edit.selected.is_some()),
            ("value", edit.numbers()),
            ("page", edit.page.is_some()),
        ] {
            if on && !has(&object, what) {
                return Err(ControlError::Lacks(what));
            }
        }
        if edit.lock_text.is_some() && !has(&object, "text") {
            return Err(ControlError::Lacks("text locking"));
        }
        // Its format: a button's font, 配置 and 余白 (Excel's コントロールの
        // 書式設定 has them for a button only). What an `ActiveX` control
        // has besides.
        let fmt = edit.format.clone().unwrap_or_default();
        let button = object == "Button";
        for (on, ok, what) in [
            (fmt.font_asked() || fmt.fore_color.is_some(), button, "font"),
            (
                edit.text_align.is_some() || edit.text_valign.is_some(),
                button,
                "text alignment",
            ),
            (
                edit.inset.is_some() || edit.inset_auto.is_some(),
                button,
                "margins",
            ),
            (fmt.activex_only(), false, "properties of ActiveX controls"),
        ] {
            if on && !ok {
                return Err(ControlError::Lacks(what));
            }
        }

        // The value in its range.
        let now = |p: &str, c: &str, d: i64| -> i64 {
            prop(p)
                .or_else(|| client(c))
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
        };
        let mut numbers: Vec<(&str, &str, i64)> = Vec::new();
        if has(&object, "value") && (edit.numbers() || edit.page.is_some()) {
            let min = edit.min.unwrap_or_else(|| now("min", "Min", 0));
            let max = edit.max.unwrap_or_else(|| now("max", "Max", 100));
            if min > max {
                return Err(ControlError::MinAboveMax(min, max));
            }
            let value = edit.value.unwrap_or_else(|| now("val", "Val", min));
            if edit.value.is_some() && !(min..=max).contains(&value) {
                return Err(ControlError::ValueOutside(value, min, max));
            }
            let step = edit.step.unwrap_or_else(|| now("inc", "Inc", 1));
            if step < 1 {
                return Err(ControlError::OutOfRange("the step"));
            }
            numbers.push(("val", "Val", value.clamp(min, max)));
            numbers.push(("min", "Min", min));
            numbers.push(("max", "Max", max));
            numbers.push(("inc", "Inc", step));
            if let Some(page) = edit.page {
                if page < 1 {
                    return Err(ControlError::OutOfRange("the page"));
                }
                numbers.push(("page", "Page", page));
            }
        }

        // The settings: (the attribute of the properties, the element of
        // VML, the value; `None` takes it away).
        let mut set: Vec<(&str, &str, Option<String>)> = Vec::new();
        if let Some(link) = &edit.link {
            set.push(("fmlaLink", "FmlaLink", link.clone()));
        }
        if let Some(items) = &edit.items {
            set.push(("fmlaRange", "FmlaRange", items.clone()));
        }
        if let Some(on) = edit.checked {
            set.push(("checked", "Checked", on.then(|| "1".to_string())));
        }
        if let Some(sel) = edit.selected {
            let items = edit
                .items
                .clone()
                .unwrap_or_else(|| prop("fmlaRange").or_else(|| client("FmlaRange")))
                .filter(|r| !r.is_empty());
            let count = items.as_deref().map_or(0, cells_of);
            if sel > count {
                return Err(ControlError::ItemOutOfRange(
                    usize::try_from(count).unwrap_or(0),
                ));
            }
            set.push(("sel", "Sel", Some(sel.to_string())));
        }
        for (p, c, v) in &numbers {
            set.push((p, c, Some(v.to_string())));
        }
        // 配置: VML's `Left`, `Center`, ...; the properties' `left`, ...
        let capital = |v: &str| {
            let mut c = v.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        };
        let mut props_extra: Vec<(&str, Option<String>)> = Vec::new();
        if let Some(a) = &edit.text_align {
            set.push(("", "TextHAlign", Some(capital(a))));
            props_extra.push(("textHAlign", Some(a.clone())));
        }
        if let Some(a) = &edit.text_valign {
            set.push(("", "TextVAlign", Some(capital(a))));
            props_extra.push(("textVAlign", Some(a.clone())));
        }
        if let Some(on) = edit.lock_text {
            props_extra.push(("lockText", on.then(|| "1".to_string())));
        }
        let styled = BoxStyle {
            face:      fmt.font_name.clone(),
            size:      fmt.font_size,
            color:     fmt.fore_color.clone(),
            bold:      fmt.bold,
            italic:    fmt.italic,
            underline: fmt.underline,
            strike:    fmt.strike,
            align:     edit.text_align.clone(),
        };
        let link = edit
            .link
            .clone()
            .unwrap_or_else(|| prop("fmlaLink").or_else(|| client("FmlaLink")))
            .filter(|l| !l.is_empty());

        // VML: `x:ClientData`'s elements and the text box.
        if let Some(i) = shape {
            let s = &mut self.vml[i];
            for (_, name, value) in &set {
                s.set_client_value(name, value.as_deref());
            }
            if edit.text.is_some() || styled.any() {
                let text = edit.text.as_deref();
                let done = if !s.has_box() {
                    // (A text box put on it, styled as it is asked.)
                    let (face, pt) = edit.defaults.ui_font();
                    s.put_box(&new_textbox(text.unwrap_or_default(), &face, pt))
                        && (!styled.any() || s.style_box(text, &styled, edit.defaults.text_face()))
                } else if styled.any() {
                    s.style_box(text, &styled, edit.defaults.text_face())
                } else {
                    s.set_box_text(text.unwrap_or_default())
                };
                if !done {
                    return Err(ControlError::Text);
                }
            }
            if edit.inset.is_some() || edit.inset_auto.is_some() {
                let auto = edit.inset_auto.unwrap_or(false) && edit.inset.is_none();
                s.set_insets(auto, edit.inset.unwrap_or([None; 4]));
            }
        }
        // The properties (the checked state as `Checked`).
        if let Some(f) = self.list.get_mut(id).and_then(SheetControl::form_mut) {
            for (p, _, v) in &set {
                if p.is_empty() {
                    continue;
                }
                let v = if *p == "checked" {
                    v.as_ref().map(|_| "Checked".to_string())
                } else {
                    v.clone()
                };
                f.set(p, v.as_deref());
            }
            for (p, v) in &props_extra {
                f.set(p, v.as_deref());
            }
        }
        // The linked cell: a check box's state, a list's item, a spin
        // button's or scroll bar's value.
        let cell = match (&link, object.as_str()) {
            (Some(l), "Checkbox") => edit
                .checked
                .map(|on| (l.clone(), if on { "TRUE" } else { "FALSE" }.to_string())),
            (Some(l), "List" | "Drop") => edit
                .selected
                .filter(|n| *n > 0)
                .map(|n| (l.clone(), n.to_string())),
            (Some(l), "Spin" | "Scroll") => numbers
                .iter()
                .find(|n| n.0 == "val")
                .map(|n| (l.clone(), n.2.to_string())),
            _ => None,
        };
        // The text of its mirror, formatted, its 配置 and 余白.
        if let Some(text) = &edit.text {
            self.drawing.mirror_text(self.mirror(id), id, text);
        }
        if styled.any()
            || edit.text_valign.is_some()
            || edit.inset.is_some()
            || edit.inset_auto.is_some()
        {
            let f = MirrorFormat {
                style:      Some(&styled),
                valign:     edit.text_valign.as_deref(),
                inset:      edit.inset,
                inset_auto: edit.inset_auto,
            };
            self.drawing.mirror_format(self.mirror(id), id, &f);
        }
        self.sheet_settings(id, edit)?;
        if edit.placement.is_some()
            || edit.print.is_some()
            || edit.locked.is_some()
            || edit.lock_text.is_some()
        {
            self.placed(id, edit)?;
        }
        Ok(cell)
    }

    /// An `ActiveX` control's text and settings changed: its data, its
    /// linked cell and items in its `controlPr`.
    fn configure_activex(
        &mut self,
        id: ShapeId,
        edit: &ControlEdit,
    ) -> Result<Option<LinkedValue>, ControlError> {
        let Some(ControlPart::ActiveX(part)) = self.list.get(id).and_then(SheetControl::part)
        else {
            return Err(ControlError::NotFound);
        };
        let (class, display) =
            crate::drawingml::controls::class_of(&part.class_id().unwrap_or_default());
        let forms = forms_type(class, display);
        if forms.is_empty() {
            return Err(ControlError::NotForms);
        }
        for (what, on) in [
            ("text", edit.text.is_some()),
            ("checked", edit.checked.is_some()),
            ("link", edit.link.is_some()),
            ("items", edit.items.is_some()),
            ("value", edit.numbers()),
            ("page", edit.page.is_some()),
        ] {
            if on && !activex_has(forms, what) {
                return Err(ControlError::Lacks(what));
            }
        }
        if edit.selected.is_some() {
            return Err(ControlError::Lacks("selected"));
        }
        if edit.lock_text.is_some()
            || edit.text_align.is_some()
            || edit.text_valign.is_some()
            || edit.inset.is_some()
            || edit.inset_auto.is_some()
        {
            return Err(ControlError::Lacks("text locking, alignment and margins"));
        }
        let fmt = edit.format.clone().unwrap_or_default();
        let bar = matches!(forms, "SpinButton" | "ScrollBar");
        for (on, without, what) in [
            (fmt.font_asked(), bar, "font"),
            (fmt.opaque.is_some(), bar, "BackStyle"),
            (
                fmt.word_wrap.is_some(),
                bar || matches!(forms, "ListBox" | "ComboBox"),
                "WordWrap",
            ),
            (
                fmt.auto_size.is_some(),
                bar || forms == "ListBox",
                "AutoSize",
            ),
        ] {
            if on && without {
                return Err(ControlError::Lacks(what));
            }
        }

        // The properties kept in its data: (name, value).
        let mut props: Vec<(&str, String)> = Vec::new();
        let listed = matches!(forms, "TextBox" | "ListBox" | "ComboBox");
        if let Some(t) = &edit.text {
            props.push((if listed { "Value" } else { "Caption" }, t.clone()));
        }
        if let Some(on) = edit.checked {
            props.push(("Value", if on { "1" } else { "0" }.to_string()));
        }
        // Its data as it is: a stream (others are changed elsewhere).
        let persistence = part.persistence().unwrap_or_default();
        let mut stream = match part.data() {
            Some(d) if is_stream(&persistence) => {
                Some(Stream::read(class, d).ok_or(ControlError::Data)?)
            }
            _ => None,
        };
        let numbers_asked = edit.numbers() || edit.page.is_some();
        if numbers_asked {
            let now = |name: &str, d: i64| match &stream {
                Some(st) => st.number(name).unwrap_or(d),
                None => part
                    .bag_value(name)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(d),
            };
            let min = edit.min.unwrap_or_else(|| now("Min", 0));
            let max = edit
                .max
                .unwrap_or_else(|| now("Max", if forms == "ScrollBar" { 32767 } else { 100 }));
            if min > max {
                return Err(ControlError::MinAboveMax(min, max));
            }
            let value = edit.value.unwrap_or_else(|| now("Position", min));
            if edit.value.is_some() && !(min..=max).contains(&value) {
                return Err(ControlError::ValueOutside(value, min, max));
            }
            let step = edit.step.unwrap_or_else(|| now("SmallChange", 1));
            if step < 1 || edit.page.is_some_and(|p| p < 1) {
                return Err(ControlError::OutOfRange("the step"));
            }
            props.push(("Min", min.to_string()));
            props.push(("Max", max.to_string()));
            props.push(("Position", value.clamp(min, max).to_string()));
            props.push(("SmallChange", step.to_string()));
            if let Some(p) = edit.page {
                props.push(("LargeChange", p.to_string()));
            }
        }
        if edit.format.is_some() {
            let Some(st) = &mut stream else {
                return Err(ControlError::Data);
            };
            let (fore, back) = default_colors(forms);
            if let Some(c) = &fmt.fore_color {
                st.set_raw("ForeColor", c.as_deref().and_then(ole_of).unwrap_or(fore));
            }
            if let Some(c) = &fmt.back_color {
                st.set_raw("BackColor", c.as_deref().and_then(ole_of).unwrap_or(back));
            }
            for (on, bit) in [
                (fmt.opaque, BACK_STYLE),
                (fmt.enabled, ENABLED),
                (fmt.word_wrap, WORD_WRAP),
                (fmt.auto_size, AUTO_SIZE),
            ] {
                if let Some(on) = on {
                    st.set_bit(bit, on);
                }
            }
            #[allow(clippy::cast_possible_truncation)]
            let changed = !fmt.font_asked()
                || st.change_font(edit.defaults.stored_font(), |f| {
                    if let Some(n) = &fmt.font_name {
                        f.set_string("FontName", n);
                    }
                    if let Some(pt) = fmt.font_size {
                        f.set_number("FontHeight", (pt * 20.0).round() as i64);
                    }
                    let effects = [
                        (fmt.bold, BOLD),
                        (fmt.italic, ITALIC),
                        (fmt.underline, UNDERLINE),
                        (fmt.strike, STRIKE),
                    ];
                    if effects.iter().any(|e| e.0.is_some()) {
                        let mut e = f.number("FontEffects").unwrap_or(0);
                        for (on, bit) in effects {
                            match on {
                                Some(true) => e |= bit,
                                Some(false) => e &= !bit,
                                None => {}
                            }
                        }
                        f.set_number("FontEffects", e);
                    }
                    // Excel reads bold from the weight (400 without one),
                    // not from the effects: written as Excel writes it.
                    if let Some(b) = fmt.bold {
                        f.set_number("FontWeight", if b { 700 } else { 400 });
                    }
                });
            if !changed {
                return Err(ControlError::Data);
            }
        }
        if !props.is_empty() || edit.format.is_some() {
            let part = self.list.get_mut(id).and_then(SheetControl::part_mut);
            let Some(ControlPart::ActiveX(part)) = part else {
                return Err(ControlError::NotFound);
            };
            match &mut stream {
                Some(st) => {
                    for (name, v) in &props {
                        if matches!(*name, "Caption" | "Value") {
                            st.set_string(name, v);
                        } else {
                            st.set_number(name, v.parse().unwrap_or(0));
                        }
                    }
                    part.set_data(st.write());
                }
                None if persistence == "persistPropertyBag" => {
                    if !part.set_bag_values(&props) {
                        return Err(ControlError::Data);
                    }
                }
                None => return Err(ControlError::Data),
            }
        }

        // The linked cell and the items: its `controlPr`.
        let pr = self.list.get_mut(id).and_then(SheetControl::properties_mut);
        let linked_now = pr.as_ref().and_then(|p| p.linked_cell.clone());
        if edit.link.is_some() || edit.items.is_some() {
            let Some(pr) = pr else {
                return Err(ControlError::NoSettings);
            };
            if let Some(v) = &edit.link {
                pr.linked_cell.clone_from(v);
            }
            if let Some(v) = &edit.items {
                pr.list_fill_range.clone_from(v);
            }
        }
        self.sheet_settings(id, edit)?;
        if edit.placement.is_some() || edit.print.is_some() || edit.locked.is_some() {
            self.placed(id, edit)?;
        }
        let link = edit
            .link
            .clone()
            .unwrap_or(linked_now)
            .filter(|l| !l.is_empty());
        let cell = link.and_then(|l| {
            if let Some(on) = edit.checked {
                return Some((l, if on { "TRUE" } else { "FALSE" }.to_string()));
            }
            if numbers_asked {
                return props
                    .iter()
                    .find(|p| p.0 == "Position")
                    .map(|p| (l, p.1.clone()));
            }
            let text = edit.text.as_ref().filter(|_| listed)?;
            // (A text typed as it is: not read as a number or a formula.)
            Some((l, format!("'{text}")))
        });
        Ok(cell)
    }

    /// Its settings in `<controls>` (`controlPr`): オブジェクトを印刷する,
    /// ロック ("0" when off), 代替テキスト, オブジェクトの位置関係 (its
    /// anchor's `moveWithCells`, `sizeWithCells`).
    fn sheet_settings(&mut self, id: ShapeId, edit: &ControlEdit) -> Result<(), ControlError> {
        let pr = self.list.get_mut(id).and_then(SheetControl::properties_mut);
        let Some(pr) = pr else {
            // (Its VML shape has the others too.)
            if edit.alt_text.is_some() {
                return Err(ControlError::NoSettings);
            }
            return Ok(());
        };
        let off = |on: bool| (!on).then_some(false);
        if let Some(on) = edit.print {
            pr.print = off(on);
        }
        if let Some(on) = edit.locked {
            pr.locked = off(on);
        }
        if let Some(t) = &edit.alt_text {
            pr.alt_text = Some(t.clone()).filter(|t| !t.is_empty());
        }
        if let (Some(p), Some(a)) = (&edit.placement, pr.anchor.as_mut()) {
            a.move_with_cells = *p != EditAsValues::Absolute;
            a.size_with_cells = *p == EditAsValues::TwoCell;
        }
        Ok(())
    }

    /// オブジェクトの位置関係, オブジェクトを印刷する, ロック and
    /// 文字列のロック where its VML shape keeps them (`x:ClientData`:
    /// `x:MoveWithCells` and `x:SizeWithCells` there when it does not move or
    /// size with the cells, `x:PrintObject`, `x:Locked` and `x:LockText` False
    /// when off) and its mirror in the drawing.
    fn placed(&mut self, id: ShapeId, edit: &ControlEdit) -> Result<(), ControlError> {
        if let Some(i) = self.shape(id) {
            let s = &mut self.vml[i];
            let mut drop: Vec<&str> = Vec::new();
            if edit.placement.is_some() {
                drop.extend(["MoveWithCells", "SizeWithCells"]);
            }
            if edit.print.is_some() {
                drop.push("PrintObject");
            }
            if edit.locked.is_some() {
                drop.push("Locked");
            }
            if edit.lock_text.is_some() {
                drop.push("LockText");
            }
            let mut head: Vec<(&str, Option<&str>)> = Vec::new();
            match edit.placement {
                Some(EditAsValues::OneCell) => head.push(("SizeWithCells", None)),
                Some(EditAsValues::Absolute) => {
                    head.extend([("MoveWithCells", None), ("SizeWithCells", None)]);
                }
                _ => {}
            }
            if edit.locked == Some(false) {
                head.push(("Locked", Some("False")));
            }
            if edit.print == Some(false) {
                head.push(("PrintObject", Some("False")));
            }
            if edit.lock_text == Some(false) {
                head.push(("LockText", Some("False")));
            }
            if s.client_is_empty() {
                return Err(ControlError::Vml);
            }
            s.remove_client_values(&drop);
            if !head.is_empty() && !s.put_client_values_first(&head) {
                return Err(ControlError::Vml);
            }
        }
        {
            self.drawing.mirror_settings(
                self.mirror(id),
                id,
                MirrorSettings {
                    placement: edit.placement.as_ref(),
                    print:     edit.print,
                    locked:    edit.locked,
                    lock_text: edit.lock_text,
                },
            );
        }
        Ok(())
    }

    /// Hidden or shown (the `visibility` of its VML shape, which is all
    /// Excel writes of it) and (a form control) running a macro when it is
    /// clicked (its `controlPr`'s `macro` and its VML `x:FmlaMacro`).
    fn shown_and_macro(
        &mut self,
        id: ShapeId,
        hidden: Option<bool>,
        macro_name: Option<&Option<String>>,
    ) {
        let macro_name = macro_name.map(|m| m.as_deref().map(macro_value));
        if let Some(m) = &macro_name {
            if let Some(pr) = self.list.get_mut(id).and_then(SheetControl::properties_mut) {
                pr.macro_name.clone_from(m);
            }
        }
        for s in self.vml.iter_mut().filter(|s| s.shape_id() == id) {
            if let Some(h) = hidden {
                let style = styled_visibility(s.style(), h);
                s.set_style(&style);
            }
            if let Some(m) = &macro_name {
                s.set_macro(m.as_deref());
            }
        }
    }

    /// Named `new`: in `<controls>`, in its mirror, and (an `ActiveX`
    /// control) in its VML shape (named after it).
    fn rename(&mut self, id: ShapeId, new: &str) -> Result<(), ControlError> {
        let entry = self.list.get(id);
        if entry.is_some_and(SheetControl::is_activex) {
            let mut chars = new.chars();
            let fine = chars.next().is_some_and(char::is_alphabetic)
                && chars.all(|c| c.is_alphanumeric() || c == '_');
            if !fine {
                return Err(ControlError::BadName);
            }
        }
        let spid = format!("_x0000_s{id}");
        // The names it has now, and where they are written.
        let mut own: Vec<String> = entry
            .and_then(SheetControl::name)
            .map(str::to_string)
            .into_iter()
            .collect();
        let named: Vec<usize> = self
            .vml
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.spid_attribute() == Some(spid.as_str())
                    && s.id().is_some_and(|n| !n.starts_with("_x0000_s"))
            })
            .map(|(i, _)| i)
            .collect();
        own.extend(
            named
                .iter()
                .filter_map(|&i| self.vml[i].id().map(str::to_string)),
        );
        let mirror = self.mirror(id);
        let mirror_names = self.drawing.mirror_names(mirror, id);
        if entry.is_none() && named.is_empty() && mirror.is_none() {
            return Err(ControlError::NoName);
        }
        own.extend(mirror_names);
        let lower = new.to_lowercase();
        if !own.iter().any(|n| n.to_lowercase() == lower) {
            let mut names: Vec<String> = self
                .list
                .list()
                .iter()
                .filter_map(|c| c.name().map(str::to_string))
                .collect();
            names.extend(self.vml.iter().filter_map(|s| s.id().map(str::to_string)));
            names.extend(self.drawing.object_names());
            if names.iter().any(|n| n.to_lowercase() == lower) {
                return Err(ControlError::NameTaken);
            }
        }
        if let Some(e) = self.list.get_mut(id) {
            e.set_name(new);
        }
        for i in named {
            self.vml[i].set_id(new);
        }
        self.drawing.rename_mirror(mirror, id, new);
        Ok(())
    }
}

impl Worksheet {
    /// The number of the shape (1025 of `_x0000_s1025`) of the control
    /// named `name`: of the sheet's controls, else of the mirrors in its
    /// drawing.
    #[must_use]
    pub fn control_named(&self, name: &str) -> Option<ShapeId> {
        self.sheet_controls()
            .list()
            .iter()
            .find(|c| c.name() == Some(name))
            .map(SheetControl::shape_id)
            .or_else(|| self.worksheet_drawing().mirror_named(name))
    }

    /// The objects of the drawing of the sheet in their order, as Excel
    /// lists them in `Shapes` (see [`WorksheetDrawing::listed_objects`]).
    #[must_use]
    pub fn listed_objects(&self) -> Vec<ListedObject> {
        self.worksheet_drawing().listed_objects()
    }

    /// The text of the control whose shape is `id` (1025 of `_x0000_s1025`)
    /// as it shows: a form control's of its text box, an `ActiveX`
    /// control's caption. None when it has none.
    #[must_use]
    pub fn control_text(&self, id: ShapeId) -> Option<String> {
        if let Some(ControlPart::ActiveX(part)) =
            self.sheet_controls().get(id).and_then(SheetControl::part)
        {
            let (class, _) =
                crate::drawingml::controls::class_of(&part.class_id().unwrap_or_default());
            return part
                .data()
                .filter(|_| is_stream(&part.persistence().unwrap_or_default()))
                .and_then(|d| Stream::read(class, d))
                .and_then(|st| st.string("Caption"))
                .or_else(|| part.bag_value("Caption"));
        }
        self.vml_controls()
            .iter()
            .find(|s| s.shape_id() == id)
            .and_then(VmlControlShape::box_text)
    }

    /// The control whose shape is `id` (1025 of `_x0000_s1025`) changed as
    /// Excel changes it (see [`ControlEdit`]): moved and sized on the sheet
    /// whose columns and rows are `sizes`, given a text and its settings,
    /// hidden, given a macro, put elsewhere among the objects, renamed, or
    /// deleted, in all the places it is kept. Returns the cell it is linked
    /// to and what goes in it, when the edit changes its state or value
    /// (Excel writes the cell then; the cell is not written here).
    ///
    /// # Errors
    ///
    /// When there is no such control, or it cannot be changed so: nothing is
    /// changed then.
    pub fn edit_control(
        &mut self,
        sizes: &Sizes,
        id: ShapeId,
        edit: &ControlEdit,
    ) -> Result<Option<LinkedValue>, ControlError> {
        let mut c = Controls {
            list:     self.sheet_controls().clone(),
            vml:      self.vml_controls().to_vec(),
            drawing:  self.worksheet_drawing().clone(),
            pictures: Vec::new(),
        };
        let in_sheet = c.list.get(id).is_some();
        let in_vml = c
            .shape(id)
            .is_some_and(|i| c.vml[i].object_type() != "Note");
        if !in_sheet && !in_vml {
            return Err(ControlError::NotFound);
        }
        if c.vml_alone() {
            return Err(ControlError::VmlAlone);
        }
        let mut cell = None;
        if edit.place.is_some() || edit.delete {
            c.change(sizes, id, edit)?;
        }
        if !edit.delete {
            if edit.text.is_some() || edit.control_only() || edit.formatted() {
                cell = c.configure(id, edit)?;
            }
            if edit.hidden.is_some() || edit.macro_name.is_some() {
                c.shown_and_macro(id, edit.hidden, edit.macro_name.as_ref());
            }
            if let Some(order) = edit.order {
                c.drawing.reorder_mirror(c.mirror(id), order);
            }
            if let Some(new) = &edit.rename {
                c.rename(id, new)?;
            }
        }
        *self.sheet_controls_mut() = c.list;
        *self.vml_controls_mut() = c.vml;
        self.set_worksheet_drawing(c.drawing);
        for id in c.pictures {
            if !self.refers_to_kept(&id) {
                self.kept_content_mut().remove(&id);
            }
        }
        Ok(cell)
    }
}
