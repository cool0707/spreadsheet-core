//! The persisted data of an `ActiveX` control of Microsoft Forms 2.0
//! (MS-OFORMS) as Excel keeps it in `xl/activeX/activeX<n>.bin` (the
//! control's CLSID, then its stream: `persistStream` or
//! `persistStreamInit`): read, changed and written again.
//!
//! A control's stream starts with its record: a mask of the properties it
//! has, a `DataBlock` (each property aligned to its size) and an
//! `ExtraDataBlock` (strings and the size, aligned to 4). What follows the
//! record (its pictures, its font) is kept as it is.
//!
//! The one reader of these streams: [`Stream::read`] for a stream that is
//! changed and written again (its record read whole, or not at all),
//! [`Stream::control`] and [`Stream::font`] for what a control shows
//! ([`crate::drawingml::controls::read_activex_stream`]).

use std::collections::HashMap;

/// A field of a `DataBlock`: (mask bit, name, size).
type Field = (u8, &'static str, usize);

const COMMAND_BUTTON: &[Field] = &[
    (0, "ForeColor", 4),
    (1, "BackColor", 4),
    (2, "VariousPropertyBits", 4),
    (3, "Caption", 4),
    (4, "PicturePosition", 4),
    (6, "MousePointer", 1),
    (7, "Picture", 2),
    (8, "Accelerator", 2),
    (10, "MouseIcon", 2),
];
const LABEL: &[Field] = &[
    (0, "ForeColor", 4),
    (1, "BackColor", 4),
    (2, "VariousPropertyBits", 4),
    (3, "Caption", 4),
    (4, "PicturePosition", 4),
    (6, "MousePointer", 1),
    (7, "BorderColor", 4),
    (8, "BorderStyle", 2),
    (9, "SpecialEffect", 2),
    (10, "Picture", 2),
    (11, "Accelerator", 2),
    (12, "MouseIcon", 2),
];
const MORPH_DATA: &[Field] = &[
    (0, "VariousPropertyBits", 4),
    (1, "BackColor", 4),
    (2, "ForeColor", 4),
    (3, "MaxLength", 4),
    (4, "BorderStyle", 1),
    (5, "ScrollBars", 1),
    (6, "DisplayStyle", 1),
    (7, "MousePointer", 1),
    (9, "PasswordChar", 2),
    (10, "ListWidth", 4),
    (11, "BoundColumn", 2),
    (12, "TextColumn", 2),
    (13, "ColumnCount", 2),
    (14, "ListRows", 2),
    (15, "cColumnInfo", 2),
    (16, "MatchEntry", 1),
    (17, "ListStyle", 1),
    (18, "ShowDropButtonWhen", 1),
    (20, "DropButtonStyle", 1),
    (21, "MultiSelect", 1),
    (22, "Value", 4),
    (23, "Caption", 4),
    (24, "PicturePosition", 4),
    (25, "BorderColor", 4),
    (26, "SpecialEffect", 4),
    (27, "MouseIcon", 2),
    (28, "Picture", 2),
    (29, "Accelerator", 2),
    (32, "GroupName", 4),
];
const SPIN_BUTTON: &[Field] = &[
    (0, "ForeColor", 4),
    (1, "BackColor", 4),
    (2, "VariousPropertyBits", 4),
    (5, "Min", 4),
    (6, "Max", 4),
    (7, "Position", 4),
    (8, "PrevEnabled", 4),
    (9, "NextEnabled", 4),
    (10, "SmallChange", 4),
    (11, "Orientation", 4),
];
const SCROLL_BAR: &[Field] = &[
    (0, "ForeColor", 4),
    (1, "BackColor", 4),
    (2, "VariousPropertyBits", 4),
    (4, "MousePointer", 1),
    (5, "Min", 4),
    (6, "Max", 4),
    (7, "Position", 4),
    (9, "PrevEnabled", 4),
    (10, "NextEnabled", 4),
    (11, "SmallChange", 4),
    (12, "LargeChange", 4),
    (13, "Orientation", 4),
];

/// The font of a control (what follows the record of a `CommandButton`,
/// `Label` or `MorphData`, after its pictures).
const TEXT_PROPS: &[Field] = &[
    (0, "FontName", 4),
    (1, "FontEffects", 4),
    (2, "FontHeight", 4),
    (4, "FontCharSet", 1),
    (5, "FontPitchAndFamily", 1),
    (6, "ParagraphAlign", 1),
    (7, "FontWeight", 2),
];

/// The size in the `ExtraDataBlock`.
const SIZE: &str = "#Size";

/// A class's record: its fields, a 64-bit mask, its `ExtraDataBlock`.
type Spec = (&'static [Field], bool, &'static [(u8, &'static str)]);

/// How a class's record is laid out: its fields, whether its mask has 64
/// bits, its `ExtraDataBlock` (mask bit, name: a string, or the size).
fn spec(class: &str) -> Option<Spec> {
    Some(match class {
        "CommandButton" => (COMMAND_BUTTON, false, &[(3, "Caption"), (5, SIZE)]),
        "Label" => (LABEL, false, &[(3, "Caption"), (5, SIZE)]),
        "MorphData" => (
            MORPH_DATA,
            true,
            &[(8, SIZE), (22, "Value"), (23, "Caption"), (32, "GroupName")],
        ),
        "SpinButton" => (SPIN_BUTTON, false, &[(3, SIZE)]),
        "ScrollBar" => (SCROLL_BAR, false, &[(3, SIZE)]),
        "TextProps" => (TEXT_PROPS, false, &[(0, "FontName")]),
        _ => return None,
    })
}

/// The `&'static` name of a class.
fn spec_class(class: &str) -> Option<&'static str> {
    [
        "CommandButton",
        "Label",
        "MorphData",
        "SpinButton",
        "ScrollBar",
        "TextProps",
    ]
    .into_iter()
    .find(|c| *c == class)
}

/// The Microsoft Forms name of a class (`MorphData` by its display style).
pub(crate) fn forms_type(class: &str, display: u8) -> &'static str {
    match (class, display) {
        ("MorphData", 1) => "TextBox",
        ("MorphData", 2) => "ListBox",
        ("MorphData", 3) => "ComboBox",
        ("MorphData", 4) => "CheckBox",
        ("MorphData", 5) => "OptionButton",
        ("MorphData", 6) => "ToggleButton",
        ("CommandButton", _) => "CommandButton",
        ("Label", _) => "Label",
        ("SpinButton", _) => "SpinButton",
        ("ScrollBar", _) => "ScrollBar",
        _ => "",
    }
}

/// The persisted data of a control: its record read, and what is around
/// it.
#[derive(Clone, Debug)]
pub(crate) struct Stream {
    class:   &'static str,
    /// The CLSID before the stream (of a `.bin` part), kept.
    head:    Vec<u8>,
    mask:    u64,
    values:  HashMap<&'static str, u32>,
    /// The strings of the `ExtraDataBlock` as they are stored.
    strings: HashMap<&'static str, Vec<u8>>,
    size:    Option<(i32, i32)>,
    /// What follows the record.
    rest:    Vec<u8>,
}

fn u16_at(d: &[u8], i: usize) -> Option<u16> {
    d.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], i: usize) -> Option<u32> {
    d.get(i..i + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// `n` made a multiple of `of` (up).
fn aligned(n: usize, of: usize) -> usize {
    n.div_ceil(of) * of
}

/// The data of a control (a `.bin` part) as its CLSID (16 bytes, when it
/// has it before the stream) and its stream.
pub(crate) fn split_clsid(data: &[u8]) -> (&[u8], &[u8]) {
    if data.len() > 16 && data[16..].starts_with(&[0, 2]) {
        data.split_at(16)
    } else {
        (&[], data)
    }
}

impl Stream {
    /// The data of a control of `class` (a `.bin` part with its CLSID, or
    /// the stream alone). `None` when its record is not read whole as the
    /// class lays it out.
    pub(crate) fn read(class: &str, data: &[u8]) -> Option<Stream> {
        // A control's data starts with its CLSID (16 bytes); a font
        // (`TextProps`) has none, and its bytes 16.. can look like a record's
        // start (an ANSI font: character set 0, then the pitch 2).
        let (head, d) = if class == "TextProps" {
            (&[][..], data)
        } else {
            split_clsid(data)
        };
        // Read whole, or not at all (a property the fields do not know).
        let (mut stream, whole) = Self::record(class, d)?;
        if !whole {
            return None;
        }
        stream.head = head.to_vec();
        Some(stream)
    }

    /// The stream of a control of `class` (without its CLSID), to read what
    /// the control shows: a record that goes on after the properties the
    /// class's fields know is read as far as they go. Not to be written
    /// again.
    pub(crate) fn control(class: &str, stream: &[u8]) -> Option<Stream> {
        if class == "TextProps" {
            return None;
        }
        Self::record(class, stream).map(|(stream, _)| stream)
    }

    /// The font of a control read by [`Stream::control`] (the `TextProps`
    /// after its pictures), read as far as its fields go.
    pub(crate) fn font(&self) -> Option<Stream> {
        if !matches!(self.class, "CommandButton" | "Label" | "MorphData") {
            return None;
        }
        let tail = self.rest.get(self.font_at()?..)?;
        Self::record("TextProps", tail).map(|(font, _)| font)
    }

    /// The record of `class` at the start of `d`, and whether it was read
    /// whole (it ends where its last property does). `None` when it is not
    /// a record, or its properties go past its end.
    #[allow(clippy::cast_possible_wrap)]
    fn record(class: &str, d: &[u8]) -> Option<(Stream, bool)> {
        let (fields, mask64, extra) = spec(class)?;
        let class = spec_class(class)?;
        if d.len() < 8 || d[0] != 0 || d[1] != 2 {
            return None;
        }
        let end = 4 + u16_at(d, 2)? as usize;
        let rest = d.get(end..)?;
        let mut mask = u64::from(u32_at(d, 4)?);
        let mut pos: usize = 8;
        if mask64 {
            mask |= u64::from(u32_at(d, 8)?) << 32;
            pos = 12;
        }
        let mut values = HashMap::new();
        for &(bit, name, size) in fields {
            if mask & (1 << bit) == 0 {
                continue;
            }
            pos = aligned(pos, size);
            let v = match size {
                1 => u32::from(*d.get(pos)?),
                2 => u32::from(u16_at(d, pos)?),
                _ => u32_at(d, pos)?,
            };
            values.insert(name, v);
            pos += size;
        }
        pos = aligned(pos, 4);
        let mut strings = HashMap::new();
        let mut size = None;
        for &(bit, name) in extra {
            if mask & (1 << bit) == 0 {
                continue;
            }
            if name == SIZE {
                size = u32_at(d, pos)
                    .zip(u32_at(d, pos + 4))
                    .map(|(w, h)| (w as i32, h as i32));
                pos += 8;
                continue;
            }
            let len = (values.get(name).copied().unwrap_or(0) & 0x7fff_ffff) as usize;
            strings.insert(name, d.get(pos..pos.checked_add(len)?)?.to_vec());
            pos = aligned(pos + len, 4);
        }
        if pos > end {
            return None;
        }
        Some((
            Stream {
                class,
                head: Vec::new(),
                mask,
                values,
                strings,
                size,
                rest: rest.to_vec(),
            },
            pos == end,
        ))
    }

    /// The data written again: the CLSID, the record, what followed it.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn write(&self) -> Vec<u8> {
        let (fields, mask64, extra) = spec(self.class).unwrap_or((&[], false, &[]));
        let mut r: Vec<u8> = vec![0, 2, 0, 0];
        r.extend((self.mask as u32).to_le_bytes());
        if mask64 {
            r.extend(((self.mask >> 32) as u32).to_le_bytes());
        }
        let pad = |r: &mut Vec<u8>, n: usize| {
            while !r.len().is_multiple_of(n) {
                r.push(0);
            }
        };
        for &(bit, name, size) in fields {
            if self.mask & (1 << bit) == 0 {
                continue;
            }
            pad(&mut r, size);
            let v = self.values.get(name).copied().unwrap_or(0);
            r.extend(&v.to_le_bytes()[..size]);
        }
        pad(&mut r, 4);
        for &(bit, name) in extra {
            if self.mask & (1 << bit) == 0 {
                continue;
            }
            if name == SIZE {
                let (w, h) = self.size.unwrap_or((0, 0));
                r.extend(w.to_le_bytes());
                r.extend(h.to_le_bytes());
                continue;
            }
            r.extend(self.strings.get(name).map_or(&[][..], Vec::as_slice));
            pad(&mut r, 4);
        }
        let cb = (r.len() - 4) as u16;
        r[2..4].copy_from_slice(&cb.to_le_bytes());
        let mut out = self.head.clone();
        out.extend(r);
        out.extend(&self.rest);
        out
    }

    /// The mask bit and the `&'static` name of a field.
    fn field(&self, name: &str) -> Option<(u8, &'static str)> {
        let (fields, _, extra) = spec(self.class)?;
        fields
            .iter()
            .map(|f| (f.0, f.1))
            .chain(extra.iter().copied())
            .find(|f| f.1 == name)
    }

    /// A number of the `DataBlock` (signed).
    #[allow(clippy::cast_possible_wrap)]
    pub(crate) fn number(&self, name: &str) -> Option<i64> {
        self.values.get(name).map(|v| i64::from(*v as i32))
    }

    /// A number of the `DataBlock` as it is stored (unsigned: a color, a
    /// set of bits).
    pub(crate) fn raw(&self, name: &str) -> Option<u32> {
        self.values.get(name).copied()
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn set_number(&mut self, name: &str, v: i64) {
        if let Some((bit, key)) = self.field(name) {
            self.mask |= 1 << bit;
            self.values.insert(key, v as i32 as u32);
        }
    }

    /// A string of the `ExtraDataBlock` (`Caption`, `Value`).
    pub(crate) fn string(&self, name: &str) -> Option<String> {
        let raw = self.strings.get(name)?;
        let packed = self.values.get(name).copied().unwrap_or(0);
        Some(if packed & 0x8000_0000 != 0 {
            raw.iter().map(|b| char::from(*b)).collect()
        } else {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        })
    }

    /// A string set: stored compressed (a byte a character) when it is
    /// ASCII, else as UTF-16.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn set_string(&mut self, name: &str, s: &str) {
        let Some((bit, key)) = self.field(name) else {
            return;
        };
        let (raw, flag): (Vec<u8>, u32) = if s.is_ascii() {
            (s.as_bytes().to_vec(), 0x8000_0000)
        } else {
            (s.encode_utf16().flat_map(u16::to_le_bytes).collect(), 0)
        };
        self.mask |= 1 << bit;
        self.values.insert(key, raw.len() as u32 | flag);
        self.strings.insert(key, raw);
    }

    /// The size set.
    pub(crate) fn set_size(&mut self, w: i32, h: i32) {
        if let Some((bit, _)) = self.field(SIZE) {
            self.mask |= 1 << bit;
            self.size = Some((w, h));
        }
    }
}

/// The mask bits of a class's pictures (`Picture`, `MouseIcon`): its
/// `StreamData` has them before its font.
fn picture_bits(class: &str) -> &'static [u8] {
    match class {
        "CommandButton" => &[7, 10],
        "Label" => &[10, 12],
        "MorphData" => &[27, 28],
        _ => &[],
    }
}

/// `VariousPropertyBits` (MS-OFORMS): 有効 (`Enabled`), 背景が不透明
/// (`BackStyle`), 折り返し (`WordWrap`), 自動サイズ (`AutoSize`).
pub(crate) const ENABLED: i64 = 1 << 1;
pub(crate) const BACK_STYLE: i64 = 1 << 3;
pub(crate) const WORD_WRAP: i64 = 1 << 23;
pub(crate) const AUTO_SIZE: i64 = 1 << 28;

/// `FontEffects` of a font (MS-OFORMS `TextProps`): 太字, 斜体, 下線,
/// 取り消し線.
pub(crate) const BOLD: i64 = 1;
pub(crate) const ITALIC: i64 = 2;
pub(crate) const UNDERLINE: i64 = 4;
pub(crate) const STRIKE: i64 = 8;

/// The `VariousPropertyBits` a class has when its record leaves them out
/// (MS-OFORMS).
fn default_bits(class: &str) -> i64 {
    match class {
        "Label" => 0x0080_001b,
        "MorphData" => 0x2c80_481b,
        _ => 0x1b,
    }
}

/// The colors (`OLE_COLOR`) a Microsoft Forms type has as Excel puts it on a
/// sheet: (`ForeColor`, `BackColor`). A text, list or combo box, a check box,
/// an option button and a label: the window's; the others: the button
/// face's.
pub(crate) fn default_colors(forms: &str) -> (u32, u32) {
    match forms {
        "TextBox" | "ListBox" | "ComboBox" | "CheckBox" | "OptionButton" | "Label" => {
            (0x8000_0008, 0x8000_0005)
        }
        _ => (0x8000_0012, 0x8000_000F),
    }
}

/// An `OLE_COLOR` of `#RRGGBB` (`0x00BBGGRR`).
pub(crate) fn ole_of(hex: &str) -> Option<u32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v & 0xff) << 16) | (v & 0xff00) | ((v >> 16) & 0xff))
}

