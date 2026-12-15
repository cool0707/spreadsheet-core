//! xljs: the engine over cells it does not hold itself. This file is xljs's.
//!
//! `MapBook` is a second implementation of [`BookRead`], [`BookWrite`] and [`BookInfo`], as unlike the model's own
//! as a host's is: the cells are in hash maps, their values in a type of its own (converted for
//! each visit), and what is not a cell (sheets, names, a table, merged cells, hidden rows,
//! formats, settings) is in a `Plan` of its own: it holds no `Workbook` and no `Sheet`. The same
//! edits and calculations run on it and on a `Workbook`, and every cell must show the same.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gridcraft_core::{Array, CellError, CellRef, DateSystem, RangeRef, Value};
use gridcraft_formula::Expr;
use gridcraft_model::{
    CalcSettings, Cell, Formula, PhoneticProps, PhoneticRun, PhoneticString, Workbook,
};

use crate::book::{BookRead, BookWrite, CellView, FormulaData, with_cell};
use crate::story::{Edit, FILE, SALES, at, range, story};
use crate::{BookInfo, Calc, Key, NameInfo, PhoneticInfo, PhoneticKind, PhoneticSpan, TableInfo};

/// A value as `MapBook` keeps it.
#[derive(Clone, Debug, PartialEq)]
enum Plain {
    Number(f64),
    Text(String),
    Logical(bool),
    Error(CellError),
}

fn plain(v: &Value) -> Option<Plain> {
    match v {
        Value::Empty => None,
        Value::Number(n) => Some(Plain::Number(*n)),
        Value::Text(t) => Some(Plain::Text(t.to_string())),
        Value::Bool(b) => Some(Plain::Logical(*b)),
        Value::Error(e) => Some(Plain::Error(*e)),
        // No cell holds an array: the engine stores its first value and spills the rest.
        Value::Array(_) => Some(Plain::Error(CellError::Value)),
    }
}

fn value(p: Option<&Plain>) -> Value {
    match p {
        None => Value::Empty,
        Some(Plain::Number(n)) => Value::Number(*n),
        Some(Plain::Text(t)) => Value::text(t.as_str()),
        Some(Plain::Logical(b)) => Value::Bool(*b),
        Some(Plain::Error(e)) => Value::Error(*e),
    }
}

/// A formula as `MapBook` keeps it.
struct Rule {
    source: String,
    tree: Option<Arc<Expr>>,
    entered_in: Option<RangeRef>,
}

impl FormulaData for Rule {
    fn expr(&self) -> Option<Arc<Expr>> {
        self.tree.clone()
    }
    fn text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.source)
    }
    fn array(&self) -> Option<RangeRef> {
        self.entered_in
    }
}

#[derive(Default)]
struct Slot {
    value: Option<Plain>,
    rule: Option<Rule>,
}

/// A table as `MapBook` keeps it: the `Table` the engine reads is built for each call.
struct Grid {
    sheet: usize,
    name: &'static str,
    range: RangeRef,
    columns: Vec<&'static str>,
}

/// What `MapBook` knows of its workbook apart from the cells.
#[derive(Default)]
struct Plan {
    sheets: Vec<&'static str>,
    /// Name, scope, formula.
    names: Vec<(&'static str, Option<usize>, &'static str)>,
    grids: Vec<Grid>,
    merged: Vec<(usize, RangeRef)>,
    hidden_rows: HashSet<(usize, u32)>,
    /// The rows (sheet, first, last) a filter with a criterion may hide.
    filter_rows: Vec<(usize, u32, u32)>,
    /// Column widths in characters; 8.43 for the others.
    widths: HashMap<(usize, u32), f64>,
    protected: HashSet<usize>,
    formats: HashMap<Key, &'static str>,
    unlocked: HashSet<Key>,
    concealed: HashSet<Key>,
    round_as_shown: bool,
    file: Option<PathBuf>,
}

struct MapBook {
    plan: Plan,
    slots: HashMap<Key, Slot>,
    /// `None`: an empty value, spilled like any other.
    spilled: HashMap<Key, Option<Plain>>,
    areas: HashMap<Key, RangeRef>,
    /// The furigana of cells: the text they are of, its reading, whether shown in hiragana.
    readings: HashMap<Key, (String, String, bool)>,
}

impl MapBook {
    fn visit(&self, k: Key, f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool) -> bool {
        let Some(slot) = self.slots.get(&k) else {
            return true;
        };
        let v = value(slot.value.as_ref());
        f(
            k.1,
            CellView {
                value: &v,
                formula: slot.rule.as_ref().map(|r| r as &dyn FormulaData),
            },
        )
    }

    /// The stored cells of `sheet` that `keep` takes, row by row.
    fn ordered(&self, sheet: usize, keep: impl Fn(CellRef) -> bool) -> Vec<CellRef> {
        let mut at: Vec<CellRef> = self
            .slots
            .keys()
            .filter(|k| k.0 == sheet && keep(k.1))
            .map(|k| k.1)
            .collect();
        at.sort();
        at
    }
}

impl Plan {
    fn exists(&self, sheet: usize) -> bool {
        sheet < self.sheets.len()
    }
    /// The `i`th table of the plan, which numbers its tables through all the sheets.
    fn table_info(&self, i: usize) -> TableInfo {
        let g = &self.grids[i];
        TableInfo {
            sheet: g.sheet,
            index: i,
            range: g.range,
            header_row: true,
            totals_row: false,
            columns: g.columns.len(),
        }
    }
}

