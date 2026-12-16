//! xljs: a block of cells that many formulas of one calculation read.
//!
//! This file is xljs's. A function is given a range as an array of its values. The engine used
//! to build that array for every formula, and the lookups and the criteria functions then went
//! through all of it: 300 VLOOKUPs into a table of 60,000 rows copied the table 300 times and
//! compared 300 times 60,000 keys. A [`Block`] is the array of a range the engine keeps for one
//! calculation (the values can't change during it), with what was worked out of it, each made by
//! the first function that needs it:
//!
//! - an [`Exact`] index of a column or a row, for the lookups that match exactly (VLOOKUP, HLOOKUP,
//!   MATCH, XLOOKUP, XMATCH): where each distinct key is first and last;
//! - the [`Typed`] form, for the criteria functions (COUNTIF, SUMIFS…): every value as a small
//!   copyable slot, text as its number in a list of the block's distinct texts, so that a criterion
//!   is tested once for each distinct text and a cell's test is a look at a table.
//!
//! - an [`Equal`] index of the whole block, for the criteria functions with an "equal to"
//!   criterion (`COUNTIF(A:A,A2)`, `SUMIF(A:A,"x",B:B)`…): where the cells of each value a
//!   criterion can pick are, so that a criterion finds its cells without testing every one.
//!
//! All of them only speed up what the functions did before: the index answers where a scan would stop
//! (and the entry it finds is compared again as the scan compares), a criterion's answer for a
//! text is the one `Criterion::matches` gives.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, OnceLock};

use gridcraft_core::parse::parse_number_text;
use gridcraft_core::{Array, CellError, Value};

use crate::criteria::Criterion;
use crate::hash::HashMap;

/// The values of a range kept for one calculation, with what the functions worked out of them.
pub struct Block {
    array: Arc<Array>,
    typed: OnceLock<Typed>,
    exact: Mutex<HashMap<LineId, Arc<Exact>>>,
    /// `None` inside: the block holds a value the index does not (an array).
    equal: OnceLock<Option<Equal>>,
}

impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Block").field("rows", &self.array.rows).field("cols", &self.array.cols).finish()
    }
}

/// A column or a row of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LineId {
    Column(usize),
    Row(usize),
}

impl Block {
    pub fn new(array: Arc<Array>) -> Block {
        Block { array, typed: OnceLock::new(), exact: Mutex::new(HashMap::default()), equal: OnceLock::new() }
    }

    /// The values, row by row.
    pub fn array(&self) -> &Arc<Array> {
        &self.array
    }

    /// The values in their typed form, made at the first call.
    pub(crate) fn typed(&self) -> &Typed {
        self.typed.get_or_init(|| Typed::of(&self.array.data))
    }

    /// The index of the cells an "equal to" criterion picks, made at the first call. `None`: the
    /// block holds a value the index does not, and the cells are tested one by one.
    pub(crate) fn equal(&self) -> Option<&Equal> {
        self.equal.get_or_init(|| Equal::of(&self.array.data)).as_ref()
    }

