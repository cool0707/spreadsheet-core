//! How formulas are spelled in xlsx files, against the canonical text the parser and the printer
//! use: the `_xlfn.` prefixes of newer functions ([`file_function_name`]), the `_xlpm.` prefixes of
//! LET and LAMBDA parameters, `_xlfn.ANCHORARRAY(A1)` for `A1#`, `_xlfn.SINGLE(x)` for `@x` and
//! the long form of `[@Col]`. The parser reads either spelling; [`parse_file`] gives the canonical
//! tree of a formula of a file, and [`expr_to_file`] writes a canonical tree as a file holds it.

use crate::{Expr, ParseError, UnOp};

mod functions;
pub use functions::file_function_name;

struct Xlsx;

impl crate::printer::Dialect for Xlsx {
    fn scalar_text_limit(&self) -> Option<std::num::NonZeroUsize> {
        std::num::NonZeroUsize::new(255)
    }
}

/// The canonical tree of a cell formula as a file holds it (with or without `=`).
pub fn parse_file(text: &str) -> Result<Expr, ParseError> {
    crate::parse(text).map(strip_param_prefixes)
}

/// The canonical tree of a defined name's formula as a file holds it: a comma at the top level
/// is the union operator ([`crate::parse_name`]).
pub fn parse_file_name(text: &str) -> Result<Expr, ParseError> {
    crate::parse_name(text).map(strip_param_prefixes)
}

/// The text of a canonical tree for a file. Most formulas have nothing the file spells
/// differently: those are printed without copying the tree.
pub fn print_file(e: &Expr) -> String {
    if needs_file_spelling(e) {
        expr_to_file(e.clone())
    } else {
        crate::printer::print_with(e, &Xlsx)
    }
}

/// Whether [`expr_to_file`] would change anything in `e`: a LET or LAMBDA (parameter prefixes),
/// a function with a file prefix, a spill, `@` or trim operator, or a structured reference.
pub fn needs_file_spelling(e: &Expr) -> bool {
    let mut found = false;
    e.walk(&mut |x| {
        found |= match x {
            Expr::Call(name, _) => {
                name == "LET" || name == "LAMBDA" || file_function_name(name).is_some()
            }
            Expr::Unary(UnOp::Spill | UnOp::At | UnOp::Trim(_), _) => true,
            Expr::Struct(_) => true,
            _ => false,
        }
    });
    found
}

/// Arbitrary formula text (names, CF, validation) for a file. Unparseable text is kept.
pub fn text_to_file(text: &str) -> String {
    let body = text.strip_prefix('=').unwrap_or(text);
    match crate::parse(body) {
        Ok(e) => expr_to_file(e),
        Err(_) => body.to_string(),
    }
}

const PARAM_PREFIX: &str = "_xlpm.";

/// Adds Excel's `_xlpm.` prefix to LET/LAMBDA parameter names, at the declaration and at every use in scope.
fn prefix_params(e: Expr, scope: &[String]) -> Expr {
    let sub = |x: Box<Expr>, sc: &[String]| Box::new(prefix_params(*x, sc));
    match e {
        Expr::Name(n) if scope.iter().any(|s| s.eq_ignore_ascii_case(&n)) => {
            Expr::Name(format!("{PARAM_PREFIX}{n}"))
        }
        Expr::Unary(op, x) => Expr::Unary(op, sub(x, scope)),
        Expr::Paren(x) => Expr::Paren(sub(x, scope)),
        Expr::Binary(op, a, b) if !matches!(*a, Expr::Binary(..)) => {
            Expr::Binary(op, sub(a, scope), sub(b, scope))
        }
        Expr::Binary(op, a, b) => {
            // A long chain such as A1+A2+… nests on its left: follow it in a loop, not one
            // level of recursion per operand.
            let mut spine = vec![(op, b)];
            let mut left = *a;
            while let Expr::Binary(op, a, b) = left {
                spine.push((op, b));
                left = *a;
            }
            let mut acc = prefix_params(left, scope);
            while let Some((op, b)) = spine.pop() {
                acc = Expr::Binary(op, Box::new(acc), sub(b, scope));
            }
            acc
        }
        Expr::Invoke(c, args) => Expr::Invoke(
            sub(c, scope),
            args.into_iter().map(|a| prefix_params(a, scope)).collect(),
        ),
        Expr::Call(name, args) if name == "LET" || name == "LAMBDA" => {
            let last = args.len().saturating_sub(1);
            let is_let = name == "LET";
            let mut sc = scope.to_vec();
            let mut pending: Option<String> = None;
            let mut out = Vec::with_capacity(args.len());
            for (i, a) in args.into_iter().enumerate() {
                let declares = i < last && (!is_let || i % 2 == 0);
                match a {
                    Expr::Name(n) if declares => {
                        out.push(Expr::Name(format!("{PARAM_PREFIX}{n}")));
                        if is_let {
                            pending = Some(n);
                        } else {
                            sc.push(n);
                        }
                    }
                    other => {
                        out.push(prefix_params(other, &sc));
                        // A LET name is in scope only after its value expression.
                        if let Some(n) = pending.take() {
                            sc.push(n);
                        }
                    }
                }
            }
            Expr::Call(name, out)
        }
        // A LET-bound LAMBDA called by name, e.g. `f(3)`.
        Expr::Call(name, args) if scope.iter().any(|s| s.eq_ignore_ascii_case(&name)) => {
            Expr::Call(
                format!("{PARAM_PREFIX}{name}"),
                args.into_iter().map(|a| prefix_params(a, scope)).collect(),
            )
        }
        Expr::Call(name, args) => Expr::Call(
            name,
            args.into_iter().map(|a| prefix_params(a, scope)).collect(),
        ),
        other => other,
    }
}

