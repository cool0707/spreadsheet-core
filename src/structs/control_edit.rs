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
        Worksheet,
        activex_stream::{
            Stream,
            forms_type,
        },
        drawing::spreadsheet::{
            Bx,
            ControlMirror,
            EditAsValues,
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
        vml::KeptVmlShape,
    },
};

/// What is changed of a control (`None`: as it is).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlEdit {
    /// Moved and sized.
    pub place:      Option<ObjectPlace>,
    /// Deleted, with its parts (the rest is not changed).
    pub delete:     bool,
    /// Its text (a button's, a check box's...: one paragraph a line); an
    /// `ActiveX` control's caption, or the value of a text, list or combo
    /// box.
    pub text:       Option<String>,
    /// The cell it is linked to (`$B$2`, `Sheet2!$B$2`; `Some(None)`: none).
    pub link:       Option<Option<String>>,
    /// The cells of the items of a list or combo box.
    pub items:      Option<Option<String>>,
    /// A check box or option button checked.
    pub checked:    Option<bool>,
    /// The item selected in a list or combo box (1 for the first; 0: none).
    pub selected:   Option<i64>,
    /// A spin button's or scroll bar's value, least and greatest, step and
    /// page (0 to 30000).
    pub value:      Option<i64>,
    pub min:        Option<i64>,
    pub max:        Option<i64>,
    pub step:       Option<i64>,
    pub page:       Option<i64>,
    /// オブジェクトの位置関係: how it moves and sizes with the cells.
    pub placement:  Option<EditAsValues>,
    /// オブジェクトを印刷する.
    pub print:      Option<bool>,
    /// ロック.
    pub locked:     Option<bool>,
    /// 文字列のロック (of a control with a text).
    pub lock_text:  Option<bool>,
    /// 代替テキスト (empty: none).
    pub alt_text:   Option<String>,
    /// Its new name: one no other object of the sheet has (an `ActiveX`
    /// control's is the name VBA knows it by, so an identifier).
    pub rename:     Option<String>,
    pub hidden:     Option<bool>,
    /// The macro it runs when clicked (a form control's; `Some(None)`: none).
    pub macro_name: Option<Option<String>>,
    /// Its place among the objects drawn over one another (its mirror's).
    pub order:      Option<Order>,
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
        self.placement.is_some()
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
            Self::NoPosition => f.write_str("cannot read its position"),
            Self::NoSettings => f.write_str("it has no settings (controlPr)"),
            Self::BadName => f.write_str("an ActiveX control's name must be an identifier"),
            Self::NoName => f.write_str("it has no name saved"),
            Self::NameTaken => f.write_str("another object of the sheet has the name"),
            Self::Data => f.write_str("cannot read or change its data"),
            Self::Text => f.write_str("cannot write its text as it is kept"),
            Self::Vml => f.write_str("its x:ClientData has nothing in it"),
        }
    }
}

impl std::error::Error for ControlError {}

