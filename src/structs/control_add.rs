//! Putting controls on a sheet as Excel puts them (see
//! [`Workbook::add_form_control`], [`Workbook::add_activex_control`]),
//! and writing the form controls a sheet keeps in its VML drawing alone in
//! the four places Excel 2010 and later keep them
//! ([`Worksheet::complete_controls`]): all on the model, as Excel writes
//! them when it saves the sheet.

use std::collections::HashSet;

use quick_xml::escape::escape;

use crate::{
    drawingml::sizes::Sizes,
    helper::const_str::{
        DRAWING_MAIN_NS,
        DRAWINGML_MAIN_NS,
        EXCEL_NS,
        MC_NS,
        OFFICE_NS,
        REL_OFC_NS,
        SHEET_DRAWING_NS,
        SHEET_MAIN_NS,
        SHEET_MS_MAIN_NS,
        VML_NS,
    },
    structs::{
        KeptPart,
        Workbook,
        Worksheet,
        control_edit::{
            ControlError,
            FORM_KINDS,
        },
        drawing::spreadsheet::{
            Bx,
            EMU_PX,
            KeptAnchor,
            ObjectPlace,
            WorksheetDrawing,
            box_of,
            marker_at,
        },
        sheet_controls::{
            ActiveXPart,
            ControlPart,
            FormControlProperties,
            SheetControl,
            SheetControls,
        },
        vml::KeptVmlShape,
    },
    tree::{
        Context,
        Tree,
    },
};

/// The type of the shapes of controls in VML, as Excel writes it.
const CONTROL_SHAPETYPE: &str = "<v:shapetype id=\"_x0000_t201\" coordsize=\"21600,21600\" \
                                 o:spt=\"201\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke \
                                 joinstyle=\"miter\"/><v:path shadowok=\"f\" o:extrusionok=\"f\" \
                                 strokeok=\"f\" fillok=\"f\" o:connecttype=\"rect\"/><o:lock \
                                 v:ext=\"edit\" shapetype=\"t\"/></v:shapetype>";

const CTRL_PROP_TYPE: &str = "application/vnd.ms-excel.controlproperties+xml";
const ACTIVEX_TYPE: &str = "application/vnd.ms-office.activeX+xml";
const ACTIVEX_BIN_TYPE: &str = "application/vnd.ms-office.activeX";
const ACTIVEX_BINARY: &str =
    "http://schemas.microsoft.com/office/2006/relationships/activeXControlBinary";

/// A kind of form control: its key, its `ObjectType` in VML and in its
/// properties, the name Excel gives a new one (followed by its number), its
/// size when it is put with a click (px, as Excel 2021 puts it on a sheet of
/// 游ゴシック 11), and whether it shows a text.
struct Kind {
    key:  &'static str,
    vml:  &'static str,
    prop: &'static str,
    name: &'static str,
    size: (f64, f64),
    text: bool,
}

const KINDS: [Kind; 9] = [
    Kind {
        key:  "button",
        vml:  "Button",
        prop: "Button",
        name: "ボタン",
        size: (62.0, 30.0),
        text: true,
    },
    Kind {
        key:  "checkBox",
        vml:  "Checkbox",
        prop: "CheckBox",
        name: "チェック",
        size: (65.0, 25.0),
        text: true,
    },
    Kind {
        key:  "optionButton",
        vml:  "Radio",
        prop: "Radio",
        name: "オプション",
        size: (77.0, 25.0),
        text: true,
    },
    Kind {
        key:  "label",
        vml:  "Label",
        prop: "Label",
        name: "ラベル",
        size: (42.0, 19.0),
        text: true,
    },
    Kind {
        key:  "groupBox",
        vml:  "GBox",
        prop: "GBox",
        name: "グループ",
        size: (98.0, 96.0),
        text: true,
    },
    Kind {
        key:  "listBox",
        vml:  "List",
        prop: "List",
        name: "リスト",
        size: (96.0, 94.0),
        text: false,
    },
    Kind {
        key:  "comboBox",
        vml:  "Drop",
        prop: "Drop",
        name: "ドロップ",
        size: (96.0, 96.0),
        text: false,
    },
    Kind {
        key:  "spinner",
        vml:  "Spin",
        prop: "Spin",
        name: "スピン",
        size: (20.0, 40.0),
        text: false,
    },
    Kind {
        key:  "scrollBar",
        vml:  "Scroll",
        prop: "Scroll",
        name: "スクロール",
        size: (96.0, 288.0),
        text: false,
    },
];