impl BookInfo for MapBook {
    fn sheet_count(&self) -> usize {
        self.plan.sheets.len()
    }
    fn sheet_index(&self, name: &str) -> Option<usize> {
        self.plan
            .sheets
            .iter()
            .position(|s| s.eq_ignore_ascii_case(name))
    }
    fn sheet_name(&self, sheet: usize) -> Option<Cow<'_, str>> {
        self.plan.sheets.get(sheet).map(|s| Cow::Borrowed(*s))
    }
    fn date_system(&self) -> DateSystem {
        DateSystem::default()
    }
    fn calc_settings(&self) -> CalcSettings {
        CalcSettings {
            precision_as_displayed: self.plan.round_as_shown,
            ..CalcSettings::default()
        }
    }
    fn name(&self, name: &str, sheet: usize) -> Option<NameInfo<'_>> {
        let names = &self.plan.names;
        let found = |scope: Option<usize>| {
            names
                .iter()
                .find(|n| n.1 == scope && n.0.eq_ignore_ascii_case(name))
        };
        let (_, scope, formula) = found(Some(sheet)).or_else(|| found(None))?;
        Some(NameInfo {
            formula: Cow::Borrowed(*formula),
            scope: *scope,
        })
    }
    fn table(&self, name: &str) -> Option<TableInfo> {
        let i = self
            .plan
            .grids
            .iter()
            .position(|g| g.name.eq_ignore_ascii_case(name))?;
        Some(self.plan.table_info(i))
    }
    fn table_at(&self, sheet: usize, c: CellRef) -> Option<TableInfo> {
        let i = self
            .plan
            .grids
            .iter()
            .position(|g| g.sheet == sheet && g.range.contains(c))?;
        Some(self.plan.table_info(i))
    }
    fn table_column(&self, table: &TableInfo, name: &str) -> Option<usize> {
        self.plan
            .grids
            .get(table.index)?
            .columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case(name))
    }
    fn merged_in(&self, sheet: usize, range: RangeRef) -> bool {
        self.plan
            .merged
            .iter()
            .any(|(s, m)| *s == sheet && m.intersects(&range))
    }
    fn row_hidden(&self, sheet: usize, row: u32) -> bool {
        self.plan.hidden_rows.contains(&(sheet, row))
    }
    fn row_filtered(&self, sheet: usize, row: u32) -> bool {
        self.row_hidden(sheet, row)
            && self
                .plan
                .filter_rows
                .iter()
                .any(|(s, first, last)| *s == sheet && (*first..=*last).contains(&row))
    }
    fn column_width(&self, sheet: usize, col: u32) -> f64 {
        self.plan.widths.get(&(sheet, col)).copied().unwrap_or(8.43)
    }
    fn sheet_protected(&self, sheet: usize) -> bool {
        self.plan.protected.contains(&sheet)
    }
    fn number_format(&self, sheet: usize, c: CellRef) -> Cow<'_, str> {
        let general = if self.plan.exists(sheet) {
            "General"
        } else {
            ""
        };
        Cow::Borrowed(
            self.plan
                .formats
                .get(&(sheet, c))
                .copied()
                .unwrap_or(general),
        )
    }
    fn cell_locked(&self, sheet: usize, c: CellRef) -> bool {
        self.plan.exists(sheet) && !self.plan.unlocked.contains(&(sheet, c))
    }
    fn formula_hidden(&self, sheet: usize, c: CellRef) -> bool {
        self.plan.concealed.contains(&(sheet, c))
    }
    fn source_path(&self) -> Option<&Path> {
        self.plan.file.as_deref()
    }
    fn phonetic(&self, sheet: usize, c: CellRef) -> Option<PhoneticInfo<'_>> {
        let (text, reading, hiragana) = self.readings.get(&(sheet, c))?;
        let slot = self
            .slots
            .get(&(sheet, c))
            .filter(|slot| slot.rule.is_none())?;
        if !matches!(&slot.value, Some(Plain::Text(t)) if t == text) {
            return None;
        }
        let end = text.encode_utf16().count() as u32;
        Some(PhoneticInfo {
            spans: vec![PhoneticSpan {
                start: 0,
                end,
                reading: Cow::Borrowed(reading.as_str()),
            }],
            kind: if *hiragana {
                PhoneticKind::Hiragana
            } else {
                PhoneticKind::FullwidthKatakana
            },
        })
    }
}

impl BookRead for MapBook {
    fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
        self.visit((sheet, c), &mut |_, view| {
            f(view);
            true
        });
    }
    fn walk(
        &self,
        sheet: usize,
        range: RangeRef,
        f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool,
    ) {
        for c in self.ordered(sheet, |c| range.contains(c)) {
            if !self.visit((sheet, c), f) {
                break;
            }
        }
    }
    fn used_range(&self, sheet: usize) -> Option<RangeRef> {
        let cells = self
            .slots
            .keys()
            .filter(|k| k.0 == sheet)
            .map(|k| RangeRef::new(k.1, k.1));
        let areas = self
            .areas
            .iter()
            .filter(|(k, _)| k.0 == sheet)
            .map(|(_, r)| *r);
        cells.chain(areas).reduce(|a, b| a.union(&b))
    }
    fn spilled(&self, sheet: usize, c: CellRef) -> Option<Value> {
        self.spilled.get(&(sheet, c)).map(|p| value(p.as_ref()))
    }
    fn walk_spilled(
        &self,
        sheet: usize,
        range: RangeRef,
        f: &mut dyn FnMut(CellRef, &Value) -> bool,
    ) {
        let mut at: Vec<CellRef> = self
            .spilled
            .keys()
            .filter(|k| k.0 == sheet && range.contains(k.1))
            .map(|k| k.1)
            .collect();
        at.sort();
        for c in at {
            if !f(
                c,
                &value(self.spilled.get(&(sheet, c)).and_then(Option::as_ref)),
            ) {
                break;
            }
        }
    }
    fn spill_area(&self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        self.areas.get(&(sheet, anchor)).copied()
    }
    fn walk_spill_areas(&self, sheet: usize, f: &mut dyn FnMut(CellRef, RangeRef) -> bool) {
        let mut all: Vec<(CellRef, RangeRef)> = self
            .areas
            .iter()
            .filter(|(k, _)| k.0 == sheet)
            .map(|(k, r)| (k.1, *r))
            .collect();
        all.sort_by_key(|(anchor, _)| *anchor);
        for (anchor, area) in all {
            if !f(anchor, area) {
                break;
            }
        }
    }
}