/// The text of a canonical tree for a file, with what the file spells differently rewritten.
pub fn expr_to_file(e: Expr) -> String {
    let e = prefix_params(e, &[]);
    let e = e.map(&mut |x| match x {
        Expr::Call(name, args) => match file_function_name(&name) {
            Some(n) => Expr::Call(n, args),
            None => Expr::Call(name, args),
        },
        // Files have no `#` operator: Excel writes `A1#` as `_xlfn.ANCHORARRAY(A1)`, and a spill
        // reference that became `#REF!` (its cell was deleted) as plain `#REF!`.
        Expr::Unary(UnOp::Spill, r) if matches!(*r, Expr::Error(_)) => *r,
        Expr::Unary(UnOp::Spill, r) => Expr::Call("_xlfn.ANCHORARRAY".into(), vec![*r]),
        // Nor an `@` operator: Excel writes `@x` as `_xlfn.SINGLE(x)`. The reader puts back the
        // parentheses of `@(A1:A3*2)`, `@(-A1:A3)` and the like, so only those are dropped;
        // others (a union's, redundant ones) are kept so the text reads back the same.
        Expr::Unary(UnOp::At, x) => Expr::Call(
            "_xlfn.SINGLE".into(),
            vec![match *x {
                Expr::Paren(inner) if rewrapped_by_single(&inner) => *inner,
                other => other,
            }],
        ),
        // Nor the `[@Col]` shorthand: files spell it `[[#This Row],[Col]]`, or Excel repairs
        // the file and drops the table. Carried as a name, which prints verbatim.
        Expr::Struct(st) => Expr::Name(crate::printer::struct_ref_file(&st)),
        // Nor trim-reference operators: written as the equivalent `TRIMRANGE(range,n,n)`, which
        // every Excel with trim references reads. (Excel's own file spelling of `A1:.E10` is
        // not publicly documented; the `_xlfn._TRO_*` call forms are accepted on read.)
        Expr::Unary(UnOp::Trim(mode), x) => {
            let code = Expr::Number(f64::from(mode.code()));
            Expr::Call("_xlfn.TRIMRANGE".into(), vec![*x, code.clone(), code])
        }
        other => other,
    });
    crate::printer::print_with(&e, &Xlsx)
}

/// The operands whose parentheses the reader adds back to `_xlfn.SINGLE(x)` (see the formula
/// parser): a binary operation other than a union, and a prefix or postfix operator.
fn rewrapped_by_single(e: &Expr) -> bool {
    use crate::{BinOp, UnOp};
    matches!(e, Expr::Binary(op, ..) if *op != BinOp::Union)
        || matches!(e, Expr::Unary(UnOp::Neg | UnOp::Plus | UnOp::Percent, _))
}

/// `_xlpm.x` → `x` (any case, as the parser upper-cases function names).
fn strip_param_prefix(n: String) -> String {
    match (n.get(..PARAM_PREFIX.len()), n.get(PARAM_PREFIX.len()..)) {
        (Some(p), Some(rest)) if p.eq_ignore_ascii_case(PARAM_PREFIX) => rest.to_string(),
        _ => n,
    }
}

/// Formula text read from a file → model text (strips prefixes when it parses).
pub fn from_file(text: &str) -> String {
    let body = text.strip_prefix('=').unwrap_or(text);
    match crate::parse(body) {
        Ok(e) => crate::print(&strip_param_prefixes(e)),
        Err(_) => body.to_string(),
    }
}

/// The tree of formula text read from a file: that of the text [`from_file`] gives, `None` when
/// the text does not parse. Parsed once where parsing `from_file(text)` parses it three times (to
/// check it, to strip its prefixes, and its model text again): most of what reading a sheet of
/// formulas takes. A formula with `_xlpm.` names is read the long way (its names are other
/// tokens once stripped).
pub fn expr_from_file(text: &str) -> Option<Expr> {
    let body = text.strip_prefix('=').unwrap_or(text);
    let e = crate::parse(body).ok()?;
    let mut prefixed = false;
    e.walk(&mut |x| {
        if let Expr::Name(n) | Expr::Call(n, _) = x {
            prefixed |= n
                .get(..PARAM_PREFIX.len())
                .is_some_and(|p| p.eq_ignore_ascii_case(PARAM_PREFIX));
        }
    });
    if prefixed {
        crate::parse(&crate::print(&strip_param_prefixes(e))).ok()
    } else {
        Some(e)
    }
}

fn strip_param_prefixes(e: Expr) -> Expr {
    e.map(&mut |x| match x {
        Expr::Name(n) => Expr::Name(strip_param_prefix(n)),
        Expr::Call(n, args) => Expr::Call(strip_param_prefix(n), args),
        other => other,
    })
}