/// A form control to put on a sheet (開発 > 挿入 > フォーム コントロール).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewFormControl {
    /// `button`, `checkBox`, `optionButton`, `label`, `groupBox`, `listBox`,
    /// `comboBox`, `spinner`, `scrollBar`.
    pub kind:       String,
    /// Where (`None`: at the top left of the sheet, of its own size).
    pub place:      Option<ObjectPlace>,
    /// What it shows (a button, a check box...; its name when `None`).
    pub text:       Option<String>,
    /// The macro it runs (`Module1.run`).
    pub macro_name: Option<String>,
    /// The cell it is linked to (`$B$2`), and (a list or combo box) the
    /// cells of its items.
    pub link:       Option<String>,
    pub range:      Option<String>,
    /// A check box or an option button checked.
    pub checked:    bool,
    /// A spin button's or a scroll bar's value, least and greatest, step and
    /// page.
    pub value:      Option<i64>,
    pub min:        Option<i64>,
    pub max:        Option<i64>,
    pub step:       Option<i64>,
    pub page:       Option<i64>,
    /// A scroll bar across.
    pub horizontal: bool,
    /// The face and size (pt) of its text.
    pub font:       (String, f64),
    /// Its name and the number of its shape (`None`: as Excel names and
    /// numbers a new one; the number where the sheet has it already too).
    pub name:       Option<String>,
    pub shape:      Option<u32>,
}

/// The data of a new `ActiveX` control: given its name and its size
/// (HIMETRIC), its stream (None: it cannot be made).
pub type ActiveXData<'a> = dyn Fn(&str, (i32, i32)) -> Option<Vec<u8>> + 'a;

/// An `ActiveX` control of Microsoft Forms 2.0 to put on a sheet (開発 >
/// 挿入 > `ActiveX` コントロール).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewActiveX {
    /// Its Microsoft Forms type (`CommandButton`): the name Excel gives a
    /// new one, followed by its number.
    pub forms:    String,
    /// Its class (`8BD21D40-EC42-11CE-9E0D-00AA006002F3`).
    pub class_id: String,
    /// Its size when it is put with a click (px).
    pub size:     (f64, f64),
    pub place:    Option<ObjectPlace>,
    /// Its name (`None`: its type and the first number no object of the
    /// sheet has).
    pub name:     Option<String>,
}

/// The number of a new control's shape and the first of its block, the
/// numbers taken, its `z-index`.
struct NewShape {
    id:   u32,
    low:  u32,
    used: HashSet<u32>,
    z:    usize,
}

fn emu(px: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    let v = (px * EMU_PX).round() as i64;
    v
}