impl BookWrite for MapBook {
    fn set_value(&mut self, sheet: usize, c: CellRef, v: Value) -> Option<bool> {
        let slot = self.slots.get_mut(&(sheet, c))?;
        let new = plain(&v);
        let changed = slot.value != new;
        slot.value = new;
        Some(changed)
    }
    fn set_formula(&mut self, sheet: usize, c: CellRef, formula: Formula) -> bool {
        let Some(slot) = self.slots.get_mut(&(sheet, c)) else {
            return false;
        };
        slot.rule = Some(Rule {
            tree: formula.expr_arc(),
            source: formula.text,
            entered_in: formula.array,
        });
        true
    }
    fn set_spill(&mut self, sheet: usize, anchor: CellRef, area: RangeRef, values: &Array) {
        for (i, c) in area.iter().enumerate().skip(1) {
            self.spilled
                .insert((sheet, c), values.data.get(i).and_then(plain));
        }
        self.areas.insert((sheet, anchor), area);
    }
    fn remove_spill(&mut self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
        let area = self.areas.remove(&(sheet, anchor))?;
        self.spilled
            .retain(|k, _| k.0 != sheet || !area.contains(k.1));
        Some(area)
    }
    fn clear_spills(&mut self, sheet: usize) {
        self.spilled.retain(|k, _| k.0 != sheet);
        self.areas.retain(|k, _| k.0 != sheet);
    }
}

impl Edit for MapBook {
    fn new_book() -> Self {
        let plan = Plan {
            sheets: vec!["Sheet1", "Data"],
            names: vec![
                ("Rate", None, "0.5"),
                ("First", None, "$A$1"),
                ("Top", Some(1), "$A$2"),
            ],
            grids: vec![Grid {
                sheet: 0,
                name: "Sales",
                range: range("O1:R5"),
                columns: SALES.to_vec(),
            }],
            merged: vec![(0, range("U1:V2"))],
            hidden_rows: [(0, 2), (0, 7)].into(),
            // The data rows of the table, whose filter has a criterion.
            filter_rows: vec![(0, 1, 4)],
            widths: [((0, 1), 0.0), ((0, 2), 13.57)].into(),
            protected: [1].into(),
            formats: [
                ((0, at("A1")), "0.00"),
                ((0, at("B1")), "yyyy/mm/dd"),
                ((0, at("N1")), "0.0"),
            ]
            .into(),
            unlocked: [(0, at("A2"))].into(),
            concealed: [(1, at("C1"))].into(),
            round_as_shown: true,
            file: Some(FILE.into()),
        };
        MapBook {
            plan,
            slots: HashMap::new(),
            spilled: HashMap::new(),
            areas: HashMap::new(),
            readings: HashMap::new(),
        }
    }
    fn put(&mut self, sheet: usize, at: CellRef, input: &str, array: Option<RangeRef>) {
        if input.is_empty() {
            self.slots.remove(&(sheet, at));
        } else if let Some(body) = input.strip_prefix('=') {
            let tree = gridcraft_formula::parse(body).ok().map(Arc::new);
            let source = tree
                .as_ref()
                .map_or_else(|| body.to_string(), |e| gridcraft_formula::print(e));
            self.slots.insert(
                (sheet, at),
                Slot {
                    value: None,
                    rule: Some(Rule {
                        source,
                        tree,
                        entered_in: array,
                    }),
                },
            );
        } else {
            let value = Some(
                input
                    .parse()
                    .map_or_else(|_| Plain::Text(input.to_string()), Plain::Number),
            );
            self.slots.insert((sheet, at), Slot { value, rule: None });
        }
    }
    fn furigana(&mut self, sheet: usize, at: CellRef, reading: &str, hiragana: bool) {
        if let Some(Slot {
            value: Some(Plain::Text(text)),
            rule: None,
        }) = self.slots.get(&(sheet, at))
        {
            self.readings
                .insert((sheet, at), (text.clone(), reading.to_string(), hiragana));
        }
    }
}

