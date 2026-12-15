//! The sizes Excel gives the columns and rows of a sheet from the default
//! font of the workbook (the font of its Normal style): the width of a digit
//! of the font, which the widths of columns are counted in, the padding of a
//! cell, and the height of a row of the font.
//!
//! A column's width is held three ways:
//! - in the file (`<col width>`, [`Column::width`]): digits with the padding of
//!   the cell, in 256ths;
//! - as Excel's 列の幅 dialog and VBA's `ColumnWidth` show it: the digits
//!   without the padding, to 2 decimals ([`FontMetrics::column_width`]);
//! - in pixels at 100% ([`FontMetrics::width_px`]).
//!
//! The conversions are Excel's: checked on Excel 2021 with 25 fonts at 8
//! sizes, the digits 4 to 21 pixels wide. The widths of the digits and the
//! heights of the rows ([`FontMetrics::of`]) are those Excel 2021 (Japanese,
//! 96 dpi) shows, measured at 21 sizes from 6 to 72 points: they do not grow
//! with the size in proportion, and fonts of the same size differ. Between
//! the sizes measured they are interpolated, outside them scaled.
//!
//! The font a workbook shows is not always the name its Normal style has:
//! see [`ShownFonts`].
//!
//! [`Column::width`]: crate::structs::Column::width

/// The sizes of the cells that come from a font: the width of its digits and
/// the height of a row of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    /// The width of the widest digit in pixels at 100% (游ゴシック 11: 8,
    /// Calibri 11: 7).
    pub digit_width: f64,
    /// The height of a row of the font in points (游ゴシック 11: 18.75,
    /// Calibri 11: 15).
    pub row_height:  f64,
}

/// The sizes (points) the fonts were measured at.
const SIZES: [f64; 21] = [
    6.0, 7.0, 8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 24.0,
    26.0, 28.0, 36.0, 48.0, 72.0,
];