/// A marker of an anchor (`from`, `to`) at a point, its children prefixed
/// `xdr:`; the element named `tag`.
fn marker_xml(tag: &str, sizes: &Sizes, x: f64, y: f64) -> String {
    let (col, dx, row, dy) = marker_at(sizes, x, y);
    format!(
        "<{tag}><xdr:col>{col}</xdr:col><xdr:colOff>{dx}</xdr:colOff><xdr:row>{row}</xdr:row><xdr:\
         rowOff>{dy}</xdr:rowOff></{tag}>"
    )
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

/// The VML style of a box (pt).
fn vml_style(start: &str, b: Bx) -> String {
    let pt = |px: f64| format!("{}pt", (px * 0.75 * 100.0).round() / 100.0);
    format!(
        "{start};margin-left:{};margin-top:{};width:{};height:{}",
        pt(b.0),
        pt(b.1),
        pt(b.2 - b.0),
        pt(b.3 - b.1)
    )
}

/// The box a new control is put in: `place`, of its own size `own`.
fn new_box(sizes: &Sizes, place: Option<&ObjectPlace>, own: (f64, f64)) -> Bx {
    let at = ObjectPlace::At {
        col:    0,
        row:    0,
        dx:     0.0,
        dy:     0.0,
        width:  None,
        height: None,
    };
    let b = box_of(sizes, place.unwrap_or(&at), own);
    (b.0, b.1, b.2.max(b.0 + 1.0), b.3.max(b.1 + 1.0))
}

/// The text of a control as VML writes it in its text box.
fn vml_textbox(text: &str, align: &str, font: &(String, f64)) -> String {
    #[allow(clippy::cast_possible_truncation)]
    let size = (font.1 * 20.0).round() as i64;
    let face = escape(&font.0);
    let lines = text
        .replace("\r\n", "\n")
        .split('\n')
        .map(|l| {
            format!(
                "<div style=\"text-align:{align}\"><font face=\"{face}\" size=\"{size}\" \
                 color=\"#000000\">{}</font></div>",
                escape(l)
            )
        })
        .collect::<Vec<_>>()
        .concat();
    format!("<v:textbox style=\"mso-direction-alt:auto\" o:singleclick=\"f\">{lines}</v:textbox>")
}

/// The greatest value of a new spin button or scroll bar, as Excel puts one.
fn default_max(k: &Kind) -> i64 {
    if k.key == "spinner" { 30000 } else { 100 }
}

/// The VML shape of a new form control.
fn vml_shape(
    k: &Kind,
    id: u32,
    style: &str,
    anchor: &str,
    c: &NewFormControl,
    text: &str,
) -> String {
    let opt = |name: &str, v: Option<&String>| {
        v.map(|v| format!("<x:{name}>{}</x:{name}>", escape(v.as_str())))
            .unwrap_or_default()
    };
    let num = |name: &str, v: Option<i64>, default: i64| {
        format!("<x:{name}>{}</x:{name}>", v.unwrap_or(default))
    };
    let link = opt("FmlaLink", c.link.as_ref());
    let macro_ = opt(
        "FmlaMacro",
        c.macro_name.as_ref().map(|m| format!("[0]!{m}")).as_ref(),
    );
    let range = opt("FmlaRange", c.range.as_ref());
    let plain = "filled=\"f\" fillcolor=\"window [65]\" stroked=\"f\" strokecolor=\"windowText \
                 [64]\" o:insetmode=\"auto\"";
    let bare = "stroked=\"f\" strokecolor=\"windowText [64]\" o:insetmode=\"auto\"";
    let lock = "<o:lock v:ext=\"edit\" rotation=\"t\"/>";
    let (attrs, inner, data) = match k.key {
        "button" => (
            "o:button=\"t\" fillcolor=\"buttonFace [67]\" strokecolor=\"windowText [64]\" \
             o:insetmode=\"auto\"",
            format!(
                "<v:fill color2=\"buttonFace [67]\" o:detectmouseclick=\"t\"/>{lock}{}",
                vml_textbox(text, "center", &c.font)
            ),
            format!(
                "<x:PrintObject>False</x:PrintObject><x:AutoFill>False</x:AutoFill>{macro_}<x:\
                 TextHAlign>Center</x:TextHAlign><x:TextVAlign>Center</x:TextVAlign>"
            ),
        ),
        "checkBox" | "optionButton" => (
            plain,
            format!(
                "<v:path shadowok=\"t\" strokeok=\"t\" fillok=\"t\"/>{lock}{}",
                vml_textbox(text, "left", &c.font)
            ),
            format!(
                "<x:AutoFill>False</x:AutoFill><x:AutoLine>False</x:AutoLine>{macro_}<x:\
                 TextVAlign>Center</x:TextVAlign>{link}{}<x:NoThreeD/>",
                if c.checked {
                    "<x:Checked>1</x:Checked>"
                } else {
                    ""
                }
            ),
        ),
        "label" => (
            plain,
            format!("{lock}{}", vml_textbox(text, "left", &c.font)),
            format!("<x:AutoFill>False</x:AutoFill><x:AutoLine>False</x:AutoLine>{macro_}"),
        ),
        "groupBox" => (
            plain,
            format!("{lock}{}", vml_textbox(text, "left", &c.font)),
            format!(
                "<x:AutoFill>False</x:AutoFill><x:AutoLine>False</x:AutoLine>{macro_}<x:NoThreeD/>"
            ),
        ),
        "listBox" => (
            bare,
            lock.to_string(),
            format!(
                "<x:AutoLine>False</x:AutoLine>{macro_}{range}{link}<x:Sel>0</x:Sel><x:\
                 SelType>Single</x:SelType><x:NoThreeD2/>"
            ),
        ),
        "comboBox" => (
            bare,
            lock.to_string(),
            format!(
                "<x:AutoLine>False</x:AutoLine>{macro_}{range}{link}<x:Val>0</x:Val><x:Sel>0</x:\
                 Sel><x:DropLines>8</x:DropLines><x:DropStyle>Combo</x:DropStyle><x:NoThreeD2/>"
            ),
        ),
        _ => (
            // Spin buttons and scroll bars.
            bare,
            lock.to_string(),
            format!(
                "<x:AutoLine>False</x:AutoLine>{macro_}{}{}{}{}{}{link}{}",
                num("Val", c.value, c.min.unwrap_or(0)),
                num("Min", c.min, 0),
                num("Max", c.max, default_max(k)),
                num("Inc", c.step, 1),
                num("Page", c.page, 10),
                if k.key == "scrollBar" && c.horizontal {
                    "<x:Horiz/>"
                } else {
                    ""
                }
            ),
        ),
    };
    format!(
        "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t201\" style=\"{style}\" \
         {attrs}>{inner}<x:ClientData \
         ObjectType=\"{}\"><x:Anchor>{anchor}</x:Anchor>{data}</x:ClientData></v:shape>",
        k.vml
    )
}

/// The properties of a new form control (`formControlPr`).
fn props_xml(k: &Kind, c: &NewFormControl) -> String {
    let attr = |name: &str, v: Option<&String>| {
        v.map(|v| format!(" {name}=\"{}\"", escape(v.as_str())))
            .unwrap_or_default()
    };
    let (link, range) = (
        attr("fmlaLink", c.link.as_ref()),
        attr("fmlaRange", c.range.as_ref()),
    );
    let checked = if c.checked {
        " checked=\"Checked\""
    } else {
        ""
    };
    let rest = match k.key {
        "button" | "label" => " lockText=\"1\"".to_string(),
        "checkBox" | "optionButton" => format!("{checked}{link} lockText=\"1\" noThreeD=\"1\""),
        "groupBox" => " noThreeD=\"1\"".to_string(),
        "listBox" => format!(" dx=\"16\"{range}{link} noThreeD=\"1\" sel=\"0\""),
        "comboBox" => format!(
            " dropStyle=\"combo\" dx=\"16\"{range}{link} noThreeD=\"1\" sel=\"0\" val=\"0\""
        ),
        _ => format!(
            " dx=\"16\"{link}{} inc=\"{}\" max=\"{}\" min=\"{}\" page=\"{}\" val=\"{}\"",
            if k.key == "scrollBar" && c.horizontal {
                " horiz=\"1\""
            } else {
                ""
            },
            c.step.unwrap_or(1),
            c.max.unwrap_or(default_max(k)),
            c.min.unwrap_or(0),
            c.page.unwrap_or(10),
            c.value.unwrap_or(c.min.unwrap_or(0))
        ),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<formControlPr \
         xmlns=\"{SHEET_MS_MAIN_NS}\" objectType=\"{}\"{rest}/>",
        k.prop
    )
}

/// The hidden mirror of a new form control in the drawing, as Excel 2010 and
/// later write it.
fn mirror_xml(
    sizes: &Sizes,
    id: u32,
    name: &str,
    k: &Kind,
    text: &str,
    b: Bx,
    font: &(String, f64),
) -> String {
    let body = if k.text {
        let algn = if k.key == "button" { "ctr" } else { "l" };
        #[allow(clippy::cast_possible_truncation)]
        let sz = (font.1 * 100.0).round() as i64;
        let face = escape(&font.0);
        format!(
            "<xdr:txBody><a:bodyPr vertOverflow=\"clip\" wrap=\"square\" lIns=\"27432\" \
             tIns=\"27432\" rIns=\"27432\" bIns=\"27432\" anchor=\"ctr\" \
             upright=\"1\"/><a:lstStyle/><a:p><a:pPr algn=\"{algn}\" rtl=\"0\"><a:defRPr \
             sz=\"1000\"/></a:pPr><a:r><a:rPr lang=\"ja-JP\" altLang=\"en-US\" sz=\"{sz}\" \
             b=\"0\" i=\"0\" u=\"none\" strike=\"noStrike\" \
             baseline=\"0\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill><a:latin \
             typeface=\"{face}\"/><a:ea \
             typeface=\"{face}\"/></a:rPr><a:t>{}</a:t></a:r></a:p></xdr:txBody>",
            escape(text)
        )
    } else {
        String::new()
    };
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC_NS}\"><mc:Choice xmlns:a14=\"{DRAWING_MAIN_NS}\" \
         Requires=\"a14\"><xdr:twoCellAnchor editAs=\"oneCell\">{}{}<xdr:sp macro=\"\" \
         textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"{}\" \
         hidden=\"1\"><a:extLst><a:ext \
         uri=\"{{63B3BB69-23CF-44E3-9099-C40C66FF867C}}\"><a14:compatExt \
         spid=\"_x0000_s{id}\"/></a:ext></a:extLst></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:\
         spPr bwMode=\"auto\"><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" \
         cy=\"{}\"/></a:xfrm><a:prstGeom \
         prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></xdr:spPr>{body}</xdr:sp><xdr:\
         clientData \
         fPrintsWithSheet=\"0\"/></xdr:twoCellAnchor></mc:Choice><mc:Fallback/></mc:\
         AlternateContent>",
        marker_xml("xdr:from", sizes, b.0, b.1),
        marker_xml("xdr:to", sizes, b.2, b.3),
        escape(name),
        emu(b.0),
        emu(b.1),
        emu(b.2 - b.0),
        emu(b.3 - b.1)
    )
}

