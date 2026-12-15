//! Cells.

use std::sync::Arc;

use crate::style::StyleId;
use gridcraft_core::{RangeRef, Value};
use gridcraft_formula::{Expr, Shift, shape};

/// A parsed formula. `text` is the canonical formula text without the leading `=`.
// xljs: `PartialEq` is written out below (a shared tree is compared as the formula's own).
#[derive(Clone, Debug)]
pub struct Formula {
    pub text: String,
    /// The tree. xljs: when `shift` is not [`Shift::NONE`] it is a tree shared with other
    /// formulas of the same shape, and the formula's own is this one moved by `shift`: read it
    /// through [`Formula::expr`], [`Formula::expr_arc`] or [`Formula::with_expr`] (the formula's
    /// own tree) or [`Formula::shared`] (the tree with its shift, nothing copied).
    pub expr: Option<Arc<Expr>>,
    /// xljs: how far this formula is from the one `expr` was written for ([`crate::Shapes`]).
    pub shift: Shift,
    /// Legacy array formula (Ctrl+Shift+Enter) covering this range; the formula lives in the
    /// top-left cell.
    pub array: Option<RangeRef>,
    /// Read from a file that marks this formula as a dynamic-array formula (cell metadata `cm`).
    /// The writer keeps the mark, so a formula Excel evaluates as an array is never saved as a
    /// legacy formula (which Excel evaluates with implicit intersection). Formulas entered or
    /// rewritten in GridCraft start without it, and the writer decides from their shape.
    pub dynamic: bool,
}

impl Formula {
    /// Parses `text` (with or without `=`). Unparseable formulas keep their text and evaluate to
    /// `#NAME?`.
    pub fn new(text: &str) -> Formula {
        let body = text.strip_prefix('=').unwrap_or(text);
        match gridcraft_formula::parse(body) {
            Ok(e) => Formula {
                text: gridcraft_formula::print(&e),
                expr: Some(Arc::new(e)),
                shift: Shift::NONE,
                array: None,
                dynamic: false,
            },
            Err(_) => Formula {
                text: body.to_string(),
                expr: None,
                shift: Shift::NONE,
                array: None,
                dynamic: false,
            },
        }
    }
    pub fn from_expr(e: Expr) -> Formula {
        Formula {
            text: gridcraft_formula::print(&e),
            expr: Some(Arc::new(e)),
            shift: Shift::NONE,
            array: None,
            dynamic: false,
        }
    }
    /// xljs: the tree as it is held, with the shift that makes it this formula's: nothing is
    /// copied. The evaluator and the collection of precedents read it so. `None`: the text did
    /// not parse.
    pub fn shared(&self) -> Option<(Arc<Expr>, Shift)> {
        match &self.expr {
            Some(e) => Some((Arc::clone(e), self.shift)),
            None => gridcraft_formula::parse(&self.text)
                .ok()
                .map(|e| (Arc::new(e), Shift::NONE)),
        }
    }
    /// The parsed expression, re-parsing when no tree is cached.
    pub fn expr(&self) -> Option<Expr> {
        // xljs: a shared tree is moved to this formula.
        self.expr
            .as_deref()
            .map(|e| shape::moved(e, self.shift))
            .or_else(|| gridcraft_formula::parse(&self.text).ok())
    }
    /// The parsed expression without copying it (re-parses when no tree is cached).
    pub fn expr_arc(&self) -> Option<Arc<Expr>> {
        // xljs: a shared tree is copied and moved to this formula.
        if !self.shift.is_none() {
            return self.expr().map(Arc::new);
        }
        self.expr
            .clone()
            .or_else(|| gridcraft_formula::parse(&self.text).ok().map(Arc::new))
    }
    /// Runs `f` on the parsed expression, borrowing the cached tree or, when none is cached,
    /// a freshly parsed one that is dropped afterwards. Unlike [`expr`](Self::expr) it never copies
    /// the tree, and unlike [`expr_arc`](Self::expr_arc) it needs no reference count or `Arc`
    /// allocation. `None` when the text does not parse.
    pub fn with_expr<R>(&self, f: impl FnOnce(&Expr) -> R) -> Option<R> {
        match &self.expr {
            // xljs: a shared tree is copied and moved to this formula.
            Some(e) if !self.shift.is_none() => Some(f(&shape::moved(e, self.shift))),
            Some(e) => Some(f(e)),
            None => gridcraft_formula::parse(&self.text).ok().map(|e| f(&e)),
        }
    }
}

// xljs: two formulas are equal when they read the same, whether or not either shares its tree.
impl PartialEq for Formula {
    fn eq(&self, other: &Formula) -> bool {
        if self.text != other.text || self.array != other.array || self.dynamic != other.dynamic {
            return false;
        }
        match (&self.expr, &other.expr) {
            (None, None) => true,
            (Some(a), Some(b)) if self.shift == other.shift => Arc::ptr_eq(a, b) || a == b,
            (Some(a), Some(b)) => shape::moved(a, self.shift) == shape::moved(b, other.shift),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    /// Constant value, or the cached result of the formula.
    pub value: Value,
    pub formula: Option<Arc<Formula>>,
    pub style: StyleId,
}

impl Cell {
    pub fn value(v: Value) -> Cell {
        Cell {
            value: v,
            formula: None,
            style: StyleId::DEFAULT,
        }
    }
    pub fn formula(f: Formula) -> Cell {
        Cell {
            value: Value::Empty,
            formula: Some(Arc::new(f)),
            style: StyleId::DEFAULT,
        }
    }
    /// A value cell with this style.
    pub fn styled(v: Value, style: StyleId) -> Cell {
        Cell {
            value: v,
            formula: None,
            style,
        }
    }
    /// No value, no formula and the default style: storing it is pointless.
    pub fn is_blank(&self) -> bool {
        self.value.is_empty() && self.formula.is_none() && self.style == StyleId::DEFAULT
    }
    /// Whether the cell holds content (a value or a formula), formats aside.
    pub fn has_content(&self) -> bool {
        !self.value.is_empty() || self.formula.is_some()
    }
}
