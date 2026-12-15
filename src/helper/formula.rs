//! The formulas of the workbook as trees: every formula is read with
//! `gridcraft-formula` (the parser the calculation uses), rewritten as a tree
//! and written again as the file spells it (`_xlfn.` and the like:
//! `gridcraft_formula::file`). Inserting and removing rows and columns,
//! renaming, removing and copying a sheet are such rewrites.

use std::sync::Arc;

use gridcraft_core::{
    CellRef,
    RangeRef,
};
pub use gridcraft_formula::Expr;
use gridcraft_formula::{
    SheetSel,
    adjust::{
        self,
        Axis,
        Edit,
    },
    file,
};

use crate::helper::rewrite::{
    LineAxis,
    LineEdit,
};

/// A function that rewrites formulas: given the sheet the references
/// without a sheet name refer to (`None` when they refer to none, as in the
/// names of the workbook and the series of charts) and a formula as a tree
/// (as the parser of `gridcraft-formula` reads it: `LET(x,1,x)`, not
/// `_xlfn.LET(_xlpm.x,1,_xlpm.x)`), it returns the new formula, or `None`
/// to leave it as it is.
pub type FormulaFn<'a> = dyn FnMut(Option<&str>, &Expr) -> Option<Expr> + 'a;

/// What a program that calculates the workbook keeps with the formula of a
/// cell ([`crate::CellFormula::parsed`]): the formula as it parsed it. What
/// rewrites the formulas of the workbook (rows and columns inserted and
/// removed, a sheet renamed...) rewrites it with the text, so the two stay
/// one formula.
pub trait ParsedFormula: std::any::Any + Send + Sync {
    /// The formula as a tree of its own (not one shared with the formulas
    /// of the same shape). `None`: it did not parse.
    fn expr(&self) -> Option<Arc<Expr>>;

    /// The same formula with another tree: `expr` rewritten.
    fn rewritten(&self, expr: Arc<Expr>) -> Arc<dyn ParsedFormula>;
}

/// The tree of the formula of a cell, as the file holds it (with or
/// without `=`). `None`: it does not parse.
#[must_use]
pub fn parse(text: &str) -> Option<Expr> {
    file::parse_file(body(text).1).ok()
}

/// The tree of any other formula of the file (a name, a data validation,
/// a conditional format, the series of a chart...): a comma at the top is
/// the union of areas (`Sheet1!$A:$B,Sheet1!$1:$2`).
#[must_use]
pub fn parse_name(text: &str) -> Option<Expr> {
    file::parse_file_name(body(text).1).ok()
}

/// A tree as the file holds the formula (no `=`).
#[must_use]
pub fn print(expr: &Expr) -> String {
    file::print_file(expr)
}

/// The formula of a cell as it is when the cell is copied `dr` rows down
/// and `dc` columns to the right: the relative references move with it
/// (`#REF!` off the sheet). `None`: it does not parse.
#[must_use]
pub fn moved(text: &str, dr: i64, dc: i64) -> Option<String> {
    let (lead, formula) = body(text);
    let expr = file::parse_file(formula).ok()?;
    Some(format!(
        "{lead}{}",
        print(&adjust::shift_relative(expr, dr, dc))
    ))
}

/// A formula without what is around it: (the `=` and the spaces before it,
/// the formula).
fn body(text: &str) -> (&str, &str) {
    let trimmed = text.trim_start();
    let lead = text.len() - trimmed.len();
    let lead = lead + usize::from(trimmed.starts_with('='));
    (&text[..lead], text[lead..].trim_end())
}

/// What rewrites the formulas the model holds as text.
pub(crate) struct Rewriter<'a> {
    f: &'a mut FormulaFn<'a>,
}

impl<'a> Rewriter<'a> {
    pub(crate) fn new(f: &'a mut FormulaFn<'a>) -> Self {
        Self { f }
    }

    /// A formula that is not a cell's, rewritten; `None` when it is left as
    /// it is (or does not parse).
    pub(crate) fn text(&mut self, host: Option<&str>, text: &str) -> Option<String> {
        let (lead, formula) = body(text);
        if formula.is_empty() {
            return None;
        }
        let expr = file::parse_file_name(formula).ok()?;
        let new = (self.f)(host, &expr)?;
        Some(format!("{lead}{}", print(&new)))
    }

    /// The formula of a cell rewritten, with what is kept with it
    /// ([`ParsedFormula`]); whether it changed.
    pub(crate) fn cell(
        &mut self,
        host: Option<&str>,
        formula: &mut crate::structs::CellFormula,
    ) -> bool {
        let kept = formula.parsed_any();
        let expr = if let Some(kept) = &kept {
            kept.expr()
        } else {
            let text = formula.text();
            if text.is_empty() {
                return false;
            }
            parse(text).map(Arc::new)
        };
        let Some(expr) = expr else { return false };
        let Some(new) = (self.f)(host, &expr) else {
            return false;
        };
        formula.set_text(print(&new));
        if let Some(kept) = kept {
            formula.set_parsed(Some(kept.rewritten(Arc::new(new))));
        }
        true
    }
}