/// A control's entry of `<controls>` (as Excel 2010 and later write it: in
/// an `mc:AlternateContent` with the control without its settings as its
/// fallback), with its part.
#[allow(clippy::too_many_arguments)]
fn entry(
    sizes: &Sizes,
    id: u32,
    name: &str,
    settings: &str,
    anchor_attrs: &str,
    b: Bx,
    part: ControlPart,
) -> Result<SheetControl, ControlError> {
    let name = escape(name);
    let xml = format!(
        "<controls xmlns=\"{SHEET_MAIN_NS}\" xmlns:r=\"{REL_OFC_NS}\" xmlns:mc=\"{MC_NS}\" \
         xmlns:x14=\"{SHEET_MS_MAIN_NS}\" \
         xmlns:xdr=\"{SHEET_DRAWING_NS}\"><mc:AlternateContent><mc:Choice \
         Requires=\"x14\"><control shapeId=\"{id}\" r:id=\"rIdNew\" name=\"{name}\"><controlPr \
         defaultSize=\"0\"{settings}><anchor{anchor_attrs}>{}{}</anchor></controlPr></control></\
         mc:Choice><mc:Fallback><control shapeId=\"{id}\" r:id=\"rIdNew\" \
         name=\"{name}\"/></mc:Fallback></mc:AlternateContent></controls>",
        marker_xml("from", sizes, b.0, b.1),
        marker_xml("to", sizes, b.2, b.3),
    );
    SheetControl::made(&xml, part).ok_or(ControlError::Xml)
}

/// The tree of a mirror made here, in the drawing.
fn mirror_anchor(xml: &str) -> Result<KeptAnchor, ControlError> {
    let mut tree = Tree::parse(xml.as_bytes()).map_err(|_| ControlError::Xml)?;
    tree.set_context(Context::new([
        ("xdr", SHEET_DRAWING_NS),
        ("a", DRAWINGML_MAIN_NS),
    ]));
    Ok(KeptAnchor::made(tree))
}

