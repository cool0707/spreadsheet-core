//! The formulas of a workbook as it is read, made the engine's: parsed and kept with their
//! cells, what the arrays filled taken out of the cells; and the formulas written back as a file
//! has them.

use std::collections::HashMap;
use std::sync::Arc;

use gridcraft_calc::Key;
use gridcraft_core::{CellRef, RangeRef, Value};
use gridcraft_formula::{Expr, SheetSel, Shift, shape};
use gridcraft_model::{Formula, Shapes};
use gridcraft_xlsx_formulas::{FunctionInfo, Names, SaveAs, apply_legacy, fmla, save_as};
use umya_spreadsheet::{Cell, CellFormula, CellFormulaValues, Style, Workbook, Worksheet};

use crate::formula::{kept, parsed, parsed_arc};
use crate::grid::{Grid, GridRef};
use crate::info::Info;
use crate::value::{at_of, coord, value_of};

/// How a formula was saved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// As Excel without dynamic arrays writes a formula.
    Legacy,
    /// As a dynamic array formula, with the range it filled.
    Dynamic(RangeRef),
    /// As an array formula (entered with Ctrl+Shift+Enter), with its range.
    Array(RangeRef),
}

/// The formula of the cell `c` of a file, at `at`, as the engine takes it, and how it was
/// saved. `None`: the cell has no formula, or one the engine cannot read (a data table, a text
/// it does not parse).
pub fn read_formula(c: &Cell, at: CellRef) -> Option<(Formula, Kind)> {
    read_with(c, at, parsed_text)
}

/// The formula of a text of a file (without its `=`), parsed.
fn parsed_text(body: &str) -> Option<Formula> {
    // (Parsed once: as `Formula::new(&fmla::from_file(body))` gives it.)
    Some(Formula::from_expr(fmla::expr_from_file(body)?))
}

/// [`read_formula`], the text made a formula by `formula`.
fn read_with(c: &Cell, at: CellRef, formula: impl FnOnce(&str) -> Option<Formula>) -> Option<(Formula, Kind)> {
    let f = c.formula_obj()?;
    let text = f.text().trim();
    if *f.formula_type() == CellFormulaValues::DataTable || text.is_empty() {
        return None;
    }
    let body = text.strip_prefix('=').unwrap_or(text);
    let mut formula = formula(body)?;
    let dynamic = f.dynamic_array();
    let kind = if *f.formula_type() == CellFormulaValues::Array {
        let area = RangeRef::parse(f.reference()).filter(|r| r.start == at).unwrap_or(RangeRef::cell(at));
        if dynamic {
            Kind::Dynamic(area)
        } else {
            formula.array = Some(area);
            Kind::Array(area)
        }
    } else if dynamic {
        Kind::Dynamic(RangeRef::cell(at))
    } else {
        Kind::Legacy
    };
    formula.dynamic = dynamic;
    Some((formula, kind))
}

/// The trees of the formulas read so far, by the shapes of their texts
/// (`gridcraft_formula::filled`): a column filled down is parsed once, and the other rows are
/// given the tree of the first with their shifts.
#[derive(Default)]
struct Texts {
    trees: HashMap<Vec<u8>, Filled, std::hash::BuildHasherDefault<KeyHasher>>,
    /// The key of the text being read.
    key: Vec<u8>,
}

/// The formula of the first text of a key.
struct Filled {
    tree: Arc<Expr>,
    /// The cell `tree` was written for.
    base: CellRef,
    /// The text is as the printer writes the formula: so are the others of the key.
    printed: bool,
}

/// FNV-1a: the keys are short, and one is looked up for each formula read.
struct KeyHasher(u64);

impl Default for KeyHasher {
    fn default() -> Self {
        KeyHasher(0xcbf2_9ce4_8422_2325)
    }
}

