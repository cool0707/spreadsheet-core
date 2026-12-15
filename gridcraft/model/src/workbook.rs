//! Workbooks.

use std::sync::Arc;

use gridcraft_core::DateSystem;

use crate::sheet::Sheet;
use crate::style::StyleTable;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalcMode {
    #[default]
    Automatic,
    AutomaticExceptTables,
    Manual,
}

/// The workbook's imported convention for cell references supplied as text to INDIRECT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndirectReferenceSyntax {
    ExcelA1,
    ExcelR1C1,
    CalcA1,
    CalcA1ExcelA1,
    Unspecified,
}

/// File › Options › Formulas › Calculation options, stored per workbook.
#[derive(Clone, Debug, PartialEq)]
pub struct CalcSettings {
    pub mode: CalcMode,
    /// Enable iterative calculation: circular references are calculated repeatedly instead of
    /// reporting an error.
    pub iterative: bool,
    /// Maximum Iterations, 1 to [`CalcSettings::MAX_ITERATIONS`].
    pub max_iterations: u32,
    /// Maximum Change: iteration stops once no value in a circular reference changes by more.
    pub max_change: f64,
    /// Use precision as displayed.
    pub precision_as_displayed: bool,
    /// The separate LibreOffice reference-string setting. Absent in ordinary Excel workbooks.
    pub indirect_reference_syntax: Option<IndirectReferenceSyntax>,
}

impl Default for CalcSettings {
    fn default() -> Self {
        CalcSettings {
            mode: CalcMode::Automatic,
            iterative: false,
            max_iterations: Self::DEFAULT_ITERATIONS,
            max_change: Self::DEFAULT_CHANGE,
            precision_as_displayed: false,
            indirect_reference_syntax: None,
        }
    }
}

impl CalcSettings {
    pub const DEFAULT_ITERATIONS: u32 = 100;
    pub const DEFAULT_CHANGE: f64 = 0.001;
    /// The largest Maximum Iterations Excel accepts.
    pub const MAX_ITERATIONS: u32 = 32_767;

    /// Sets Maximum Iterations, kept within 1 to [`CalcSettings::MAX_ITERATIONS`].
    pub fn set_max_iterations(&mut self, n: u32) {
        self.max_iterations = n.clamp(1, Self::MAX_ITERATIONS);
    }