/// A VML shape made here.
fn vml(xml: &str) -> Result<KeptVmlShape, ControlError> {
    let context = Context::new([("v", VML_NS), ("o", OFFICE_NS), ("x", EXCEL_NS)]);
    KeptVmlShape::new(xml, &context, None).ok_or(ControlError::Xml)
}

/// The name Excel gives a form control of a VML kind, in English as it saves
/// the controls of a sheet kept in VML alone (`Button 1`).
fn english_name(vml: &str) -> Option<&'static str> {
    Some(match vml {
        "Button" => "Button",
        "Checkbox" => "Check Box",
        "Radio" => "Option Button",
        "Label" => "Label",
        "GBox" => "Group Box",
        "List" => "List Box",
        "Drop" => "Drop Down",
        "Spin" => "Spinner",
        "Scroll" => "Scroll Bar",
        _ => return None,
    })
}

/// The properties (`formControlPr`) of a control kept in VML alone, from its
/// `x:ClientData`.
fn props_of_vml(s: &KeptVmlShape, k: &Kind) -> String {
    let mut attrs: Vec<(&str, String)> = Vec::new();
    let value = |name: &str| s.client_value(name);
    let flag = |name: &str| s.client_value(name).is_some();
    let lower = |v: String| v.to_ascii_lowercase();
    match value("Checked").as_deref() {
        Some("1") => attrs.push(("checked", "Checked".into())),
        Some("2") => attrs.push(("checked", "Mixed".into())),
        _ => {}
    }
    if let Some(v) = value("DropStyle") {
        attrs.push(("dropStyle", lower(v)));
    }
    for (vml, attr) in [
        ("Dx", "dx"),
        ("FmlaGroup", "fmlaGroup"),
        ("FmlaRange", "fmlaRange"),
        ("FmlaLink", "fmlaLink"),
        ("FmlaTxbx", "fmlaTxbx"),
    ] {
        if let Some(v) = value(vml) {
            attrs.push((attr, v));
        }
    }
    if flag("FirstButton") {
        attrs.push(("firstButton", "1".into()));
    }
    if flag("Horiz") {
        attrs.push(("horiz", "1".into()));
    }
    for (vml, attr) in [
        ("Inc", "inc"),
        ("Max", "max"),
        ("Min", "min"),
        ("Page", "page"),
        ("DropLines", "dropLines"),
    ] {
        if let Some(v) = value(vml) {
            attrs.push((attr, v));
        }
    }
    if matches!(k.key, "button" | "label" | "checkBox" | "optionButton") {
        attrs.push(("lockText", "1".into()));
    }
    if flag("NoThreeD") || flag("NoThreeD2") {
        attrs.push(("noThreeD", "1".into()));
    }
    if let Some(v) = value("Sel") {
        attrs.push(("sel", v));
    }
    if let Some(v) = value("SelType") {
        attrs.push(("selType", lower(v)));
    }
    if let Some(v) = value("TextHAlign") {
        attrs.push(("textHAlign", lower(v)));
    }
    if let Some(v) = value("TextVAlign") {
        attrs.push(("textVAlign", lower(v)));
    }
    if let Some(v) = value("Val") {
        attrs.push(("val", v));
    }
    let rest = attrs
        .iter()
        .map(|(n, v)| format!(" {n}=\"{}\"", escape(v.as_str())))
        .collect::<Vec<_>>()
        .concat();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<formControlPr \
         xmlns=\"{SHEET_MS_MAIN_NS}\" objectType=\"{}\"{rest}/>",
        k.prop
    )
}

impl Worksheet {
    /// The blocks of 1024 numbers of shapes its VML drawing has, as written
    /// (the frames of the notes and the embedded objects from 1025, the
    /// controls' as they are).
    fn vml_blocks(&self) -> Vec<u32> {
        let mut blocks = vec![1u32];
        for c in self.vml_controls() {
            let block = c.shape_id() / 1024;
            if block > 0 && !blocks.contains(&block) {
                blocks.push(block);
            }
        }
        blocks
    }

    /// The names its objects have: its controls', its VML shapes' (an
    /// `ActiveX` control's shape is named after it) and its drawing's.
    fn object_names_lower(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .sheet_controls()
            .list()
            .iter()
            .filter_map(|c| c.name().map(str::to_lowercase))
            .collect();
        names.extend(
            self.vml_controls()
                .iter()
                .filter_map(|s| s.id().map(str::to_lowercase)),
        );
        names.extend(
            self.worksheet_drawing()
                .object_names()
                .iter()
                .map(|n| n.to_lowercase()),
        );
        names
    }