impl std::hash::Hasher for KeyHasher {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

impl Texts {
    /// The formula of the text `body` of the cell `at`, sharing the tree of the formulas of its
    /// shape (`shapes`).
    fn formula(&mut self, body: &str, at: CellRef, shapes: &mut Shapes) -> Option<Formula> {
        let keyed = gridcraft_formula::filled::key(body, at, &mut self.key);
        if keyed && let Some(first) = self.trees.get(self.key.as_slice()) {
            let shift = Shift::between(first.base, at);
            let text = if first.printed { body.to_string() } else { gridcraft_formula::print(&shape::moved(&first.tree, shift)) };
            let formula = Formula { text, expr: Some(first.tree.clone()), shift, array: None, dynamic: false };
            // (The same formula as parsing gives: checked in the tests of everything that reads
            // a workbook.)
            debug_assert_eq!(Some(&formula), parsed_text(body).as_ref(), "{body}");
            return Some(formula);
        }
        let mut formula = parsed_text(body)?;
        shapes.share(&mut formula, at);
        if keyed
            && let Some(tree) = &formula.expr
            && let (Some(row), Some(col)) = (at.row.checked_add_signed(-formula.shift.rows), at.col.checked_add_signed(-formula.shift.cols))
        {
            let first = Filled { tree: tree.clone(), base: CellRef::new(row, col), printed: formula.text == body };
            self.trees.insert(std::mem::take(&mut self.key), first);
        }
        Some(formula)
    }
}

/// What the host says of the formulas the engine is given ([`unsupported`]).
#[derive(Clone, Copy)]
pub struct Supports<'a> {
    /// Whether a call of this function is worked out as Excel does: one of the engine's, or one
    /// of the host's own. (Asked for a call that is not of a name of `LET` or `LAMBDA`, nor of a
    /// defined name.)
    pub function: &'a dyn Fn(&str) -> bool,
    /// Whether the definition of a name (as the engine parses it) is one a formula cannot be
    /// calculated with: it refers to another workbook, in a way only the host tells.
    pub name_outside: &'a dyn Fn(&str) -> bool,
}

impl Supports<'_> {
    /// The functions of the engine, and every name.
    pub const ENGINE: Supports<'static> = Supports { function: &gridcraft_calc::is_known_function, name_outside: &|_| false };
}

/// Whether the engine would not work out the formula `e` of the sheet `sheet` as Excel does: it
/// calls a function the host does not support, uses a name or a table the workbook does not
/// have, or refers to another workbook. Such a formula is left to the file, with its saved
/// value.
pub fn unsupported(book: Info<'_>, sheet: usize, e: &Expr, supports: &Supports<'_>) -> bool {
    left_why(book, sheet, e, supports).is_some()
}

/// Why a formula is left to the file ([`unsupported`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Left {
    /// It uses a name the workbook does not have (and nothing else the engine leaves): Excel
    /// gives #NAME? for it, as the engine does.
    MissingName,
    /// Anything else: a function the host does not support, a table the workbook does not have,
    /// another workbook.
    Other,
}

fn left_why(book: Info<'_>, sheet: usize, e: &Expr, supports: &Supports<'_>) -> Option<Left> {
    let mut locals: Vec<&str> = Vec::new();
    e.walk(&mut |x| {
        if let Expr::Call(name, args) = x
            && (name == "LET" || name == "LAMBDA")
        {
            let last = args.len().saturating_sub(1);
            for (i, a) in args.iter().enumerate() {
                if let Expr::Name(n) = a
                    && i < last
                    && (name == "LAMBDA" || i % 2 == 0)
                {
                    locals.push(n);
                }
            }
        }
    });
    let local = |n: &str| locals.iter().any(|l| gridcraft_formula::same_name(l, n));
    let external = |s: &str| s.contains('[');
    let check = |x: &Expr| -> Option<Left> {
        let other = |b: bool| b.then_some(Left::Other);
        match x {
            Expr::Call(name, _) => other(!((supports.function)(name) || local(name) || book.name(name, sheet).is_some())),
            Expr::Ref(r) => other(match &r.sheet {
                SheetSel::Named(s) => external(s),
                SheetSel::Span(a, z) => external(a) || external(z),
                SheetSel::Current => false,
            }),
            Expr::Name(n) => {
                if book.name(n, sheet).is_some_and(|d| (supports.name_outside)(&d.formula)) {
                    return Some(Left::Other);
                }
                let (scope, bare) = match n.rsplit_once('!') {
                    Some((s, _)) if external(s) => return Some(Left::Other),
                    Some((s, bare)) => (book.sheet_index(&gridcraft_core::unquote_sheet(s)).unwrap_or(sheet), bare),
                    None => (sheet, n.as_str()),
                };
                (!(local(bare) || book.name(bare, scope).is_some() || book.table(bare).is_some())).then_some(Left::MissingName)
            }
            Expr::Struct(st) => other(!st.table.is_empty() && book.table(&st.table).is_none()),
            _ => None,
        }
    };
    let mut found = None;
    e.walk(&mut |x| {
        if found != Some(Left::Other) {
            found = check(x).or(found);
        }
    });
    found
}

