//! What a cell of the workbook holds, as the engine's value and back.

use std::collections::HashMap;

use gridcraft_core::{CellError, CellRef, Value};
use umya_spreadsheet::{Cell, CellErrorType, CellRawValue};

/// umya-spreadsheet's (column, row), counted from 1, of the engine's cell.
#[inline]
pub fn coord(at: CellRef) -> (u32, u32) {
    (at.col + 1, at.row + 1)
}

/// The engine's place of a cell of the workbook.
pub fn at_of(c: &Cell) -> CellRef {
    let co = c.coordinate();
    CellRef::new(co.row_num().saturating_sub(1), co.col_num().saturating_sub(1))
}

/// The engine's error for one of the workbook.
pub fn error_of(e: &CellErrorType) -> CellError {
    CellError::parse(&e.to_string()).unwrap_or(CellError::Value)
}

/// The error as the workbook can hold it (it knows the errors of Excel 2007): `#N/A` for
/// `#GETTING_DATA`, `#VALUE!` for the other errors it has no value for.
pub fn error_to(e: CellError) -> CellErrorType {
    match e {
        CellError::Null => CellErrorType::Null,
        CellError::Div0 => CellErrorType::Div0,
        CellError::Ref => CellErrorType::Ref,
        CellError::Name => CellErrorType::Name,
        CellError::Num => CellErrorType::Num,
        CellError::NA | CellError::GettingData => CellErrorType::NA,
        _ => CellErrorType::Value,
    }
}

/// Whether the workbook can hold the error as it is.
pub fn kept_by_file(e: CellError) -> bool {
    matches!(e, CellError::Null | CellError::Div0 | CellError::Value | CellError::Ref | CellError::Name | CellError::Num | CellError::NA)
}

/// The results that are errors the workbook has no value for (`#SPILL!`, `#CALC!`, a circular
/// reference...), by sheet and cell: the cell of the workbook has what the error is saved as
/// ([`error_to`]; 0 for a circular reference), and the engine reads the error from here.
#[derive(Default)]
pub struct Errors {
    errors: HashMap<(usize, CellRef), CellError>,
}

impl Errors {
    /// Forgets every error: the sheets are others, or their cells moved (the cells show what
    /// the workbook has for them until they are calculated again).
    pub fn clear(&mut self) {
        self.errors.clear();
    }

    /// Whether no error is kept.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// Notes what the cell at `at` holds from now on: an error the workbook has no value for is
    /// kept, and anything else forgets the one kept for the cell.
    pub fn note(&mut self, sheet: usize, at: CellRef, value: &Value) {
        match value {
            Value::Error(e) if !kept_by_file(*e) => {
                self.errors.insert((sheet, at), *e);
            }
            _ if !self.errors.is_empty() => {
                self.errors.remove(&(sheet, at));
            }
            _ => {}
        }
    }

    /// The error kept for the cell.
    #[inline]
    pub fn get(&self, sheet: usize, at: CellRef) -> Option<CellError> {
        if self.errors.is_empty() { None } else { self.errors.get(&(sheet, at)).copied() }
    }

    /// Forgets the error kept for the cell, and returns it.
    pub fn remove(&mut self, sheet: usize, at: CellRef) -> Option<CellError> {
        if self.errors.is_empty() { None } else { self.errors.remove(&(sheet, at)) }
    }
}

/// What a cell of the workbook holds, for the engine. `special`: the error kept beside it
/// ([`Errors::get`]), which is the value then.
#[inline]
pub fn value_of(c: &Cell, special: Option<CellError>) -> Value {
    if let Some(e) = special {
        return Value::Error(e);
    }
    match c.raw_value() {
        CellRawValue::Empty => Value::Empty,
        CellRawValue::Numeric(n) => Value::number(*n),
        CellRawValue::Bool(v) => Value::Bool(*v),
        CellRawValue::Error(e) => Value::Error(error_of(e)),
        // (A formula's empty text is a result, "", and not a blank cell.)
        CellRawValue::String(s) if s.is_empty() && !c.is_formula() => Value::Empty,
        CellRawValue::String(s) => Value::Text(s.clone()),
        other => {
            let s = other.to_string();
            if s.is_empty() && !c.is_formula() { Value::Empty } else { Value::text(s) }
        }
    }
}

/// Writes what a cell holds (a constant, or the result of its formula, which stays). An error
/// the workbook has no value for is written as what it is saved as; who writes it notes the
/// error itself ([`Errors::note`]).
pub fn set_raw(c: &mut Cell, v: &Value) {
    let raw = match v {
        Value::Empty => CellRawValue::Empty,
        Value::Number(n) => CellRawValue::Numeric(*n),
        Value::Bool(x) => CellRawValue::Bool(*x),
        // (Excel shows a circular reference as 0, and saves that.)
        Value::Error(CellError::Circ) => CellRawValue::Numeric(0.0),
        Value::Error(e) => CellRawValue::Error(error_to(*e)),
        Value::Text(s) => {
            // Rich text of the same text is kept (its characters' formats are the cell's).
            if matches!(c.raw_value(), CellRawValue::RichText(rt) if rt.text() == s.as_ref()) {
                return;
            }
            CellRawValue::String(s.clone())
        }
        Value::Array(_) => return set_raw(c, &v.scalar()),
    };
    c.cell_value_mut().set_raw_value(raw);
}