#[test]
fn the_engine_calculates_cells_it_does_not_hold() {
    let (model, map) = (story::<Workbook>(), story::<MapBook>());
    assert_eq!(model.len(), map.len());
    for (a, b) in model.iter().zip(&map) {
        assert_eq!(a.1, b.1, "{}: what the cells show", a.0);
        assert_eq!(a.2, b.2, "{}: what the engine reports", a.0);
    }
    // The story is the one it is meant to be.
    let cell = |step: usize, sheet: usize, name: &str| {
        let found = model
            .get(step)
            .and_then(|s| s.1.iter().find(|(si, c, _)| *si == sheet && c == name));
        found.map_or(Value::Empty, |(_, _, v)| v.clone())
    };
    assert_eq!(cell(0, 0, "D1"), Value::Number(110.0));
    assert_eq!(cell(0, 0, "G4"), Value::Number(8.0), "a spilled value");
    assert_eq!(cell(0, 0, "H1"), Value::Number(36.0));
    assert_eq!(cell(0, 0, "J1"), Value::Error(CellError::Spill));
    assert_eq!(cell(0, 0, "L1"), Value::Error(CellError::Circ));
    assert_eq!(
        cell(0, 0, "M4"),
        Value::Error(CellError::NA),
        "a legacy array formula fills the range it was entered in"
    );
    assert_eq!(
        cell(0, 0, "E1"),
        Value::Number(110.0 + 36.0 + 50.0 + 1.0),
        "read on demand, out of order"
    );
    assert_eq!(
        cell(0, 1, "D4"),
        Value::Number(4.0),
        "a spill on the other sheet"
    );
    assert_eq!(cell(1, 0, "D1"), Value::Number(149.0));
    assert_eq!(cell(1, 0, "K1"), Value::Error(CellError::Name));
    assert_eq!(
        cell(2, 0, "J3"),
        Value::Number(3.0),
        "the spill is laid out once nothing is in its way"
    );
    assert_eq!(
        cell(2, 0, "G4"),
        Value::Empty,
        "the smaller spill left the cell"
    );
    assert_eq!(
        cell(3, 0, "I1"),
        Value::Error(CellError::Spill),
        "a pasted value blocks the spill"
    );
    assert_eq!(cell(4, 0, "I2"), Value::Empty);
    assert_eq!(cell(4, 0, "L1"), Value::Number(6.0));
    assert_eq!(cell(0, 1, "G9"), Value::Empty, "a blank cell of the pivot");
    assert_eq!(cell(0, 1, "E9"), Value::Error(CellError::Spill));
    assert!(
        model.get(5).is_some_and(|s| s.2.starts_with("[] ")),
        "{:?}",
        model.get(5).map(|s| &s.2)
    );
    assert_eq!(
        model.get(4).map(|s| &s.1),
        model.get(6).map(|s| &s.1),
        "calculating everything again changes nothing"
    );
    // What the book was asked for.
    let text = |s: &str| Value::text(s);
    assert_eq!(
        cell(0, 0, "A17"),
        Value::Number(5.0),
        "a name of the workbook"
    );
    assert_eq!(
        (cell(0, 0, "A18"), cell(0, 1, "E1")),
        (Value::Number(1.0), Value::Number(0.0)),
        "its reference is on the sheet that uses it"
    );
    assert_eq!(
        cell(1, 0, "A18"),
        Value::Number(40.0),
        "a formula with a name follows the cell the name refers to"
    );
    assert_eq!(
        cell(0, 0, "A19"),
        Value::Number(100.0),
        "a name of another sheet, with the sheet"
    );
    assert_eq!(
        cell(0, 0, "A20"),
        Value::Error(CellError::Name),
        "and without it"
    );
    assert_eq!(
        cell(0, 0, "B17"),
        Value::Number(100.0),
        "a column of the table"
    );
    assert_eq!(
        cell(0, 0, "B18"),
        text("4x4"),
        "the table by its name, in either case"
    );
    assert_eq!(cell(0, 0, "B19"), text("Price"));
    assert_eq!(cell(0, 0, "B20"), Value::Number(300.0));
    assert_eq!(
        cell(0, 0, "Q4"),
        Value::Number(60.0),
        "this row of the table the formula is in"
    );
    assert_eq!(
        cell(0, 0, "C17"),
        Value::Number(80.0),
        "SUBTOTAL leaves out the row the filter hides"
    );
    assert_eq!(
        cell(0, 0, "C18"),
        Value::Number(44.0),
        "109 leaves out the row hidden by hand too"
    );
    assert_eq!(cell(0, 0, "C19"), Value::Number(52.0), "9 does not");
    assert_eq!(cell(0, 0, "C20"), Value::Number(44.0));
    assert_eq!(cell(0, 0, "D17"), text("F2"), "CELL(\"format\")");
    assert_eq!(cell(0, 0, "D18"), text("D1G"));
    assert_eq!(
        cell(0, 0, "D19"),
        text("01"),
        "an unlocked cell and a locked one"
    );
    assert_eq!(
        cell(0, 0, "D20"),
        text("0/14/8"),
        "a hidden column, a wide one, one as it comes"
    );
    assert_eq!(
        cell(0, 0, "E17"),
        text(
            &Path::new("/books")
                .join("[budget.xlsx]Data")
                .to_string_lossy()
        )
    );
    assert_eq!(
        cell(0, 0, "E18"),
        text("hidden=SUM(A1:B10)"),
        "a hidden formula on a protected sheet"
    );
    assert_eq!(cell(0, 0, "E19"), text("222"));
    assert_eq!(
        cell(0, 0, "E20"),
        text("トウキョウひがしきょうpear"),
        "the furigana of two cells with the same text, and a text without any"
    );
    assert_eq!(
        cell(0, 0, "N1"),
        Value::Number(3.3),
        "precision as displayed"
    );
    assert_eq!(
        cell(0, 0, "R2"),
        Value::Error(CellError::Spill),
        "no array spills from a table"
    );
    assert_eq!(
        cell(0, 0, "T1"),
        Value::Error(CellError::Spill),
        "nor over merged cells"
    );
}

