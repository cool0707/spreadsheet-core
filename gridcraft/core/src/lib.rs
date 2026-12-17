//! GridCraft core types: cell addresses, values and Excel's coercion rules, error values,
//! date serials and typed-input parsing. No dependencies on the rest of the workspace.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod addr;
pub mod arith;
pub mod color;
pub mod date;
// xljs: numbers in kanji, for the `[DBNum1]` formats and NUMBERSTRING.
pub mod kanji;
// xljs: which Excel the host is (Japanese or not).
pub mod locale;
pub mod parse;
pub mod value;

pub use addr::{
    CategoryLevels, CellRef, MAX_CELL_CHARS, MAX_COLS, MAX_ROWS, RangeRef, category_levels, col_to_letters, letters_to_col, quote_sheet,
    sheet_needs_quotes, split_areas, split_sheet, unquote_sheet,
};
pub use date::DateSystem;
pub use value::{Array, CellError, MAX_TEXT_CHARS, Value, cap_text, cap_value, compare, compare_numbers, compare_text, number_to_text, number_to_wide_text, sort_compare};
