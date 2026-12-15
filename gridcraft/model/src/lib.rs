//! The engine's own workbook: sheets, a copy-on-write cell store, interned styles, defined
//! names, tables and filters, as much of each as the engine reads. Pure data; calculation lives
//! in `gridcraft-calc`, which reads and writes a workbook through its `BookInfo`, `BookRead` and
//! `BookWrite` traits. A host with a workbook of its own implements those traits and takes only
//! the types from here that the traits speak in (`Formula`, `Cell`, `DefinedName`, `Table`...).
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

pub mod cell;
pub mod features;
// One tree for the formulas of one shape.
pub mod shapes;
pub mod sheet;
pub mod store;
pub mod style;
pub mod workbook;

pub use cell::{Cell, Formula};
pub use features::*;
pub use shapes::Shapes;
pub use sheet::{DEFAULT_COL_WIDTH, Sheet, points_to_chars};
pub use store::CellStore;
pub use style::{Color, NumFmt, Protection, Style, StyleId, StyleTable};
pub use workbook::{
    CalcMode, CalcSettings, DefinedName, IndirectReferenceSyntax, PhoneticProps, PhoneticRun,
    PhoneticString, Workbook,
};