/// What the provided methods of [`BookRead`] work out is what the model's own lookups give.
#[test]
fn the_provided_lookups_agree_with_the_models() {
    let mut book = Workbook::new();
    book.put(0, at("A1"), "=SEQUENCE(2)", None);
    book.put(0, at("B1"), "=SUM(", None);
    book.put(0, at("C1"), "text", None);
    book.put(
        0,
        at("D1"),
        "=A1:A2",
        Some(RangeRef::new(at("D1"), at("D2"))),
    );
    Calc::new().recalc_all(&mut book);
    /// The workbook through the required methods only.
    struct Bare(Workbook);
    impl BookInfo for Bare {
        fn sheet_count(&self) -> usize {
            self.0.sheet_count()
        }
        fn sheet_index(&self, name: &str) -> Option<usize> {
            BookInfo::sheet_index(&self.0, name)
        }
        fn sheet_name(&self, sheet: usize) -> Option<Cow<'_, str>> {
            self.0.sheet_name(sheet)
        }
        fn date_system(&self) -> DateSystem {
            BookInfo::date_system(&self.0)
        }
        fn calc_settings(&self) -> CalcSettings {
            self.0.calc_settings()
        }
        fn name(&self, name: &str, sheet: usize) -> Option<NameInfo<'_>> {
            BookInfo::name(&self.0, name, sheet)
        }
        fn table(&self, name: &str) -> Option<TableInfo> {
            BookInfo::table(&self.0, name)
        }
        fn table_at(&self, sheet: usize, c: CellRef) -> Option<TableInfo> {
            self.0.table_at(sheet, c)
        }
        fn table_column(&self, table: &TableInfo, name: &str) -> Option<usize> {
            self.0.table_column(table, name)
        }
        fn merged_in(&self, sheet: usize, range: RangeRef) -> bool {
            self.0.merged_in(sheet, range)
        }
        fn row_hidden(&self, sheet: usize, row: u32) -> bool {
            self.0.row_hidden(sheet, row)
        }
        fn row_filtered(&self, sheet: usize, row: u32) -> bool {
            self.0.row_filtered(sheet, row)
        }
        fn column_width(&self, sheet: usize, col: u32) -> f64 {
            self.0.column_width(sheet, col)
        }
        fn sheet_protected(&self, sheet: usize) -> bool {
            self.0.sheet_protected(sheet)
        }
        fn number_format(&self, sheet: usize, c: CellRef) -> Cow<'_, str> {
            self.0.number_format(sheet, c)
        }
        fn cell_locked(&self, sheet: usize, c: CellRef) -> bool {
            self.0.cell_locked(sheet, c)
        }
        fn formula_hidden(&self, sheet: usize, c: CellRef) -> bool {
            self.0.formula_hidden(sheet, c)
        }
    }
    impl BookRead for Bare {
        fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
            self.0.cell(sheet, c, f);
        }
        fn walk(
            &self,
            sheet: usize,
            range: RangeRef,
            f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool,
        ) {
            self.0.walk(sheet, range, f);
        }
        fn used_range(&self, sheet: usize) -> Option<RangeRef> {
            BookRead::used_range(&self.0, sheet)
        }
        fn spilled(&self, sheet: usize, c: CellRef) -> Option<Value> {
            self.0.spilled(sheet, c)
        }
        fn walk_spilled(
            &self,
            sheet: usize,
            range: RangeRef,
            f: &mut dyn FnMut(CellRef, &Value) -> bool,
        ) {
            self.0.walk_spilled(sheet, range, f);
        }
        fn spill_area(&self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
            self.0.spill_area(sheet, anchor)
        }
        fn walk_spill_areas(&self, sheet: usize, f: &mut dyn FnMut(CellRef, RangeRef) -> bool) {
            self.0.walk_spill_areas(sheet, f);
        }
    }
    impl BookWrite for Bare {
        fn set_value(&mut self, sheet: usize, c: CellRef, value: Value) -> Option<bool> {
            self.0.set_value(sheet, c, value)
        }
        fn set_formula(&mut self, sheet: usize, c: CellRef, formula: Formula) -> bool {
            self.0.set_formula(sheet, c, formula)
        }
        fn set_spill(&mut self, sheet: usize, anchor: CellRef, area: RangeRef, values: &Array) {
            self.0.set_spill(sheet, anchor, area, values);
        }
        fn remove_spill(&mut self, sheet: usize, anchor: CellRef) -> Option<RangeRef> {
            self.0.remove_spill(sheet, anchor)
        }
        fn clear_spills(&mut self, sheet: usize) {
            self.0.clear_spills(sheet);
        }
    }
    let bare = Bare(book.clone());
    let mut walked = Vec::new();
    bare.walk_sheet(0, &mut |c, _| {
        walked.push(c);
        true
    });
    assert_eq!(walked, [at("A1"), at("B1"), at("C1"), at("D1")]);
    for name in ["A1", "A2", "B1", "C1", "D1", "D2", "E9"] {
        let c = at(name);
        let cell = book.sheet(0).and_then(|s| s.cell(c));
        assert_eq!(
            bare.value(0, c),
            book.sheet(0).map(|s| s.value(c)).unwrap_or_default(),
            "{name}"
        );
        assert_eq!(bare.value(0, c), book.value(0, c), "{name}");
        assert_eq!(
            with_cell(&bare, 0, c, |x| x.value.clone()),
            cell.map(|x| x.value.clone()),
            "{name}"
        );
        assert_eq!(
            bare.has_content(0, c),
            cell.is_some_and(Cell::has_content),
            "{name}"
        );
        assert_eq!(
            with_cell(&bare, 0, c, |x| x.formula.is_some()).unwrap_or(false),
            cell.is_some_and(|x| x.formula.is_some()),
            "{name}"
        );
        assert_eq!(
            bare.formula_expr(0, c),
            cell.and_then(|x| x.formula.as_ref())
                .and_then(|f| f.expr_arc()),
            "{name}"
        );
        assert_eq!(
            bare.formula_text(0, c),
            cell.and_then(|x| x.formula.as_ref())
                .map(|f| f.text.clone()),
            "{name}"
        );
        assert_eq!(
            bare.formula_array(0, c),
            cell.and_then(|x| x.formula.as_ref()).and_then(|f| f.array),
            "{name}"
        );
    }
    assert_eq!(bare.value(0, at("A2")), Value::Number(2.0));
    assert!(
        with_cell(&bare, 0, at("B1"), |x| x.formula.is_some()) == Some(true)
            && bare.formula_expr(0, at("B1")).is_none()
    );
    assert_eq!(
        bare.value(5, at("A1")),
        Value::Empty,
        "a sheet that does not exist has no cells"
    );
}