    /// Where a new control goes in its VML drawing: its number after the
    /// others in the drawing's last block (the sheet's controls and the
    /// objects of its drawing do not have it either; a drawing made has the
    /// block `new_block`), after the drawing's shapes.
    fn new_shape(&self, new_block: u32) -> Result<NewShape, ControlError> {
        let has_vml = self.has_legacy_drawing();
        let block = if has_vml {
            self.vml_blocks().into_iter().max().unwrap_or(1)
        } else {
            new_block
        };
        let (low, high) = (block * 1024, block * 1024 + 1023);
        let controls: Vec<u32> = self
            .vml_controls()
            .iter()
            .map(KeptVmlShape::shape_id)
            .collect();
        let mut used: HashSet<u32> = controls.iter().copied().collect();
        // (The numbers the writer gives the embedded objects and the frames
        // of the notes.)
        let mut n = 1025u32;
        let mut shapes = controls.len();
        if has_vml {
            for _ in self.ole_objects().ole_object() {
                used.insert(n);
                n += 1;
                shapes += 1;
            }
            for _ in self.comments() {
                while controls.contains(&n) {
                    n += 1;
                }
                used.insert(n);
                n += 1;
                shapes += 1;
            }
        }
        used.extend(
            self.sheet_controls()
                .list()
                .iter()
                .map(SheetControl::shape_id),
        );
        used.extend(self.worksheet_drawing().object_ids());
        let id = used
            .iter()
            .filter(|n| (low..=high).contains(*n))
            .max()
            .map_or(low + 1, |n| n + 1);
        if id > high {
            return Err(ControlError::Full);
        }
        Ok(NewShape {
            id,
            low,
            used,
            z: shapes + 1,
        })
    }

    /// The type of the shapes of controls kept for the VML drawing, where it
    /// is not.
    fn keep_control_shapetype(&mut self) {
        let key = "id=\"_x0000_t201\"";
        let has = self
            .kept_relationships()
            .xml("v:shapetype")
            .iter()
            .any(|xml| xml[..xml.find('>').unwrap_or(0)].contains(key));
        if !has {
            self.kept_relationships_mut()
                .add_xml("v:shapetype", CONTROL_SHAPETYPE.to_string());
        }
    }

    /// Whether the sheet has form controls kept in its VML drawing alone (no
    /// entry in `<controls>`: as Excel 2007 and `XlsxWriter` write them).
    #[must_use]
    pub fn has_controls_in_vml_alone(&self) -> bool {
        self.vml_controls().iter().any(|s| {
            FORM_KINDS.contains(&s.object_type())
                && self.sheet_controls().get(s.shape_id()).is_none()
        })
    }

    /// The form controls kept in its VML drawing alone written in all four
    /// places as Excel 2010 and later save them (Excel 2021 writes them so
    /// whenever it saves the sheet): named (`Button 1`), with their
    /// properties, their mirrors in the drawing (their text in `font`: face
    /// and size in points) and their entries in `<controls>`. Its columns
    /// and rows are `sizes`.
    pub fn complete_controls(&mut self, sizes: &Sizes, font: &(String, f64)) {
        let low = 1024;
        let mut made = Vec::new();
        for s in self.vml_controls() {
            let (Some(k), id) = (
                KINDS.iter().find(|k| k.vml == s.object_type()),
                s.shape_id(),
            ) else {
                continue;
            };
            if self.sheet_controls().get(id).is_some() {
                continue;
            }
            let Some(v) = s.anchor() else {
                continue;
            };
            let b = (
                sizes.x(v[0]) + f64::from(v[1]),
                sizes.y(v[2]) + f64::from(v[3]),
                sizes.x(v[4]) + f64::from(v[5]),
                sizes.y(v[6]) + f64::from(v[7]),
            );
            let name = format!(
                "{} {}",
                english_name(k.vml).unwrap_or(k.name),
                id.saturating_sub(low)
            );
            let text = s
                .box_text()
                .map(|t| t.trim().to_string())
                .unwrap_or_default();
            let props = props_of_vml(s, k);
            let mirror = mirror_xml(sizes, id, &name, k, &text, b, font);
            // (In VML, `x:MoveWithCells` and `x:SizeWithCells` say that it
            // does not move or size with the cells.)
            let with = |flag: &str, attr: &str| {
                if s.client_value(flag).is_some() {
                    String::new()
                } else {
                    format!(" {attr}=\"1\"")
                }
            };
            let off = |flag: &str, attr: &str| match s.client_value(flag) {
                Some(v) if v.eq_ignore_ascii_case("false") => format!(" {attr}=\"0\""),
                _ => String::new(),
            };
            let macro_ = s
                .client_value("FmlaMacro")
                .map(|m| format!(" macro=\"{}\"", escape(m.as_str())))
                .unwrap_or_default();
            let settings = format!(
                "{}{}{}{} autoPict=\"0\"{macro_}",
                off("PrintObject", "print"),
                off("AutoFill", "autoFill"),
                off("AutoLine", "autoLine"),
                if s.client_value("Disabled").is_some() {
                    " disabled=\"1\""
                } else {
                    ""
                },
            );
            let anchor_attrs = format!(
                "{}{}",
                with("MoveWithCells", "moveWithCells"),
                with("SizeWithCells", "sizeWithCells")
            );
            made.push((id, name, b, props, mirror, settings, anchor_attrs));
        }
        for (id, name, b, props, mirror, settings, anchor_attrs) in made {
            let Some(form) = FormControlProperties::parse(props.as_bytes()) else {
                continue;
            };
            let part = ControlPart::Form(form, "xl/ctrlProps/ctrlProp1.xml".into());
            let (Ok(entry), Ok(mirror)) = (
                entry(sizes, id, &name, &settings, &anchor_attrs, b, part),
                mirror_anchor(&mirror),
            ) else {
                continue;
            };
            self.worksheet_drawing_mut()
                .kept_anchor_collection_mut()
                .push(mirror);
            self.sheet_controls_mut().list_mut().push(entry);
        }
    }