/// The fonts measured on Excel 2021: their names (fonts that measured the
/// same share a row), the width of a digit (pixels) and the height of a row
/// (pixels: points / 0.75) at each of [`SIZES`]. Aptos, 等线 and 新細明體
/// are not here: they were not on the PC measured on.
#[rustfmt::skip]
const FONTS: &[(&[&str], [u8; 21], [u8; 21])] = &[
    (
        &["游ゴシック", "Yu Gothic"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 11, 11, 12, 13, 15, 16, 18, 19, 21, 27, 36, 53],
        [13, 15, 17, 21, 22, 23, 25, 26, 27, 32, 33, 34, 40, 44, 47, 53, 57, 59, 78, 102, 154],
    ),
    (
        &["游明朝", "Yu Mincho"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 10, 11, 11, 13, 15, 16, 17, 19, 20, 26, 35, 52],
        [13, 15, 17, 21, 22, 23, 24, 26, 27, 32, 33, 34, 40, 44, 46, 52, 56, 61, 77, 104, 155],
    ),
    (
        &["游ゴシック Light", "Yu Gothic Light"],
        [4, 5, 6, 6, 7, 8, 8, 9, 9, 10, 11, 11, 13, 14, 16, 17, 19, 20, 26, 34, 51],
        [13, 15, 17, 21, 22, 23, 24, 26, 27, 32, 33, 34, 40, 44, 47, 53, 56, 61, 77, 102, 154],
    ),
    (
        &["游ゴシック Medium", "Yu Gothic Medium"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 11, 11, 12, 13, 15, 16, 18, 19, 21, 27, 36, 53],
        [13, 15, 17, 21, 22, 23, 24, 26, 27, 32, 33, 34, 40, 44, 47, 53, 56, 61, 77, 102, 154],
    ),
    (
        &["ＭＳ Ｐゴシック", "ＭＳ ゴシック", "ＭＳ 明朝", "ＭＳ Ｐ明朝", "MS PGothic", "MS Gothic", "MS Mincho", "MS PMincho", "HGｺﾞｼｯｸM", "HGGothicM"],
        [4, 5, 6, 6, 7, 7, 8, 8, 9, 10, 10, 11, 12, 14, 15, 16, 18, 19, 24, 32, 48],
        [12, 13, 14, 15, 16, 17, 18, 19, 20, 23, 24, 25, 28, 32, 34, 38, 41, 43, 56, 74, 111],
    ),
    (
        &["メイリオ", "Meiryo"],
        [5, 6, 7, 7, 8, 9, 9, 10, 11, 12, 12, 13, 15, 17, 18, 20, 22, 23, 30, 40, 60],
        [13, 16, 19, 20, 22, 23, 25, 26, 27, 30, 32, 33, 38, 44, 47, 51, 55, 58, 76, 101, 151],
    ),
    (
        &["Meiryo UI"],
        [5, 6, 7, 7, 8, 9, 9, 10, 11, 12, 12, 13, 15, 17, 18, 20, 22, 23, 30, 40, 60],
        [11, 14, 16, 16, 19, 20, 21, 22, 24, 26, 27, 28, 32, 38, 40, 44, 47, 50, 65, 86, 129],
    ),
    (
        &["BIZ UDPゴシック", "BIZ UDPGothic"],
        [6, 7, 8, 9, 10, 11, 11, 12, 13, 14, 15, 16, 18, 21, 22, 24, 27, 28, 36, 49, 73],
        [12, 13, 15, 16, 16, 17, 18, 19, 20, 22, 23, 25, 28, 31, 33, 37, 40, 42, 55, 73, 109],
    ),
    (
        &["BIZ UDゴシック", "BIZ UDGothic", "BIZ UD明朝 Medium", "BIZ UDMincho Medium"],
        [4, 5, 6, 6, 7, 7, 8, 8, 9, 10, 10, 11, 12, 14, 15, 16, 18, 19, 24, 32, 48],
        [12, 13, 15, 16, 16, 17, 18, 19, 20, 22, 23, 25, 28, 31, 33, 37, 40, 42, 55, 73, 109],
    ),
    (
        &["BIZ UDP明朝 Medium", "BIZ UDPMincho Medium"],
        [5, 6, 7, 8, 9, 10, 10, 11, 12, 13, 14, 14, 16, 18, 20, 22, 24, 25, 33, 44, 65],
        [12, 13, 15, 16, 16, 17, 18, 19, 20, 22, 23, 25, 28, 31, 33, 37, 40, 42, 55, 73, 109],
    ),
    (
        &["HGPｺﾞｼｯｸM", "HGPGothicM"],
        [5, 5, 6, 7, 8, 8, 9, 9, 10, 11, 12, 12, 14, 16, 17, 19, 20, 22, 28, 37, 56],
        [12, 13, 14, 15, 16, 17, 18, 19, 20, 23, 24, 25, 28, 32, 34, 38, 41, 43, 56, 74, 111],
    ),
    (
        &["HG丸ｺﾞｼｯｸM-PRO", "HGMaruGothicMPRO"],
        [6, 7, 8, 9, 10, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 26, 27, 36, 48, 71],
        [12, 13, 14, 15, 16, 17, 18, 19, 20, 23, 24, 25, 28, 32, 34, 38, 41, 43, 56, 74, 111],
    ),
    (
        &["맑은 고딕", "Malgun Gothic"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 10, 11, 12, 13, 15, 16, 18, 19, 20, 26, 35, 53],
        [13, 13, 15, 16, 18, 21, 22, 23, 26, 27, 32, 35, 35, 42, 45, 51, 52, 55, 72, 93, 137],
    ),
    (
        &["Yu Gothic UI", "Segoe UI"],
        [4, 5, 6, 6, 7, 8, 8, 9, 9, 10, 11, 11, 13, 15, 16, 17, 19, 20, 26, 35, 52],
        [13, 14, 14, 16, 19, 21, 22, 23, 25, 27, 32, 34, 35, 41, 44, 50, 51, 54, 70, 92, 136],
    ),
    (
        &["Calibri"],
        [4, 5, 6, 6, 7, 7, 7, 8, 9, 10, 10, 11, 12, 14, 15, 16, 18, 19, 24, 32, 49],
        [11, 12, 15, 16, 17, 19, 20, 21, 23, 25, 26, 28, 31, 35, 38, 42, 45, 48, 62, 82, 123],
    ),
    (
        &["Calibri Light"],
        [4, 5, 6, 6, 7, 7, 8, 8, 9, 10, 10, 11, 12, 14, 15, 16, 18, 19, 24, 32, 49],
        [11, 12, 15, 16, 17, 19, 20, 21, 23, 25, 26, 28, 31, 35, 38, 42, 45, 48, 62, 82, 123],
    ),
    (
        &["Cambria"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 11, 11, 12, 13, 15, 16, 18, 19, 20, 27, 35, 53],
        [11, 12, 14, 16, 17, 18, 19, 21, 22, 24, 25, 27, 30, 34, 36, 40, 44, 46, 60, 79, 118],
    ),
    (
        &["Arial"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 11, 11, 12, 13, 15, 16, 18, 19, 21, 27, 36, 53],
        [11, 13, 15, 16, 17, 18, 19, 20, 22, 24, 25, 27, 31, 34, 36, 40, 44, 46, 59, 79, 120],
    ),
    (
        &["Tahoma"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 10, 11, 11, 13, 15, 16, 17, 19, 20, 26, 35, 52],
        [11, 12, 14, 15, 17, 18, 19, 20, 22, 24, 25, 26, 30, 34, 36, 40, 43, 46, 59, 78, 117],
    ),
    (
        &["Verdana"],
        [5, 7, 7, 8, 8, 9, 10, 10, 11, 12, 13, 13, 15, 17, 18, 20, 22, 24, 31, 41, 61],
        [11, 14, 14, 15, 17, 18, 19, 20, 21, 24, 27, 26, 30, 33, 36, 39, 43, 47, 61, 80, 117],
    ),
    (
        &["Times New Roman"],
        [4, 5, 6, 6, 6, 7, 7, 8, 9, 9, 10, 11, 12, 14, 14, 16, 18, 19, 24, 32, 48],
        [11, 14, 15, 16, 17, 18, 20, 21, 22, 25, 26, 27, 31, 35, 37, 41, 44, 47, 61, 82, 122],
    ),
    (
        &["Consolas"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 10, 11, 12, 13, 15, 16, 18, 19, 20, 26, 35, 53],
        [11, 12, 15, 16, 17, 19, 20, 21, 22, 25, 26, 27, 31, 35, 37, 41, 45, 47, 61, 81, 121],
    ),
    (
        &["Century"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 11, 11, 12, 13, 15, 16, 18, 19, 21, 27, 36, 53],
        [16, 17, 17, 18, 17, 18, 19, 21, 22, 24, 25, 27, 30, 34, 36, 40, 44, 46, 59, 79, 118],
    ),
    (
        &["Century Gothic"],
        [4, 5, 6, 7, 7, 8, 8, 9, 9, 11, 11, 12, 13, 15, 16, 18, 19, 21, 27, 35, 53],
        [15, 15, 18, 19, 18, 21, 22, 23, 22, 24, 25, 26, 32, 35, 38, 41, 44, 46, 61, 82, 119],
    ),
    (
        &["Georgia"],
        [5, 6, 8, 8, 9, 9, 9, 10, 10, 12, 12, 13, 15, 17, 18, 20, 21, 23, 29, 39, 59],
        [11, 13, 15, 16, 17, 18, 19, 20, 22, 24, 26, 27, 31, 34, 36, 40, 44, 46, 60, 79, 118],
    ),
];