/// Probe: the cost of the paths that read and write cells.
/// `cargo test -p gridcraft-calc --release -- --ignored --nocapture cell_access_probe`
#[test]
#[ignore = "a measurement"]
#[allow(clippy::disallowed_methods)]
fn cell_access_probe() {
    use std::time::Instant;
    fn best(n: usize, mut f: impl FnMut() -> std::time::Duration) -> std::time::Duration {
        (0..n).map(|_| f()).min().unwrap_or_default()
    }
    let put = |book: &mut Workbook, r: u32, c: u32, text: &str| {
        let cell = if text.starts_with('=') {
            Cell::formula(Formula::new(text))
        } else {
            Cell::value(Value::Number(text.parse().unwrap()))
        };
        book.sheet_mut(0)
            .unwrap()
            .cells
            .set(CellRef::new(r, c), cell);
    };
    // Rows of six numbers and a SUM of each; a running total down a column.
    let rows = 200_000u32;
    let mut book = Workbook::new();
    for r in 0..rows {
        for c in 0..6 {
            put(&mut book, r, c, &format!("{}", r % 97 + c));
        }
        put(&mut book, r, 6, &format!("=SUM(A{0}:F{0})", r + 1));
        put(
            &mut book,
            r,
            7,
            &if r == 0 {
                "=G1".to_string()
            } else {
                format!("=H{}+G{}", r, r + 1)
            },
        );
    }
    let mut calc = Calc::new();
    let t = best(5, || {
        let s = Instant::now();
        calc.rebuild(&book);
        s.elapsed()
    });
    eprintln!("rebuild, 400k formulas: {t:?}");
    let t = best(5, || {
        let s = Instant::now();
        calc.recalc_all(&mut book);
        s.elapsed()
    });
    eprintln!("recalc_all, 400k formulas: {t:?}");
    let changed: Vec<(usize, CellRef)> = (0..rows).map(|r| (0, CellRef::new(r, 2))).collect();
    let mut n = 0.0;
    let t = best(5, || {
        n += 1.0;
        for k in &changed {
            book.sheet_mut(0)
                .unwrap()
                .cells
                .set(k.1, Cell::value(Value::Number(n)));
        }
        let s = Instant::now();
        calc.cells_changed(&mut book, &changed);
        s.elapsed()
    });
    eprintln!("cells_changed, 200k values: {t:?}");
    let t = best(9, || {
        n += 1.0;
        put(&mut book, 0, 0, &format!("{n}"));
        let s = Instant::now();
        calc.cells_changed(&mut book, &[(0, CellRef::new(0, 0))]);
        s.elapsed()
    });
    eprintln!("cells_changed, one value above a 200k chain: {t:?}");
    // Growing sums, arrays read whole, and lookups.
    let mut book = Workbook::new();
    let rows = 4_000u32;
    for r in 0..rows {
        put(&mut book, r, 0, &format!("{}", (r * 7919) % 1000));
        put(&mut book, r, 1, &format!("=SUM(A$1:A{})", r + 1));
        put(&mut book, r, 2, &format!("=SUMPRODUCT(A$1:A${rows}*2)"));
        put(
            &mut book,
            r,
            3,
            &format!("=COUNTIF(A$1:A${rows},A{})", r + 1),
        );
        put(
            &mut book,
            r,
            4,
            &format!("=MATCH(A{},B$1:B${rows},0)", r + 1),
        );
    }
    let mut calc = Calc::new();
    let t = best(5, || {
        let s = Instant::now();
        calc.recalc_all(&mut book);
        s.elapsed()
    });
    eprintln!("recalc_all, 16k range formulas over 4k rows: {t:?}");
    // A large spill laid out, laid out again unchanged, and read.
    let mut book = Workbook::new();
    put(&mut book, 0, 0, "=SEQUENCE(1000,500)");
    put(&mut book, 0, 600, "=SUM(A1:SF1000)");
    put(&mut book, 1, 600, "=COUNT(A1#)");
    let mut calc = Calc::new();
    let s = Instant::now();
    calc.recalc_all(&mut book);
    eprintln!("recalc_all, a 500k spill, first: {:?}", s.elapsed());
    let t = best(5, || {
        let s = Instant::now();
        calc.recalc_all(&mut book);
        s.elapsed()
    });
    eprintln!("recalc_all, a 500k spill, again: {t:?}");
    let t = best(5, || {
        let s = Instant::now();
        calc.cells_changed(&mut book, &[(0, CellRef::new(0, 0))]);
        s.elapsed()
    });
    eprintln!("cells_changed, the anchor of a 500k spill: {t:?}");
    assert_eq!(
        book.sheet(0).map(|s| s.value(CellRef::new(1, 600))),
        Some(Value::Number(500_000.0))
    );
    // What is asked of the book: hidden rows (SUBTOTAL asks per row), names, sheet names.
    let mut book = Workbook::new();
    let rows = 200_000u32;
    for r in 0..rows {
        put(&mut book, r, 0, &format!("{}", r % 97));
        if r < 20_000 {
            put(&mut book, r, 2, &format!("=Rate*A{}", r + 1));
            put(&mut book, r, 3, &format!("=Sheet1!A{}+1", r + 1));
        }
        if r % 3 == 0 {
            book.sheet_mut(0).unwrap().rows.entry(r).or_default().hidden = true;
        }
    }
    for r in 0..20 {
        put(&mut book, r, 1, &format!("=SUBTOTAL(109,A1:A{})", rows - r));
    }
    book.names.push(gridcraft_model::DefinedName {
        name: "Rate".into(),
        scope: None,
        formula: "0.07".into(),
        comment: String::new(),
        hidden: false,
    });
    let mut calc = Calc::new();
    let t = best(5, || {
        let s = Instant::now();
        calc.recalc_all(&mut book);
        s.elapsed()
    });
    eprintln!("recalc_all, 20 SUBTOTALs of 200k rows, 20k names, 20k sheet references: {t:?}");
}