    fn add_form_control_in(
        &mut self,
        sizes: &Sizes,
        c: &NewFormControl,
        ui_font: &(String, f64),
        new_block: u32,
    ) -> Result<(u32, String), ControlError> {
        let k = KINDS
            .iter()
            .find(|k| k.key == c.kind)
            .ok_or(ControlError::Kind)?;
        let b = new_box(sizes, c.place.as_ref(), k.size);
        let before = (
            self.sheet_controls().clone(),
            self.vml_controls().to_vec(),
            self.worksheet_drawing().clone(),
        );
        // (The sheet's controls kept in VML alone are written as Excel 2010
        // saves them first, as Excel does when it saves the sheet.)
        self.complete_controls(sizes, ui_font);
        let made = self.put_form_control(sizes, c, k, b, new_block);
        if made.is_err() {
            self.put_back(before);
        }
        made
    }

    fn put_back(&mut self, before: (SheetControls, Vec<KeptVmlShape>, WorksheetDrawing)) {
        *self.sheet_controls_mut() = before.0;
        *self.vml_controls_mut() = before.1;
        self.set_worksheet_drawing(before.2);
    }

    fn put_form_control(
        &mut self,
        sizes: &Sizes,
        c: &NewFormControl,
        k: &Kind,
        b: Bx,
        new_block: u32,
    ) -> Result<(u32, String), ControlError> {
        let n = self.new_shape(new_block)?;
        // (The number and the name the edit gives, where the sheet has
        // neither.)
        let id = c
            .shape
            .filter(|i| (n.low + 1..n.low + 1024).contains(i) && !n.used.contains(i))
            .unwrap_or(n.id);
        let name = match &c.name {
            Some(name) => {
                if self.object_names_lower().contains(&name.to_lowercase()) {
                    return Err(ControlError::NameTaken);
                }
                name.clone()
            }
            None => format!("{} {}", k.name, id - n.low),
        };
        let text = c.text.clone().unwrap_or_else(|| name.clone());
        let style = vml_style(
            &format!("position:absolute;z-index:{};mso-wrap-style:tight", n.z),
            b,
        );
        let shape = vml(&vml_shape(k, id, &style, &vml_anchor(sizes, b), c, &text))?;
        let form =
            FormControlProperties::parse(props_xml(k, c).as_bytes()).ok_or(ControlError::Xml)?;
        let mirror = mirror_anchor(&mirror_xml(sizes, id, &name, k, &text, b, &c.font))?;
        let print = if k.key == "button" {
            " print=\"0\""
        } else {
            ""
        };
        // (As Excel 2021 puts them: a button, a label and a spin button sized
        // with the cells too.)
        let size_with = if matches!(k.key, "button" | "label" | "spinner") {
            " sizeWithCells=\"1\""
        } else {
            ""
        };
        let macro_ = c
            .macro_name
            .as_ref()
            .map(|m| format!(" macro=\"[0]!{}\"", escape(m.as_str())))
            .unwrap_or_default();
        let entry = entry(
            sizes,
            id,
            &name,
            &format!("{print} autoFill=\"0\" autoLine=\"0\" autoPict=\"0\"{macro_}"),
            &format!(" moveWithCells=\"1\"{size_with}"),
            b,
            ControlPart::Form(form, "xl/ctrlProps/ctrlProp1.xml".into()),
        )?;
        self.keep_control_shapetype();
        self.vml_controls_mut().push(shape);
        self.worksheet_drawing_mut()
            .kept_anchor_collection_mut()
            .push(mirror);
        self.sheet_controls_mut().list_mut().push(entry);
        Ok((id, name))
    }

    fn add_activex_in(
        &mut self,
        sizes: &Sizes,
        c: &NewActiveX,
        data: &ActiveXData<'_>,
        ui_font: &(String, f64),
        new_block: u32,
    ) -> Result<(u32, String), ControlError> {
        let before = (
            self.sheet_controls().clone(),
            self.vml_controls().to_vec(),
            self.worksheet_drawing().clone(),
        );
        self.complete_controls(sizes, ui_font);
        let made = self.put_activex(sizes, c, data, new_block);
        if made.is_err() {
            self.put_back(before);
        }
        made
    }

