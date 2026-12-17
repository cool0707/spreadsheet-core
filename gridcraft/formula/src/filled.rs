//! The shape of a formula told from its text, without parsing it.
//!
//! A column filled down holds one formula as R1C1 writes it ([`crate::shape`]), and reading a
//! file parsed each of its rows to find that out. [`key`] reads the text of a formula once, byte
//! by byte, and writes it with every relative row and column as a distance from the formula's
//! cell: two texts with the same key parse to trees of the same shape, the second being the first
//! moved by [`crate::Shift::between`] their cells ([`crate::shape::moved`]). A reader parses the
//! first text of a key and gives the others its tree.
//!
//! That holds because the key is only written for texts in which what the tokenizer and the
//! parser make of every byte is certain here:
//!
//! * a word that is a cell (`A1`, `$B$2`), not a function (`LOG10(`) nor a sheet (`A1!`), is
//!   written as its distances; so are both ends of `A:C`. A tree holds the ends of a range as
//!   they are written, so no end changes sides when the formula moves;
//! * everything else is written as it is, and means the same wherever the formula is: numbers,
//!   texts, operators, the names of functions, of sheets and of defined names;
//! * a text with anything else that may depend on where the words are is refused (`false`):
//!   rows (`1:5`), a name or a number beside a `:`, trim references (`A1.:B5`), sheets from
//!   one to another without quotes (`Sheet1:Sheet3!A1`), structured references, array constants,
//!   error literals, `#`, and the parameters of LAMBDA as files write them (`_xlpm.x`, which a
//!   reader parses twice).
//!
//! The cells must be spelled as the printer spells them (capital letters, no leading zero), so
//! that when the first text of a key is what the printer writes for its tree, so are the others.

use gridcraft_core::addr::parse_a1_prefix;
use gridcraft_core::{CellRef, letters_to_col};

/// A byte of a word as the tokenizer reads one: a letter, a digit, `_`, `.`, `$`, or a byte of a
/// character outside ASCII (a letter of another script, or a character the tokenizer refuses).
/// `\` and `?` are of words too, and are refused where they are met.
fn word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$') || b >= 0x80
}

/// The end of the word that starts at `i`.
fn word_end(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while b.get(j).is_some_and(|c| word_byte(*c)) {
        j += 1;
    }
    j
}

/// The word `w` as the parser reads it (`word_is_cell`): a cell (column, row, and whether each
/// is absolute), or not one. `Err`: a cell not spelled as the printer writes it.
fn cell(w: &str) -> Result<Option<(u32, u32, bool, bool)>, ()> {
    let Some((col, row, col_abs, row_abs, "")) = parse_a1_prefix(w) else { return Ok(None) };
    let digits = w.trim_start_matches(|c: char| c == '$' || c.is_ascii_alphabetic());
    if w.bytes().any(|c| c.is_ascii_lowercase()) || digits.starts_with('0') {
        return Err(());
    }
    Ok(Some((col, row, col_abs, row_abs)))
}

/// A column as the parser reads the word `w` beside a `:` (`word_is_cols`), spelled as the
/// printer writes it.
fn column(w: &str) -> Option<(u32, bool)> {
    let (abs, letters) = match w.strip_prefix('$') {
        Some(l) => (true, l),
        None => (false, w),
    };
    let spelled = letters.bytes().all(|c| c.is_ascii_uppercase());
    letters_to_col(letters).filter(|_| spelled).map(|c| (c, abs))
}

/// Writes a row or a column: where it is when absolute, how far from the cell when relative.
fn line(out: &mut Vec<u8>, v: u32, abs: bool, at: u32) {
    let n = if abs { v as i32 } else { (i64::from(v) - i64::from(at)) as i32 };
    out.push(u8::from(abs));
    out.extend_from_slice(&n.to_le_bytes());
}

/// Marks of what is written as distances (no text holds them: a control character is refused).
const CELL: u8 = 1;
const COLUMNS: u8 = 2;

/// Writes into `out` the key of the formula `text` (without its `=`) of the cell `at`. `false`:
/// the text is not one whose shape is told here; it is parsed.
pub fn key(text: &str, at: CellRef, out: &mut Vec<u8>) -> bool {
    out.clear();
    written(text, at, out).is_some()
}