/// Empties a cell (its format stays) and returns what it held: its value, and the formula the
/// engine calculated there. A cell that has nothing left, no format either, is no longer one of
/// the sheet's (as a cell the file never had: it does not count for the used range). `None`: no
/// cell is stored there.
pub fn take(ws: &mut Worksheet, at: CellRef) -> Option<(Value, Option<Arc<Formula>>)> {
    let c = ws.existing_cell_mut(coord(at))?;
    let (value, formula) = (value_of(c), parsed_arc(c));
    c.cell_value_mut().set_blank();
    if *c.style() == Style::default() {
        ws.remove_cell(coord(at));
    }
    (formula.is_some() || !value.is_empty()).then_some((value, formula))
}

/// Makes the formulas of a workbook as it was read the engine's, once, before anything is
/// calculated:
///
/// * each formula the engine reads ([`read_formula`]) and works out as Excel does
///   ([`unsupported`]) gets its parsed formula (`CellFormula::parsed`); the formulas of one
///   shape share one tree (`shapes`). The others stay formulas of the file with their saved
///   values, constants to the engine;
/// * the range an array formula filled is noted with its sheet (`Worksheet::spills`), and what
///   the cells of the range hold, which a file has as cells of their own, is taken out of the
///   cells and kept there (writing the workbook writes them as cells again);
/// * the formulas saved without the mark of a dynamic array are read as Excel without dynamic
///   arrays evaluates them (`gridcraft_xlsx_formulas::apply_legacy`).
///
/// Returns the formulas without a saved value, which the host calculates
/// (`Calc::cells_changed`, after `Calc::rebuild`).
pub fn load(book: &mut Workbook, shapes: &mut Shapes, supports: &Supports<'_>, functions: FunctionInfo) -> Vec<Key> {
    let mut formulas: Vec<(usize, CellRef, Kind)> = Vec::new();
    let mut texts = Texts::default();
    let mut filled: Vec<(usize, CellRef, CellRef)> = Vec::new();
    for (si, ws) in book.sheet_collection_mut().iter_mut().enumerate() {
        // cell -> first cell of the array formula that fills it
        let mut cover: HashMap<CellRef, CellRef> = HashMap::new();
        for (col, row, c) in ws.cell_collection().iter() {
            let Some(f) = c.formula_obj().filter(|f| *f.formula_type() == CellFormulaValues::Array) else {
                continue;
            };
            let at = at_of(col, row);
            let Some(r) = RangeRef::parse(f.reference()).filter(|r| r.start == at && !r.is_single()) else {
                continue;
            };
            cover.extend(r.iter().filter(|p| *p != at).map(|p| (p, at)));
        }
        for (col, row, c) in ws.cells_mut() {
            let at = at_of(col, row);
            if !c.is_formula() {
                if let Some(first) = cover.get(&at)
                    && !c.raw_value().is_empty()
                {
                    filled.push((si, at, *first));
                }
                continue;
            }
            // A column filled down is one tree, not one for each row, and is parsed once.
            if let Some((formula, kind)) = read_with(c, at, |body| texts.formula(body, at, shapes))
                && let Some(f) = c.cell_value_mut().formula_obj_mut()
            {
                f.set_parsed(Some(kept(Arc::new(formula))));
                formulas.push((si, at, kind));
            }
        }
    }
    // The formulas left to the file. (What `unsupported` asks of a formula does not depend on
    // where it is on its sheet: the formulas of a sheet that share a tree are asked once, of the
    // tree as it is.) xljs: one that only uses a name the workbook does not have is calculated
    // when the file has no value for it (Excel gives #NAME?), not left empty.
    let left: Vec<bool> = {
        let info = Info(book);
        let cell = |si: usize, at: CellRef| info.0.sheet_collection().get(si)?.cell(coord(at));
        let mut asked: HashMap<(usize, *const Expr), Option<Left>> = HashMap::new();
        formulas
            .iter()
            .map(|(si, at, _)| {
                let Some((tree, _)) = cell(*si, *at).and_then(parsed).and_then(Formula::shared) else { return true };
                match *asked.entry((*si, Arc::as_ptr(&tree))).or_insert_with(|| left_why(info, *si, &tree, supports)) {
                    None => false,
                    Some(Left::MissingName) => cell(*si, *at).is_some_and(|c| !value_of(c).is_empty()),
                    Some(Left::Other) => true,
                }
            })
            .collect()
    };
    let mut legacy: Vec<Vec<CellRef>> = vec![Vec::new(); book.sheet_count()];
    let mut fresh = Vec::new();
    for ((si, at, kind), left) in formulas.into_iter().zip(left) {
        let Some(ws) = book.sheet_collection_mut().get_mut(si) else { continue };
        let Some(c) = ws.existing_cell_mut(coord(at)) else { continue };
        if left {
            if let Some(f) = c.cell_value_mut().formula_obj_mut() {
                f.set_parsed(None);
            }
            continue;
        }
        if value_of(c).is_empty() {
            fresh.push((si, at));
        }
        match kind {
            Kind::Legacy => legacy[si].push(at),
            Kind::Array(r) | Kind::Dynamic(r) if !r.is_single() => ws.spills_mut().set_area(at, r),
            _ => {}
        }
    }
    // What an array formula filled is what it spills: the cells hold nothing themselves.
    for (si, at, first) in filled {
        let Some(ws) = book.sheet_collection_mut().get_mut(si) else { continue };
        if ws.spills().area(first).is_some()
            && let Some((value, _)) = take(ws, at)
        {
            ws.spills_mut().set_value(at, value);
        }
    }
    apply_legacy(&mut Grid(book), legacy.into_iter().enumerate().filter(|(_, v)| !v.is_empty()).collect(), functions);
    fresh
}