    /// The index of the exact matches along `line`, made at the first call for it.
    pub(crate) fn exact(&self, line: LineId) -> Arc<Exact> {
        let mut kept = match self.exact.lock() {
            Ok(k) => k,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(ix) = kept.get(&line) {
            return Arc::clone(ix);
        }
        let a = &self.array;
        let ix = Arc::new(match line {
            LineId::Column(c) => Exact::of(a.data.iter().skip(c).step_by(a.cols.max(1))),
            LineId::Row(r) => Exact::of(a.data.iter().skip(r * a.cols).take(a.cols)),
        });
        kept.insert(line, Arc::clone(&ix));
        ix
    }

    /// Adds rows at the bottom (`data`, row by row, as many columns as the block has): the rows
    /// a range that grows or moves down reads next. What was worked out of the block follows,
    /// where nothing else holds it; an index that would cost more to extend than to make again is
    /// dropped and made again when it is next needed. Windows given out before stay right: their
    /// rows don't change.
    pub fn extend(&mut self, data: Vec<Value>) {
        let cols = self.array.cols.max(1);
        let added = data.len() / cols;
        if added == 0 {
            return;
        }
        let from = self.array.data.len();
        let array = Arc::make_mut(&mut self.array);
        array.data.extend(data.into_iter().take(added * cols));
        array.rows += added;
        let array = &self.array;
        if let Some(t) = self.typed.get_mut() {
            t.extend(array.data.get(from..).unwrap_or(&[]));
        }
        if let Some(slot) = self.equal.get_mut()
            && let Some(e) = slot
            && !e.extend(array.data.get(from..).unwrap_or(&[]))
        {
            *slot = None;
        }
        let kept = match self.exact.get_mut() {
            Ok(k) => k,
            Err(poisoned) => poisoned.into_inner(),
        };
        kept.retain(|line, ix| match *line {
            // The rows of a block are as long as before.
            LineId::Row(_) => true,
            LineId::Column(c) => match Arc::get_mut(ix) {
                Some(ix) if ix.tail_len + added <= ix.positions.len().max(TAIL_MIN) => {
                    ix.extend(array.data.iter().skip(from + c).step_by(cols));
                    true
                }
                _ => false,
            },
        });
    }
}

/// Positions an index takes at its end before it is made again, at the least.
const TAIL_MIN: usize = 4096;

// ---------------------------------------------------------------------------------------------
// Windows

/// Rows of a kept block, given to a function in place of an array: the range a formula reads
/// when the engine keeps the columns it is in (a range that moves or grows with the row of its
/// formula is a different range in every formula, and no array is built for each). Only the
/// arguments [`reads_window`] names are given one.
#[derive(Clone, Debug)]
pub struct Window {
    pub block: Arc<Block>,
    /// The first row of the range in the block.
    pub row: usize,
    pub rows: usize,
}

impl Window {
    /// The window's values: `None` when it does not lie in its block.
    pub fn of(block: Arc<Block>, row: usize, rows: usize) -> Option<Window> {
        (rows > 0 && row.checked_add(rows)? <= block.array.rows).then_some(Window { block, row, rows })
    }

    pub fn cols(&self) -> usize {
        self.block.array.cols
    }

