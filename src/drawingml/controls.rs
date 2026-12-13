//! The controls of a sheet, read from its parts: form controls (buttons, check
//! boxes, option buttons, list and combo boxes, spin buttons, scroll bars,
//! labels, group boxes, edit boxes), ActiveX controls (Microsoft Forms 2.0:
//! CommandButton, CheckBox, TextBox...) and embedded objects, with what they
//! show and the cells they are linked to. Only read: the structs of this
//! crate keep the parts of the controls as they were read and write them back
//! (`ctrlProps`, `activeX`, the sheet's `controls`), and a program draws the
//! controls itself.
//!
//! A control is in several places of the file: the sheet's `<controls>` (its
//! name, where it is, its properties: `xl/ctrlProps/*.xml` for a form
//! control, `xl/activeX/*.xml` and the persisted control for an ActiveX one),
//! the sheet's VML drawing (where it is, its text and font, its state: what
//! Excel 2007 reads) and, from Excel 2010 on, a hidden mirror in the sheet's
//! drawing (its place among the shapes, its text: [`Control::apply_mirror`]).
//! The ActiveX controls are read from their persisted data (MS-OFORMS): their
//! caption, value, colors and font.

// (Names of Excel and of MS-OFORMS in the documentation; a text and a
// control have their flags.)
#![allow(clippy::doc_markdown, clippy::struct_excessive_bools)]

use std::collections::HashMap;

use super::{
    EMU_PX,
    anchor::Anchor,
    color::color_of,
};
use crate::{
    structs::{
        ControlPart,
        ShapeId,
        Worksheet,
        activex_stream::{
            BACK_STYLE,
            BOLD,
            ITALIC,
            Stream,
            UNDERLINE,
            forms_type,
            split_clsid,
        },
    },
    tree::Element,
    writer::xlsx::vml_drawing,
};

/// 1025 of a shape id "_x0000_s1025" (VML, the mirror's `compatExt`), or of
/// "1025".
#[must_use]
pub fn spid_number(s: &str) -> Option<ShapeId> {
    let digits = s.rsplit(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok().map(ShapeId)
}

/// A text as a control shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlText {
    pub text:      String,
    pub font:      Option<String>,
    /// In points.
    pub size:      Option<f64>,
    /// `#RRGGBB`.
    pub color:     Option<String>,
    pub bold:      bool,
    pub italic:    bool,
    pub underline: bool,
    pub strike:    bool,
    /// "left", "center", "right".
    pub align:     Option<&'static str>,
    /// "top", "center", "bottom".
    pub valign:    Option<&'static str>,
}

/// What an ActiveX control (`xl/activeX/activeXN.xml` and its persisted
/// data) says of itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActiveX {
    /// The class of the control as it is read: "CommandButton", "Label",
    /// "MorphData" (text box, list and combo boxes, check box, option and
    /// toggle buttons: see `display`), "SpinButton", "ScrollBar"; empty for
    /// another one.
    pub class:       &'static str,
    pub caption:     Option<String>,
    pub value:       Option<String>,
    /// `#RRGGBB`.
    pub fore:        Option<String>,
    pub back:        Option<String>,
    /// The back is drawn (BackStyle opaque).
    pub opaque:      bool,
    pub font:        Option<String>,
    /// In points.
    pub size:        Option<f64>,
    pub bold:        bool,
    pub italic:      bool,
    pub underline:   bool,
    pub align:       Option<&'static str>,
    /// `MorphData`'s `DisplayStyle` (1 text, 2 list, 3 combo, 4 check box, 5
    /// option button, 6 toggle button, 7 drop-down list).
    pub display:     u8,
    pub min:         i64,
    pub max:         i64,
    pub position:    i64,
    /// Orientation: 0 vertical, 1 horizontal.
    pub orientation: i64,
}

impl ActiveX {
    /// The Microsoft Forms 2.0 type of the control (`TextBox`; empty for
    /// another control).
    #[must_use]
    pub fn msforms_type(&self) -> &'static str {
        match self.class {
            "MorphData" => forms_type(self.class, self.display),
            class => class,
        }
    }

    /// Whether the value is on (a check box, an option or toggle button).
    #[must_use]
    pub fn is_on(&self) -> bool {
        matches!(
            self.value
                .as_deref()
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("1" | "-1" | "true")
        )
    }
}

/// The state of a check box or an option button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Checked,
    /// Neither (a check box linked to a cell holding `#N/A`).
    Mixed,
}