    fn put_activex(
        &mut self,
        sizes: &Sizes,
        c: &NewActiveX,
        data: &ActiveXData<'_>,
        new_block: u32,
    ) -> Result<(u32, String), ControlError> {
        let b = new_box(sizes, c.place.as_ref(), c.size);
        let n = self.new_shape(new_block)?;
        let taken = self.object_names_lower();
        let name = match &c.name {
            Some(name) => {
                if taken.contains(&name.to_lowercase()) {
                    return Err(ControlError::NameTaken);
                }
                name.clone()
            }
            None => (1..=u32::MAX)
                .map(|i| format!("{}{i}", c.forms))
                .find(|n| !taken.contains(&n.to_lowercase()))
                .unwrap_or_default(),
        };
        #[allow(clippy::cast_possible_truncation)]
        let himetric = |px: f64| (px * 2540.0 / 96.0).round() as i32;
        let bin =
            data(&name, (himetric(b.2 - b.0), himetric(b.3 - b.1))).ok_or(ControlError::Data)?;
        let ocx = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<ax:ocx ax:classid=\"{{{}}}\" ax:persistence=\"persistStreamInit\" r:id=\"rId1\" xmlns:ax=\"http://schemas.microsoft.com/office/2006/activeX\" xmlns:r=\"{REL_OFC_NS}\"/>",
            c.class_id
        );
        let part = KeptPart::new("xl/activeX/activeX1.xml", ACTIVEX_TYPE, ocx.into_bytes())
            .with_related(
                ACTIVEX_BINARY,
                "activeX1.bin",
                KeptPart::new("xl/activeX/activeX1.bin", ACTIVEX_BIN_TYPE, bin),
            );
        let id = n.id;
        // Its VML shape: named after it, its picture made by Excel
        // (`x:AutoPict`).
        let style = vml_style(&format!("position:absolute;z-index:{}", n.z), b);
        let shape = vml(&format!(
            "<v:shape id=\"{}\" o:spid=\"_x0000_s{id}\" type=\"#_x0000_t201\" style=\"{style}\" \
             stroked=\"f\" strokecolor=\"windowText [64]\" o:insetmode=\"auto\"><o:lock \
             v:ext=\"edit\" rotation=\"t\" text=\"t\"/><x:ClientData \
             ObjectType=\"Pict\"><x:SizeWithCells/><x:Anchor>{}</x:Anchor><x:CF>Pict</x:CF><x:\
             AutoPict/></x:ClientData></v:shape>",
            escape(name.as_str()),
            vml_anchor(sizes, b)
        ))?;
        let entry = entry(
            sizes,
            id,
            &name,
            " autoLine=\"0\" autoPict=\"0\"",
            " moveWithCells=\"1\"",
            b,
            ControlPart::ActiveX(ActiveXPart::made(part)),
        )?;
        self.keep_control_shapetype();
        self.vml_controls_mut().push(shape);
        self.sheet_controls_mut().list_mut().push(entry);
        Ok((id, name))
    }
}

impl Workbook {
    /// The block of shape numbers a VML drawing made for a sheet has: the one
    /// after those of the drawings of the workbook.
    fn new_vml_block(&self) -> u32 {
        self.sheet_collection_no_check()
            .iter()
            .filter(|ws| ws.has_legacy_drawing())
            .flat_map(Worksheet::vml_blocks)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// A form control put on the sheet `index` (whose columns and rows are
    /// `sizes`) as Excel puts one: its VML shape (and the sheet's VML drawing
    /// when it has none), and as Excel 2010 and later keep it, its entry of
    /// the sheet's `<controls>`, its properties and its hidden mirror in the
    /// drawing. The sheet's form controls kept in VML alone are written in
    /// full first ([`Worksheet::complete_controls`], their mirrors' text in
    /// `ui_font`). Returns the number of its shape and its name.
    ///
    /// # Errors
    ///
    /// When there is no such sheet or kind, the name is another object's, or
    /// the sheet's VML drawing has no more numbers: nothing is changed then.
    pub fn add_form_control(
        &mut self,
        index: usize,
        sizes: &Sizes,
        c: &NewFormControl,
        ui_font: &(String, f64),
    ) -> Result<(u32, String), ControlError> {
        let block = self.new_vml_block();
        self.sheet_mut(index)
            .map_err(|_| ControlError::NotFound)?
            .add_form_control_in(sizes, c, ui_font, block)
    }

    /// An `ActiveX` control put on the sheet `index` as Excel puts one: its
    /// part (`persistStreamInit`) and its data (`data` gives it from its
    /// name and its size in HIMETRIC), its entry of `<controls>` and its VML
    /// shape (`ObjectType="Pict"`, named after it). The sheet's form controls
    /// kept in VML alone are written in full first, as
    /// [`Workbook::add_form_control`] does. Returns the number of its shape
    /// and its name.
    ///
    /// # Errors
    ///
    /// When there is no such sheet, the name is another object's, its data
    /// cannot be made, or the sheet's VML drawing has no more numbers:
    /// nothing is changed then.
    pub fn add_activex_control(
        &mut self,
        index: usize,
        sizes: &Sizes,
        c: &NewActiveX,
        data: &ActiveXData<'_>,
        ui_font: &(String, f64),
    ) -> Result<(u32, String), ControlError> {
        let block = self.new_vml_block();
        self.sheet_mut(index)
            .map_err(|_| ControlError::NotFound)?
            .add_activex_in(sizes, c, data, ui_font, block)
    }
}