    pub fn len(&self) -> usize {
        self.rows * self.cols()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Whether argument `i` of the function `name` may be a [`Window`]: the table of a lookup, the
/// ranges of the functions that count or add by criteria, the arrays of SUMPRODUCT. They read it
/// through [`ArgRows`]. (INDEX and the ranges of XLOOKUP are references: the engine reads only the
/// cells they answer, and the lookup range of XLOOKUP as XMATCH's.)
pub fn reads_window(name: &str, i: usize) -> bool {
    match name {
        "VLOOKUP" | "HLOOKUP" | "MATCH" | "XMATCH" => i == 1,
        "LOOKUP" => i == 1 || i == 2,
        "SUMPRODUCT" => true,
        "COUNTIF" => i == 0,
        "SUMIF" | "AVERAGEIF" => i == 0 || i == 2,
        "COUNTIFS" => i % 2 == 0,
        "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => i == 0 || i % 2 == 1,
        _ => false,
    }
}

/// The values of an argument that is a range, an array or a single value, as the functions
/// [`reads_window`] names read them: row by row, whether the argument is an array or a window.
pub(crate) struct ArgRows<'a> {
    array: Cow<'a, Array>,
    /// The first row of the argument in `array`.
    row: usize,
    pub(crate) rows: usize,
    pub(crate) cols: usize,
    /// The kept block `array` is of.
    pub(crate) block: Option<&'a Block>,
}

impl<'a> ArgRows<'a> {
    pub(crate) fn of(arg: &'a crate::Arg) -> ArgRows<'a> {
        if let Some(w) = &arg.window {
            let a = w.block.array.as_ref();
            return ArgRows { array: Cow::Borrowed(a), row: w.row, rows: w.rows, cols: a.cols, block: Some(&w.block) };
        }
        let array = crate::util::as_array(&arg.value);
        let (rows, cols) = (array.rows, array.cols);
        ArgRows { array, row: 0, rows, cols, block: arg.block() }
    }

    /// The first row of the argument in its block.
    pub(crate) fn row(&self) -> usize {
        self.row
    }

    /// The values, row by row.
    pub(crate) fn data(&self) -> &[Value] {
        self.array.data.get(self.row * self.cols..(self.row + self.rows) * self.cols).unwrap_or(&[])
    }

    pub(crate) fn len(&self) -> usize {
        self.rows * self.cols
    }

    pub(crate) fn get(&self, r: usize, c: usize) -> Option<&Value> {
        if r < self.rows && c < self.cols { self.array.data.get((self.row + r) * self.cols + c) } else { None }
    }
}

// ---------------------------------------------------------------------------------------------
// Exact matches

/// Where each distinct value of a line is, by what an exact lookup compares: numbers by their
/// value, text without regard to case, logicals. The positions of a key are in rising order, so
/// the first and the last of them inside any stretch of the line are found by bisection (a
/// [`Window`] is a stretch of a kept column).
#[derive(Default)]
pub(crate) struct Exact {
    numbers: HashMap<u64, u32>,
    texts: HashMap<Arc<str>, u32>,
    bools: [Option<u32>; 2],
    /// Key `k` is at `positions[starts[k]..starts[k + 1]]`.
    starts: Vec<u32>,
    positions: Vec<u32>,
    /// xljs: the positions of the entries added after the index was made ([`Block::extend`]), by
    /// key: all of them after those in `positions`.
    tail: HashMap<u32, Vec<u32>>,
    tail_len: usize,
    /// The keys, and the entries, the index knows.
    keys: u32,
    len: u32,
}

/// What the index knows of a needle.
pub(crate) enum Found {
    /// The first (or last) entry the needle may equal: the caller compares it.
    At(usize),
    /// No entry equals it.
    Nowhere,
    /// Not a value the index holds: the line is scanned.
    Unknown,
}

/// The bits a number is indexed by: `0.0` and `-0.0` are equal. `None`: NaN equals nothing.
fn number_key(n: f64) -> Option<u64> {
    if n.is_nan() { None } else { Some((n + 0.0).to_bits()) }
}

/// Text as an exact lookup compares it: two texts are equal when their characters are, each in
/// lowercase (the last level of `compare_text`, which alone says "equal").
fn fold(t: &str) -> Cow<'_, str> {
    if t.is_ascii() {
        if t.bytes().any(|b| b.is_ascii_uppercase()) { Cow::Owned(t.to_ascii_lowercase()) } else { Cow::Borrowed(t) }
    } else {
        Cow::Owned(t.chars().flat_map(char::to_lowercase).collect())
    }
}

impl Exact {
    fn of<'a>(values: impl Iterator<Item = &'a Value>) -> Exact {
        let mut ix = Exact::default();
        // The key of each entry (`NONE`: a value the index does not hold), then the entries by key.
        const NONE: u32 = u32::MAX;
        let mut keys: Vec<u32> = Vec::new();
        let mut count: Vec<u32> = Vec::new();
        for v in values {
            if keys.len() >= NONE as usize {
                break;
            }
            let next = count.len() as u32;
            let k = match v {
                Value::Number(n) => number_key(*n).map(|k| *ix.numbers.entry(k).or_insert(next)),
                Value::Text(t) => Some(match fold(t) {
                    // Text already in lowercase is the key itself: nothing is copied.
                    Cow::Borrowed(_) => *ix.texts.entry(Arc::clone(t)).or_insert(next),
                    Cow::Owned(f) => match ix.texts.get(f.as_str()) {
                        Some(k) => *k,
                        None => {
                            ix.texts.insert(Arc::from(f), next);
                            next
                        }
                    },
                }),
                Value::Bool(b) => Some(*ix.bools[usize::from(*b)].get_or_insert(next)),
                Value::Empty | Value::Error(_) | Value::Array(_) => None,
            };
            if let Some(k) = k {
                if k == next {
                    count.push(0);
                }
                if let Some(n) = count.get_mut(k as usize) {
                    *n += 1;
                }
            }
            keys.push(k.unwrap_or(NONE));
        }
        let mut starts = Vec::with_capacity(count.len() + 1);
        let mut total = 0u32;
        for n in &count {
            starts.push(total);
            total += n;
        }
        starts.push(total);
        let mut fill = starts.clone();
        let mut positions = vec![0u32; total as usize];
        for (i, k) in keys.iter().enumerate() {
            if let Some(at) = fill.get_mut(*k as usize) {
                if let Some(slot) = positions.get_mut(*at as usize) {
                    *slot = i as u32;
                }
                *at += 1;
            }
        }
        ix.starts = starts;
        ix.positions = positions;
        ix.keys = count.len() as u32;
        ix.len = keys.len() as u32;
        ix
    }

