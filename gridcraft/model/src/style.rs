//! Cell formats, as much as the engine reads of them: the number format and the protection.
//! Styles are interned in a [`StyleTable`]; cells hold a small [`StyleId`].

use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StyleId(pub u32);

impl StyleId {
    pub const DEFAULT: StyleId = StyleId(0);
}

/// A colour: explicit RGB, a theme slot with tint, or automatic. The engine reads no colour; it
/// is what a filter by colour ([`crate::FilterCriterion`]) names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Color {
    #[default]
    Auto,
    /// 0xRRGGBB
    Rgb(u32),
    /// Theme index and tint in thousandths (-1000..=1000).
    Theme(u8, i16),
}

impl Color {
    pub fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color::Rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }
    pub fn from_hex(s: &str) -> Option<Color> {
        let s = s.trim().trim_start_matches('#');
        let s = if s.len() == 8 { s.get(2..)? } else { s };
        if s.len() != 6 {
            return None;
        }
        u32::from_str_radix(s, 16).ok().map(Color::Rgb)
    }
}

/// Cell protection flags (Format Cells, Protection).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Protection {
    pub locked: bool,
    pub hidden: bool,
}

impl Default for Protection {
    fn default() -> Self {
        Protection {
            locked: true,
            hidden: false,
        }
    }
}

/// What a cell's format says to the engine.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    /// Number format code, e.g. `0.00`, `m/d/yyyy`, `General`.
    pub num_fmt: NumFmt,
    pub protection: Protection,
}

/// A number format code.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NumFmt(pub Arc<str>);

impl Default for NumFmt {
    fn default() -> Self {
        NumFmt(Arc::from("General"))
    }
}

impl NumFmt {
    pub fn new(s: &str) -> NumFmt {
        NumFmt(Arc::from(s))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Interned styles. Index 0 is always the default style.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleTable {
    styles: Vec<Arc<Style>>,
    index: HashMap<Arc<Style>, u32>,
}

impl Default for StyleTable {
    fn default() -> Self {
        let normal = Arc::new(Style::default());
        let mut index = HashMap::new();
        index.insert(normal.clone(), 0);
        StyleTable {
            styles: vec![normal],
            index,
        }
    }
}

impl StyleTable {
    pub fn get(&self, id: StyleId) -> &Style {
        self.styles
            .get(id.0 as usize)
            .or_else(|| self.styles.first())
            .map(|s| s.as_ref())
            .unwrap_or(&FALLBACK)
    }
    pub fn intern(&mut self, s: Style) -> StyleId {
        if let Some(&i) = self.index.get(&s) {
            return StyleId(i);
        }
        let a = Arc::new(s);
        let i = self.styles.len() as u32;
        self.styles.push(a.clone());
        self.index.insert(a, i);
        StyleId(i)
    }
    /// Returns the id of `id`'s style modified by `f`.
    pub fn derive(&mut self, id: StyleId, f: impl FnOnce(&mut Style)) -> StyleId {
        let mut s = self.get(id).clone();
        f(&mut s);
        self.intern(s)
    }
}

static FALLBACK: std::sync::LazyLock<Style> = std::sync::LazyLock::new(Style::default);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interning() {
        let mut t = StyleTable::default();
        let fixed = t.derive(StyleId::DEFAULT, |s| s.num_fmt = NumFmt::new("0.00"));
        let again = t.derive(StyleId::DEFAULT, |s| s.num_fmt = NumFmt::new("0.00"));
        assert_eq!(fixed, again);
        assert_ne!(fixed, StyleId::DEFAULT);
        assert_eq!(t.get(fixed).num_fmt.as_str(), "0.00");
        assert!(t.get(fixed).protection.locked);
        // An id the table does not hold reads as the default style.
        assert_eq!(t.get(StyleId(99)), t.get(StyleId::DEFAULT));
    }

    #[test]
    fn colors() {
        assert_eq!(Color::from_hex("#FF8000"), Some(Color::Rgb(0xFF8000)));
        assert_eq!(Color::from_hex("FFFF8000"), Some(Color::Rgb(0xFF8000)));
        assert_eq!(Color::from_hex("12"), None);
        assert_eq!(Color::rgb(255, 128, 0), Color::Rgb(0xFF8000));
    }
}