/// The row of [`FONTS`] for a font not measured: Excel shows a font it does
/// not have as Arial when the name is ASCII, else as ＭＳ Ｐゴシック.
fn fallback(name: &str) -> usize {
    let like = if name.is_ascii() {
        "Arial"
    } else {
        "ＭＳ Ｐゴシック"
    };
    FONTS
        .iter()
        .position(|(names, ..)| names.contains(&like))
        .unwrap_or(0)
}

impl FontMetrics {
    /// Calibri 11, Excel's Normal font in English (2007 to 2021).
    pub const CALIBRI_11: Self = Self {
        digit_width: 7.0,
        row_height:  15.0,
    };
    /// 游ゴシック 11, Excel's Normal font in Japanese.
    pub const YU_GOTHIC_11: Self = Self {
        digit_width: 8.0,
        row_height:  18.75,
    };

    /// The sizes of the font `name` at `size` points, as Excel 2021 shows
    /// them. A font not measured is taken as Excel shows a font it does not
    /// have (as Arial when its name is ASCII, else as ＭＳ Ｐゴシック): a font
    /// installed but not measured may differ.
    #[must_use]
    pub fn of(name: &str, size: f64) -> Self {
        let size = if size > 0.0 { size } else { 11.0 };
        let row = FONTS
            .iter()
            .position(|(names, ..)| {
                names
                    .iter()
                    .any(|n| *n == name || (n.is_ascii() && n.eq_ignore_ascii_case(name)))
            })
            .unwrap_or_else(|| fallback(name));
        let (_, digits, rows) = &FONTS[row];
        let (digit, px) = at_size(digits, rows, size);
        Self {
            digit_width: digit.round().max(1.0),
            row_height:  px.round().max(1.0) * 0.75,
        }
    }