// ---- the cells that share one formula ----

/// A cell address (`B3`, `$B$3`) as (column, row), 1-based.
pub(crate) fn cell_index(address: &str) -> Option<(u32, u32)> {
    let (col, row, _, _, rest) = gridcraft_core::addr::parse_a1_prefix(address)?;
    rest.is_empty().then_some((col + 1, row + 1))
}

/// The first of the cells that share one formula (`t="shared"`): the one
/// that holds it.
pub(crate) struct SharedMaster {
    col:  u32,
    row:  u32,
    expr: Option<Expr>,
}

impl SharedMaster {
    pub(crate) fn new(col: u32, row: u32, text: &str) -> Self {
        Self {
            col,
            row,
            expr: parse(text),
        }
    }

    /// The formula as it is in the cell at (`col`, `row`): the relative
    /// references moved as the cell is from the first one (around the
    /// edges of the sheet, as Excel does). `None`: the formula does not
    /// parse.
    pub(crate) fn text_at(&self, col: u32, row: u32) -> Option<String> {
        let expr = self.expr.as_ref()?;
        let (dr, dc) = (
            i64::from(row) - i64::from(self.row),
            i64::from(col) - i64::from(self.col),
        );
        Some(print(&adjust::shift_relative_wrapping(
            expr.clone(),
            dr,
            dc,
        )))
    }
}

/// How the cells of a sheet that say they share a formula are written:
/// (column, row) -> the first of a group, with the range of the group, or
/// another of it (`None`). The cells not here have formulas of their own.
///
/// The first cell (rows first) of an index holds the formula; another one
/// shares it when its formula is that one moved to it (or it has none: a
/// group whose formula does not parse is written as it was read). The range
/// is the one that holds them all (the first cell need not be its corner:
/// Excel writes such groups).
// The lifetime must be named: an anonymous one in `impl Trait` is not stable.
#[allow(single_use_lifetimes)]
pub(crate) fn shared_groups<'a>(
    cells: impl Iterator<Item = (u32, u32, &'a crate::structs::CellFormula)>,
) -> std::collections::HashMap<(u32, u32), Option<String>> {
    use std::collections::HashMap;
    struct Group {
        master: SharedMaster,
        // the first and last columns and the last row of the cells of the group
        cols:   (u32, u32),
        last:   u32,
        count:  usize,
    }
    let mut groups: HashMap<u32, Group> = HashMap::new();
    let mut members: Vec<((u32, u32), u32)> = Vec::new();
    for (col, row, formula) in cells {
        if formula.is_array()
            || formula.formula_type() != &crate::structs::CellFormulaValues::Shared
            || !formula.shared_index_has_value()
        {
            continue;
        }
        let index = formula.shared_index();
        match groups.get_mut(&index) {
            None => {
                groups.insert(
                    index,
                    Group {
                        master: SharedMaster::new(col, row, formula.text()),
                        cols:   (col, col),
                        last:   row,
                        count:  0,
                    },
                );
            }
            Some(group) => {
                let shares = row >= group.master.row
                    && (formula.text().is_empty()
                        || group.master.text_at(col, row).as_deref() == Some(formula.text()));
                if shares {
                    group.cols = (group.cols.0.min(col), group.cols.1.max(col));
                    group.last = group.last.max(row);
                    group.count += 1;
                    members.push(((col, row), index));
                }
            }
        }
    }
    let mut out: HashMap<(u32, u32), Option<String>> = HashMap::new();
    for group in groups.values().filter(|g| g.count > 0) {
        let a = CellRef::new(group.master.row - 1, group.cols.0 - 1);
        let b = CellRef::new(group.last - 1, group.cols.1 - 1);
        out.insert(
            (group.master.col, group.master.row),
            Some(RangeRef::new(a, b).a1()),
        );
    }
    for (at, _) in members {
        out.insert(at, None);
    }
    out
}

/// A sheet no formula is on: the references without a sheet name of the
/// names of the workbook refer to none.
const NO_SHEET: &str = "\u{0}";

