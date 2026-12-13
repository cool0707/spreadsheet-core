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
//! The conversions of the widths are those Excel 2021 shows with 游ゴシック
//! 11 (checked on Excel). The widths of the digits and the heights of the rows
//! of the fonts ([`FontMetrics::of`]) are not all checked on Excel yet: those
//! of 游ゴシック 11 and Calibri 11 are Excel's; the others are worked out from
//! them and may be off.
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

/// The fonts known: the start of their names, the size they are given at,
/// the width of a digit (pixels) and the height of a row (points) there.
/// (Not all checked on Excel: see the module.)
const FONTS: &[(&[&str], f64, f64, f64)] = &[
    (
        &["游ゴシック", "Yu Gothic", "游明朝", "Yu Mincho"],
        11.0,
        8.0,
        18.75,
    ),
    (
        &[
            "ＭＳ Ｐゴシック",
            "ＭＳ ゴシック",
            "ＭＳ Ｐ明朝",
            "ＭＳ 明朝",
            "MS PGothic",
            "MS Gothic",
            "MS PMincho",
            "MS Mincho",
        ],
        11.0,
        8.0,
        13.5,
    ),
    (&["メイリオ", "Meiryo"], 11.0, 9.0, 18.75),
    (&["BIZ UD"], 11.0, 8.0, 18.75),
    (&["맑은 고딕", "Malgun Gothic"], 11.0, 8.0, 16.5),
    (&["等线", "DengXian"], 11.0, 8.0, 14.25),
    (
        &["新細明體", "PMingLiU", "細明體", "MingLiU"],
        12.0,
        8.0,
        15.0,
    ),
    (&["Calibri"], 11.0, 7.0, 15.0),
    (&["Aptos"], 11.0, 7.0, 15.0),
    (&["Arial"], 10.0, 7.0, 12.75),
    (&["Tahoma", "Verdana"], 10.0, 7.0, 12.75),
    (&["Times New Roman"], 10.0, 6.0, 12.75),
];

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

    /// The sizes of the font `name` at `size` points: those of a font known
    /// at its size scaled to `size` (a digit in whole pixels, a row in whole
    /// pixels of 0.75 points); a font not known is taken as Calibri, or as
    /// 游ゴシック when its name is not ASCII (Japanese, Chinese, Korean).
    #[must_use]
    pub fn of(name: &str, size: f64) -> Self {
        let size = if size > 0.0 { size } else { 11.0 };
        let (at, digit, row) = FONTS
            .iter()
            .find(|(names, ..)| names.iter().any(|n| name.starts_with(n)))
            .map_or_else(
                || {
                    if name.is_ascii() {
                        (11.0, 7.0, 15.0)
                    } else {
                        (11.0, 8.0, 18.75)
                    }
                },
                |&(_, at, digit, row)| (at, digit, row),
            );
        let k = size / at;
        Self {
            digit_width: (digit * k).round().max(1.0),
            row_height:  ((row * k) / 0.75).round() * 0.75,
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

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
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

    #[test]
    fn fonts_are_known_by_name_and_scaled_to_their_size() {
        assert_eq!(
            FontMetrics::of("游ゴシック", 11.0),
            FontMetrics::YU_GOTHIC_11
        );
        assert_eq!(FontMetrics::of("Calibri", 11.0), FontMetrics::CALIBRI_11);
        assert_eq!(FontMetrics::of("Arial", 10.0).digit_width, 7.0);
        assert_eq!(FontMetrics::of("ＭＳ Ｐゴシック", 11.0).row_height, 13.5);
        assert_eq!(FontMetrics::of("游ゴシック", 9.0).row_height, 15.0);
        assert_eq!(FontMetrics::of("見知らぬ", 11.0), FontMetrics::YU_GOTHIC_11);
        assert_eq!(FontMetrics::of("Unknown", 11.0), FontMetrics::CALIBRI_11);
    }
}