/// A control of a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Control {
    /// The id of its shape (1025 of `_x0000_s1025`), which the sheet's
    /// `controls`, its VML and the mirror in its drawing share.
    pub shape_id: ShapeId,
    pub name:     String,
    /// The form control's object type ("Button", "CheckBox", "Radio",
    /// "Drop", "List", "Spin", "Scroll", "Label", "GBox", "EditBox"...),
    /// "ActiveX", or "Pict" for an embedded object.
    pub kind:     String,
    pub anchor:   Option<Anchor>,
    /// The form control's properties (the attributes of `formControlPr`:
    /// `fmlaLink`, `checked`, `val`...).
    pub props:    HashMap<String, String>,
    /// The values of the VML shape's `x:ClientData` (`Checked`, `FmlaLink`,
    /// `FmlaMacro`...).
    pub client:   HashMap<String, String>,
    pub text:     Option<ControlText>,
    pub activex:  Option<ActiveX>,
    /// The picture Excel shows for it (an embedded object's, an ActiveX
    /// control's preview), by the name of its file (`image1.emf`):
    /// [`Worksheet::picture`] gives its data.
    pub image:    Option<String>,
    /// Hidden (`visibility:hidden` in VML).
    pub hidden:   bool,
}

impl Control {
    /// A property of the form control, from `formControlPr` (`prop`) or else
    /// from VML (`client`); None when empty.
    #[must_use]
    pub fn property(&self, prop: &str, client: &str) -> Option<&str> {
        self.props
            .get(prop)
            .or_else(|| self.client.get(client))
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    fn number(&self, prop: &str, client: &str) -> Option<i64> {
        self.property(prop, client)
            .and_then(|v| v.trim().parse().ok())
    }

    /// The cell the control is linked to (`$A$1`, `Sheet1!$B$2`).
    #[must_use]
    pub fn linked_cell(&self) -> Option<&str> {
        self.property("fmlaLink", "FmlaLink")
    }

    /// The range a list or combo box takes its items from.
    #[must_use]
    pub fn list_range(&self) -> Option<&str> {
        self.property("fmlaRange", "FmlaRange")
    }

    /// The macro it runs (without the `[0]!` of the workbook).
    #[must_use]
    pub fn macro_name(&self) -> Option<&str> {
        self.client
            .get("FmlaMacro")
            .map(|m| m.trim_start_matches("[0]!"))
            .filter(|m| !m.is_empty())
    }

    /// The state saved with a check box or an option button (that of a cell
    /// it is linked to is the cell's).
    #[must_use]
    pub fn checked(&self) -> CheckState {
        match self.property("checked", "Checked") {
            Some("Checked" | "1") => CheckState::Checked,
            Some("Mixed" | "2") => CheckState::Mixed,
            _ => CheckState::Unchecked,
        }
    }

    /// The item selected in a list or combo box (1-based; 0 none).
    #[must_use]
    pub fn selected(&self) -> i64 {
        self.number("sel", "Sel").unwrap_or(0)
    }

    /// The value of a spin button or scroll bar, and its least and greatest.
    #[must_use]
    pub fn value_range(&self) -> (i64, i64, i64) {
        (
            self.number("val", "Val").unwrap_or(0),
            self.number("min", "Min").unwrap_or(0),
            self.number("max", "Max").unwrap_or(100),
        )
    }

    /// Whether a spin button or scroll bar is horizontal.
    #[must_use]
    pub fn is_horizontal(&self) -> bool {
        self.props
            .get("horiz")
            .is_some_and(|h| h == "1" || h == "true")
            || self.client.contains_key("Horiz")
    }

    /// Whether the control is drawn flat (without 3D shading).
    #[must_use]
    pub fn is_flat(&self) -> bool {
        self.props.contains_key("noThreeD") || self.client.contains_key("NoThreeD")
    }

    /// Takes what the hidden mirror of the control in the sheet's drawing
    /// (an `xdr:sp`) says: its name when the control has none, its text (read
    /// better from DrawingML than from VML), its macro. `theme`: the theme's
    /// colours ([`Workbook::theme_colors`](crate::structs::Workbook::theme_colors)).
    pub fn apply_mirror(&mut self, sp: Element<'_>, theme: &HashMap<String, String>) {
        if self.name.is_empty() {
            self.name = sp
                .find("cNvPr")
                .and_then(|x| x.attr("name"))
                .unwrap_or("")
                .to_string();
        }
        if self.kind != "ActiveX" {
            if let Some(t) = sp.child("txBody").and_then(|t| mirror_text(t, theme)) {
                let old = self.text.take().unwrap_or_default();
                self.text = Some(ControlText {
                    align: t.align.or(old.align),
                    valign: old.valign.or(t.valign),
                    ..t
                });
            }
        }
        if self.client.get("FmlaMacro").is_none_or(String::is_empty) {
            if let Some(m) = sp.attr("macro").filter(|m| !m.is_empty()) {
                self.client.insert("FmlaMacro".into(), m.to_string());
            }
        }
    }
}

/// The control of the shape `id` in `list`, added when there is none yet.
fn at(list: &mut Vec<Control>, id: ShapeId, kind: &str) -> usize {
    if let Some(i) = list.iter().position(|x| x.shape_id == id) {
        return i;
    }
    list.push(Control {
        shape_id: id,
        kind: kind.to_string(),
        ..Default::default()
    });
    list.len() - 1
}

/// The control of a shape of a VML drawing (`sh`: a `v:shape`) read into
/// `list`; the frame of a note and a shape without `x:ClientData` are no
/// controls.
fn read_vml_shape(
    list: &mut Vec<Control>,
    sh: Element<'_>,
    image: &dyn Fn(&str) -> Option<String>,
) {
    let Some(data) = sh.child("ClientData") else {
        return;
    };
    let object = data.attr("ObjectType").unwrap_or("");
    if object == "Note" {
        return;
    }
    let Some(id) = sh
        .attr("spid")
        .or_else(|| sh.attr("id"))
        .and_then(spid_number)
    else {
        return;
    };
    let i = at(list, id, "");
    let ctl = &mut list[i];
    if ctl.kind.is_empty() {
        ctl.kind = form_kind(object).to_string();
    }
    ctl.client = data
        .elements()
        .map(|c| (c.name().to_string(), c.all_text().trim().to_string()))
        .collect();
    ctl.hidden = sh
        .attr("style")
        .is_some_and(|s| s.replace(' ', "").contains("visibility:hidden"));
    if ctl.anchor.is_none() {
        ctl.anchor = ctl.client.get("Anchor").and_then(|a| vml_anchor(a));
    }
    if let Some(tb) = sh.child("textbox") {
        ctl.text = Some(vml_text(tb, &ctl.client));
    }
    // The picture of an object or an ActiveX control.
    if ctl.image.is_none() {
        if let Some(p) = sh
            .child("imagedata")
            .and_then(|d| d.attr("relid"))
            .and_then(image)
        {
            ctl.image = Some(p);
        }
    }
}

/// The object type of `formControlPr` for a VML `ObjectType`.
fn form_kind(vml: &str) -> &str {
    match vml {
        "Checkbox" => "CheckBox",
        "Edit" => "EditBox",
        other => other,
    }
}

/// A VML `x:Anchor` (columns and rows with offsets in pixels) as a drawing
/// anchor.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn vml_anchor(s: &str) -> Option<Anchor> {
    let v: Vec<i64> = s
        .split(',')
        .map(|x| x.trim().parse::<i64>())
        .collect::<Result<_, _>>()
        .ok()?;
    if v.len() != 8 || v.iter().any(|x| *x < 0) {
        return None;
    }
    let px = |p: i64| (p as f64 * EMU_PX) as i64;
    Some(Anchor {
        from: Some((v[0] as u32, px(v[1]), v[2] as u32, px(v[3]))),
        to: Some((v[4] as u32, px(v[5]), v[6] as u32, px(v[7]))),
        ..Default::default()
    })
}

