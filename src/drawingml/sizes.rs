//! The sizes of the columns and rows of a sheet in pixels, as Excel shows
//! them at 100%, and where a point of the sheet is as the anchor of a
//! drawing object has it (the cell, the offset in it).

use std::collections::BTreeMap;

use super::EMU_PX;
use crate::{
    metrics::{
        FontMetrics,
        ShownFonts,
    },
    structs::Worksheet,
};

/// The last column and row (0-based) of a sheet.
const LAST_COL: u32 = 16_383;
const LAST_ROW: u32 = 1_048_575;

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

    /// The sizes of a sheet as Excel shows them, with `fonts` the fonts of
    /// the workbook ([`Workbook::shown_fonts`]): a column is as many pixels
    /// as its width in digits, rounded; a row its height in points at 96 dpi,
    /// rounded; hidden ones none.
    ///
    /// The height of a row Excel works out when it opens the file
    /// ([`Sizes::fitted_heights`]) unless the row is given its height by
    /// hand (`customHeight`), or has a height and was written by Excel (it
    /// has a descent, `x14ac:dyDescent`: Excel writes the height it works
    /// out). (Excel 2021 keeps the height of a row with a descent that is
    /// in its window when it opens the file, even when scrolled away and
    /// back, and works out the others: which rows depends on the window. The
    /// rows Excel wrote have the height it works out.)
    ///
    /// [`Workbook::shown_fonts`]: crate::structs::Workbook::shown_fonts
    #[must_use]
    pub fn of(ws: &Worksheet, fonts: &ShownFonts) -> Self {
        let font = fonts.normal();
        let px = |w: f64| font.width_px(w);
        let default_w = ws.default_column_px(font);
        let row_px = FontMetrics::height_px;
        let default_pt = ws.default_row_height(font);
        let default_h = row_px(default_pt);
        let mut sizes = Self::new(default_w, default_h);
        for c in ws.column_dimensions() {
            let w = if c.hidden() {
                0.0
            } else if c.has_width() {
                px(c.width())
            } else {
                default_w
            };
            if let Some(col) = c.col_num().checked_sub(1) {
                sizes.set_width(col, w);
            }
        }
        let mut fitted = Self::fitted_heights(ws, fonts);
        for r in ws.row_dimensions() {
            let Some(row) = r.row_num().checked_sub(1) else {
                continue;
            };
            let fit = fitted.remove(&r.row_num());
            // (A height of 0 given: hidden.)
            if r.hidden() || (r.custom_height() && r.height() <= 0.0) {
                sizes.set_height(row, 0.0);
            } else if r.height_given() {
                sizes.set_height(row, row_px(r.height()));
            } else if !r.has_descent() {
                if let Some(pt) = fit {
                    sizes.set_height(row, row_px(pt));
                }
            }
        }
        // (Rows of cells without a row of their own.)
        for (row, pt) in fitted {
            if let Some(row) = row.checked_sub(1) {
                sizes.set_height(row, row_px(pt));
            }
        }
        sizes
    }

    /// The heights (points) Excel gives the rows of `ws` (1-based) that have
    /// cells, or a style of their own, from their fonts (`fonts`: those of
    /// the workbook): the height of the tallest font of the row, of its
    /// cells (those without a value too; the Normal style's font for a cell
    /// without one of its own) and of the row's style, a cell whose text is
    /// wrapped (`wrapText`) as high as its lines. (Measured on Excel 2021;
    /// the lines are those the text breaks at, not those a long text is
    /// wrapped into, which are not worked out.)
    #[must_use]
    pub fn fitted_heights(ws: &Worksheet, fonts: &ShownFonts) -> BTreeMap<u32, f64> {
        let normal = fonts.normal().row_height;
        let mut out: BTreeMap<u32, f64> = BTreeMap::new();
        for r in ws.row_dimensions() {
            if let Some(f) = r.style().font() {
                out.insert(r.row_num(), fonts.of(f).row_height);
            }
        }
        // (The cells come by rows: the tallest of a row is looked up in the map
        // once, not for each of its cells, which was most of what an edit of a
        // cell of a large sheet took.)
        let mut tallest: Option<(u32, f64)> = None;
        let put = |out: &mut BTreeMap<u32, f64>, (row, pt): (u32, f64)| {
            let at = out.entry(row).or_insert(normal);
            *at = at.max(pt);
        };
        // (The font of the cell before, with its line: most cells have the font
        // of the one before, and finding a font's sizes by its name was most of
        // what this took.)
        let mut last: Option<(&str, &str, f64, f64)> = None;
        for (_, row, cell) in ws.cells() {
            let style = cell.style();
            let line = match style.font() {
                None => normal,
                Some(f) => match last {
                    Some((name, scheme, size, line))
                        if name == f.name()
                            && scheme == f.scheme()
                            && size.to_bits() == f.size().to_bits() =>
                    {
                        line
                    }
                    _ => {
                        let line = fonts.of(f).row_height;
                        last = Some((f.name(), f.scheme(), f.size(), line));
                        line
                    }
                },
            };
            let lines = if style
                .alignment()
                .is_some_and(crate::structs::Alignment::wrap_text)
            {
                cell.value().split('\n').count()
            } else {
                1
            };
            #[allow(clippy::cast_precision_loss, reason = "a few lines")]
            let pt = line * lines as f64;
            match &mut tallest {
                Some((r, h)) if *r == row => *h = h.max(pt),
                _ => {
                    if let Some(done) = tallest.replace((row, pt)) {
                        put(&mut out, done);
                    }
                }
            }
        }
        if let Some(done) = tallest {
            put(&mut out, done);
        }
        out
    }

    /// The width of a column of the default width (pixels).
    #[must_use]
    pub fn default_w(&self) -> f64 {
        self.default_w
    }

    /// The height of a row of the default height (pixels).
    #[must_use]
    pub fn default_h(&self) -> f64 {
        self.default_h
    }

    /// The columns (0-based) not of the default width, with theirs.
    #[must_use]
    pub fn widths(&self) -> &BTreeMap<u32, f64> {
        &self.widths
    }

    /// The rows (0-based) not of the default height, with theirs.
    #[must_use]
    pub fn heights(&self) -> &BTreeMap<u32, f64> {
        &self.heights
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

    /// The box (pixels: left, top, right, bottom) of an object of the anchor
    /// `an`: from its markers, or its place and extent; none for one without
    /// them, or turned inside out.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn anchor_box(&self, an: &super::anchor::Anchor) -> Option<(f64, f64, f64, f64)> {
        let (x, y) = match (an.from, an.pos) {
            (Some(f), _) => self.point(f.0, f.1, f.2, f.3),
            (None, Some((x, y))) => (x as f64 / EMU_PX, y as f64 / EMU_PX),
            _ => return None,
        };
        let (x2, y2) = match (an.to, an.ext) {
            (Some(t), _) => self.point(t.0, t.1, t.2, t.3),
            (None, Some((cx, cy))) => (x + cx as f64 / EMU_PX, y + cy as f64 / EMU_PX),
            _ => return None,
        };
        (x2 >= x && y2 >= y).then_some((x, y, x2, y2))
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