    /// The key of `v`, a new one when the index does not know it.
    fn key(&mut self, v: &Value) -> Option<u32> {
        let next = self.keys;
        let k = match v {
            Value::Number(n) => *self.numbers.entry(number_key(*n)?).or_insert(next),
            Value::Text(t) => {
                let f = fold(t);
                match self.texts.get(&*f) {
                    Some(k) => *k,
                    None => {
                        let f: Arc<str> = match f {
                            Cow::Borrowed(_) => Arc::clone(t),
                            Cow::Owned(f) => Arc::from(f),
                        };
                        self.texts.insert(f, next);
                        next
                    }
                }
            }
            Value::Bool(b) => *self.bools[usize::from(*b)].get_or_insert(next),
            Value::Empty | Value::Error(_) | Value::Array(_) => return None,
        };
        if k == next {
            self.keys += 1;
        }
        Some(k)
    }

    /// Indexes the entries after the last one it knows.
    fn extend<'a>(&mut self, values: impl Iterator<Item = &'a Value>) {
        for v in values {
            if self.len == u32::MAX {
                break;
            }
            if let Some(k) = self.key(v) {
                self.tail.entry(k).or_default().push(self.len);
                self.tail_len += 1;
            }
            self.len += 1;
        }
    }

    /// The first entry (the last when `reverse`) of the stretch `from..to` of the line that may
    /// equal `x`.
    pub(crate) fn find(&self, x: &Value, reverse: bool, from: usize, to: usize) -> Found {
        let key = match x {
            Value::Number(n) => number_key(*n).and_then(|k| self.numbers.get(&k)).copied(),
            Value::Text(t) => self.texts.get(&*fold(t)).copied(),
            Value::Bool(b) => self.bools[usize::from(*b)],
            Value::Empty | Value::Error(_) | Value::Array(_) => return Found::Unknown,
        };
        let at = key.and_then(|k| {
            let made = (k as usize)
                .checked_add(1)
                .and_then(|end| self.positions.get(*self.starts.get(k as usize)? as usize..*self.starts.get(end)? as usize))
                .unwrap_or(&[]);
            let added = self.tail.get(&k).map_or(&[][..], Vec::as_slice);
            // The added positions all come after the others.
            let (one, two) = if reverse { (added, made) } else { (made, added) };
            within(one, reverse, from, to).or_else(|| within(two, reverse, from, to))
        });
        match at {
            Some(p) => Found::At(p as usize),
            None => Found::Nowhere,
        }
    }
}

/// The first (the last when `reverse`) of the rising positions `all` in `from..to`.
fn within(all: &[u32], reverse: bool, from: usize, to: usize) -> Option<u32> {
    if reverse {
        let n = all.partition_point(|p| (*p as usize) < to);
        all.get(n.checked_sub(1)?).copied().filter(|p| *p as usize >= from)
    } else {
        all.get(all.partition_point(|p| (*p as usize) < from)).copied().filter(|p| (*p as usize) < to)
    }
}

// ---------------------------------------------------------------------------------------------
// Typed values

/// One value of a block. Text is its number in [`Typed::texts`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Slot {
    Empty,
    Number(f64),
    Text(u32),
    Bool(bool),
    Error(CellError),
}

/// The values of a block, row by row, in a form that is tested without touching a string.
pub(crate) struct Typed {
    pub(crate) slots: Vec<Slot>,
    /// The distinct texts of the block (told apart by their exact characters).
    pub(crate) texts: Vec<Arc<str>>,
    ids: HashMap<Arc<str>, u32>,
    /// The text before, with its number: runs of one text (and cells that share one string, as
    /// the cells of a file's shared string do) are found without hashing.
    last: Option<(Arc<str>, u32)>,
}