fn align_of(s: &str) -> Option<&'static str> {
    match s.to_ascii_lowercase().as_str() {
        "left" | "l" | "justify" | "distributed" => Some("left"),
        "center" | "ctr" | "centered" => Some("center"),
        "right" | "r" => Some("right"),
        "top" | "t" => Some("top"),
        "bottom" | "b" => Some("bottom"),
        _ => None,
    }
}

/// The text of a VML text box as Excel reads it (see
/// [`crate::structs::vml::text`]): its lines (`div`), and the font of its
/// first run.
fn vml_text(tb: Element<'_>, client: &HashMap<String, String>) -> ControlText {
    use crate::structs::vml::text::{
        Piece,
        Reader,
        is_spacerun,
    };
    // (`run`: in a span of spaces.)
    fn walk(n: Element<'_>, run: bool, r: &mut Reader) {
        fn text(t: &str, run: bool) -> Piece<'_> {
            if run {
                Piece::Spacerun(t)
            } else {
                Piece::Text(t)
            }
        }
        r.push(text(&n.text_before(), run));
        for c in n.elements() {
            if c.name().eq_ignore_ascii_case("br") {
                r.push(Piece::Break);
            } else {
                let spaces = c.name() == "span" && c.attr("style").is_some_and(is_spacerun);
                walk(c, run || spaces, r);
            }
            r.push(text(&c.tail(), run));
        }
    }
    let divs = tb.find_all("div");
    let mut reader = Reader::new();
    if divs.is_empty() {
        walk(tb, false, &mut reader);
    }
    for (i, d) in divs.iter().enumerate() {
        if i > 0 {
            reader.push(Piece::Paragraph);
        }
        walk(*d, false, &mut reader);
    }
    let mut t = ControlText {
        text: reader.text(),
        ..Default::default()
    };
    if let Some(f) = tb.find("font") {
        t.font = f.attr("face").map(str::to_string);
        // In twentieths of a point.
        t.size = f
            .attr("size")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0)
            .map(|v| v / 20.0);
        t.color = f
            .attr("color")
            .filter(|c| c.starts_with('#') && c.len() == 7)
            .map(str::to_string);
        t.bold = f.find("b").is_some();
        t.italic = f.find("i").is_some();
        t.underline = f.find("u").is_some();
        t.strike = f.find("s").is_some();
    }
    let style = divs.first().and_then(|d| d.attr("style")).unwrap_or("");
    t.align = style
        .split(';')
        .find_map(|p| p.trim().strip_prefix("text-align:"))
        .and_then(|a| align_of(a.trim()));
    if let Some(a) = client.get("TextHAlign").and_then(|a| align_of(a)) {
        t.align = Some(a);
    }
    t.valign = client.get("TextVAlign").and_then(|a| align_of(a));
    t
}

