use super::{Area, BinOp, Ev, Expr, Reference, SheetSel, Value};
use gridcraft_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};

/// SUMIF and AVERAGEIF with a sum range: Excel sizes the sum range like the criteria range.
pub(super) fn resizes_sum_range(name: &str, args: usize) -> bool {
    args == 3 && matches!(name, "SUMIF" | "AVERAGEIF")
}

/// Height and width of a single-area reference or an array argument.
pub(super) fn ev_shape(ev: &Ev) -> Option<(u32, u32)> {
    match ev {
        Ev::R(areas) => match areas.as_slice() {
            [a] => Some((a.range.height(), a.range.width())),
            _ => None,
        },
        Ev::V(Value::Array(a)) => Some((u32::try_from(a.rows).unwrap_or(u32::MAX), u32::try_from(a.cols).unwrap_or(u32::MAX))),
        Ev::V(_) => Some((1, 1)),
        Ev::L(_) => None,
    }
}

/// The range SUMIF/AVERAGEIF add up: from the sum range's top-left cell, as many rows and columns
/// as the criteria range (`height` × `width`), cut off at the sheet's edge.
pub fn resized_sum_range(sum: RangeRef, height: u32, width: u32) -> RangeRef {
    let row = sum.start.row.saturating_add(height.saturating_sub(1)).min(MAX_ROWS - 1);
    let col = sum.start.col.saturating_add(width.saturating_sub(1)).min(MAX_COLS - 1);
    RangeRef::new(sum.start, CellRef::new(row, col))
}

/// Most expression nodes [`precedents`] visits before giving up and marking the formula dynamic.
const MAX_PRECEDENT_NODES: usize = 1_000_000;

/// How a formula's value can change while no cell it reads does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Volatility {
    /// Only when a cell it reads changes.
    #[default]
    None,
    /// xljs: TODAY: also when the date changes.
    Today,
    /// NOW, RAND, RANDBETWEEN, RANDARRAY, INFO, CELL of what a cell's value doesn't tell: at
    /// every calculation.
    Always,
}

/// xljs: what [`precedents_shifted`] finds of a formula.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// The references written in it, with their sheets resolved.
    pub areas: Vec<Area>,
    /// It reads references only known while it is evaluated (INDIRECT, OFFSET, names, tables,
    /// LAMBDAs): the recalculation learns them each time it evaluates the formula.
    pub dynamic: bool,
    pub volatile: Volatility,
}

/// The `info_type`s of CELL whose answer follows from the reference and its value alone.
fn cell_of_value(info: &str) -> bool {
    ["address", "col", "row", "contents", "type"].iter().any(|t| t.eq_ignore_ascii_case(info))
}

/// Collects the static references of an expression with their sheets resolved; `dynamic` is
/// set when the formula uses INDIRECT/OFFSET/names/tables whose targets can change, or a
/// function whose value changes by itself (NOW, RAND, ...).
///
/// Every node is visited once (#2183: range-operator chains used to re-walk shared operands,
/// costing 2^k for k operands), with an explicit stack, so a flat chain as long as Excel allows
/// (`1+1+…`, about 4,000 levels deep) never recurses. Past [`MAX_PRECEDENT_NODES`] the result
/// is conservative: `dynamic` is set so the formula recalculates every time.
// xljs: of any book (it was `&Workbook`).
pub fn precedents(book: &dyn crate::BookInfo, sheet: usize, e: &Expr) -> (Vec<Area>, bool) {
    let found = precedents_shifted(book, sheet, e, gridcraft_formula::Shift::NONE);
    (found.areas, found.dynamic || found.volatile != Volatility::None)
}

/// xljs: [`precedents`] of a formula that is `shift` away from the one the tree was written for
/// (a tree shared by formulas of one shape).
pub fn precedents_shifted(book: &dyn crate::BookInfo, sheet: usize, e: &Expr, shift: gridcraft_formula::Shift) -> Found {
    let mut lambdas = false;
    e.walk(&mut |x| {
        if let Expr::Call(n, _) = x
            && (n == "LET" || n == "LAMBDA")
        {
            lambdas = true;
        }
    });
    let mut c = Precedents { book, sheet, shift, out: Vec::new(), dynamic: false, volatile: Volatility::None, boxes: Vec::new(), lambdas };
    c.collect(e);
    Found { areas: c.out, dynamic: c.dynamic, volatile: c.volatile }
}

/// Grows the per-sheet bounding box in `boxes` to cover `area`.
fn union_box(boxes: &mut Vec<Area>, area: Area) {
    match boxes.iter_mut().find(|x| x.sheet == area.sheet) {
        Some(x) => x.range = x.range.union(&area.range),
        None => boxes.push(area),
    }
}

/// One entry of [`Precedents::collect`]'s explicit stack. `boxes` indexes
/// [`Precedents::boxes`]: the bounding boxes of the innermost enclosing range operator, if any.
enum PrecedentStep<'e> {
    /// Visit an expression and queue its children.
    Visit(&'e Expr, Option<usize>),
    /// Both operands of a range operator have been visited: record the bounding boxes they
    /// collected in `inner`, growing the `outer` operator's boxes too.
    Close { inner: usize, outer: Option<usize> },
}