impl LineEdit {
    /// The edit as the formulas follow it.
    pub(crate) fn formula_edit(&self) -> Edit {
        let axis = match self.axis {
            LineAxis::Rows => Axis::Rows,
            LineAxis::Columns => Axis::Cols,
        };
        let at = self.at.saturating_sub(1);
        let count = self.count;
        let Some((lo, hi)) = self.band else {
            return if self.insert {
                Edit::Insert { axis, at, count }
            } else {
                Edit::Delete { axis, at, count }
            };
        };
        let (lo, hi) = (lo.saturating_sub(1), hi.saturating_sub(1));
        let last = at.saturating_add(count.saturating_sub(1));
        let range = match self.axis {
            LineAxis::Rows => RangeRef::new(CellRef::new(at, lo), CellRef::new(last, hi)),
            LineAxis::Columns => RangeRef::new(CellRef::new(lo, at), CellRef::new(hi, last)),
        };
        if self.insert {
            Edit::InsertCells { axis, range }
        } else {
            Edit::DeleteCells { axis, range }
        }
    }
}

/// The rewrite that moves the references to the cells of the sheet `sheet`
/// as `edit` moves the cells.
pub(crate) fn lines_edited<'a>(
    sheet: &'a str,
    edit: &LineEdit,
) -> impl FnMut(Option<&str>, &Expr) -> Option<Expr> + 'a {
    let edit = edit.formula_edit();
    move |host, expr| adjust::adjust_if_changed(expr, host.unwrap_or(NO_SHEET), sheet, &edit)
}

/// Whether the formula names the sheet `name` (in a reference, a span of
/// sheets or the sheet of a name).
pub(crate) fn names_sheet(expr: &Expr, name: &str) -> bool {
    let mut found = false;
    expr.walk(&mut |x| {
        if found {
            return;
        }
        found = match x {
            Expr::Ref(r) => match &r.sheet {
                SheetSel::Current => false,
                SheetSel::Named(n) => n.eq_ignore_ascii_case(name),
                SheetSel::Span(a, b) => {
                    a.eq_ignore_ascii_case(name) || b.eq_ignore_ascii_case(name)
                }
            },
            Expr::Name(n) => n
                .rsplit_once('!')
                .is_some_and(|(sheet, _)| sheet.eq_ignore_ascii_case(name)),
            _ => false,
        };
    });
    found
}

/// The rewrite that renames the sheet `old` in what refers to it. As in
/// Excel, the name is compared without regard to case, and the sheets of
/// other workbooks (`[1]Sheet1!A1`) and the text of strings
/// (`INDIRECT("Sheet1!A1")`) are left alone.
pub(crate) fn sheet_renamed<'a>(
    old: &'a str,
    new: &'a str,
) -> impl FnMut(Option<&str>, &Expr) -> Option<Expr> + 'a {
    move |_, expr| names_sheet(expr, old).then(|| adjust::rename_sheet(expr.clone(), old, new))
}

/// The rewrite that makes the references to the sheet `name` `#REF!`, as
/// Excel does when it removes the sheet. `order` is the names of the sheets
/// before that: a span of sheets that loses an end narrows.
pub(crate) fn sheet_removed<'a>(
    name: &'a str,
    order: &'a [String],
) -> impl FnMut(Option<&str>, &Expr) -> Option<Expr> + 'a {
    move |_, expr| {
        if !names_sheet(expr, name) {
            return None;
        }
        let new = adjust::delete_sheet(expr.clone(), name, order);
        // A name of the sheet (`Sheet2!Total`) is no more.
        let new = new.map(&mut |x| match x {
            Expr::Name(n)
                if n.rsplit_once('!')
                    .is_some_and(|(sheet, _)| sheet.eq_ignore_ascii_case(name)) =>
            {
                Expr::Error(gridcraft_core::CellError::Ref)
            }
            other => other,
        });
        Some(new)
    }
}