/// The text of a control's mirror (`txBody`): its paragraphs and the font of
/// its first run.
fn mirror_text(tx: Element<'_>, theme: &HashMap<String, String>) -> Option<ControlText> {
    let mut lines = Vec::new();
    let mut first: Option<Element<'_>> = None;
    for p in tx.children("p") {
        let mut line = String::new();
        for r in p.elements() {
            match r.name() {
                "r" | "fld" => {
                    line.push_str(
                        &r.child("t")
                            .map(|t| t.text().into_owned())
                            .unwrap_or_default(),
                    );
                    first = first.or(r.child("rPr"));
                }
                "br" => line.push('\n'),
                _ => {}
            }
        }
        lines.push(line);
    }
    let text = lines.join("\n");
    if text.trim().is_empty() {
        return None;
    }
    let mut t = ControlText {
        text,
        ..Default::default()
    };
    t.align = tx
        .children("p")
        .next()
        .and_then(|p| p.child("pPr"))
        .and_then(|p| p.attr("algn"))
        .and_then(align_of);
    t.valign = tx
        .child("bodyPr")
        .and_then(|b| b.attr("anchor"))
        .and_then(align_of);
    if let Some(r) = first {
        t.size = r
            .attr("sz")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| v / 100.0);
        t.bold = matches!(r.attr("b"), Some("1" | "true"));
        t.italic = matches!(r.attr("i"), Some("1" | "true"));
        t.underline = r.attr("u").is_some_and(|u| u != "none");
        t.strike = r.attr("strike").is_some_and(|s| s != "noStrike");
        t.font = ["ea", "latin"].iter().find_map(|k| {
            r.child(k)
                .and_then(|c| c.attr("typeface"))
                .filter(|f| !f.is_empty() && !f.starts_with('+'))
                .map(str::to_string)
        });
        t.color = r.child("solidFill").and_then(|f| color_of(f, theme));
    }
    Some(t)
}

/// An `OLE_COLOR` as `#RRGGBB`: a system color (0x80 in the high byte; as
/// Windows 10 has them) or 0x00BBGGRR.
fn ole_color(v: u32) -> String {
    if v & 0xff00_0000 == 0x8000_0000 {
        return match v & 0xff {
            0x00 => "#c8c8c8",
            0x04 | 0x0f => "#f0f0f0",
            0x05 | 0x0e | 0x14 => "#ffffff",
            0x06 => "#646464",
            0x0a => "#b4b4b4",
            0x0b => "#f4f7fc",
            0x0c => "#ababab",
            0x0d => "#0078d7",
            0x10 => "#a0a0a0",
            0x11 => "#6d6d6d",
            0x15 => "#696969",
            0x16 => "#e3e3e3",
            0x18 => "#ffffe1",
            _ => "#000000",
        }
        .to_string();
    }
    format!(
        "#{:02x}{:02x}{:02x}",
        v & 0xff,
        (v >> 8) & 0xff,
        (v >> 16) & 0xff
    )
}

/// The class of an ActiveX control by its CLSID, with `MorphData`'s
/// `DisplayStyle` (`TextBox` 1, `ListBox` 2, `ComboBox` 3, `CheckBox` 4,
/// `OptionButton` 5, `ToggleButton` 6).
pub(crate) fn class_of(clsid: &str) -> (&'static str, u8) {
    match clsid.trim_matches(['{', '}']).to_ascii_uppercase().as_str() {
        "D7053240-CE69-11CD-A777-00DD01143C57" => ("CommandButton", 0),
        "978C9E23-D4B0-11CE-BF2D-00AA003F40D0" => ("Label", 0),
        "8BD21D10-EC42-11CE-9E0D-00AA006002F3" => ("MorphData", 1),
        "8BD21D20-EC42-11CE-9E0D-00AA006002F3" => ("MorphData", 2),
        "8BD21D30-EC42-11CE-9E0D-00AA006002F3" => ("MorphData", 3),
        "8BD21D40-EC42-11CE-9E0D-00AA006002F3" => ("MorphData", 4),
        "8BD21D50-EC42-11CE-9E0D-00AA006002F3" => ("MorphData", 5),
        "8BD21D60-EC42-11CE-9E0D-00AA006002F3" => ("MorphData", 6),
        "79176FB0-B7F2-11CE-97EF-00AA006D2776" => ("SpinButton", 0),
        "DFD181E0-5E2F-11CE-A449-00AA004A803D" => ("ScrollBar", 0),
        _ => ("", 0),
    }
}