    /// The padding of a cell in pixels, which the width of a column has in
    /// the file: 5 for a digit 7 or 8 pixels wide.
    #[must_use]
    pub fn padding(&self) -> f64 {
        2.0 * (self.digit_width / 4.0).ceil() + 1.0
    }

    /// The pixels of a column `width` wide as the file has it (digits with
    /// the padding): the digits, rounded.
    #[must_use]
    pub fn width_px(&self, width: f64) -> f64 {
        if width <= 0.0 {
            0.0
        } else {
            (width * self.digit_width + 0.5).trunc()
        }
    }

    /// The pixels of a column `chars` wide as Excel's 列の幅 shows it
    /// (`ColumnWidth`): the digits, rounded, and the padding (a column under
    /// a character is narrowed with its padding).
    #[must_use]
    pub fn column_width_px(&self, chars: f64) -> f64 {
        let (d, pad) = (self.digit_width, self.padding());
        if chars <= 0.0 {
            0.0
        } else if chars < 1.0 {
            (chars * (d + pad) + 0.5).trunc()
        } else {
            (chars * d + 0.5).trunc() + pad
        }
    }

    /// The width as Excel's 列の幅 shows it (`ColumnWidth`, to 2 decimals) of
    /// a column `px` pixels wide.
    #[must_use]
    pub fn column_width_of_px(&self, px: f64) -> f64 {
        let (d, pad) = (self.digit_width, self.padding());
        let chars = if px < d + pad {
            px / (d + pad)
        } else {
            (px - pad) / d
        };
        ((chars * 100.0 + 0.5).trunc() / 100.0).max(0.0)
    }

    /// The width as Excel's 列の幅 shows it (`ColumnWidth`) of a column
    /// `width` wide as the file has it.
    #[must_use]
    pub fn column_width(&self, width: f64) -> f64 {
        self.column_width_of_px(self.width_px(width))
    }

    /// The width a file gives a column `chars` wide as Excel's 列の幅 has it
    /// (`ColumnWidth`): its pixels in digits, in 256ths.
    #[must_use]
    pub fn file_width(&self, chars: f64) -> f64 {
        if chars <= 0.0 {
            return 0.0;
        }
        (self.column_width_px(chars) / self.digit_width * 256.0).trunc() / 256.0
    }

    /// The pixels of a column of a sheet that gives none (no
    /// `defaultColWidth`), `base` digits wide (`baseColWidth`; 0: 8), as
    /// ECMA-376 works it out: the digits and the padding, up to a multiple of 8
    /// (64 with Calibri 11, 72 with 游ゴシック 11).
    #[must_use]
    pub fn default_width_px(&self, base: u32) -> f64 {
        let base = if base == 0 { 8.0 } else { f64::from(base) };
        ((base * self.digit_width + self.padding()) / 8.0).ceil() * 8.0
    }

    /// The pixels of a row `pt` points high (at 96 dots an inch).
    #[must_use]
    pub fn height_px(pt: f64) -> f64 {
        (pt * 96.0 / 72.0).round()
    }
}