/// Writes the formulas the engine calculates as a file has them, before the workbook is
/// written: the text from the parsed formula, and whether each is an array formula with the
/// mark of a dynamic array (`cm`) and the range it fills, which depends on what it gives now
/// (`gridcraft_xlsx_formulas::save_as`). A formula read as a dynamic array stays one. The parsed
/// formulas stay with their formulas: the workbook is calculated on as it was.
pub fn save_formulas(book: &mut Workbook, functions: FunctionInfo, names: &mut Names) {
    for si in 0..book.sheet_count() {
        let mut writes: Vec<(CellRef, CellFormula)> = Vec::new();
        {
            let view = GridRef(book);
            let Some(ws) = book.sheet_collection().get(si) else { continue };
            for (col, row, c) in ws.cell_collection().iter() {
                let Some(f) = parsed_arc(c) else { continue };
                let at = at_of(col, row);
                let spill = || ws.spills().area(at).unwrap_or(RangeRef::cell(at));
                // The file has it as a dynamic array formula: one read so, or saved so.
                let read_dynamic = f.dynamic && c.formula_obj().is_some_and(CellFormula::dynamic_array);
                let (text, area, dynamic) = if let Some(area) = f.array {
                    (fmla::to_file(&f), Some(area), false)
                } else if read_dynamic {
                    // Written as one, as Excel keeps it, even when it gives one value either way.
                    (fmla::to_file(&f), Some(spill()), true)
                } else {
                    match save_as(&view, si, at, &f, functions, names) {
                        SaveAs::Unchanged => (fmla::to_file(&f), None, false),
                        SaveAs::Legacy(e) => (fmla::to_file(&Formula::from_expr(e)), None, false),
                        SaveAs::Dynamic => (fmla::to_file(&f), Some(spill()), true),
                    }
                };
                let mut out = CellFormula::default();
                out.set_text(text);
                if let Some(area) = area {
                    out.set_formula_type(CellFormulaValues::Array);
                    out.set_reference(area.a1());
                    out.set_dynamic_array(dynamic);
                }
                out.set_parsed(Some(kept(f)));
                writes.push((at, out));
            }
        }
        let Some(ws) = book.sheet_collection_mut().get_mut(si) else { continue };
        for (at, f) in writes {
            if let Some(c) = ws.existing_cell_mut(coord(at)) {
                c.cell_value_mut().set_formula_obj(f);
            }
        }
    }
}