/// What an ActiveX control says of itself: its part (`ocx`, the root of
/// `xl/activeX/activeXN.xml`) and its persisted data (`bin`).
fn activex_of(ocx: Element<'_>, bin: Option<&[u8]>) -> ActiveX {
    let (class, display) = class_of(ocx.attr("classid").unwrap_or(""));
    let mut ax = ActiveX {
        class,
        display,
        max: 100,
        ..Default::default()
    };
    // persistPropertyBag: the properties as they are.
    for p in ocx.children("ocxPr") {
        let v = p.attr("value").unwrap_or("").to_string();
        match p.attr("name").unwrap_or("") {
            "Caption" => ax.caption = Some(v),
            "Value" => ax.value = Some(v),
            _ => {}
        }
    }
    if let Some(data) = bin {
        // persistStream: the CLSID, then the control's stream (MS-OFORMS); a
        // storage (CFB) is not read.
        read_stream(&mut ax, split_clsid(data).1);
    }
    ax
}

/// The numbers of the shapes of the embedded objects of the sheet `ws`
/// ([`Control::shape_id`] of each), in the order of the objects
/// (`ws.ole_objects().ole_object()`): what an embedded object is (its
/// program, its data) is read there.
#[must_use]
pub fn embedded_shape_ids(ws: &Worksheet) -> Vec<ShapeId> {
    vml_drawing::ole_shape_ids(ws)
        .into_iter()
        .filter_map(|n| u32::try_from(n).ok())
        .map(ShapeId)
        .collect()
}

/// The controls (and embedded objects) of the sheet `ws` as the model has
/// them now, in the order of the sheet; the frames of notes are left out.
/// Read from the model itself (nothing is written): the sheet's
/// `<controls>` and their parts (the properties of the form controls, the
/// `ActiveX` controls and their data) from their structs, the embedded
/// objects from theirs, the VML shapes of the controls from the trees the
/// model holds them as ([`Worksheet::vml_controls`]). Where they are is the
/// anchor of the sheet's `controls` (of an embedded object: its
/// `objectPr`) or of VML; the place of a control's mirror in the drawing,
/// when it has one, is better ([`Control::apply_mirror`] for the rest of
/// it). The picture shown in place of a control or an embedded object
/// ([`Control::image`]) is named by its file; its data is
/// [`Worksheet::picture`] of the name.
#[must_use]
pub fn controls_of(ws: &Worksheet) -> Vec<Control> {
    let mut list: Vec<Control> = Vec::new();
    for c in ws.sheet_controls().list() {
        let i = at(&mut list, c.shape_id(), "");
        let ctl = &mut list[i];
        if ctl.name.is_empty() {
            ctl.name = c.name().unwrap_or("").to_string();
        }
        if ctl.anchor.is_none() {
            if let Some(a) = c.properties().and_then(|p| p.anchor.as_ref()) {
                let marker =
                    |m: &crate::structs::ControlMarker| (m.col, m.col_off, m.row, m.row_off);
                ctl.anchor = Some(Anchor {
                    from: Some(marker(&a.from)),
                    to: Some(marker(&a.to)),
                    ..Default::default()
                });
            }
        }
        match c.part() {
            Some(ControlPart::Form(p, _)) => {
                ctl.props = p
                    .attributes()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect();
                if let Some(t) = p.get("objectType") {
                    ctl.kind = t.to_string();
                }
            }
            Some(ControlPart::ActiveX(part)) if ctl.activex.is_none() => {
                ctl.kind = "ActiveX".into();
                ctl.activex = Some(
                    part.tree()
                        .and_then(crate::tree::Tree::top)
                        .map(|ocx| activex_of(ocx, part.data()))
                        .unwrap_or_default(),
                );
            }
            _ => {}
        }
        // The picture shown in its place.
        if ctl.image.is_none() {
            ctl.image = c
                .properties()
                .and_then(crate::structs::ControlProperties::picture)
                .and_then(|id| ws.kept_content().parts().find(|(read, ..)| *read == id))
                .and_then(|(_, _, part)| part.path().rsplit('/').next())
                .map(str::to_string);
        }
    }
    // The embedded objects, numbered as their shapes are written: where
    // they are and their pictures.
    for (id, o) in embedded_shape_ids(ws)
        .into_iter()
        .zip(ws.ole_objects().ole_object())
    {
        let i = at(&mut list, id, "Pict");
        let ctl = &mut list[i];
        // Its name is its mirror's in the drawing, as Excel names it
        // ("Object 1"); without a mirror (files of Excel 2007), its program.
        if ctl.name.is_empty() {
            ctl.name = ws
                .worksheet_drawing()
                .mirror_name(id)
                .unwrap_or_else(|| o.prog_id().to_string());
        }
        let pr = o.embedded_object_properties();
        if ctl.anchor.is_none() {
            let a = pr.object_anchor();
            let (from, to) = (a.from_marker(), a.to_marker());
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            let marker = |col: usize, col_off: usize, row: usize, row_off: usize| {
                (col as u32, col_off as i64, row as u32, row_off as i64)
            };
            ctl.anchor = Some(Anchor {
                from: Some(marker(
                    from.col(),
                    from.col_off(),
                    from.row(),
                    from.row_off(),
                )),
                to: Some(marker(to.col(), to.col_off(), to.row(), to.row_off())),
                ..Default::default()
            });
        }
        if ctl.image.is_none() && !pr.image().image_name().is_empty() {
            ctl.image = Some(pr.image().image_name().to_string());
        }
    }
    // The shapes in the order of the VML drawing: the embedded objects',
    // then the controls'. An embedded object's shape is a struct, which has
    // no tree: it is read of what the struct writes.
    for xml in vml_drawing::ole_shapes_xml(ws) {
        if let Some(sh) = crate::tree::Tree::read_lenient(&xml) {
            if let Some(top) = sh.top() {
                read_vml_shape(&mut list, top, &|_| None);
            }
        }
    }
    for shape in ws.vml_controls() {
        if let Some(sh) = shape.tree().top() {
            let picture = shape.picture().map(|m| m.image_name().to_string());
            read_vml_shape(&mut list, sh, &|_| picture.clone());
        }
    }
    list
}