/// The kinds of form controls (VML's `ObjectType`).
const FORM_KINDS: [&str; 9] = [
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

/// A VML anchor: the columns and rows with the offsets in pixels.
#[allow(clippy::cast_possible_truncation)]
fn vml_anchor(sizes: &Sizes, b: Bx) -> String {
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

/// A VML style with the position and size of a box (pt) written in it.
fn vml_style(style: &str, b: Bx) -> String {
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
    vml:      Vec<KeptVmlShape>,
    drawing:  WorksheetDrawing,
    /// The relationships of the pictures of the controls deleted.
    pictures: Vec<String>,
}

/// A cell a control is linked to (as written: `$B$2`, `Sheet2!$B$2`) and
/// what goes in it (as typed: `TRUE`, `3`, `'text`).
pub type LinkedValue = (String, String);

impl Controls {
    fn shape(&self, id: u32) -> Option<usize> {
        self.vml.iter().position(|s| s.shape_id() == id)
    }

    fn mirror(&self, id: u32) -> ControlMirror {
        self.drawing.control_mirror(id)
    }

    /// Whether the sheet has form controls kept in VML alone.
    fn vml_alone(&self) -> bool {
        self.vml
            .iter()
            .any(|s| FORM_KINDS.contains(&s.object_type()) && self.list.get(s.shape_id()).is_none())
    }

    /// Moved and sized, or deleted.
    fn change(&mut self, sizes: &Sizes, id: u32, edit: &ControlEdit) -> Result<(), ControlError> {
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
        self.drawing.place_mirror(mirror, sizes, b);
        Ok(())
    }

    /// Its text and settings changed: in its VML shape, its properties, its
    /// mirror, its entry of `<controls>`. Returns the cell it is linked to
    /// and what goes in it, when its state or value changed (Excel writes
    /// the cell then).
    fn configure(
        &mut self,
        id: u32,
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
            return Err(ControlError::Lacks("text"));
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
                return Err(ControlError::OutOfRange("the minimum"));
            }
            let value = edit.value.unwrap_or_else(|| now("val", "Val", min));
            if edit.value.is_some() && !(min..=max).contains(&value) {
                return Err(ControlError::OutOfRange("the value"));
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
                return Err(ControlError::OutOfRange("the item selected"));
            }
            set.push(("sel", "Sel", Some(sel.to_string())));
        }
        for (p, c, v) in &numbers {
            set.push((p, c, Some(v.to_string())));
        }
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
            if let Some(text) = &edit.text {
                if !s.set_box_text(text) {
                    return Err(ControlError::Text);
                }
            }
        }
        // The properties (the checked state as `Checked`).
        if let Some(f) = self.list.get_mut(id).and_then(SheetControl::form_mut) {
            for (p, _, v) in &set {
                let v = if *p == "checked" {
                    v.as_ref().map(|_| "Checked".to_string())
                } else {
                    v.clone()
                };
                f.set(p, v.as_deref());
            }
            if let Some(on) = edit.lock_text {
                f.set("lockText", on.then_some("1"));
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
        // The text of its mirror.
        if let Some(text) = &edit.text {
            if !self.drawing.mirror_text(self.mirror(id), id, text) {
                return Err(ControlError::Text);
            }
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
        id: u32,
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
        if edit.lock_text.is_some() {
            return Err(ControlError::Lacks("lock_text"));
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
            let Some(st) = &stream else {
                return Err(ControlError::Data);
            };
            let now = |name: &str, d: i64| st.number(name).unwrap_or(d);
            let min = edit.min.unwrap_or_else(|| now("Min", 0));
            let max = edit
                .max
                .unwrap_or_else(|| now("Max", if forms == "ScrollBar" { 32767 } else { 100 }));
            if min > max {
                return Err(ControlError::OutOfRange("the minimum"));
            }
            let value = edit.value.unwrap_or_else(|| now("Position", min));
            if edit.value.is_some() && !(min..=max).contains(&value) {
                return Err(ControlError::OutOfRange("the value"));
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
        if !props.is_empty() {
            let Some(st) = &mut stream else {
                return Err(ControlError::Data);
            };
            for (name, v) in &props {
                if matches!(*name, "Caption" | "Value") {
                    st.set_string(name, v);
                } else {
                    st.set_number(name, v.parse().unwrap_or(0));
                }
            }
            let data = st.write();
            if let Some(ControlPart::ActiveX(part)) =
                self.list.get_mut(id).and_then(SheetControl::part_mut)
            {
                part.set_data(data);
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
    fn sheet_settings(&mut self, id: u32, edit: &ControlEdit) -> Result<(), ControlError> {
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
    fn placed(&mut self, id: u32, edit: &ControlEdit) -> Result<(), ControlError> {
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
        id: u32,
        hidden: Option<bool>,
        macro_name: Option<&Option<String>>,
    ) {
        if let Some(m) = macro_name {
            if let Some(pr) = self.list.get_mut(id).and_then(SheetControl::properties_mut) {
                pr.macro_name.clone_from(m);
            }
        }
        for s in self.vml.iter_mut().filter(|s| s.shape_id() == id) {
            if let Some(h) = hidden {
                let style = styled_visibility(s.style(), h);
                s.set_style(&style);
            }
            if let Some(m) = macro_name {
                s.set_macro(m.as_deref());
            }
        }
    }

    /// Named `new`: in `<controls>`, in its mirror, and (an `ActiveX`
    /// control) in its VML shape (named after it).
    fn rename(&mut self, id: u32, new: &str) -> Result<(), ControlError> {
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
        if entry.is_none() && named.is_empty() && mirror == ControlMirror::None {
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
    pub fn control_named(&self, name: &str) -> Option<u32> {
        self.sheet_controls()
            .list()
            .iter()
            .find(|c| c.name() == Some(name))
            .map(SheetControl::shape_id)
            .or_else(|| self.worksheet_drawing().mirror_named(name))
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
        id: u32,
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
                self.kept_relationships_mut().remove(&id);
            }
        }
        Ok(cell)
    }
}