/// A font (`TextProps`) as a control stores it: its face, height (twips),
/// character set and pitch.
pub type StoredFont<'a> = (&'a str, i64, i64, i64);

impl Stream {
    /// Where the font starts in what follows the record (after its
    /// pictures).
    fn font_at(&self) -> Option<usize> {
        let mut pos = 0usize;
        for bit in picture_bits(self.class) {
            if self.mask & (1 << bit) == 0 {
                continue;
            }
            let size = u32_at(&self.rest, pos + 20)? as usize;
            pos = pos.checked_add(24 + size)?;
            if pos > self.rest.len() {
                return None;
            }
        }
        Some(pos)
    }

    /// The font changed by `f` (`fresh` when it has none, as the VBA editor
    /// stores one). False for a class without a font or one whose font is
    /// not read.
    pub(crate) fn change_font(
        &mut self,
        fresh: StoredFont<'_>,
        f: impl FnOnce(&mut Stream),
    ) -> bool {
        if !matches!(self.class, "CommandButton" | "Label" | "MorphData") {
            return false;
        }
        let Some(at) = self.font_at() else {
            return false;
        };
        let tail = &self.rest[at..];
        let (mut font, after) = if tail.is_empty() {
            let mut font = Stream {
                class:   "TextProps",
                head:    Vec::new(),
                mask:    0,
                values:  HashMap::new(),
                strings: HashMap::new(),
                size:    None,
                rest:    Vec::new(),
            };
            let (name, height, charset, pitch) = fresh;
            font.set_string("FontName", name);
            font.set_number("FontHeight", height);
            font.set_number("FontCharSet", charset);
            font.set_number("FontPitchAndFamily", pitch);
            (font, Vec::new())
        } else {
            let Some(mut font) = Stream::read("TextProps", tail) else {
                return false;
            };
            let after = std::mem::take(&mut font.rest);
            (font, after)
        };
        f(&mut font);
        let mut rest = self.rest[..at].to_vec();
        rest.extend(font.write());
        rest.extend(after);
        self.rest = rest;
        true
    }

