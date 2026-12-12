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
//!   (the host did not give it one: it uses another workbook, a function the engine has not...):
//!   the cell is a constant to the engine, its saved value, and the workbook keeps its formula.
//! * The cells an array spills into hold nothing in the workbook while it is calculated: their
//!   values are kept beside it, for each sheet ([`Spills`]), and the host writes them into the
//!   cells when it saves.
//! * The errors a workbook cannot hold (`#SPILL!`, `#CALC!`, a circular reference) are kept
//!   beside the cells ([`Errors`]): the workbook has what they are saved as.
//!
//! A host keeps a `Vec` of [`Spills`] (one for each sheet, in the order of the workbook's) and
//! an [`Errors`] beside its workbook, gives each formula it wants calculated a parsed formula
//! ([`file_formula`]), and hands the engine a [`Grid`] (to calculate) or a [`GridRef`] (to
//! evaluate a formula on the side).

mod formula;
mod grid;
mod info;
mod spills;
mod value;

#[cfg(test)]
mod tests;

pub use formula::{Parsed, file_formula, kept, parsed, parsed_arc, share};
pub use grid::{Grid, GridRef, WHOLE, seen, stored_bounds};
pub use info::{Info, builtin_name, filter_hides, filters, locked, merges, name_formula, names, range_of, style_at, table_info, table_name, table_range, tables};
pub use spills::Spills;
pub use value::{Errors, at_of, coord, error_of, error_to, kept_by_file, set_raw, value_of};