/// The width of a digit and the height of a row (pixels) of a row of
/// [`FONTS`] at `size` points: between two sizes measured, on the line
/// between them; under or over all of them, in proportion to the nearest.
fn at_size(digits: &[u8; 21], rows: &[u8; 21], size: f64) -> (f64, f64) {
    let at = |i: usize| (f64::from(digits[i]), f64::from(rows[i]));
    let last = SIZES.len() - 1;
    let scaled = |i: usize| {
        let (d, r) = at(i);
        let k = size / SIZES[i];
        (d * k, r * k)
    };
    if size <= SIZES[0] {
        return scaled(0);
    }
    if size >= SIZES[last] {
        return scaled(last);
    }
    // (A size measured: the end of the line, t = 1.)
    let i = SIZES.iter().position(|&s| s >= size).unwrap_or(last);
    let ((d0, r0), (d1, r1)) = (at(i - 1), at(i));
    let t = (size - SIZES[i - 1]) / (SIZES[i] - SIZES[i - 1]);
    (d0 + (d1 - d0) * t, r0 + (r1 - r0) * t)
}

/// The fonts a workbook shows, which the sizes of its cells come from.
///
/// A font of the theme (`<scheme val="minor"/>`, the body font 本文, or
/// `major`, the headings font 見出し) is not the name the font has in the
/// file: Excel shows the theme's font for the script of its language (in
/// Japanese, the `Jpan` font of the theme; the `ea` and `latin` fonts are not
/// used), and the name when the theme has none. A workbook whose `workbookPr`
/// has `defaultThemeVersion="166925"` (Office 2013-2022) or `124226`
/// (Office 2007-2010) is shown with the fonts of that built-in theme, whatever
/// its theme part says. (Checked on Excel 2021 in Japanese; the other
/// languages are worked out the same way, not checked.) Workbooks Excel
/// saved have the name of the font shown; others may not: a workbook of
/// openpyxl (Calibri, with the theme of Office 2007) is shown in ＭＳ
/// Ｐゴシック by Japanese Excel.
#[derive(Clone, Debug, PartialEq)]
pub struct ShownFonts {
    /// The body font and the headings font of the theme, as shown.
    minor:  Option<String>,
    major:  Option<String>,
    /// The font of the Normal style as shown: its name and size.
    normal: (String, f64),
    /// Its sizes, when given (`From<FontMetrics>`) rather than worked out of
    /// its name.
    given:  Option<FontMetrics>,
}

impl From<FontMetrics> for ShownFonts {
    /// Fonts shown as they are named (no theme), the Normal style's of the
    /// sizes `normal` (its name not known: a cell without a font of its own
    /// is as high as `normal` says).
    fn from(normal: FontMetrics) -> Self {
        Self {
            minor:  None,
            major:  None,
            normal: (String::new(), 11.0),
            given:  Some(normal),
        }
    }
}

/// The script of the theme's fonts Excel in the language `lang` (`ja-JP`...)
/// shows: none for the Latin font.
fn script_of(lang: &str) -> Option<&'static str> {
    let lang = lang.to_ascii_lowercase();
    if lang.starts_with("ja") {
        Some("Jpan")
    } else if lang.starts_with("ko") {
        Some("Hang")
    } else if ["zh-tw", "zh-hk", "zh-mo", "zh-hant"]
        .iter()
        .any(|p| lang.starts_with(p))
    {
        Some("Hant")
    } else if lang.starts_with("zh") {
        Some("Hans")
    } else {
        None
    }
}

/// The font of a built-in theme Excel shows a workbook with for its
/// `defaultThemeVersion`: the headings font (`major`) or the body font, for
/// `script` (none: Latin).
fn built_in(version: &str, script: Option<&str>, major: bool) -> Option<&'static str> {
    let pick = |m: &'static str, b: &'static str| Some(if major { m } else { b });
    match (version, script) {
        ("166925", Some("Jpan")) => pick("游ゴシック Light", "游ゴシック"),
        ("166925", Some("Hans")) => pick("等线 Light", "等线"),
        ("166925", None) => pick("Calibri Light", "Calibri"),
        ("124226", Some("Jpan")) => Some("ＭＳ Ｐゴシック"),
        ("124226", Some("Hans")) => Some("宋体"),
        ("124226", None) => pick("Cambria", "Calibri"),
        ("166925" | "124226", Some("Hang")) => Some("맑은 고딕"),
        ("166925" | "124226", Some("Hant")) => Some("新細明體"),
        _ => None,
    }
}