struct Precedents<'w> {
    book: &'w dyn crate::BookInfo,
    sheet: usize,
    /// xljs: the shift of the formula from the one the tree was written for.
    shift: gridcraft_formula::Shift,
    out: Vec<Area>,
    dynamic: bool,
    volatile: Volatility,
    /// Per-sheet bounding boxes, one list per range operator (`A1:INDEX(…)`) met so far.
    boxes: Vec<Vec<Area>>,
    /// xljs: the formula has a LET or a LAMBDA (whose variables may hold a LAMBDA to call).
    lambdas: bool,
}

impl Precedents<'_> {
    /// Records `area`, also growing the bounding boxes of the enclosing range operator, if any.
    fn add(&mut self, area: Area, boxes: Option<usize>) {
        if let Some(b) = boxes.and_then(|i| self.boxes.get_mut(i)) {
            union_box(b, area);
        }
        self.out.push(area);
    }

    fn push(&mut self, r: &Reference, range: RangeRef, boxes: Option<usize>) {
        match &r.sheet {
            SheetSel::Current => self.add(Area { sheet: self.sheet, range }, boxes),
            SheetSel::Named(n) => {
                if let Some(i) = self.book.sheet_index(n) {
                    self.add(Area { sheet: i, range }, boxes);
                }
            }
            SheetSel::Span(a, b) => {
                if let (Some(i), Some(j)) = (self.book.sheet_index(a), self.book.sheet_index(b)) {
                    for s in i.min(j)..=i.max(j) {
                        self.add(Area { sheet: s, range }, boxes);
                    }
                }
            }
        }
    }

    /// Visits every node of `root` once, parents before children, left to right. Areas found
    /// inside a range operator (`A1:INDEX(…)`) also grow that operator's per-sheet bounding boxes.
    fn collect(&mut self, root: &Expr) {
        let mut pending = vec![PrecedentStep::Visit(root, None)];
        let mut nodes = 0usize;
        while let Some(step) = pending.pop() {
            let (x, boxes) = match step {
                PrecedentStep::Visit(x, boxes) => (x, boxes),
                PrecedentStep::Close { inner, outer } => {
                    let areas = self.boxes.get_mut(inner).map(std::mem::take).unwrap_or_default();
                    for area in areas {
                        self.add(area, outer);
                    }
                    continue;
                }
            };
            nodes = nodes.saturating_add(1);
            if nodes > MAX_PRECEDENT_NODES {
                self.dynamic = true;
                self.volatile = Volatility::Always;
                return;
            }
            self.visit(x, boxes, &mut pending);
        }
    }

    /// Handles one node for [`Precedents::collect`], queueing the children still to visit.
    fn visit<'e>(&mut self, x: &'e Expr, boxes: Option<usize>, pending: &mut Vec<PrecedentStep<'e>>) {
        match x {
            // xljs: moved by the shift (a reference moved off the sheet reads nothing).
            Expr::Ref(r) => {
                if let Some(range) = gridcraft_formula::shape::range(r, self.shift) {
                    self.push(r, range, boxes);
                }
            }
            // The cells SUMIF/AVERAGEIF really read from the sum range (see `resized_sum_range`); when
            // the criteria range's size isn't known statically, recalculate the formula every time.
            Expr::Call(n, args) if resizes_sum_range(n, args.len()) => match (args.first(), args.get(2)) {
                (Some(Expr::Ref(c)), Some(Expr::Ref(s))) => {
                    if let (Some(crit), Some(sum)) = (gridcraft_formula::shape::range(c, self.shift), gridcraft_formula::shape::range(s, self.shift)) {
                        self.push(s, resized_sum_range(sum, crit.height(), crit.width()), boxes);
                    }
                }
                (_, Some(Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Error(_) | Expr::Array(_) | Expr::Missing)) => {}
                _ => self.dynamic = true,
            },
            // GETPIVOTDATA reads the report cells, so it depends on the whole report its reference
            // points into (pivot commands recalculate everything). Any other reference is dynamic.
            Expr::Call(n, args) if n == "GETPIVOTDATA" => match args.get(1) {
                Some(Expr::Ref(r)) => {
                    let si = match &r.sheet {
                        SheetSel::Current => Some(self.sheet),
                        SheetSel::Named(name) => self.book.sheet_index(name),
                        SheetSel::Span(..) => None,
                    };
                    // xljs: the report from the book; under the formula's shift.
                    let report = si.zip(gridcraft_formula::shape::range(r, self.shift)).and_then(|(i, range)| self.book.pivot_report(i, range));
                    match report {
                        Some(lr) => self.push(r, lr, boxes),
                        None => self.dynamic = true,
                    }
                }
                _ => self.dynamic = true,
            },
            // xljs: INDIRECT and OFFSET are volatile in Excel. Here the references they come to
            // are learnt when the formula is evaluated, and it is calculated again when one of
            // them or one of its arguments changes, as a formula that wrote those references.
            Expr::Call(n, _) if matches!(n.as_str(), "INDIRECT" | "OFFSET") => {
                self.dynamic = true;
                // xljs: OFFSET's base reference gives a place, not values it reads.
                if let Expr::Call(_, args) = x
                    && n == "OFFSET"
                    && matches!(args.first(), Some(Expr::Ref(_)))
                {
                    pending.extend(args.iter().skip(1).rev().map(|e| PrecedentStep::Visit(e, boxes)));
                    return;
                }
            }
            // xljs: TODAY changes only with the date.
            Expr::Call(n, _) if n == "TODAY" => self.volatile = self.volatile.max(Volatility::Today),
            // xljs: CELL of a reference's address, row, column, value or type of value depends
            // on the reference only.
            Expr::Call(n, args)
                if n == "CELL" && args.len() == 2 && matches!(args.first(), Some(Expr::Text(t)) if cell_of_value(t)) => {}
            Expr::Call(n, _) if matches!(n.as_str(), "NOW" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "CELL" | "INFO") => {
                self.volatile = Volatility::Always
            }
            Expr::Name(_) | Expr::Struct(_) => self.dynamic = true,
            // xljs: a call of a name that is no worksheet function: a LAMBDA a defined name or a
            // LET/LAMBDA variable holds (its cells are known when it runs), else a user-defined
            // function (`Calc::user_functions`), which depends on its arguments only as Excel's
            // that are not volatile do (or nothing: `#NAME?`).
            Expr::Call(n, _)
                if gridcraft_functions::lookup(n).is_none()
                    && !is_special(n)
                    && (self.lambdas || self.book.name(n, self.sheet).is_some()) =>
            {
                self.dynamic = true
            }
            // A range ending in a function's result (`A1:INDEX(B1:B9,n)`), or a chain of plain
            // references the parser can't fold into one (`A1:B2:C3`), covers the cells between the
            // references inside it, not only those references. Both operands are visited once,
            // collecting their bounding boxes on the way, which `Close` then records.
            Expr::Binary(BinOp::Range, a, b) => {
                let inner = self.boxes.len();
                self.boxes.push(Vec::new());
                pending.push(PrecedentStep::Close { inner, outer: boxes });
                pending.push(PrecedentStep::Visit(b, Some(inner)));
                pending.push(PrecedentStep::Visit(a, Some(inner)));
                return;
            }
            _ => {}
        }
        // Children are pushed in reverse so they pop left to right.
        let visit = |e: &'e Expr| PrecedentStep::Visit(e, boxes);
        match x {
            Expr::Array(rows) => pending.extend(rows.iter().flatten().rev().map(visit)),
            Expr::Unary(_, e) | Expr::Paren(e) => pending.push(visit(e)),
            Expr::Binary(_, a, b) => {
                pending.push(visit(b));
                pending.push(visit(a));
            }
            Expr::Call(_, args) => pending.extend(args.iter().rev().map(visit)),
            Expr::Invoke(c, args) => {
                pending.extend(args.iter().rev().map(visit));
                pending.push(visit(c));
            }
            _ => {}
        }
    }
}

