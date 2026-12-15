//! GridCraft's calculation engine: the evaluator (references, names, tables, LET/LAMBDA,
//! dynamic arrays) and dependency-driven recalculation with spills and cycle detection.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

// xljs: the cells as the engine reads and writes them.
pub mod book;
pub mod eval;
// xljs: what the engine reads of a workbook apart from its cells.
pub mod book_info;
mod pivotdata;
mod precision;
pub mod recalc;
mod spill_index;
// The story of `book_tests.rs`, for the crates that implement the book traits (feature `story`).
#[cfg(any(test, feature = "story"))]
pub mod story;
mod trimrange;
// xljs: functions the host defines.
pub mod user;

pub use book::{BookRead, BookWrite, CellView, FormulaData, with_cell};
pub use book_info::{BookInfo, NameInfo, PhoneticInfo, PhoneticKind, PhoneticSpan, TableInfo};
pub use eval::{Area, SPECIAL_FUNCTIONS, is_known_function};
pub use precision::DisplayedPrecision;
pub use recalc::{Bounded, Calc, Key, now_serial};
pub use user::{UserArg, UserCall, UserFunctions, UserFunctionsSlot};

// xljs: formulas that read the same block many times.
#[cfg(test)]
mod block_tests;
#[cfg(test)]
mod book_tests;
// xljs: formulas of one shape that share a tree.
#[cfg(test)]
mod shape_tests;
#[cfg(test)]
mod tests;