/// The persisted data of an ActiveX control (its stream, MS-OFORMS, without
/// the CLSID a `.bin` part has before it) read into `ax`, whose class is
/// known.
pub fn read_activex_stream(ax: &mut ActiveX, data: &[u8]) {
    read_stream(ax, data);
}

/// The control's stream: its caption, value, colors and font.
#[allow(clippy::cast_possible_truncation)]
fn read_stream(ax: &mut ActiveX, data: &[u8]) {
    let Some(r) = Stream::control(ax.class, data) else {
        return;
    };
    ax.caption = r.string("Caption").or(ax.caption.take());
    ax.value = r.string("Value").or(ax.value.take());
    ax.fore = r.raw("ForeColor").map(ole_color);
    ax.back = r.raw("BackColor").map(ole_color);
    // fBackStyle: opaque unless said otherwise (the default bits of each class
    // have it).
    ax.opaque = r.bits() & BACK_STYLE != 0;
    if ax.class == "MorphData" {
        ax.display = r.raw("DisplayStyle").map_or(ax.display, |d| d as u8);
    }
    ax.min = r.number("Min").unwrap_or(0);
    ax.max = r
        .number("Max")
        .unwrap_or(if ax.class == "ScrollBar" { 32767 } else { 100 });
    ax.position = r.number("Position").unwrap_or(0);
    // Automatic (-1): by the shape of the control, which is not known here;
    // vertical.
    ax.orientation = r.number("Orientation").filter(|o| *o != -1).unwrap_or(0);
    // TextProps after the pictures.
    let Some(t) = r.font() else {
        return;
    };
    ax.font = t.string("FontName").filter(|s| !s.is_empty());
    ax.size = t
        .raw("FontHeight")
        .map(|h| f64::from(h) / 20.0)
        .filter(|s| *s > 0.0);
    if let Some(e) = t.number("FontEffects") {
        ax.bold = e & BOLD != 0;
        ax.italic = e & ITALIC != 0;
        ax.underline = e & UNDERLINE != 0;
    }
    if let Some(w) = t.raw("FontWeight") {
        ax.bold = w > 550;
    }
    ax.align = match t.raw("ParagraphAlign") {
        Some(1) => Some("left"),
        Some(2) => Some("right"),
        Some(3) => Some("center"),
        _ => None,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::parse_lenient;

    #[test]
    fn shape_ids() {
        assert_eq!(spid_number("_x0000_s1025"), Some(ShapeId(1025)));
        assert_eq!(spid_number("2049"), Some(ShapeId(2049)));
        assert_eq!(spid_number("CommandButton1"), Some(ShapeId(1)));
        assert_eq!(spid_number("x"), None);
    }

    #[test]
    fn vml_anchors() {
        let a = vml_anchor(" 5, 10, 4, 0, 7, 0, 6, 12").unwrap();
        assert_eq!(a.from, Some((5, 95_250, 4, 0)));
        assert_eq!(a.to, Some((7, 0, 6, 114_300)));
        assert!(vml_anchor("1, 2, 3").is_none());
    }

    /// The stream of a `CommandButton` (MS-OFORMS 2.2.1) with a caption and a
    /// font.
    #[allow(clippy::cast_possible_truncation)]
    fn command_button(caption: &str, font: &str, height: u32) -> Vec<u8> {
        let utf16 = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<u8>>()
        };
        let pad = |v: &mut Vec<u8>| {
            while !v.len().is_multiple_of(4) {
                v.push(0);
            }
        };
        let cap = utf16(caption);
        let mask: u32 = 0b10_1111;
        let mut block = Vec::new();
        block.extend(0x8000_0012u32.to_le_bytes());
        block.extend(0x8000_000Fu32.to_le_bytes());
        block.extend(0x0000_001Bu32.to_le_bytes());
        block.extend((cap.len() as u32).to_le_bytes());
        block.extend(&cap);
        pad(&mut block);
        block.extend(2000i32.to_le_bytes());
        block.extend(600i32.to_le_bytes());
        let mut out = vec![0, 2];
        out.extend(((4 + block.len()) as u16).to_le_bytes());
        out.extend(mask.to_le_bytes());
        out.extend(block);
        let name = utf16(font);
        let mut tp = Vec::new();
        tp.extend((name.len() as u32).to_le_bytes());
        tp.extend(1u32.to_le_bytes());
        tp.extend(height.to_le_bytes());
        tp.extend(700u16.to_le_bytes());
        pad(&mut tp);
        tp.extend(&name);
        pad(&mut tp);
        out.extend([0, 2]);
        out.extend(((4 + tp.len()) as u16).to_le_bytes());
        out.extend(0b1000_0111u32.to_le_bytes());
        out.extend(tp);
        out
    }

    #[test]
    fn command_button_stream() {
        let data = command_button("実行", "ＭＳ Ｐゴシック", 220);
        let mut ax = ActiveX {
            class: "CommandButton",
            ..Default::default()
        };
        read_stream(&mut ax, &data);
        assert_eq!(ax.caption.as_deref(), Some("実行"));
        assert_eq!(
            (ax.fore.as_deref(), ax.back.as_deref()),
            (Some("#000000"), Some("#f0f0f0"))
        );
        assert_eq!(
            (ax.font.as_deref(), ax.size),
            (Some("ＭＳ Ｐゴシック"), Some(11.0))
        );
        assert!(ax.bold);
        assert_eq!(ax.msforms_type(), "CommandButton");
    }

    #[test]
    fn form_and_activex_controls_of_a_sheet() {
        let rel = |id: &str, t: &str, target: &str| {
            format!(
                r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{t}" Target="{target}"/>"#
            )
        };
        // A workbook of one sheet, read into the model.
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let mut add = |name: &str, data: Vec<u8>| {
            use std::io::Write;
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&data).unwrap();
        };
        add(
            "[Content_Types].xml",
            br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/><Default Extension="bin" ContentType="application/vnd.ms-office.activeX"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/ctrlProps/ctrlProp1.xml" ContentType="application/vnd.ms-excel.controlproperties+xml"/><Override PartName="/xl/activeX/activeX1.xml" ContentType="application/vnd.ms-office.activeX+xml"/></Types>"#.to_vec(),
        );
        add(
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,
                rel("rId1", "officeDocument", "xl/workbook.xml")
            )
            .into_bytes(),
        );
        add(
            "xl/workbook.xml",
            br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#.to_vec(),
        );
        add(
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,
                rel("rId1", "worksheet", "worksheets/sheet1.xml")
            )
            .into_bytes(),
        );
        add(
            "xl/worksheets/sheet1.xml",
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"><sheetData/><legacyDrawing r:id="rId1"/><controls><control shapeId="1025" r:id="rId2" name="Check Box 1"><controlPr><anchor><from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></from><to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>0</xdr:rowOff></to></anchor></controlPr></control><control shapeId="1026" r:id="rId3" name="CommandButton1"/></controls></worksheet>"#.to_vec(),
        );
        add(
            "xl/worksheets/_rels/sheet1.xml.rels",
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}{}{}</Relationships>",
                rel("rId1", "vmlDrawing", "../drawings/vmlDrawing1.vml"),
                rel("rId2", "ctrlProp", "../ctrlProps/ctrlProp1.xml"),
                rel("rId3", "control", "../activeX/activeX1.xml"),
            )
            .into_bytes(),
        );
        add(
            "xl/ctrlProps/ctrlProp1.xml",
            br#"<formControlPr xmlns="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" objectType="CheckBox" checked="Checked" fmlaLink="$D$3" noThreeD="1"/>"#.to_vec(),
        );
        add(
            "xl/drawings/vmlDrawing1.vml",
            "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" \
             xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
             xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><v:shape id=\"_x0000_s1025\" \
             style=\"position:absolute\"><v:textbox><div style='text-align:left'><font \
             face=\"ＭＳ Ｐゴシック\" \
             size=\"220\">確認済み<br></font></div></v:textbox><x:ClientData \
             ObjectType=\"Checkbox\"><x:Anchor>1, 0, 2, 0, 3, 0, 3, \
             0</x:Anchor><x:FmlaMacro>[0]!Checked</x:FmlaMacro><x:Checked>1</x:Checked></x:\
             ClientData></v:shape><v:shape id=\"_x0000_s1027\"><x:ClientData \
             ObjectType=\"Note\"><x:Row>1</x:Row></x:ClientData></v:shape></xml>"
                .as_bytes()
                .to_vec(),
        );
        add(
            "xl/activeX/activeX1.xml",
            br#"<ax:ocx xmlns:ax="http://schemas.microsoft.com/office/2006/activeX" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" ax:classid="{D7053240-CE69-11CD-A777-00DD01143C57}" ax:persistence="persistStreamInit" r:id="rId1"/>"#.to_vec(),
        );
        add(
            "xl/activeX/_rels/activeX1.xml.rels",
            format!(
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>",
                rel("rId1", "activeXControlBinary", "activeX1.bin")
            )
            .into_bytes(),
        );
        let mut bin = vec![0u8; 16];
        bin.extend(command_button("実行", "Meiryo UI", 180));
        add("xl/activeX/activeX1.bin", bin);
        let book = crate::reader::xlsx::read_reader(std::io::Cursor::new(
            zip.finish().unwrap().into_inner(),
        ))
        .unwrap();

        let list = controls_of(book.sheet(0).unwrap());
        assert_eq!(list.len(), 2, "{list:?}");
        let check = &list[0];
        assert_eq!(
            (check.shape_id, check.name.as_str(), check.kind.as_str()),
            (ShapeId(1025), "Check Box 1", "CheckBox")
        );
        assert_eq!(check.linked_cell(), Some("$D$3"));
        assert_eq!(check.checked(), CheckState::Checked);
        assert_eq!(check.macro_name(), Some("Checked"));
        assert!(check.is_flat());
        assert_eq!(
            check.anchor.as_ref().and_then(|a| a.from),
            Some((1, 0, 2, 0))
        );
        // (Its `<br>` at the end is a line break at the end, as Excel 2021
        // reads one.)
        let text = check.text.as_ref().unwrap();
        assert_eq!(
            (
                text.text.as_str(),
                text.font.as_deref(),
                text.size,
                text.align
            ),
            (
                "確認済み\n",
                Some("ＭＳ Ｐゴシック"),
                Some(11.0),
                Some("left")
            )
        );
        let button = &list[1];
        assert_eq!(button.kind, "ActiveX");
        let ax = button.activex.as_ref().unwrap();
        assert_eq!(
            (ax.caption.as_deref(), ax.font.as_deref(), ax.size),
            (Some("実行"), Some("Meiryo UI"), Some(9.0))
        );

        // The mirror in the drawing: its text, and the name of a control
        // without one.
        let mut check = check.clone();
        let sp = parse_lenient(r#"<xdr:sp xmlns:xdr="x" xmlns:a="a" macro=""><xdr:nvSpPr><xdr:cNvPr id="1025" name="Check Box 1"/></xdr:nvSpPr><xdr:txBody><a:bodyPr anchor="ctr"/><a:p><a:pPr algn="l"/><a:r><a:rPr sz="1000" b="1"/><a:t>確認済み</a:t></a:r></a:p></xdr:txBody></xdr:sp>"#.as_bytes()).unwrap();
        check.apply_mirror(sp, &HashMap::new());
        let text = check.text.unwrap();
        assert_eq!(
            (text.size, text.bold, text.align),
            (Some(10.0), true, Some("left"))
        );
        assert_eq!(
            check.client.get("FmlaMacro").map(String::as_str),
            Some("[0]!Checked")
        );
    }

    /// The text of text boxes as Excel 2021 wrote them, read as Excel reads
    /// them back from a sheet with the VML only.
    #[test]
    fn vml_text_as_excel_reads_it() {
        let read = |inner: &str| {
            let xml = format!(
                "<v:textbox style='mso-direction-alt:auto'>\r\n   {inner}\r\n  </v:textbox>"
            );
            let tb = parse_lenient(xml.as_bytes()).unwrap();
            vml_text(tb, &HashMap::new()).text
        };
        let div = |s: &str| {
            format!(
                "<div style='text-align:left'><font face=\"Meiryo UI\" size=\"180\" \
                 color=\"auto\">{s}</font></div>"
            )
        };
        assert_eq!(
            read(&div("Check\r\n   A<br />\r\n      line 2")),
            "Check A\nline 2"
        );
        assert_eq!(
            read(&div(
                "ラベル1<br\r\n   />\r\n      ラベル2<br>\r\n      ラベル3"
            )),
            "ラベル1\nラベル2\nラベル3"
        );
        assert_eq!(
            read(&div("a<span\r\n   style='mso-spacerun:yes'>\u{a0} </span>b")),
            "a  b"
        );
        assert_eq!(
            read(&div(
                "x<br\r\n   />\r\n      <span style='mso-spacerun:yes'>\u{a0} </span>y"
            )),
            "x\n  y"
        );
        assert_eq!(
            read(&div(
                "p\r\n   <br />\r\n      <span style='mso-spacerun:yes'>\u{a0}</span>q"
            )),
            "p \n q"
        );
        assert_eq!(read(&div("end<br\r\n   />\r\n      ")), "end\n");
        assert_eq!(read(&div("a&amp;b&lt;c&gt;")), "a&b<c>");
        // A no-break space out of a span of spaces stays one.
        assert_eq!(read(&div("\u{a0}\u{a0}a")), "\u{a0}\u{a0}a");
        // What RAS writes reads back.
        let line = "  a  b   c ";
        assert_eq!(read(&div(&crate::structs::vml::text::line_xml(line))), line);
        // One paragraph a line, as RAS writes them.
        assert_eq!(
            read(&format!("{}{}{}", div("m"), div(""), div("n"))),
            "m\n\nn"
        );
    }
}
