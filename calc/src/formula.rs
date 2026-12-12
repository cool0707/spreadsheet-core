//! The formula the engine calculates, as the workbook keeps it with the formula of a cell.

use std::sync::Arc;

use gridcraft_core::CellRef;
use gridcraft_formula::Expr;
use gridcraft_model::{Formula, Shapes};
use umya_spreadsheet::helper::formula::ParsedFormula;
use umya_spreadsheet::{Cell, CellFormula, CellFormulaValues};

/// The engine's formula of a cell, kept in `CellFormula::parsed`. What rewrites the formulas of
/// the workbook (rows and columns inserted and removed, a sheet renamed or deleted) rewrites it
/// with the text.
pub struct Parsed(pub Arc<Formula>);

impl ParsedFormula for Parsed {
    fn expr(&self) -> Option<Arc<Expr>> {
        self.0.expr_arc()
    }

    fn rewritten(&self, expr: Arc<Expr>) -> Arc<dyn ParsedFormula> {
        // (The area of an array formula is not rewritten here: the host moves it with the cells.)
        Arc::new(Parsed(Arc::new(Formula {
            text: gridcraft_formula::print(&expr),
            expr: Some(expr),
            shift: gridcraft_formula::Shift::NONE,
            array: self.0.array,
            dynamic: self.0.dynamic,
        })))
    }
}

/// What the workbook keeps for the formula `f` (`CellFormula::set_parsed`).
pub fn kept(f: Arc<Formula>) -> Arc<dyn ParsedFormula> {
    Arc::new(Parsed(f))
}

/// The formula the engine calculates in a cell of the workbook. `None`: the cell has no
/// formula, or one the engine does not calculate (the cell is a constant to it, its saved
/// value).
#[inline]
pub fn parsed(c: &Cell) -> Option<&Formula> {
    c.formula_obj()?.parsed::<Parsed>().map(|p| &*p.0)
}

/// The same, to keep.
pub fn parsed_arc(c: &Cell) -> Option<Arc<Formula>> {
    c.formula_obj()?.parsed::<Parsed>().map(|p| p.0.clone())
}

/// The formula of the workbook for a parsed one: its text as a file writes it, the range of a
/// legacy array formula, and the parsed formula kept with it. (Whether it is saved as a dynamic
/// array depends on what it spills, which the host settles when it saves.)
pub fn file_formula(f: &Arc<Formula>) -> CellFormula {
    let mut out = CellFormula::default();
    out.set_text(gridcraft_xlsx_formulas::fmla::to_file(f));
    if let Some(area) = f.array {
        out.set_formula_type(CellFormulaValues::Array);
        out.set_reference(area.a1());
    }
    out.set_parsed(Some(kept(f.clone())));
    out
}

/// Makes the formula of the cell `at` share the tree of the formulas of its shape (a column
/// filled down holds one tree, not one for each row). What the formula reads and how it is
/// written do not change: the engine reads the shared tree with the formula's shift.
pub fn share(shapes: &mut Shapes, f: &mut Arc<Formula>, at: CellRef) {
    if f.shift.is_none() && f.expr.is_some() {
        shapes.share(Arc::make_mut(f), at);
    }
}