    /// `VariousPropertyBits` (the class's default when the record leaves
    /// them out).
    pub(crate) fn bits(&self) -> i64 {
        self.number("VariousPropertyBits")
            .map_or_else(|| default_bits(self.class), |b| b & 0xffff_ffff)
    }

    /// A bit of `VariousPropertyBits` set or cleared.
    pub(crate) fn set_bit(&mut self, bit: i64, on: bool) {
        let b = self.bits();
        self.set_number("VariousPropertyBits", if on { b | bit } else { b & !bit });
    }

    /// A number stored as it is (unsigned: a color).
    #[allow(clippy::cast_possible_wrap)]
    pub(crate) fn set_raw(&mut self, name: &str, v: u32) {
        self.set_number(name, i64::from(v as i32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `CommandButton`: `ForeColor`, a caption "OK" and a size, then
    /// `extra` in its record and `after` behind it.
    #[allow(clippy::cast_possible_truncation)]
    fn button(extra: &[u8], after: &[u8]) -> Vec<u8> {
        let mut block = Vec::new();
        block.extend(0x8000_0012u32.to_le_bytes());
        block.extend(0x8000_0002u32.to_le_bytes());
        block.extend(b"OK\0\0");
        block.extend(2000i32.to_le_bytes());
        block.extend(600i32.to_le_bytes());
        block.extend(extra);
        let mut out = vec![0, 2];
        out.extend(((4 + block.len()) as u16).to_le_bytes());
        out.extend(0b10_1001u32.to_le_bytes());
        out.extend(block);
        out.extend(after);
        out
    }

    #[test]
    fn whole_records_and_records_that_go_on() {
        // A font without a name: its height (180) alone.
        let font = [0, 2, 8, 0, 4, 0, 0, 0, 180, 0, 0, 0];
        let data = button(&[], &font);
        let s = Stream::read("CommandButton", &data).unwrap();
        assert_eq!(s.string("Caption").as_deref(), Some("OK"));
        assert_eq!(s.raw("ForeColor"), Some(0x8000_0012));
        assert_eq!(s.size, Some((2000, 600)));
        assert_eq!(s.write(), data);
        // With its CLSID before it.
        let mut part = vec![7; 16];
        part.extend(&data);
        assert_eq!(split_clsid(&part).1, data);
        assert_eq!(split_clsid(&data).1, data);
        assert_eq!(Stream::read("CommandButton", &part).unwrap().write(), part);
        // To show it: the same, and its font.
        let shown = Stream::control("CommandButton", &data).unwrap();
        assert_eq!(shown.string("Caption").as_deref(), Some("OK"));
        assert_eq!(shown.font().unwrap().number("FontHeight"), Some(180));
        assert!(Stream::control("TextProps", &font).is_none());

        // A record with more than the fields know is not changed, but shown.
        let longer = button(&[1, 2, 3, 4], &font);
        assert!(Stream::read("CommandButton", &longer).is_none());
        let shown = Stream::control("CommandButton", &longer).unwrap();
        assert_eq!(shown.string("Caption").as_deref(), Some("OK"));
        assert_eq!(shown.font().unwrap().number("FontHeight"), Some(180));

        // A record that ends before its properties, or after the data: none.
        let mut short = data.clone();
        short[2] -= 4;
        assert!(Stream::control("CommandButton", &short).is_none());
        let mut long = button(&[], &[]);
        long[2] += 3;
        assert!(Stream::read("CommandButton", &long).is_none());
        assert!(Stream::control("CommandButton", &long).is_none());
        assert!(
            Stream::control("SpinButton", &[0, 2, 4, 0, 0, 0, 0, 0])
                .unwrap()
                .font()
                .is_none()
        );
    }
}
