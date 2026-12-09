//! The sizes of the columns and rows of a sheet in pixels, as Excel shows
//! them at 100%, and where a point of the sheet is as the anchor of a
//! drawing object has it (the cell, the offset in it).

use std::collections::BTreeMap;

use super::EMU_PX;
use crate::structs::Worksheet;

/// The last column and row (0-based) of a sheet.
const LAST_COL: u32 = 16_383;
const LAST_ROW: u32 = 1_048_575;

/// The default font of a workbook, as far as the sizes of its cells go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DefaultFont {
    /// The width of a digit in pixels, which the widths of columns are
    /// counted in (游ゴシック 11: 8, Calibri 11: 7).
    pub digit_width:   f64,
    /// The height of a row of the font in points (游ゴシック 11: 18.75,
    /// Calibri 11: 15).
    pub row_height_pt: f64,
}

impl DefaultFont {
    /// 游ゴシック 11, Excel's Normal font in Japanese.
    pub const YU_GOTHIC_11: Self = Self {
        digit_width:   8.0,
        row_height_pt: 18.75,
    };
}

/// The sizes of a sheet's columns and rows in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Sizes {
    default_w: f64,
    default_h: f64,
    /// Those not of the default size (0-based).
    widths:    BTreeMap<u32, f64>,
    heights:   BTreeMap<u32, f64>,
}

impl Sizes {
    /// Columns `default_w` wide and rows `default_h` high (pixels).
    #[must_use]
    pub fn new(default_w: f64, default_h: f64) -> Self {
        Self {
            default_w,
            default_h,
            widths: BTreeMap::new(),
            heights: BTreeMap::new(),
        }
    }

    /// The column `col` (0-based) `px` wide.
    #[allow(clippy::float_cmp, reason = "a width of the default is not kept")]
    pub fn set_width(&mut self, col: u32, px: f64) -> &mut Self {
        if px == self.default_w {
            self.widths.remove(&col);
        } else {
            self.widths.insert(col, px);
        }
        self
    }

    /// The row `row` (0-based) `px` high.
    #[allow(clippy::float_cmp, reason = "a height of the default is not kept")]
    pub fn set_height(&mut self, row: u32, px: f64) -> &mut Self {
        if px == self.default_h {
            self.heights.remove(&row);
        } else {
            self.heights.insert(row, px);
        }
        self
    }

    /// The sizes of a sheet as the file gives them (the widths of columns
    /// in digits of the default font, with the padding of the cell): a
    /// column is as many pixels as its width in digits, rounded; a row its
    /// height in points at 96 dpi, rounded; hidden ones none.
    #[must_use]
    pub fn of(ws: &Worksheet, font: DefaultFont) -> Self {
        let px = |w: f64| (w * font.digit_width + 0.5).trunc();
        let fmt = ws.sheet_format_properties();
        let default_w = if fmt.default_column_width() > 0.0 {
            px(fmt.default_column_width())
        } else {
            // 8.43 characters and the padding.
            px(8.43 + 5.0 / font.digit_width)
        };
        let row_px = |pt: f64| (pt * 96.0 / 72.0).round();
        let default_h = row_px(if fmt.default_row_height() > 0.0 {
            fmt.default_row_height()
        } else {
            font.row_height_pt
        });
        let mut sizes = Self::new(default_w, default_h);
        for c in ws.column_dimensions() {
            let w = if c.hidden() { 0.0 } else { px(c.width()) };
            if let Some(col) = c.col_num().checked_sub(1) {
                sizes.set_width(col, w);
            }
        }
        for r in ws.row_dimensions() {
            let Some(row) = r.row_num().checked_sub(1) else {
                continue;
            };
            // (A height of 0 given: hidden.)
            if r.hidden() || (r.custom_height() && r.height() <= 0.0) {
                sizes.set_height(row, 0.0);
            } else if r.height() > 0.0 {
                sizes.set_height(row, row_px(r.height()));
            }
        }
        sizes
    }

    /// The width of the column `c` (0-based).
    #[must_use]
    pub fn w(&self, c: u32) -> f64 {
        self.widths.get(&c).copied().unwrap_or(self.default_w)
    }

    /// The height of the row `r` (0-based).
    #[must_use]
    pub fn h(&self, r: u32) -> f64 {
        self.heights.get(&r).copied().unwrap_or(self.default_h)
    }