impl Typed {
    fn of(values: &[Value]) -> Typed {
        let mut t = Typed { slots: Vec::with_capacity(values.len()), texts: Vec::new(), ids: HashMap::default(), last: None };
        t.extend(values);
        t
    }

    /// Adds the slots of `values` at the end.
    fn extend(&mut self, values: &[Value]) {
        self.slots.reserve(values.len());
        for v in values {
            let s = match v {
                Value::Empty => Slot::Empty,
                Value::Number(n) => Slot::Number(*n),
                Value::Bool(b) => Slot::Bool(*b),
                Value::Error(e) => Slot::Error(*e),
                // No cell holds an array; a function is given its first value.
                Value::Array(a) => match a.data.first() {
                    Some(Value::Number(n)) => Slot::Number(*n),
                    Some(Value::Bool(b)) => Slot::Bool(*b),
                    Some(Value::Error(e)) => Slot::Error(*e),
                    _ => Slot::Empty,
                },
                Value::Text(t) => Slot::Text(self.text_id(t)),
            };
            self.slots.push(s);
        }
    }

    fn text_id(&mut self, t: &Arc<str>) -> u32 {
        if let Some((l, id)) = &self.last
            && (Arc::ptr_eq(l, t) || l == t)
        {
            return *id;
        }
        let id = match self.ids.get(t) {
            Some(id) => *id,
            None => {
                let id = self.texts.len() as u32;
                self.texts.push(Arc::clone(t));
                self.ids.insert(Arc::clone(t), id);
                id
            }
        };
        self.last = Some((Arc::clone(t), id));
        id
    }