impl ShownFonts {
    /// The fonts of a workbook shown by Excel in the language `lang`: of its
    /// theme's font scheme `fonts`, its `defaultThemeVersion` `version`, and
    /// the font of its Normal style (`name`, `scheme`, `size`).
    #[must_use]
    pub fn new(
        fonts: &crate::structs::drawing::FontScheme,
        version: Option<&str>,
        normal: (&str, &str, f64),
        lang: &str,
    ) -> Self {
        let script = script_of(lang);
        let theme = |major: bool| -> Option<String> {
            if let Some(name) = version.and_then(|v| built_in(v, script, major)) {
                return Some(name.to_string());
            }
            let set = if major {
                fonts.major_font()
            } else {
                fonts.minor_font()
            };
            let name = match script {
                Some(s) => set
                    .supplemental_font_list()
                    .iter()
                    .find(|f| f.script() == s)
                    .map(|f| f.typeface().to_string()),
                None => Some(set.latin_font().typeface().to_string()),
            };
            name.filter(|n| !n.is_empty())
        };
        let mut shown = Self {
            minor:  theme(false),
            major:  theme(true),
            normal: (String::new(), normal.2),
            given:  None,
        };
        shown.normal.0 = shown.name(normal.0, normal.1).to_string();
        shown
    }

    /// Fonts shown as they are named (no theme): the Normal style's font
    /// `name` at `size`.
    #[must_use]
    pub fn plain(name: &str, size: f64) -> Self {
        Self {
            minor:  None,
            major:  None,
            normal: (name.to_string(), size),
            given:  None,
        }
    }

    /// The name of the font shown for a font named `name` of the theme's
    /// `scheme` (`minor`, `major`, or none).
    #[must_use]
    pub fn name<'a>(&'a self, name: &'a str, scheme: &str) -> &'a str {
        match scheme {
            "minor" => self.minor.as_deref().unwrap_or(name),
            "major" => self.major.as_deref().unwrap_or(name),
            _ => name,
        }
    }

    /// The font of the Normal style as shown: its name and size.
    #[must_use]
    pub fn normal_font(&self) -> (&str, f64) {
        (&self.normal.0, self.normal.1)
    }

    /// The sizes of the Normal style's font: those of the columns and of the
    /// rows of the default height.
    #[must_use]
    pub fn normal(&self) -> FontMetrics {
        self.given
            .unwrap_or_else(|| FontMetrics::of(&self.normal.0, self.normal.1))
    }

    /// The sizes of the font `font` of a cell or a row (its name shown, its
    /// size; the Normal style's for what it does not give).
    #[must_use]
    pub fn of(&self, font: &crate::structs::Font) -> FontMetrics {
        let name = if font.name().is_empty() {
            &self.normal.0
        } else {
            self.name(font.name(), font.scheme())
        };
        let size = if font.size() > 0.0 {
            font.size()
        } else {
            self.normal.1
        };
        FontMetrics::of(name, size)
    }
}

/// The height of a line of a shape's text (`DrawingML`) per point of its
/// size, as Excel 2021 sizes a shape to its text: the fonts measured, and
/// whether they have Japanese characters. Not the height of a row of cells
/// (游ゴシック: 1.69 in a shape, 1.70 a row; Calibri 1.23 and 1.36).
#[rustfmt::skip]
const SHAPE_LINES: &[(&[&str], f64, bool)] = &[
    (&["游ゴシック", "Yu Gothic", "游ゴシック Light", "Yu Gothic Light", "游ゴシック Medium",
       "Yu Gothic Medium", "游明朝", "Yu Mincho"], 1.6911, true),
    (&["ＭＳ ゴシック", "MS Gothic", "ＭＳ Ｐゴシック", "MS PGothic", "ＭＳ 明朝", "MS Mincho",
       "ＭＳ Ｐ明朝", "MS PMincho", "BIZ UDゴシック", "BIZ UDGothic", "BIZ UDPゴシック",
       "BIZ UDPGothic", "BIZ UD明朝", "BIZ UDMincho", "BIZ UDP明朝", "BIZ UDPMincho"], 1.3147, true),
    (&["メイリオ", "Meiryo"], 1.9755, true),
    (&["Meiryo UI"], 1.6689, true),
    (&["Calibri"], 1.2344, false),
    (&["Arial"], 1.1676, false),
    (&["Times New Roman"], 1.1627, false),
    (&["Century"], 1.2155, false),
    (&["Segoe UI"], 1.3447, false),
    (&["Verdana"], 1.2289, false),
    (&["Tahoma"], 1.2205, false),
    (&["Cambria"], 1.1857, false),
    (&["Consolas"], 1.1842, false),
    (&["Courier New"], 1.1456, false),
];