    /// The left of the column `c`: the widths before it.
    #[must_use]
    pub fn x(&self, c: u32) -> f64 {
        before(&self.widths, self.default_w, c)
    }

    /// The top of the row `r`: the heights before it.
    #[must_use]
    pub fn y(&self, r: u32) -> f64 {
        before(&self.heights, self.default_h, r)
    }

    /// Where a point (pixels) is as a drawing's anchor has it: the column,
    /// the offset in it, the row, the offset in it (pixels). On a line
    /// between two cells, the later cell.
    #[must_use]
    pub fn marker(&self, x: f64, y: f64) -> (u32, f64, u32, f64) {
        let (col, left) = at(&self.widths, self.default_w, LAST_COL, x);
        let (row, top) = at(&self.heights, self.default_h, LAST_ROW, y);
        (col, x - left, row, y - top)
    }

    /// The point (pixels) of a marker of an anchor: column, offset (EMU),
    /// row, offset (EMU). As Excel places it, an offset goes no further than
    /// its cell (in a hidden row, the marker is on the row's line).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn point(&self, col: u32, col_off: i64, row: u32, row_off: i64) -> (f64, f64) {
        (
            self.x(col) + (col_off as f64 / EMU_PX).min(self.w(col)),
            self.y(row) + (row_off as f64 / EMU_PX).min(self.h(row)),
        )
    }
}

/// The sum of the sizes before `n` (0-based).
#[allow(clippy::cast_precision_loss)]
fn before(sizes: &BTreeMap<u32, f64>, default: f64, n: u32) -> f64 {
    let own: f64 = sizes.range(..n).map(|(_, s)| s).sum();
    let count = sizes.range(..n).count() as f64;
    own + (f64::from(n) - count) * default
}

/// The column (or row) at `x`, and its left (top).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn at(sizes: &BTreeMap<u32, f64>, default: f64, last: u32, x: f64) -> (u32, f64) {
    if x <= 0.0 {
        return (0, 0.0);
    }
    // Over the columns of their own sizes in order, the default ones
    // between them counted at once.
    let mut n: u32 = 0;
    let mut left = 0.0;
    for (&c, &w) in sizes {
        if c < n {
            continue;
        }
        // The default ones before `c`.
        if default > 0.0 {
            let fit = ((x - left) / default).floor().max(0.0);
            let room = f64::from(c - n);
            if fit < room {
                let k = fit as u32;
                return ((n + k).min(last), left + f64::from(k) * default);
            }
        }
        left += f64::from(c - n) * default;
        n = c;
        if left + w > x || n >= last {
            return (n.min(last), left);
        }
        left += w;
        n += 1;
    }
    if default <= 0.0 {
        return (n.min(last), left);
    }
    let k = ((x - left) / default).floor().max(0.0);
    let k = if k >= f64::from(last - n.min(last)) {
        last - n.min(last)
    } else {
        k as u32
    };
    (n + k, left + f64::from(k) * default)
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    /// The column and its left, found one column after another.
    fn slow(s: &Sizes, x: f64) -> (u32, f64) {
        let (mut col, mut left) = (0, 0.0);
        while col < LAST_COL && left + s.w(col) <= x {
            left += s.w(col);
            col += 1;
        }
        (col, left)
    }

    #[test]
    fn markers_as_found_column_by_column() {
        let mut s = Sizes::new(72.0, 25.0);
        s.set_width(2, 0.0)
            .set_width(3, 10.0)
            .set_width(7, 200.0)
            .set_width(8, 0.0);
        for i in 0..2000 {
            let x = f64::from(i) * 0.75;
            let (c, dx, ..) = s.marker(x, 0.0);
            let (sc, sl) = slow(&s, x);
            assert_eq!((c, dx), (sc, x - sl), "{x}");
        }
        assert_eq!(s.x(4), 72.0 * 2.0 + 10.0);
        assert_eq!(s.x(7), 72.0 * 5.0 + 10.0);
        assert_eq!(s.marker(1e9, 0.0).0, LAST_COL);
    }

    #[test]
    fn points_of_markers_stay_in_their_cells() {
        let mut s = Sizes::new(72.0, 25.0);
        s.set_height(1, 0.0);
        assert_eq!(s.point(1, 9525 * 10, 1, 9525 * 10), (82.0, 25.0));
    }
}
