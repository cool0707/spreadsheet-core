//! "Set precision as displayed" (File › Options › Advanced; `fullPrecision="0"` in `.xlsx`,
//! CalcPrecision in `.xls`): with it on, a number is stored as its cell's number format shows it,
//! and formulas read those rounded values. The rounding itself is the number format crate's
//! ([`gridcraft_numfmt::NumberFormat::round_as_displayed`]); this module looks up each cell's
//! format.

use gridcraft_core::{CellRef, Value};
use gridcraft_numfmt::NumberFormat;

/// Rounds values to their cell's displayed precision. The format is asked of the book cell
/// by cell ([`crate::BookInfo::number_format`]); the parsed formats are remembered by their code
/// ([`NumberFormat::parse_cached`]).
#[derive(Default)]
pub struct DisplayedPrecision;

impl DisplayedPrecision {
    pub fn new() -> Self {
        Self::default()
    }

    /// `n` as the format of `c` on sheet `sheet` displays it (the cell's own style, else its
    /// row's, else its column's, as the grid shows it).
    pub fn round(&self, book: &dyn crate::BookInfo, sheet: usize, c: CellRef, n: f64) -> f64 {
        if sheet >= book.sheet_count() {
            return n;
        }
        let code = book.number_format(sheet, c);
        let f = NumberFormat::parse_cached(&code);
        // General keeps the full value.
        if f.is_general() {
            n
        } else {
            f.round_as_displayed(n)
        }
    }

    /// Like [`DisplayedPrecision::round`] for a value: only numbers change.
    pub fn round_value(
        &self,
        book: &dyn crate::BookInfo,
        sheet: usize,
        c: CellRef,
        v: Value,
    ) -> Value {
        match v {
            Value::Number(n) => {
                let r = self.round(book, sheet, c, n);
                // Bit-equal results keep the value as it was (no needless change for undo/diffs).
                if r.to_bits() == n.to_bits() {
                    Value::Number(n)
                } else {
                    Value::Number(r)
                }
            }
            v => v,
        }
    }
}