fn written(text: &str, at: CellRef, out: &mut Vec<u8>) -> Option<()> {
    let b = text.as_bytes();
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        match c {
            b'"' | b'\'' => {
                // A text, or a sheet in quotes (then with its `!`): as it is.
                let mut j = i + 1;
                loop {
                    match b.get(j) {
                        None => return None,
                        Some(q) if *q == c && b.get(j + 1) == Some(&c) => j += 2,
                        Some(q) if *q == c => break,
                        Some(_) => j += 1,
                    }
                }
                j += 1;
                if c == b'\'' {
                    if b.get(j) != Some(&b'!') {
                        return None;
                    }
                    j += 1;
                }
                out.extend_from_slice(b.get(i..j)?);
                i = j;
            }
            b'0'..=b'9' | b'.' => {
                // A number as the tokenizer reads one, alone: not an end of a range, nor with
                // a word against it.
                let digits = |mut j: usize| {
                    while b.get(j).is_some_and(u8::is_ascii_digit) {
                        j += 1;
                    }
                    j
                };
                let mut j = digits(i);
                if b.get(j) == Some(&b'.') {
                    j = digits(j + 1);
                }
                if j == i + 1 && c == b'.' {
                    return None;
                }
                if matches!(b.get(j), Some(b'e' | b'E')) {
                    let sign = usize::from(matches!(b.get(j + 1), Some(b'+' | b'-')));
                    let end = digits(j + 1 + sign);
                    if end > j + 1 + sign {
                        j = end;
                    }
                }
                let before = i.checked_sub(1).and_then(|p| b.get(p));
                if before == Some(&b':') || b.get(j).is_some_and(|n| word_byte(*n) || *n == b':') {
                    return None;
                }
                out.extend_from_slice(b.get(i..j)?);
                i = j;
            }
            c if c.is_ascii_alphabetic() || matches!(c, b'_' | b'$') || c >= 0x80 => {
                let j = word_end(b, i);
                let w = text.get(i..j)?;
                let next = b.get(j).copied();
                let before = i.checked_sub(1).and_then(|p| b.get(p)).copied();
                if w.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("_xlpm.")) || next == Some(b'[') {
                    return None;
                }
                if matches!(next, Some(b'!' | b'(')) {
                    // A sheet, a function: as it is, with its `!` or `(`.
                    out.extend_from_slice(b.get(i..j + 1)?);
                    i = j + 1;
                    continue;
                }
                if next == Some(b':') {
                    // (`Sheet1:Sheet3!`, which the tokenizer tells by the `!` after the next word.)
                    let after = word_end(b, j + 1);
                    if b.get(after) == Some(&b'!') {
                        return None;
                    }
                }
                if let Some((col, row, col_abs, row_abs)) = cell(w).ok()? {
                    out.push(CELL);
                    line(out, col, col_abs, at.col);
                    line(out, row, row_abs, at.row);
                    i = j;
                    continue;
                }
                if next == Some(b':') && before != Some(b':') {
                    // `A:C`, both ends columns and nothing more to the range.
                    let end = word_end(b, j + 1);
                    let (first, second) = (column(w)?, column(text.get(j + 1..end)?)?);
                    if matches!(b.get(end), Some(b':' | b'!' | b'(' | b'[')) {
                        return None;
                    }
                    out.push(COLUMNS);
                    line(out, first.0, first.1, at.col);
                    line(out, second.0, second.1, at.col);
                    i = end;
                    continue;
                }
                if next == Some(b':') || before == Some(b':') {
                    return None;
                }
                // A name, TRUE, FALSE: as it is.
                out.extend_from_slice(w.as_bytes());
                i = j;
            }
            b':' => {
                // (`:.`, a trim reference.)
                if b.get(i + 1) == Some(&b'.') {
                    return None;
                }
                out.push(c);
                i += 1;
            }
            b' ' | b'(' | b')' | b',' | b'+' | b'-' | b'*' | b'/' | b'^' | b'&' | b'%' | b'@' | b'=' | b'<' | b'>' => {
                out.push(c);
                i += 1;
            }
            _ => return None,
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Shift, moved};

    fn at(s: &str) -> CellRef {
        CellRef::parse(s).unwrap_or_default()
    }

    fn key_of(text: &str, cell: &str) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        key(text, at(cell), &mut out).then_some(out)
    }

    /// Texts with the same key are one formula moved: the tree of the second is the first's
    /// moved, and when the printer writes the first as it is, it writes the second as it is.
    #[test]
    fn texts_of_one_key_are_one_formula_moved() {
        let same = [
            ("D2*E2", "F2", "D7*E7", "F7"),
            ("D2*$E$2", "F2", "D7*$E$2", "F7"),
            ("D2*$E2", "F2", "E7*$E7", "G7"),
            ("D2*E$2", "F2", "D7*E$2", "F7"),
            ("SUM(A$1:A2)", "B2", "SUM(A$1:A9)", "B9"),
            ("SUM(A$9:A2)", "B2", "SUM(A$9:A20)", "B20"),
            ("VLOOKUP(A2,$H:$K,2,FALSE)", "B2", "VLOOKUP(A40,$H:$K,2,FALSE)", "B40"),
            ("SUM(B:B)", "A1", "SUM(C:C)", "B1"),
            ("Sheet2!A1+1", "A1", "Sheet2!A2+1", "A2"),
            ("'My Sheet'!A1+集計!$B$1", "A1", "'My Sheet'!A2+集計!$B$1", "A2"),
            ("'It''s'!A1:B2", "C1", "'It''s'!A5:B6", "C5"),
            ("Sheet2!A:A", "B1", "Sheet2!A:A", "B9"),
            ("IF(A2>0,\"x\",B2&\"-\"&C2)", "D2", "IF(A3>0,\"x\",B3&\"-\"&C3)", "D3"),
            ("IF(G2>10000,G2*0.05,0)", "H2", "IF(G20001>10000,G20001*0.05,0)", "H20001"),
            ("IF(A2=\"済\"\"A1\",1.5E+3,-.5)", "B2", "IF(A3=\"済\"\"A1\",1.5E+3,-.5)", "B3"),
            ("LOG10(A1)+ATAN2(A1,B1)", "C1", "LOG10(A2)+ATAN2(A2,B2)", "C2"),
            ("_xlfn.XLOOKUP(A2,Codes!$A:$A,Codes!$B:$B)", "B2", "_xlfn.XLOOKUP(A3,Codes!$A:$A,Codes!$B:$B)", "B3"),
            ("Rate*A1+TRUE", "B1", "Rate*A2+TRUE", "B2"),
            ("A1 B1:B5", "C1", "A2 B2:B6", "C2"),
            ("@A1:A3*2%", "C1", "@A2:A4*2%", "C2"),
            ("AA1+Z1", "AB1", "AB1+AA1", "AC1"),
            ("1+2", "A1", "1+2", "Z9"),
        ];
        for (a, at_a, b, at_b) in same {
            let (ka, kb) = (key_of(a, at_a), key_of(b, at_b));
            assert!(ka.is_some(), "{a} has a key");
            assert_eq!(ka, kb, "{a} at {at_a}, {b} at {at_b}");
            let (ta, tb) = (crate::parse(a).unwrap_or(Expr::Missing), crate::parse(b).unwrap_or(Expr::Missing));
            assert_ne!(ta, Expr::Missing, "{a} parses");
            assert_eq!(moved(&ta, Shift::between(at(at_a), at(at_b))), tb, "{a} moved to {at_b}");
            assert_eq!(crate::print(&ta) == a, crate::print(&tb) == b, "{a} and {b} as the printer writes them");
        }
    }

    #[test]
    fn texts_of_other_shapes_have_other_keys() {
        let other = [
            ("D2*E2", "F2", "D7*E8", "F7"),
            ("D2*$E$2", "F2", "D7*$E$7", "F7"),
            ("D2*E2", "F2", "D2*E2", "F3"),
            ("SUM(A$1:A2)", "B2", "SUM(A$1:A9)", "C9"),
            ("SUM(B:B)", "A1", "SUM(B:B)", "B1"),
            ("VLOOKUP(A2,$H:$K,2,FALSE)", "B2", "VLOOKUP(A40,$H:$K,3,FALSE)", "B40"),
            ("Sheet2!A1+1", "A1", "Sheet3!A2+1", "A2"),
            ("IF(A2>0,\"x\",1)", "D2", "IF(A3>0,\"y\",1)", "D3"),
            ("IF(A2>0,\"A2\",1)", "D2", "IF(A3>0,\"A3\",1)", "D3"),
            ("A1+1", "B1", "$A2+1", "B2"),
            ("A1+1", "B1", "A2 +1", "B2"),
            ("LOG10(A1)", "B1", "LOG11(A2)", "B2"),
            ("A1!B1", "C1", "A2!B2", "C2"),
            ("-A1", "B1", "+A2", "B2"),
            ("(A1)", "B1", "A2", "B2"),
            ("A1*10", "B1", "A2*1", "B2"),
        ];
        for (a, at_a, b, at_b) in other {
            let (ka, kb) = (key_of(a, at_a), key_of(b, at_b));
            assert!(ka.is_some() && kb.is_some(), "{a} and {b} have keys");
            assert_ne!(ka, kb, "{a} at {at_a}, {b} at {at_b}");
        }
    }

    #[test]
    fn a_text_whose_shape_is_not_certain_has_no_key() {
        let refused = [
            "SUM(1:5)",
            "SUM($1:$5)",
            "SUM(A1:5)",
            "SUM(A:B1)",
            "SUM(A1:B)",
            "SUM(A:B:C)",
            "SUM(A1:Total)",
            "SUM(Total:A1)",
            "A1.:B5",
            "A1:.B5",
            "A1.:.B5",
            "A:.C",
            "SUM(Sheet1:Sheet3!A1)",
            "A1:Sheet2!B5",
            "Sheet1!A1:Sheet1!B2",
            "Table1[@Qty]*A1",
            "[@Qty]*A1",
            "[1]Sheet1!A1",
            "{1,2;3,4}*A1",
            "A1#",
            "#REF!+A1",
            "Sheet1!#REF!",
            "#REF!A1",
            "LAMBDA(_xlpm.x,_xlpm.x+A1)(2)",
            "a1+1",
            "A01+1",
            "$a$1",
            "SUM(b:b)",
            "2A1",
            "A1\\B1",
            "A1?",
            "A1;B1",
            "\"open",
            "'Sheet 1'A1",
            "A1+\n1",
            ".+1",
            "1.:5",
            "A1~B1",
        ];
        for text in refused {
            assert_eq!(key_of(text, "D4"), None, "{text}");
        }
    }

    /// Whatever the text, when it has a key and parses, the text of that key written for
    /// another cell parses to the same tree moved: every formula of the tests of the parser
    /// and of the printer, moved a row down and a column right.
    #[test]
    fn a_key_never_takes_a_tree_for_another() {
        let texts = [
            "SUM(A1:B2)*C3-D4/E5^2",
            "IF(AND(A1>0,OR(B1<5,C1<>\"\")),A1&\" \"&B1,\"\")",
            "INDEX($A$1:$C$10,MATCH(D1,$A$1:$A$10,0),2)",
            "SUMIF($A:$A,D1,$B:$B)+COUNTIF(A:A,\">\"&D1)",
            "A1:INDEX(B:B,5)",
            "SUM(A1:B2 B1:C3)",
            "TEXT(A1,\"yyyy/mm/dd\")&\"-\"&TEXT(B1,\"0.00%\")",
            "ROUND(A1*1.1E-2,2)+10%",
            "Sheet2!A1:B2*'Other Sheet'!$C$3",
            "XFD1+A1048576",
            "XFE1+A1048577",
            "TAX2024+A1",
            "LOG10(A1)+LOG10",
            "_xlfn.IFS(A1>1,\"a\",TRUE,\"b\")",
            "_xlfn.SINGLE(A1:A3)",
            "_xlfn.ANCHORARRAY(A1)",
            "N(A1)+T(B1)",
            "A1=B1",
            "A1<=B1",
            "-(-A1)",
            "(A1,B1)",
            "A1:B2:C3",
            "TRUE+FALSE+A1",
            "A.B+A1",
            "A1.B+1",
            "x_1+A1",
            "$A1+A$1+$A$1",
            "1E5+A1",
            "1E+A1",
            "1.5.2+A1",
            "A1 B1",
            "SUM( A1 , B1 )",
        ];
        let (from, to) = (at("C3"), at("D4"));
        let mut out = Vec::new();
        for text in texts {
            if !key(text, from, &mut out) {
                continue;
            }
            let k = out.clone();
            let Ok(tree) = crate::parse(text) else { continue };
            // The same text one row down and one column right, as the printer moves it.
            let there = crate::print(&moved(&tree, Shift::between(from, to)));
            if crate::print(&tree) != text || !key(&there, to, &mut out) {
                continue;
            }
            assert_eq!(k, out, "{text} and {there}");
            assert_eq!(crate::parse(&there).ok(), Some(moved(&tree, Shift::between(from, to))), "{text}");
        }
    }

    use crate::Expr;
}