    /// Sets Maximum Change (its magnitude); a value that isn't finite is ignored.
    pub fn set_max_change(&mut self, d: f64) {
        if d.is_finite() {
            self.max_change = d.abs();
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DefinedName {
    pub name: String,
    /// `None` = workbook scope; otherwise the sheet index.
    pub scope: Option<usize>,
    /// Formula text without `=` (`Sheet1!$A$1:$A$10`, `0.07`, `LAMBDA(x,x*2)`).
    pub formula: String,
    pub comment: String,
    pub hidden: bool,
}

/// One phonetic (furigana) run of a string item (`<rPh>`): the reading `text` and the range of the
/// base text it annotates.
///
/// `start` and `end` are zero-based offsets into the base text (`sb` and `eb` in the file) with
/// `start < end`; reading keeps them within the text's length in UTF-16 code units. Behaviour
/// reference: ISO/IEC 29500-1 §18.4.6 `rPh` and the Microsoft Learn `PhoneticRun` class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneticRun {
    pub start: u32,
    pub end: u32,
    pub text: String,
}

/// The `<phoneticPr>` of a string item: how its phonetic runs are displayed. `kind` (`type`) and
/// `alignment` only ever hold values ISO/IEC 29500-1 §18.18.57 `ST_PhoneticType` / §18.18.56
/// `ST_PhoneticAlignment` define, so damaged files cannot be written back invalid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneticProps {
    /// `fontId`: a required attribute, an index into the style sheet's fonts. A file without one
    /// gets 0 — the Normal style's font, which an out-of-range index falls back to anyway.
    pub font_id: u32,
    pub kind: Option<String>,
    pub alignment: Option<String>,
}

/// The phonetic (furigana) data of the string of one cell: its `<rPh>` runs, in document order,
/// and its `<phoneticPr>` when the file had one. A sheet keeps them by cell
/// ([`crate::Sheet::phonetics`]).
///
/// `text` is the string's base text, the text the runs are offsets into: the furigana are the
/// cell's while the cell holds that text as a constant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneticString {
    pub text: String,
    pub runs: Vec<PhoneticRun>,
    pub props: Option<PhoneticProps>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workbook {
    /// Sheets are shared between clones of the workbook; [`Workbook::sheet_mut`] copies one on
    /// its first change.
    pub sheets: Vec<Arc<Sheet>>,
    pub names: Vec<DefinedName>,
    pub styles: StyleTable,
    pub date_system: DateSystem,
    pub calc: CalcSettings,
    /// The file the workbook was opened from or last saved to: what CELL("filename") and
    /// INFO("directory") answer. `None` = no file yet.
    pub source_path: Option<std::path::PathBuf>,
}

impl Default for Workbook {
    fn default() -> Self {
        Workbook::new()
    }
}

impl Workbook {
    /// A new workbook with one sheet, "Sheet1".
    pub fn new() -> Workbook {
        Workbook {
            sheets: vec![Arc::new(Sheet::new("Sheet1"))],
            names: vec![],
            styles: StyleTable::default(),
            date_system: DateSystem::D1900,
            calc: CalcSettings::default(),
            source_path: None,
        }
    }
    pub fn sheet(&self, i: usize) -> Option<&Sheet> {
        self.sheets.get(i).map(|s| s.as_ref())
    }
    pub fn sheet_mut(&mut self, i: usize) -> Option<&mut Sheet> {
        self.sheets.get_mut(i).map(Arc::make_mut)
    }
    pub fn sheet_index(&self, name: &str) -> Option<usize> {
        self.sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
    }
    /// Finds a defined name visible from `sheet`: sheet scope first, then workbook scope.
    pub fn name(&self, name: &str, sheet: usize) -> Option<&DefinedName> {
        self.names
            .iter()
            .find(|n| n.scope == Some(sheet) && n.name.eq_ignore_ascii_case(name))
            .or_else(|| {
                self.names
                    .iter()
                    .find(|n| n.scope.is_none() && n.name.eq_ignore_ascii_case(name))
            })
    }
    /// Table by name across sheets: (sheet index, table index).
    pub fn table(&self, name: &str) -> Option<(usize, usize)> {
        for (si, s) in self.sheets.iter().enumerate() {
            if let Some(ti) = s
                .tables
                .iter()
                .position(|t| t.name.eq_ignore_ascii_case(name))
            {
                return Some((si, ti));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_the_sheet_is_found_before_one_of_the_workbook() {
        let mut book = Workbook::new();
        book.sheets.push(Arc::new(Sheet::new("Data")));
        let name = |scope, formula: &str| DefinedName {
            name: "Rate".into(),
            scope,
            formula: formula.into(),
            comment: String::new(),
            hidden: false,
        };
        book.names.push(name(None, "0.1"));
        book.names.push(name(Some(1), "0.2"));
        assert_eq!(
            book.name("rate", 0).map(|n| n.formula.as_str()),
            Some("0.1")
        );
        assert_eq!(
            book.name("RATE", 1).map(|n| n.formula.as_str()),
            Some("0.2")
        );
        assert!(book.name("Other", 0).is_none());
        assert_eq!(book.sheet_index("data"), Some(1));
    }

    #[test]
    fn a_changed_sheet_is_copied_and_the_others_stay_shared() {
        let a = Workbook::new();
        let mut b = a.clone();
        b.sheets.push(Arc::new(Sheet::new("Two")));
        let two = b.sheets.get(1).cloned();
        let mut c = b.clone();
        c.sheet_mut(0).map(|s| {
            s.set_value(
                gridcraft_core::CellRef::new(0, 0),
                gridcraft_core::Value::Number(1.0),
            )
        });
        assert!(
            a.sheets
                .first()
                .zip(c.sheets.first())
                .is_some_and(|(x, y)| !Arc::ptr_eq(x, y))
        );
        assert!(
            two.zip(c.sheets.get(1))
                .is_some_and(|(x, y)| Arc::ptr_eq(&x, y))
        );
        assert_eq!(a.sheet(0).map(|s| s.cells.len()), Some(0));
    }
}