/// Probe: precision as displayed, which asks for the format of each result.
/// `cargo test -p gridcraft-calc --release -- --ignored --nocapture precision_probe`
#[test]
#[ignore = "a measurement"]
#[allow(clippy::disallowed_methods)]
fn precision_probe() {
    let rows = 200_000u32;
    let mut book = Workbook::new();
    book.calc.precision_as_displayed = true;
    let fixed = book.styles.derive(gridcraft_model::StyleId::DEFAULT, |s| {
        s.num_fmt = gridcraft_model::NumFmt::new("0.00")
    });
    let sh = book.sheet_mut(0).unwrap();
    for r in 0..rows {
        sh.cells
            .set(CellRef::new(r, 0), Cell::value(Value::Number(r as f64)));
        sh.cells.set(
            CellRef::new(r, 1),
            Cell {
                style: fixed,
                ..Cell::formula(Formula::new(&format!("=A{}/3", r + 1)))
            },
        );
        sh.cells.set(
            CellRef::new(r, 2),
            Cell::formula(Formula::new(&format!("=B{}*3", r + 1))),
        );
    }
    let mut calc = Calc::new();
    let t = (0..7)
        .map(|_| {
            let s = std::time::Instant::now();
            calc.recalc_all(&mut book);
            s.elapsed()
        })
        .min()
        .unwrap_or_default();
    eprintln!("recalc_all, precision as displayed, 400k formulas: {t:?}");
    assert_eq!(
        book.sheet(0).map(|s| s.value(CellRef::new(10, 1))),
        Some(Value::Number(3.33))
    );
}