/// The height in points of a line of a shape's text at `size` points:
/// `latin` the font of its Latin characters (a:latin), `ea` of its East
/// Asian ones (a:ea), `wide` whether the line has East Asian characters.
/// As Excel 2021 lays it out (measured on shapes sized to their text): a line
/// of Japanese characters is as tall as the East Asian font's lines, or
/// 游ゴシック's when neither font has them (Calibri with 游ゴシック, Excel's
/// defaults: 11pt, 13.58 a Latin line, 18.6 a Japanese one). A font not
/// measured is taken as Calibri when its name is ASCII, else as ＭＳ ゴシック
/// (the fonts Excel shows for fonts it does not have).
#[must_use]
pub fn shape_line_height(latin: &str, ea: &str, wide: bool, size: f64) -> f64 {
    let size = if size > 0.0 { size } else { 11.0 };
    let find = |name: &str| {
        let name = name.trim();
        SHAPE_LINES
            .iter()
            .find(|(names, ..)| {
                names
                    .iter()
                    .any(|n| *n == name || (n.is_ascii() && n.eq_ignore_ascii_case(name)))
            })
            .map(|(_, k, ja)| (*k, *ja))
            .or_else(|| (!name.is_empty() && !name.is_ascii()).then_some((1.3147, true)))
    };
    let ratio = if wide {
        [ea, latin]
            .iter()
            .filter_map(|f| find(f))
            .find(|(_, ja)| *ja)
            .map_or(1.6911, |(k, _)| k)
    } else {
        find(latin).map_or(1.2344, |(k, _)| k)
    };
    ratio * size
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    #[test]
    fn shape_lines_are_as_excel_lays_them_out() {
        let at = |latin: &str, ea: &str, wide: bool, size: f64| {
            (shape_line_height(latin, ea, wide, size) * 100.0).round() / 100.0
        };
        // Excel's defaults: Calibri, 游ゴシック.
        assert_eq!(at("Calibri", "游ゴシック", false, 11.0), 13.58);
        assert_eq!(at("Calibri", "游ゴシック", true, 11.0), 18.6);
        assert_eq!(at("Calibri", "游ゴシック", true, 20.0), 33.82);
        // A Latin font for both: Japanese in 游ゴシック.
        assert_eq!(at("Arial", "Arial", true, 11.0), 18.6);
        assert_eq!(at("Arial", "Arial", false, 11.0), 12.84);
        assert_eq!(at("ＭＳ ゴシック", "ＭＳ ゴシック", false, 11.0), 14.46);
        assert_eq!(at("NoSuchFont", "", false, 20.0), 24.69);
        assert_eq!(at("ないフォント", "ないフォント", true, 20.0), 26.29);
    }

    use super::*;

    #[test]
    fn widths_go_from_the_file_to_the_dialog_and_back() {
        let m = FontMetrics::YU_GOTHIC_11;
        assert_eq!(m.padding(), 5.0);
        assert_eq!(m.default_width_px(0), 72.0);
        assert_eq!(m.column_width_of_px(72.0), 8.38);
        assert_eq!(m.column_width_px(8.38), 72.0);
        assert_eq!(m.file_width(8.38), 9.0);
        assert_eq!(m.column_width(9.0), 8.38);
        assert_eq!(m.column_width_px(0.5), 7.0);
        assert_eq!(m.file_width(20.0), 20.625);
        assert_eq!(m.column_width(20.625), 20.0);
        let c = FontMetrics::CALIBRI_11;
        assert_eq!(c.default_width_px(0), 64.0);
        assert_eq!(c.column_width_of_px(64.0), 8.43);
        assert_eq!(c.file_width(8.43), 9.140_625);
        assert_eq!(c.column_width(12.710_937_5), 12.0);
    }

    /// (digit, row height) of `name` at `size`.
    fn of(name: &str, size: f64) -> (f64, f64) {
        let m = FontMetrics::of(name, size);
        (m.digit_width, m.row_height)
    }

    #[test]
    fn fonts_are_as_excel_shows_them_at_each_size() {
        assert_eq!(
            FontMetrics::of("游ゴシック", 11.0),
            FontMetrics::YU_GOTHIC_11
        );
        assert_eq!(FontMetrics::of("Calibri", 11.0), FontMetrics::CALIBRI_11);
        // (Measured on Excel 2021: not in proportion to the size.)
        assert_eq!(of("游ゴシック", 9.0), (7.0, 15.75));
        assert_eq!(of("游ゴシック", 12.0), (9.0, 19.5));
        assert_eq!(of("游ゴシック", 14.0), (11.0, 24.0));
        assert_eq!(of("Yu Gothic", 20.0), (15.0, 33.0));
        assert_eq!(of("游明朝", 11.0), (8.0, 18.0));
        assert_eq!(of("ＭＳ Ｐゴシック", 11.0), (8.0, 13.5));
        assert_eq!(of("ms pgothic", 11.0), (8.0, 13.5));
        assert_eq!(of("メイリオ", 11.0), (9.0, 18.75));
        assert_eq!(of("BIZ UDPゴシック", 11.0), (11.0, 13.5));
        assert_eq!(of("Calibri", 14.0), (10.0, 18.75));
        assert_eq!(of("Arial", 10.0), (7.0, 12.75));
        assert_eq!(of("Verdana", 10.0), (8.0, 12.75));
        // (A name that only begins like one is another font.)
        assert_eq!(of("游ゴシック Light", 11.0), (8.0, 18.0));
        // Fonts Excel does not have: as Arial, or as ＭＳ Ｐゴシック.
        assert_eq!(of("Unknown", 11.0), (8.0, 14.25));
        assert_eq!(of("見知らぬ", 11.0), (8.0, 13.5));
        // Between the sizes measured, and over them.
        assert_eq!(of("游ゴシック", 17.0), (13.0, 27.75));
        assert_eq!(of("游ゴシック", 144.0), (106.0, 231.0));
    }

    #[test]
    fn fonts_of_the_theme_are_those_of_the_language() {
        use crate::structs::drawing::{
            FontScheme,
            SupplementalFont,
        };
        let mut fonts = FontScheme::default();
        fonts
            .minor_font_mut()
            .latin_font_mut()
            .set_typeface("Century Gothic");
        let mut jpan = SupplementalFont::default();
        jpan.set_script("Jpan").set_typeface("メイリオ");
        fonts.minor_font_mut().add_supplemental_font_list(jpan);
        let normal = ("游ゴシック", "minor", 11.0);
        // The theme's font for the script, not the name.
        let ja = ShownFonts::new(&fonts, None, normal, "ja-JP");
        assert_eq!(ja.normal_font(), ("メイリオ", 11.0));
        assert_eq!(ja.normal(), FontMetrics::of("メイリオ", 11.0));
        assert_eq!(ja.name("Arial", ""), "Arial");
        // In English, the Latin font.
        let en = ShownFonts::new(&fonts, None, normal, "en-US");
        assert_eq!(en.normal_font().0, "Century Gothic");
        // Not of the theme: the name.
        let named = ShownFonts::new(&fonts, None, ("游ゴシック", "", 11.0), "ja-JP");
        assert_eq!(named.normal_font().0, "游ゴシック");
        // A built-in theme for the version, whatever the theme part says.
        let v = ShownFonts::new(&fonts, Some("166925"), normal, "ja-JP");
        assert_eq!(v.normal_font().0, "游ゴシック");
        assert_eq!(v.name("x", "major"), "游ゴシック Light");
        let v = ShownFonts::new(&fonts, Some("124226"), normal, "ja-JP");
        assert_eq!(v.normal_font().0, "ＭＳ Ｐゴシック");
        let v = ShownFonts::new(&fonts, Some("153222"), normal, "ja-JP");
        assert_eq!(v.normal_font().0, "メイリオ");
        // No font for the script: the name.
        let none = ShownFonts::new(&FontScheme::default(), None, normal, "ja-JP");
        assert_eq!(none.normal_font().0, "游ゴシック");
    }
}
