//! What a cell of the workbook holds, as the engine's value and back.

use gridcraft_core::{CellError, CellRef, Value};
use umya_spreadsheet::{Cell, CellErrorType, CellRawValue};

/// umya-spreadsheet's (column, row), counted from 1, of the engine's cell.
#[inline]
pub fn coord(at: CellRef) -> (u32, u32) {
    (at.col + 1, at.row + 1)
}

/// The engine's place of umya-spreadsheet's (column, row), counted from 1 (the place the
/// sheet gives with its cells: `Worksheet::cells`).
#[inline]
pub fn at_of(col: u32, row: u32) -> CellRef {
    CellRef::new(row.saturating_sub(1), col.saturating_sub(1))
}

/// The engine's error for one of the workbook.
pub fn error_of(e: &CellErrorType) -> CellError {
    CellError::parse(&e.to_string()).unwrap_or(CellError::Value)
}

/// What a cell of the workbook holds, for the engine. An error a file has no value for
/// (`#SPILL!`, `#CALC!`, a circular reference: `CellRawValue::CalcError`) is that error.
#[inline]
pub fn value_of(c: &Cell) -> Value {
    match c.raw_value() {
        CellRawValue::Empty => Value::Empty,
        CellRawValue::Numeric(n) => Value::number(*n),
        CellRawValue::Bool(v) => Value::Bool(*v),
        CellRawValue::Error(e) => Value::Error(error_of(e)),
        CellRawValue::CalcError(e) => Value::Error(*e),
        // (A formula's empty text is a result, "", and not a blank cell.)
        CellRawValue::String(s) if s.is_empty() && !c.is_formula() => Value::Empty,
        CellRawValue::String(s) => Value::Text(s.clone()),
        other => {
            let s = other.to_string();
            if s.is_empty() && !c.is_formula() {
                Value::Empty
            } else {
                Value::text(s)
            }
        }
    }
}

/// Writes what a cell holds (a constant, or the result of its formula, which stays). An error
/// a file has no value for stays that error in the workbook, which writes what a file holds for
/// it (`CellRawValue::saved`).
pub fn set_raw(c: &mut Cell, v: &Value) {
    // As Excel writes a value: the readings of the furigana go, even of the same text; how
    // they are shown stays from text to text (`CellValue::forget_readings`). A move or a copy
    // gives the cell its furigana again (`CellValue::set_furigana`).
    let text = match (v, c.raw_value()) {
        (Value::Text(s), CellRawValue::String(_) | CellRawValue::RichText(_)) => Some(s.as_ref()),
        _ => None,
    };
    c.cell_value_mut().forget_readings(text);
    let raw = match v {
        Value::Empty => CellRawValue::Empty,
        Value::Number(n) => CellRawValue::Numeric(*n),
        Value::Bool(x) => CellRawValue::Bool(*x),
        Value::Error(e) => CellRawValue::of_error(*e),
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