/// A formula evaluated on the side reads a book that cannot be written to, and gets the time,
/// the user-defined functions, the double-byte setting and the random numbers of the `Calc`.
#[test]
fn a_formula_on_the_side_reads_a_read_only_book_with_the_settings_of_the_calc() {
    use crate::{UserCall, UserFunctions, UserFunctionsSlot};

    /// One sheet with a text in A1; no way to write.
    struct ReadOnly(Value);
    impl BookInfo for ReadOnly {
        fn sheet_count(&self) -> usize {
            1
        }
        fn sheet_index(&self, name: &str) -> Option<usize> {
            name.eq_ignore_ascii_case("Sheet1").then_some(0)
        }
        fn sheet_name(&self, sheet: usize) -> Option<Cow<'_, str>> {
            (sheet == 0).then_some(Cow::Borrowed("Sheet1"))
        }
        fn date_system(&self) -> DateSystem {
            DateSystem::D1900
        }
        fn calc_settings(&self) -> CalcSettings {
            CalcSettings::default()
        }
        fn name(&self, _name: &str, _sheet: usize) -> Option<NameInfo<'_>> {
            None
        }
        fn table(&self, _name: &str) -> Option<TableInfo> {
            None
        }
        fn table_at(&self, _sheet: usize, _c: CellRef) -> Option<TableInfo> {
            None
        }
        fn table_column(&self, _table: &TableInfo, _name: &str) -> Option<usize> {
            None
        }
        fn merged_in(&self, _sheet: usize, _range: RangeRef) -> bool {
            false
        }
        fn row_hidden(&self, _sheet: usize, _row: u32) -> bool {
            false
        }
        fn row_filtered(&self, _sheet: usize, _row: u32) -> bool {
            false
        }
        fn column_width(&self, _sheet: usize, _col: u32) -> f64 {
            8.43
        }
        fn sheet_protected(&self, _sheet: usize) -> bool {
            false
        }
        fn number_format(&self, _sheet: usize, _c: CellRef) -> Cow<'_, str> {
            Cow::Borrowed("General")
        }
        fn cell_locked(&self, _sheet: usize, _c: CellRef) -> bool {
            true
        }
        fn formula_hidden(&self, _sheet: usize, _c: CellRef) -> bool {
            false
        }
    }
    impl BookRead for ReadOnly {
        fn cell(&self, sheet: usize, c: CellRef, f: &mut dyn FnMut(CellView<'_>)) {
            if sheet == 0 && c == CellRef::new(0, 0) {
                f(CellView {
                    value: &self.0,
                    formula: None,
                });
            }
        }
        fn walk(
            &self,
            sheet: usize,
            range: RangeRef,
            f: &mut dyn FnMut(CellRef, CellView<'_>) -> bool,
        ) {
            if sheet == 0 && range.contains(CellRef::new(0, 0)) {
                f(
                    CellRef::new(0, 0),
                    CellView {
                        value: &self.0,
                        formula: None,
                    },
                );
            }
        }
        fn used_range(&self, sheet: usize) -> Option<RangeRef> {
            (sheet == 0).then(|| RangeRef::new(CellRef::new(0, 0), CellRef::new(0, 0)))
        }
        fn spilled(&self, _sheet: usize, _c: CellRef) -> Option<Value> {
            None
        }
        fn walk_spilled(
            &self,
            _sheet: usize,
            _range: RangeRef,
            _f: &mut dyn FnMut(CellRef, &Value) -> bool,
        ) {
        }
        fn spill_area(&self, _sheet: usize, _anchor: CellRef) -> Option<RangeRef> {
            None
        }
        fn walk_spill_areas(&self, _sheet: usize, _f: &mut dyn FnMut(CellRef, RangeRef) -> bool) {}
    }

    struct Shout;
    impl UserFunctions for Shout {
        fn has(&self, name: &str) -> bool {
            name.eq_ignore_ascii_case("SHOUT")
        }
        fn call(&self, call: &UserCall) -> Option<Value> {
            Some(Value::text(format!("{}!", call.args.len())))
        }
    }

    let book = ReadOnly(Value::text("東京ab"));
    let here = at("C3");
    let mut calc = Calc::new();
    assert_eq!(
        calc.evaluate(&book, 0, here, "=LENB(A1)&\"/\"&COUNTA(A1:B2)"),
        Value::text("4/1")
    );
    assert_eq!(
        calc.evaluate(&book, 0, here, "=SHOUT(A1,2)"),
        Value::Error(CellError::Name)
    );

    calc.dbcs = true;
    calc.fixed_now = Some(46000.25);
    calc.user_functions = UserFunctionsSlot::new(Shout);
    assert_eq!(
        calc.evaluate(&book, 0, here, "=LENB(A1)"),
        Value::Number(6.0)
    );
    assert_eq!(
        calc.evaluate(&book, 0, here, "=NOW()"),
        Value::Number(46000.25)
    );
    assert_eq!(
        calc.evaluate(&book, 0, here, "=SHOUT(A1,2)"),
        Value::text("2!")
    );
    let parsed = gridcraft_formula::parse("LEFTB(A1,2)").unwrap();
    assert_eq!(
        calc.evaluate_expr(&book, 0, here, &parsed),
        Value::text("東")
    );
    assert!(
        matches!(calc.evaluate_bounded(&book, 0, here, "=A1:B2", 1_000), crate::Bounded::Areas(a) if a.len() == 1)
    );
    assert!(
        matches!(calc.evaluate_expr_bounded(&book, 0, here, &parsed, u64::MAX), crate::Bounded::Value(v) if v == Value::text("東"))
    );

    // The generator is the `Calc`'s: an evaluation does not move it on, a new seed does.
    let first = calc.evaluate(&book, 0, here, "=RAND()");
    assert_eq!(calc.evaluate(&book, 0, here, "=RAND()"), first);
    calc.seed(7);
    assert_ne!(calc.evaluate(&book, 0, here, "=RAND()"), first);
}

/// A workbook with texts in A1:A6 and furigana on some of them, and what `formula` gives in C1.
fn phonetic_of(book: &mut Workbook, formula: &str) -> Value {
    book.put(0, at("C1"), formula, None);
    Calc::new().recalc_all(book);
    book.value(0, at("C1"))
}

fn furigana(book: &mut Workbook, cell: &str, runs: &[(u32, u32, &str)], kind: Option<&str>) {
    let Some(sh) = book.sheet_mut(0) else { return };
    let text = sh.value(at(cell)).to_text().unwrap_or_default();
    let runs = runs
        .iter()
        .map(|(start, end, reading)| PhoneticRun {
            start: *start,
            end: *end,
            text: reading.to_string(),
        })
        .collect();
    // (With its phoneticPr, as Excel writes furigana: `kind` None, one without a kind.)
    let props = Some(PhoneticProps {
        kind: kind.map(str::to_string),
        ..PhoneticProps::default()
    });
    sh.phonetics
        .insert(at(cell), PhoneticString { text, runs, props });
}

#[test]
fn phonetic_gives_the_furigana_of_each_cell() {
    let mut book = Workbook::new();
    for (cell, text) in [
        ("A1", "東京"),
        ("A2", "東京"),
        ("A3", "東京都に行く"),
        ("A4", "ひらがなｶﾞ"),
        ("A5", "12"),
        ("B1", "=A1"),
        ("B3", "=SEQUENCE(2)&\"あ\""),
    ] {
        book.put(0, at(cell), text, None);
    }
    furigana(&mut book, "A1", &[(0, 2, "とうきょう")], None);
    furigana(&mut book, "A2", &[(0, 2, "ヒガシキョウ")], Some("Hiragana"));
    furigana(
        &mut book,
        "A3",
        &[(0, 3, "とうきょうと"), (4, 5, "い")],
        Some("halfwidthKatakana"),
    );
    // Furigana kept for cells that are not a constant text are not theirs.
    furigana(&mut book, "A5", &[(0, 1, "いち")], None);
    furigana(&mut book, "B1", &[(0, 2, "べつ")], None);
    let text = |s: &str| Value::text(s);
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(A1)"),
        text("トウキョウ"),
        "shown in full-width katakana"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(A2)"),
        text("ひがしきょう"),
        "the same text, the cell's own reading and kind"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(A3)"),
        text("ﾄｳｷｮｳﾄﾆｲｸ"),
        "the text outside the readings stays"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(A4)"),
        text("ヒラガナガ"),
        "no furigana: the text, its kana as katakana"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(A5)"),
        text(""),
        "a number has none"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(A6)"),
        text(""),
        "nor a blank cell"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(A1:A6)"),
        text("トウキョウひがしきょうﾄｳｷｮｳﾄﾆｲｸヒラガナガ"),
        "a block, one cell after the other"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(B1)"),
        text(""),
        "a formula gives nothing, as in Excel 2021"
    );
    assert_eq!(
        phonetic_of(&mut book, "=PHONETIC(B4)"),
        text(""),
        "nor does a spilled value"
    );
    // Readings without a phoneticPr (a file Excel did not write): half-width katakana, as Excel
    // 2021 shows them.
    book.sheet_mut(0)
        .expect("sheet")
        .phonetics
        .get_mut(&at("A1"))
        .expect("A1")
        .props = None;
    assert_eq!(phonetic_of(&mut book, "=PHONETIC(A1)"), text("ﾄｳｷｮｳ"));
    // The furigana are of the text they were given to.
    book.put(0, at("A1"), "京都", None);
    assert_eq!(phonetic_of(&mut book, "=PHONETIC(A1)"), text("京都"));
    // Runs out of order, empty or past the text are left out.
    furigana(
        &mut book,
        "A1",
        &[(1, 2, "ト"), (0, 1, "キョウ"), (2, 2, "x"), (1, 9, "y")],
        Some("noConversion"),
    );
    assert_eq!(phonetic_of(&mut book, "=PHONETIC(A1)"), text("京ト"));
}