/// The rewrite that renames tables (old name, new name) in the structured
/// references to them.
pub(crate) fn tables_renamed(
    renamed: &[(String, String)],
) -> impl FnMut(Option<&str>, &Expr) -> Option<Expr> + '_ {
    move |_, expr| {
        let is = |table: &str| {
            renamed
                .iter()
                .find(|(old, _)| old.eq_ignore_ascii_case(table))
        };
        let mut found = false;
        expr.walk(&mut |x| {
            if let Expr::Struct(s) = x {
                found |= is(&s.table).is_some();
            }
        });
        found.then(|| {
            expr.clone().map(&mut |x| match x {
                Expr::Struct(mut s) => {
                    if let Some((_, new)) = is(&s.table) {
                        s.table.clone_from(new);
                    }
                    Expr::Struct(s)
                }
                other => other,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(text: &str, host: Option<&str>, f: &mut FormulaFn<'_>) -> Option<String> {
        Rewriter::new(f).text(host, text)
    }

    #[test]
    fn references_follow_the_lines() {
        let edit = LineEdit::insert_rows(3, 2);
        let mut f = lines_edited("Sheet1", &edit);
        assert_eq!(
            rewrite("SUM(A1:A5)+B7", Some("Sheet1"), &mut f).as_deref(),
            Some("SUM(A1:A7)+B9")
        );
        assert_eq!(rewrite("SUM(A1:A5)", Some("Other"), &mut f), None);
        assert_eq!(
            rewrite("Sheet1!$B$2:$B$5", None, &mut f).as_deref(),
            Some("Sheet1!$B$2:$B$7")
        );
        assert_eq!(rewrite("$B$5", None, &mut f), None);
        assert_eq!(
            rewrite("(Sheet1!$A$3,Sheet1!$C$1)", None, &mut f).as_deref(),
            Some("(Sheet1!$A$5,Sheet1!$C$1)")
        );
        // What the file spells its own way is written so again.
        assert_eq!(
            rewrite(
                "_xlfn.XLOOKUP(A4,_xlfn.ANCHORARRAY(B3),C:C)",
                Some("Sheet1"),
                &mut f
            )
            .as_deref(),
            Some("_xlfn.XLOOKUP(A6,_xlfn.ANCHORARRAY(B5),C:C)")
        );
        // The references to other workbooks stay.
        assert_eq!(
            rewrite("[1]Sheet1!A4+A4", Some("Sheet1"), &mut f).as_deref(),
            Some("[1]Sheet1!A4+A6")
        );
        let edit = LineEdit::remove_rows(3, 2);
        let mut f = lines_edited("Sheet1", &edit);
        // The series of charts: absolute references move too.
        assert_eq!(
            rewrite("Sheet1!$B$2:$B$10", None, &mut f).as_deref(),
            Some("Sheet1!$B$2:$B$8")
        );
        assert_eq!(
            rewrite("Sheet1!$B$3:$B$4", None, &mut f).as_deref(),
            Some("#REF!")
        );
        assert_eq!(
            rewrite("Sheet1!$B$3:$B$9", None, &mut f).as_deref(),
            Some("Sheet1!$B$3:$B$7")
        );
        assert_eq!(
            rewrite("A3+A5", Some("Sheet1"), &mut f).as_deref(),
            Some("#REF!+A3")
        );
        assert_eq!(
            rewrite("=A5", Some("Sheet1"), &mut f).as_deref(),
            Some("=A3")
        );
    }

    #[test]
    fn whole_columns_move_with_columns() {
        let edit = LineEdit::insert_columns(2, 1);
        let mut f = lines_edited("Sheet1", &edit);
        assert_eq!(
            rewrite("Sheet1!$B:$B", None, &mut f).as_deref(),
            Some("Sheet1!$C:$C")
        );
        assert_eq!(
            rewrite(
                "'売上 表'!$A$1:$D$1",
                None,
                &mut lines_edited("売上 表", &edit)
            )
            .as_deref(),
            Some("'売上 表'!$A$1:$E$1")
        );
    }

    #[test]
    fn cells_inserted_move_the_references_within_the_band() {
        let edit = LineEdit::insert_rows(2, 1).within(2, 3);
        let mut f = lines_edited("S", &edit);
        assert_eq!(
            rewrite("B2+A2+B1:C5+A1:D5", Some("S"), &mut f).as_deref(),
            Some("B3+A2+B1:C6+A1:D5")
        );
    }

    #[test]
    fn a_sheet_is_renamed_and_removed() {
        let mut f = sheet_renamed("Sheet1", "売上 表");
        assert_eq!(
            rewrite(
                "sheet1!A1+Sheet1:Sheet3!B2+Sheet1!Total+Sheet10!A1",
                None,
                &mut f
            )
            .as_deref(),
            Some("'売上 表'!A1+'売上 表:Sheet3'!B2+'売上 表'!Total+Sheet10!A1")
        );
        assert_eq!(
            rewrite("INDIRECT(\"Sheet1!A1\")+[1]Sheet1!A1", None, &mut f),
            None
        );
        let order = [
            "Sheet1".to_string(),
            "Sheet2".to_string(),
            "Sheet3".to_string(),
        ];
        let mut f = sheet_removed("Sheet1", &order);
        assert_eq!(
            rewrite(
                "Sheet1!$A$1+Sheet1:Sheet3!B2+Sheet2!A1+Sheet1!Total",
                None,
                &mut f
            )
            .as_deref(),
            Some("#REF!+Sheet2:Sheet3!B2+Sheet2!A1+#REF!")
        );
    }

    #[test]
    fn tables_are_renamed() {
        let renamed = [("表1".to_string(), "表1_2".to_string())];
        let mut f = tables_renamed(&renamed);
        assert_eq!(
            rewrite(
                "SUM(表1[金額])+表1[[#This Row],[数量]]+表10[金額]",
                None,
                &mut f
            )
            .as_deref(),
            Some("SUM(表1_2[金額])+表1_2[[#This Row],[数量]]+表10[金額]")
        );
    }
}