    /// Clears `mask` where the value does not meet `c`. `mask` is for the values from `from` on
    /// (all of the block, or the rows of a [`Window`]).
    pub(crate) fn keep_matching(&self, c: &Criterion, mask: &mut [bool], from: usize) {
        let text: Vec<bool> = self.texts.iter().map(|t| c.matches(&Value::Text(Arc::clone(t)))).collect();
        let empty = c.matches(&Value::Empty);
        for (m, s) in mask.iter_mut().zip(self.slots.iter().skip(from)) {
            if *m {
                *m = match *s {
                    Slot::Text(id) => text.get(id as usize).copied().unwrap_or(false),
                    Slot::Empty => empty,
                    Slot::Number(n) => c.matches(&Value::Number(n)),
                    Slot::Bool(b) => c.matches(&Value::Bool(b)),
                    Slot::Error(e) => c.matches(&Value::Error(e)),
                };
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Equal values

/// xljs: what an "equal to" criterion compares a cell by ([`Criterion::matches`]): numbers at 15
/// digits (`compare_numbers`), and a text cell that reads as a number as that number too; text
/// with each char lowercased; logicals; errors by their code.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EqKey {
    /// The bits of the number rounded to 15 digits (`0.0` for `-0.0`).
    Number(u64),
    Text(Arc<str>),
    Bool(bool),
    Error(u32),
}

impl EqKey {
    /// `None`: NaN equals nothing.
    pub(crate) fn number(n: f64) -> Option<EqKey> {
        if n.is_nan() {
            return None;
        }
        Some(EqKey::Number((round15(n) + 0.0).to_bits()))
    }
}

/// `n` rounded to 15 significant digits, as `compare_numbers` rounds it: two numbers it calls
/// equal round to the same.
fn round15(n: f64) -> f64 {
    if !n.is_finite() || n == 0.0 || (n.fract() == 0.0 && n.abs() < 1e15) {
        // An integer of 15 digits or fewer is what it rounds to.
        n
    } else {
        format!("{n:.14e}").parse().unwrap_or(n)
    }
}

/// xljs: where the cells of each [`EqKey`] are in a block (row by row), in rising order, so the
/// cells of a key inside a [`Window`] are found by bisection.
pub(crate) struct Equal {
    at: HashMap<EqKey, Vec<u32>>,
    /// The keys of each distinct text of the block.
    texts: HashMap<Arc<str>, (Option<EqKey>, EqKey)>,
    len: usize,
}

impl Equal {
    /// `None`: a value the index does not hold (an array), or too many.
    fn of(values: &[Value]) -> Option<Equal> {
        let mut e = Equal { at: HashMap::default(), texts: HashMap::default(), len: 0 };
        e.extend(values).then_some(e)
    }

    /// Adds the cells after the last one it knows; `false` when it can't.
    fn extend(&mut self, values: &[Value]) -> bool {
        for v in values {
            let Ok(p) = u32::try_from(self.len) else { return false };
            let at = &mut self.at;
            let mut add = |k: EqKey| at.entry(k).or_default().push(p);
            match v {
                Value::Number(n) => {
                    if let Some(k) = EqKey::number(*n) {
                        add(k);
                    }
                }
                Value::Text(t) => {
                    // The keys of a text are worked out once.
                    let (number, text) = self.texts.entry(Arc::clone(t)).or_insert_with(|| {
                        // A number criterion picks text that reads as that number.
                        (parse_number_text(t).and_then(EqKey::number), EqKey::Text(crate::criteria::fold_text(t)))
                    });
                    if let Some(k) = number {
                        add(k.clone());
                    }
                    add(text.clone());
                }
                Value::Bool(b) => add(EqKey::Bool(*b)),
                Value::Error(e) => add(EqKey::Error(e.code())),
                Value::Empty => {}
                Value::Array(_) => return false,
            }
            self.len += 1;
        }
        true
    }

    /// The positions of the cells of `key` in `from..to`.
    pub(crate) fn within(&self, key: &EqKey, from: usize, to: usize) -> &[u32] {
        let Some(all) = self.at.get(key) else { return &[] };
        let a = all.partition_point(|p| (*p as usize) < from);
        let b = all.partition_point(|p| (*p as usize) < to);
        all.get(a..b).unwrap_or(&[])
    }
}

/// Blocks shorter than this are scanned as before: an index or a typed copy would cost more than
/// it saves.
pub(crate) const MIN_LEN: usize = 16;

#[cfg(test)]
mod tests {
    use super::*;

    fn block(values: Vec<Value>) -> Block {
        Block::new(Arc::new(Array::column(values)))
    }

    #[test]
    fn exact_index_knows_first_and_last() {
        let b = block(vec![
            Value::text("Apple"),
            Value::Number(2.0),
            Value::text("apple"),
            Value::Number(-0.0),
            Value::Bool(true),
            Value::Empty,
            Value::text("ÀB"),
            Value::Number(2.0),
            Value::Error(CellError::NA),
            Value::text("àb"),
        ]);
        let ix = b.exact(LineId::Column(0));
        let at = |x: Value, reverse| match ix.find(&x, reverse, 0, 10) {
            Found::At(p) => Some(p),
            Found::Nowhere => None,
            Found::Unknown => Some(usize::MAX),
        };
        assert_eq!((at(Value::text("APPLE"), false), at(Value::text("APPLE"), true)), (Some(0), Some(2)));
        assert_eq!((at(Value::Number(2.0), false), at(Value::Number(2.0), true)), (Some(1), Some(7)));
        assert_eq!(at(Value::Number(0.0), false), Some(3));
        assert_eq!(at(Value::Bool(true), false), Some(4));
        assert_eq!(at(Value::Bool(false), false), None);
        assert_eq!((at(Value::text("Àb"), false), at(Value::text("Àb"), true)), (Some(6), Some(9)));
        assert_eq!(at(Value::text("pear"), false), None);
        assert_eq!(at(Value::Number(f64::NAN), false), None);
        assert_eq!(at(Value::Empty, false), Some(usize::MAX));
        // The same index again.
        assert!(Arc::ptr_eq(&ix, &b.exact(LineId::Column(0))));
        // In a stretch of the line.
        let within = |x: Value, reverse, from, to| match ix.find(&x, reverse, from, to) {
            Found::At(p) => Some(p),
            Found::Nowhere => None,
            Found::Unknown => Some(usize::MAX),
        };
        assert_eq!((within(Value::text("apple"), false, 1, 10), within(Value::text("apple"), true, 1, 10)), (Some(2), Some(2)));
        assert_eq!((within(Value::text("apple"), false, 3, 10), within(Value::text("apple"), true, 0, 2)), (None, Some(0)));
        assert_eq!((within(Value::Number(2.0), false, 2, 8), within(Value::Number(2.0), true, 2, 7)), (Some(7), None));
        assert_eq!(within(Value::text("àb"), true, 0, 9), Some(6));
    }

    #[test]
    fn typed_values_answer_as_the_criterion_does() {
        let values = vec![
            Value::text("Apple"),
            Value::text("apple"),
            Value::text(""),
            Value::text("12"),
            Value::Number(12.0),
            Value::Number(0.1 + 0.2),
            Value::Bool(true),
            Value::Empty,
            Value::Error(CellError::Div0),
            Value::text("Apple"),
        ];
        let b = block(values.clone());
        assert_eq!(b.typed().texts.len(), 4);
        for c in ["apple", "a*", "<>apple", "12", ">5", "<>", "=", "", "*", "<>*", "TRUE", "#DIV/0!", "<b", "0.3", "<>12"] {
            let c = Criterion::parse(&Value::text(c));
            let mut mask = vec![true; values.len()];
            b.typed().keep_matching(&c, &mut mask, 0);
            let plain: Vec<bool> = values.iter().map(|v| c.matches(v)).collect();
            assert_eq!(mask, plain, "{c:?}");
            let mut part = vec![true; 5];
            b.typed().keep_matching(&c, &mut part, 3);
            assert_eq!(part, plain[3..8], "{c:?} from the fourth");
        }
    }

    #[test]
    fn an_extended_block_answers_as_a_new_one() {
        let value = |i: usize| match i % 7 {
            0 => Value::text(format!("Key{}", i % 5)),
            1 => Value::Number((i % 4) as f64),
            2 => Value::Empty,
            3 => Value::text(format!("key{}", i % 3)),
            4 => Value::Bool(i % 2 == 0),
            5 => Value::Error(CellError::NA),
            _ => Value::text("ÀB"),
        };
        let all: Vec<Value> = (0..12_000).map(value).collect();
        // Two columns, made at 10 rows and grown a row, then many rows, at a time: the index of a
        // column is extended until its tail is too long, then made again.
        let mut b = Block::new(Arc::new(Array::new(10, 2, all[..20].to_vec()).unwrap()));
        let _ = (b.typed(), b.exact(LineId::Column(0)), b.exact(LineId::Column(1)), b.exact(LineId::Row(3)));
        let mut at = 20;
        for step in [2, 2, 2, 400, 2, 9000, 2, 2570] {
            b.extend(all[at..at + step].to_vec());
            at += step;
            let fresh = Block::new(Arc::new(Array::new(at / 2, 2, all[..at].to_vec()).unwrap()));
            assert_eq!(b.array().as_ref(), fresh.array().as_ref());
            assert_eq!(b.typed().slots, fresh.typed().slots);
            let rows = at / 2;
            for line in [LineId::Column(0), LineId::Column(1), LineId::Row(3)] {
                let (mine, theirs) = (b.exact(line), fresh.exact(line));
                let len = if matches!(line, LineId::Row(_)) { 2 } else { rows };
                for x in [Value::text("key1"), Value::text("KEY4"), Value::Number(3.0), Value::Bool(true), Value::text("àb"), Value::text("none")] {
                    for (reverse, from, to) in [(false, 0, len), (true, 0, len), (false, len / 3, len), (true, 0, len / 2)] {
                        let found = |ix: &Exact| match ix.find(&x, reverse, from, to) {
                            Found::At(p) => Some(p),
                            Found::Nowhere => None,
                            Found::Unknown => Some(usize::MAX),
                        };
                        assert_eq!(found(&mine), found(&theirs), "{x:?} {line:?} {reverse} {from}..{to} at {rows} rows");
                    }
                }
            }
        }
    }
}
