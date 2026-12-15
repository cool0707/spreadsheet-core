//! The workbook of umya-spreadsheet (`umya_spreadsheet::Workbook`) as gridcraft's calculation
//! engine reads and writes it: the implementation of the engine's book traits
//! (`gridcraft_calc::BookInfo`, `BookRead`, `BookWrite`) that the hosts (xljs, RAS) share.
//!
//! The workbook holds the cells: what they hold (a constant, or the last result of a formula),
//! their formats and, with each formula the engine calculates, that formula as the engine parsed
//! it (`CellFormula::parsed`, a [`Parsed`]). What is not a cell (the sheets, the names, the
//! tables, the merged cells, the hidden rows, the filters) the engine asks too, and is answered
//! from the workbook each time ([`Info`]): nothing is converted ahead, so the host tells nobody
//! when it changes them (the engine's graph aside: `Calc::rebuild`).
//!
//! * A *stored* cell is one with a value or a formula the engine calculates. A cell of the
//!   workbook that has only a format is not one.
//! * A formula of the workbook without a parsed formula is one the engine does not calculate
//!   (it uses another workbook, a function the engine has not...: [`unsupported`]): the cell is
//!   a constant to the engine, its saved value, and the workbook keeps its formula.
//! * The cells an array spills into hold nothing in the workbook while it is calculated: their
//!   values are kept with their sheet (`Worksheet::spills`), and the workbook writes them as the
//!   cells a file has for them.
//! * The errors a file cannot hold (`#SPILL!`, `#CALC!`, a circular reference) are in the cells
//!   as they are (`CellRawValue::CalcError`): the workbook writes what a file holds for them.
//! * How the workbook is calculated (automatically or when asked, iteratively, with the
//!   precision the cells show) is the workbook's (`calcPr`).
//!
//! Nothing is kept beside the workbook. A host makes the formulas of a workbook it read the
//! engine's ([`load`]), gives each formula it enters a parsed formula ([`file_formula`]), hands
//! the engine a [`Grid`] (to calculate) or a [`GridRef`] (to evaluate a formula on the side),
//! and writes the formulas as a file has them before it saves ([`save_formulas`]).

mod formula;
mod grid;
mod info;
mod load;
mod value;

#[cfg(test)]
mod tests;

pub use formula::{Parsed, file_formula, kept, parsed, parsed_arc, share};
pub use grid::{Grid, GridRef, WHOLE, seen, stored_bounds};
pub use info::{
    Info, builtin_name, filter_hides, filters, locked, merges, name_formula, names, range_of,
    style_at, table_info, table_name, table_range, tables,
};
pub use load::{Kind, Supports, load, read_formula, save_formulas, take, unsupported};
pub use value::{at_of, coord, error_of, set_raw, value_of};