pub(super) fn is_special(n: &str) -> bool {
    matches!(
        n,
        "IF" | "IFS"
            | "IFERROR"
            | "IFNA"
            | "CHOOSE"
            | "SWITCH"
            | "ROW"
            | "COLUMN"
            | "ROWS"
            | "COLUMNS"
            | "AREAS"
            | "ISREF"
            | "ISFORMULA"
            | "FORMULATEXT"
            | "SHEET"
            | "SHEETS"
            | "OFFSET"
            | "INDIRECT"
            | "INDEX"
            | "CELL"
            | "PHONETIC"
            | "TRIMRANGE"
            | "GETPIVOTDATA"
            | "SUBTOTAL"
            | "AGGREGATE"
            | "TEXT"
            | "LET"
            | "LAMBDA"
            | "ISOMITTED"
            | "MAP"
            | "REDUCE"
            | "SCAN"
            | "BYROW"
            | "BYCOL"
            | "MAKEARRAY"
    )
}

/// Names of functions the evaluator implements itself (merged into the function list for UI).
pub const SPECIAL_FUNCTIONS: &[&str] = &[
    "IF",
    "IFS",
    "IFERROR",
    "IFNA",
    "CHOOSE",
    "SWITCH",
    "ROW",
    "COLUMN",
    "ROWS",
    "COLUMNS",
    "AREAS",
    "ISREF",
    "ISFORMULA",
    "FORMULATEXT",
    "SHEET",
    "SHEETS",
    "OFFSET",
    "INDIRECT",
    "INDEX",
    "CELL",
    "PHONETIC",
    "TRIMRANGE",
    "GETPIVOTDATA",
    "SUBTOTAL",
    "AGGREGATE",
    "TEXT",
    "LET",
    "LAMBDA",
    "ISOMITTED",
    "MAP",
    "REDUCE",
    "SCAN",
    "BYROW",
    "BYCOL",
    "MAKEARRAY",
];

pub fn is_known_function(n: &str) -> bool {
    is_special(&n.to_ascii_uppercase()) || gridcraft_functions::lookup(n).is_some()
}
