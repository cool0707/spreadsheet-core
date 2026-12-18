//! The cells of a pivot table, laid out from its cache as Excel lays them
//! out: the filters above it, the headers, the items of the fields of rows
//! and columns with their subtotals, the grand totals, and the values summed
//! up for each line of rows and of columns.
// (Places among fields, items and lines of a sheet are far below `u32::MAX`
// and not negative where they are taken as places.)
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::{
    cmp::Ordering,
    collections::{
        BTreeSet,
        HashMap,
    },
};

use super::{
    DATA_FIELD,
    DataFunction,
    LineItem,
    PivotCache,
    PivotError,
    PivotLocation,
    PivotTable,
    PivotValue,
    RecordValue,
};

/// What a cell of a pivot table is (how it is drawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivotCellKind {
    /// The name of a filter.
    PageName,
    /// The item a filter shows (`(すべて)`).
    PageItem,
    /// The name of the field of values, at the top left (`合計 / 金額`).
    Caption,
    /// The header of the rows or the columns (`行ラベル`, `列ラベル`, or
    /// the name of a field).
    Header,
    /// The name of a field of values heading its column (or row).
    DataName,
    RowLabel,
    ColLabel,
    /// A value of the body.
    Data,
    SubtotalLabel,
    /// A value on a line of subtotals.
    Subtotal,
    GrandLabel,
    /// A value on a line of grand totals.
    GrandTotal,
}

/// A cell of a pivot table.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotCell {
    /// Its column and row (from 1).
    pub col:           u32,
    pub row:           u32,
    pub value:         PivotValue,
    pub kind:          PivotCellKind,
    /// How far it is indented (the level of the item in compact form).
    pub indent:        u32,
    /// The format of its number.
    pub number_format: Option<u32>,
    /// It shows the button of a field.
    pub button:        bool,
}

/// A pivot table laid out: its cells, and where it is.
#[derive(Clone, Debug, Default)]
pub struct PivotLayout {
    pub cells:     Vec<PivotCell>,
    pub location:  PivotLocation,
    pub row_items: Vec<LineItem>,
    pub col_items: Vec<LineItem>,
}

impl PivotLayout {
    /// The cells the table takes, its filters with it: the first and the
    /// last (column, row).
    #[must_use]
    pub fn bounds(&self, anchor: (u32, u32)) -> ((u32, u32), (u32, u32)) {
        let ((..), (c2, r2)) = self.location.bounds().unwrap_or((anchor, anchor));
        let c2 = if self.location.page_rows() > 0 {
            c2.max(anchor.0 + 1)
        } else {
            c2
        };
        (anchor, (c2, r2))
    }
}

/// The words Excel shows in a pivot table, in the workbook's language.
struct Words {
    row_labels: &'static str,
    col_labels: &'static str,
    grand:      &'static str,
    all:        &'static str,
    multiple:   &'static str,
    blank:      &'static str,
    japanese:   bool,
}

impl Words {
    fn new(japanese: bool) -> Self {
        if japanese {
            Self {
                row_labels: "行ラベル",
                col_labels: "列ラベル",
                grand: "総計",
                all: "(すべて)",
                multiple: "(複数のアイテム)",
                blank: "(空白)",
                japanese,
            }
        } else {
            Self {
                row_labels: "Row Labels",
                col_labels: "Column Labels",
                grand: "Grand Total",
                all: "(All)",
                multiple: "(Multiple Items)",
                blank: "(blank)",
                japanese,
            }
        }
    }

    fn subtotal(&self, item: &str, data: Option<&str>) -> String {
        match (data, self.japanese) {
            (Some(d), _) => format!("{item} {d}"),
            (None, true) => format!("{item} 集計"),
            (None, false) => format!("{item} Total"),
        }
    }

    fn grand_of(&self, data: &str) -> String {
        if self.japanese {
            format!("全体の {data}")
        } else {
            format!("Total {data}")
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineKind {
    Item,
    Subtotal,
    Grand,
}

/// A line (row or column) of the body.
#[derive(Clone, Debug)]
struct Line {
    kind:   LineKind,
    /// The items of the fields of the axis it is of, from the first
    /// (positions among the items of each field, the place of the field of
    /// values for [`DATA_FIELD`]).
    keys:   Vec<u32>,
    /// The field of values of the line, when it has one of its own.
    data:   Option<u32>,
    /// How many of `keys` are the line before's.
    repeat: usize,
    /// For a subtotal, the level of its field.
    level:  usize,
}

/// The fields of an axis and how its lines are made.
struct Axis<'a> {
    fields: Vec<i32>,
    rows:   bool,
    form:   &'static str,
    table:  &'a PivotTable,
}

/// What the values of a line and column of the body are summed from.
#[derive(Clone, Debug, Default)]
struct Acc {
    count:   u64,
    nums:    u64,
    sum:     f64,
    product: f64,
    min:     f64,
    max:     f64,
    mean:    f64,
    m2:      f64,
    error:   Option<Box<str>>,
}

impl Acc {
    fn add(&mut self, v: &PivotValue) {
        match v {
            PivotValue::Missing => return,
            PivotValue::Error(e) => {
                if self.error.is_none() {
                    self.error = Some(e.clone());
                }
            }
            _ => {}
        }
        self.count += 1;
        if let Some(n) = v.number() {
            if self.nums == 0 {
                self.min = n;
                self.max = n;
                self.product = 1.0;
            }
            self.nums += 1;
            self.sum += n;
            self.product *= n;
            self.min = self.min.min(n);
            self.max = self.max.max(n);
            #[allow(clippy::cast_precision_loss)]
            let k = self.nums as f64;
            let delta = n - self.mean;
            self.mean += delta / k;
            self.m2 += delta * (n - self.mean);
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn result(&self, f: DataFunction) -> PivotValue {
        if let Some(e) = &self.error {
            if !matches!(f, DataFunction::Count | DataFunction::CountNums) {
                return PivotValue::Error(e.clone());
            }
        }
        let div0 = || PivotValue::Error("#DIV/0!".into());
        let n = self.nums as f64;
        let value = match f {
            DataFunction::Sum => self.sum,
            DataFunction::Count => self.count as f64,
            DataFunction::CountNums => n,
            DataFunction::Average | DataFunction::StdDevp | DataFunction::Varp
                if self.nums == 0 =>
            {
                return div0();
            }
            DataFunction::Average => self.sum / n,
            DataFunction::Max => {
                if self.nums == 0 {
                    0.0
                } else {
                    self.max
                }
            }
            DataFunction::Min => {
                if self.nums == 0 {
                    0.0
                } else {
                    self.min
                }
            }
            DataFunction::Product => {
                if self.nums == 0 {
                    0.0
                } else {
                    self.product
                }
            }
            DataFunction::StdDev | DataFunction::Var if self.nums < 2 => return div0(),
            DataFunction::StdDev => (self.m2 / (n - 1.0)).sqrt(),
            DataFunction::Var => self.m2 / (n - 1.0),
            DataFunction::StdDevp => (self.m2 / n).sqrt(),
            DataFunction::Varp => self.m2 / n,
        };
        PivotValue::Number(value)
    }
}

/// The order Excel sorts the items of a field in: numbers (and dates),
/// texts, booleans, errors, then the blank. Texts as Excel compares them
/// ([`gridcraft_core::compare_text`]), by their codes of `Shift_JIS` in a
/// Japanese workbook (as Japanese Excel sorts kanji, by their readings in
/// JIS).
#[must_use]
pub fn compare_values(a: &PivotValue, b: &PivotValue, japanese: bool) -> Ordering {
    fn rank(v: &PivotValue) -> u8 {
        match v {
            PivotValue::Number(_) | PivotValue::Date(_) => 0,
            PivotValue::Text(_) => 1,
            PivotValue::Bool(_) => 2,
            PivotValue::Error(_) => 3,
            PivotValue::Missing => 4,
        }
    }
    match (a, b) {
        (PivotValue::Text(x), PivotValue::Text(y)) => compare_texts(x, y, japanese),
        (PivotValue::Bool(x), PivotValue::Bool(y)) => x.cmp(y),
        (PivotValue::Error(x), PivotValue::Error(y)) => x.cmp(y),
        _ if rank(a) == 0 && rank(b) == 0 => {
            gridcraft_core::compare_numbers(a.number().unwrap_or(0.0), b.number().unwrap_or(0.0))
        }
        _ => rank(a).cmp(&rank(b)),
    }
}

fn compare_texts(a: &str, b: &str, japanese: bool) -> Ordering {
    if japanese && !(a.is_ascii() && b.is_ascii()) {
        let key = |s: &str| -> Vec<u8> {
            // (Katakana as hiragana, and letters in lower case: as the
            // dictionary sorts them.)
            let folded: String = s
                .chars()
                .flat_map(char::to_lowercase)
                .map(|c| match c {
                    '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
                    _ => c,
                })
                .collect();
            encoding_rs::SHIFT_JIS.encode(&folded).0.into_owned()
        };
        let order = key(a).cmp(&key(b));
        if order != Ordering::Equal {
            return order;
        }
    }
    gridcraft_core::compare_text(a, b)
}

impl PivotTable {
    /// The cell at the top left of the table with its filters: where it was
    /// put.
    #[must_use]
    pub fn anchor(&self) -> (u32, u32) {
        let ((c, r), _) = self.location.bounds().unwrap_or(((1, 1), (1, 1)));
        let pages = self.location.page_rows();
        let above = if pages > 0 { pages + 1 } else { 0 };
        (c, r.saturating_sub(above).max(1))
    }

    /// [`Self::anchor`] for the filters it has now: the table where it is
    /// (its first row), with as many rows above it as its filters take, or
    /// lower when there are not as many above it.
    pub(crate) fn staying_anchor(&self) -> (u32, u32) {
        let Some(((c, r), _)) = self.location.bounds() else {
            return self.anchor();
        };
        let pages = u32::try_from(self.page_fields.len()).unwrap_or(0);
        let above = if pages > 0 { pages + 1 } else { 0 };
        (c, r.saturating_sub(above).max(1))
    }

    /// The fields of rows and of columns as they are laid out: the field of
    /// values among them when there are more than one field of values (on
    /// the columns, or the rows with [`Self::data_on_rows`]), and not when
    /// there is one or none.
    pub(crate) fn axes(&self) -> (Vec<i32>, Vec<i32>) {
        let mut rows = self.row_fields.clone();
        let mut cols = self.col_fields.clone();
        if self.data_fields.len() > 1 {
            if !rows.contains(&DATA_FIELD) && !cols.contains(&DATA_FIELD) {
                if self.data_on_rows {
                    rows.push(DATA_FIELD);
                } else {
                    cols.push(DATA_FIELD);
                }
            }
        } else {
            rows.retain(|&f| f != DATA_FIELD);
            cols.retain(|&f| f != DATA_FIELD);
        }
        (rows, cols)
    }

    /// The name shown for the field of values `d`.
    fn data_name(&self, cache: &PivotCache, d: usize, japanese: bool) -> String {
        let field = &self.data_fields[d];
        match &field.name {
            Some(n) => n.to_string(),
            None => field.function.data_name(
                cache
                    .fields
                    .get(field.field as usize)
                    .map_or("", |f| f.name()),
                japanese,
            ),
        }
    }

    /// The name shown for the field `f` of the cache.
    #[must_use]
    pub fn field_name(&self, cache: &PivotCache, f: usize) -> String {
        self.fields
            .get(f)
            .and_then(|p| p.caption())
            .map(str::to_string)
            .or_else(|| cache.fields.get(f).map(|c| c.name.to_string()))
            .unwrap_or_default()
    }

    /// The value of the item at `position` among the items of the field
    /// `f`.
    fn item_value(&self, cache: &PivotCache, f: usize, position: u32) -> PivotValue {
        self.fields
            .get(f)
            .and_then(|p| p.items.as_ref())
            .and_then(|items| items.get(position as usize))
            .and_then(|i| i.x)
            .and_then(|x| cache.fields.get(f).and_then(|c| c.items.get(x as usize)))
            .map(|i| i.value.clone())
            .unwrap_or_default()
    }

    /// The label of an item, and the format of its number.
    fn item_label(
        &self,
        cache: &PivotCache,
        f: usize,
        position: u32,
        words: &Words,
    ) -> (PivotValue, Option<u32>) {
        let caption = self
            .fields
            .get(f)
            .and_then(|p| p.items.as_ref())
            .and_then(|items| items.get(position as usize))
            .and_then(|i| i.caption());
        if let Some(c) = caption {
            return (PivotValue::Text(c.into()), None);
        }
        let format = self
            .fields
            .get(f)
            .and_then(|p| p.unknown.attribute("numFmtId"))
            .and_then(|v| v.parse().ok())
            .or_else(|| cache.fields.get(f).and_then(|c| c.num_fmt_id))
            .filter(|&id| id != 0);
        match self.item_value(cache, f, position) {
            PivotValue::Missing => (PivotValue::Text(words.blank.into()), None),
            v @ (PivotValue::Number(_) | PivotValue::Date(_)) => (v, format),
            v => (v, None),
        }
    }

    /// The text of an item (for a caption of a subtotal).
    fn item_text(&self, cache: &PivotCache, f: usize, position: u32, words: &Words) -> String {
        match self.item_label(cache, f, position, words).0 {
            PivotValue::Text(t) | PivotValue::Error(t) => t.to_string(),
            PivotValue::Number(n) => gridcraft_core::number_to_text(n),
            PivotValue::Date(d) => d.split('T').next().unwrap_or_default().replace('-', "/"),
            PivotValue::Bool(b) => if b { "TRUE" } else { "FALSE" }.to_string(),
            PivotValue::Missing => String::new(),
        }
    }

    /// The items of the field `f` of the cache in the order the table has
    /// them (not those of subtotals): the text each shows, and whether it is
    /// hidden. Empty when the table keeps no items of the field.
    #[must_use]
    pub fn item_texts(&self, cache: &PivotCache, f: usize, japanese: bool) -> Vec<(String, bool)> {
        let words = Words::new(japanese);
        let Some(items) = self.fields.get(f).and_then(|p| p.items.as_ref()) else {
            return Vec::new();
        };
        items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.kind.is_none())
            .map(|(n, i)| (self.item_text(cache, f, n as u32, &words), i.hidden))
            .collect()
    }

    /// The name shown for the field of values `d` (its own, or as Excel
    /// names it: `合計 / 金額`).
    #[must_use]
    pub fn data_field_name(&self, cache: &PivotCache, d: usize, japanese: bool) -> String {
        self.data_name(cache, d, japanese)
    }

    /// Lays out the cells of the table from its cache, with the top left of
    /// the table and its filters at `anchor` (column, row, from 1). The
    /// labels are Japanese Excel's with `japanese`.
    /// # Errors
    /// When a field it shows has values the cache does not keep as items,
    /// or its cache has no records.
    pub fn layout(
        &self,
        cache: &PivotCache,
        anchor: (u32, u32),
        japanese: bool,
    ) -> Result<PivotLayout, PivotError> {
        let words = Words::new(japanese);
        let records = cache.records.as_deref().ok_or(PivotError::NoRecords)?;
        let (rows, cols) = self.axes();
        let d_count = self.data_fields.len();
        let real = |list: &[i32]| -> Vec<usize> {
            list.iter()
                .filter_map(|&f| usize::try_from(f).ok())
                .collect()
        };
        let (real_rows, real_cols) = (real(&rows), real(&cols));
        let pages: Vec<usize> = self
            .page_fields
            .iter()
            .filter_map(|p| usize::try_from(p.field).ok())
            .collect();

        // The position of each item of the cache among the items of the
        // pivot field, of the fields on the axes and the filters.
        let mut position: HashMap<usize, Vec<Option<u32>>> = HashMap::new();
        for &f in real_rows.iter().chain(&real_cols).chain(&pages) {
            let field = self.fields.get(f).ok_or(PivotError::NoField)?;
            let items = field.items.as_ref().ok_or(PivotError::NotShared)?;
            let n = cache.fields.get(f).map_or(0, |c| c.items.len());
            let mut map = vec![None; n];
            for (i, item) in items.iter().enumerate() {
                if let Some(x) = item.x.filter(|&x| (x as usize) < n) {
                    map[x as usize] = Some(u32::try_from(i).unwrap_or(u32::MAX));
                }
            }
            position.insert(f, map);
        }
        let hidden = |f: usize, p: u32| -> bool {
            self.fields[f]
                .items
                .as_ref()
                .and_then(|i| i.get(p as usize))
                .is_some_and(|i| i.hidden)
        };
        let key_of = |record: &[RecordValue], f: usize| -> Result<Option<u32>, PivotError> {
            match record.get(f) {
                Some(RecordValue::Index(i)) => Ok(position
                    .get(&f)
                    .and_then(|m| m.get(*i as usize).copied().flatten())),
                Some(RecordValue::Value(_)) => Err(PivotError::NotShared),
                None => Ok(None),
            }
        };

        // The records shown, with their items on the rows and the columns.
        let mut shown: Vec<(Vec<u32>, Vec<u32>, &Vec<RecordValue>)> = Vec::new();
        'records: for record in records {
            for page in &self.page_fields {
                let Ok(f) = usize::try_from(page.field) else {
                    continue;
                };
                let Some(p) = key_of(record, f)? else {
                    continue 'records;
                };
                if page.item.is_some_and(|item| item != p) || hidden(f, p) {
                    continue 'records;
                }
            }
            let keys = |fields: &[usize]| -> Result<Option<Vec<u32>>, PivotError> {
                let mut out = Vec::with_capacity(fields.len());
                for &f in fields {
                    match key_of(record, f)? {
                        Some(p) if !hidden(f, p) => out.push(p),
                        _ => return Ok(None),
                    }
                }
                Ok(Some(out))
            };
            let Some(rk) = keys(&real_rows)? else {
                continue;
            };
            let Some(ck) = keys(&real_cols)? else {
                continue;
            };
            shown.push((rk, ck, record));
        }

        // The sums of every combination of the items of rows and columns.
        let mut sums: HashMap<(Vec<u32>, Vec<u32>), Vec<Acc>> = HashMap::new();
        for (rk, ck, record) in &shown {
            let values: Vec<PivotValue> = self
                .data_fields
                .iter()
                .map(|d| cache.value(record, d.field as usize))
                .collect();
            for dr in 0..=rk.len() {
                for dc in 0..=ck.len() {
                    let accs = sums
                        .entry((rk[..dr].to_vec(), ck[..dc].to_vec()))
                        .or_insert_with(|| vec![Acc::default(); d_count]);
                    for (acc, v) in accs.iter_mut().zip(&values) {
                        acc.add(v);
                    }
                }
            }
        }

        let form = self.layout_form();
        let row_axis = Axis {
            fields: rows.clone(),
            rows: true,
            form,
            table: self,
        };
        let col_axis = Axis {
            fields: cols.clone(),
            rows: false,
            form,
            table: self,
        };
        let row_tuples: BTreeSet<Vec<u32>> = shown.iter().map(|s| s.0.clone()).collect();
        let col_tuples: BTreeSet<Vec<u32>> = shown.iter().map(|s| s.1.clone()).collect();
        let mut row_lines =
            row_axis.lines(cache, &row_tuples, d_count, self.col_grand_totals, japanese);
        let mut col_lines =
            col_axis.lines(cache, &col_tuples, d_count, self.row_grand_totals, japanese);
        // (An axis with no fields has one line, of all; the columns none
        // when there are no values.)
        if rows.is_empty() && (d_count > 0 || !real_cols.is_empty()) {
            row_lines = vec![Line {
                kind:   LineKind::Item,
                keys:   vec![],
                data:   None,
                repeat: 0,
                level:  0,
            }];
        }
        if cols.is_empty() && d_count > 0 {
            col_lines = vec![Line {
                kind:   LineKind::Item,
                keys:   vec![],
                data:   None,
                repeat: 0,
                level:  0,
            }];
        }

        let page_count = u32::try_from(self.page_fields.len()).unwrap_or(0);
        let top = anchor.1 + if page_count > 0 { page_count + 1 } else { 0 };
        let left = anchor.0;
        let mut out = PivotLayout::default();

        // The filters.
        for (i, page) in self.page_fields.iter().enumerate() {
            let row = anchor.1 + u32::try_from(i).unwrap_or(0);
            let Ok(f) = usize::try_from(page.field) else {
                continue;
            };
            out.cells.push(cell(
                left,
                row,
                PivotValue::Text(self.field_name(cache, f).into()),
                PivotCellKind::PageName,
            ));
            let items = self.fields.get(f).and_then(|p| p.items.as_ref());
            let visible: Vec<u32> = items
                .map(|items| {
                    items
                        .iter()
                        .enumerate()
                        .filter(|(_, i)| i.x.is_some() && !i.hidden)
                        .map(|(p, _)| u32::try_from(p).unwrap_or(0))
                        .collect()
                })
                .unwrap_or_default();
            let any_hidden = items.is_some_and(|items| items.iter().any(|i| i.hidden));
            let (value, format) = match page.item {
                Some(p) => self.item_label(cache, f, p, &words),
                None if any_hidden && visible.len() == 1 => {
                    self.item_label(cache, f, visible[0], &words)
                }
                None if any_hidden => (PivotValue::Text(words.multiple.into()), None),
                None => (PivotValue::Text(words.all.into()), None),
            };
            let mut c = cell(left + 1, row, value, PivotCellKind::PageItem);
            c.number_format = format;
            c.button = true;
            out.cells.push(c);
        }

        // Nothing on its axes: the place where the table will be.
        if rows.is_empty() && cols.is_empty() && d_count == 0 {
            out.location = PivotLocation {
                area:             area(left, top, left + 2, top + 17).into(),
                first_header_row: 1,
                first_data_row:   1,
                first_data_col:   0,
                row_page_count:   (page_count > 0).then_some(page_count),
                col_page_count:   (page_count > 0).then_some(1),
            };
            return Ok(out);
        }

        let compact = form == "compact";
        let label_cols: u32 = if rows.is_empty() {
            u32::from(!real_cols.is_empty())
        } else if compact {
            1
        } else {
            u32::try_from(rows.len()).unwrap_or(1)
        };
        let header_rows: u32 = if real_cols.is_empty() {
            1
        } else {
            1 + u32::try_from(cols.len()).unwrap_or(0)
        };
        let data_left = left + label_cols;
        let data_top = top + header_rows;
        let data_name = |d: usize| self.data_name(cache, d, japanese);
        let mut push = |c: PivotCell| out.cells.push(c);

        // The headers.
        let header = |col: u32, row: u32, text: String| {
            let mut c = cell(
                col,
                row,
                PivotValue::Text(text.into()),
                PivotCellKind::Header,
            );
            c.button = true;
            c
        };
        let row_headers = |row: u32, push: &mut dyn FnMut(PivotCell)| {
            if rows.is_empty() {
                return;
            }
            if compact {
                let text = self
                    .row_header_caption()
                    .unwrap_or(words.row_labels)
                    .to_string();
                push(header(left, row, text));
            } else {
                for (i, &f) in rows.iter().enumerate() {
                    let text = match usize::try_from(f) {
                        Ok(f) => self.field_name(cache, f),
                        Err(_) => self.data_caption.to_string(),
                    };
                    push(header(left + u32::try_from(i).unwrap_or(0), row, text));
                }
            }
        };
        if real_cols.is_empty() {
            row_headers(top, &mut push);
            if rows.is_empty() || !self.data_on_rows || d_count <= 1 {
                for (j, line) in col_lines.iter().enumerate() {
                    let d = line.data.unwrap_or(0) as usize;
                    if d < d_count {
                        let mut c = cell(
                            data_left + j as u32,
                            top,
                            PivotValue::Text(data_name(d).into()),
                            PivotCellKind::DataName,
                        );
                        c.button = rows.is_empty() && j == 0 && d_count == 1;
                        push(c);
                    }
                }
            }
        } else {
            if d_count == 1 {
                let mut c = cell(
                    left,
                    top,
                    PivotValue::Text(data_name(0).into()),
                    PivotCellKind::Caption,
                );
                c.button = true;
                push(c);
            }
            if compact {
                let text = self
                    .col_header_caption()
                    .unwrap_or(words.col_labels)
                    .to_string();
                push(header(data_left, top, text));
            } else {
                for (i, &f) in cols.iter().enumerate() {
                    let text = match usize::try_from(f) {
                        Ok(f) => self.field_name(cache, f),
                        Err(_) => self.data_caption.to_string(),
                    };
                    push(header(data_left + u32::try_from(i).unwrap_or(0), top, text));
                }
            }
            row_headers(data_top - 1, &mut push);
            // The items of the columns, a row for each field.
            for (j, line) in col_lines.iter().enumerate() {
                let col = data_left + j as u32;
                match line.kind {
                    LineKind::Item => {
                        for level in line.repeat..line.keys.len() {
                            let row = top + 1 + level as u32;
                            let (value, format) =
                                col_axis.label(cache, level, line.keys[level], &words, japanese);
                            let mut c = cell(col, row, value, PivotCellKind::ColLabel);
                            c.number_format = format;
                            push(c);
                        }
                    }
                    LineKind::Subtotal => {
                        let text = col_axis.subtotal_text(cache, line, &words, japanese);
                        push(cell(
                            col,
                            top + 1 + line.level as u32,
                            PivotValue::Text(text.into()),
                            PivotCellKind::SubtotalLabel,
                        ));
                    }
                    LineKind::Grand => {
                        let text = match line.data {
                            Some(d) if d_count > 1 => words.grand_of(&data_name(d as usize)),
                            _ => self
                                .grand_total_caption()
                                .unwrap_or(words.grand)
                                .to_string(),
                        };
                        push(cell(
                            col,
                            top + 1,
                            PivotValue::Text(text.into()),
                            PivotCellKind::GrandLabel,
                        ));
                    }
                }
            }
        }

        // The lines of rows: their labels and values.
        let indent_step = 1;
        for (i, line) in row_lines.iter().enumerate() {
            let row = data_top + i as u32;
            match line.kind {
                LineKind::Item => {
                    for level in line.repeat..line.keys.len() {
                        let (value, format) =
                            row_axis.label(cache, level, line.keys[level], &words, japanese);
                        let col = if compact { left } else { left + level as u32 };
                        let mut c = cell(col, row, value, PivotCellKind::RowLabel);
                        c.number_format = format;
                        if compact {
                            c.indent = level as u32 * indent_step;
                        }
                        push(c);
                    }
                }
                LineKind::Subtotal => {
                    let text = row_axis.subtotal_text(cache, line, &words, japanese);
                    let col = if compact {
                        left
                    } else {
                        left + line.level as u32
                    };
                    let mut c = cell(
                        col,
                        row,
                        PivotValue::Text(text.into()),
                        PivotCellKind::SubtotalLabel,
                    );
                    if compact {
                        c.indent = line.level as u32 * indent_step;
                    }
                    push(c);
                }
                LineKind::Grand => {
                    let text = match line.data {
                        Some(d) if d_count > 1 => words.grand_of(&data_name(d as usize)),
                        _ => self
                            .grand_total_caption()
                            .unwrap_or(words.grand)
                            .to_string(),
                    };
                    push(cell(
                        left,
                        row,
                        PivotValue::Text(text.into()),
                        PivotCellKind::GrandLabel,
                    ));
                }
            }
            if d_count == 0 {
                continue;
            }
            // (A line of an item that has lines of items below it shows
            // their subtotal, or nothing when its field has none.)
            let Some(row_prefix) = row_axis.prefix(line) else {
                continue;
            };
            for (j, col_line) in col_lines.iter().enumerate() {
                let Some(col_prefix) = col_axis.prefix(col_line) else {
                    continue;
                };
                let d = line.data.or(col_line.data).unwrap_or(0) as usize;
                let Some(df) = self.data_fields.get(d) else {
                    continue;
                };
                let Some(accs) = sums.get(&(row_prefix.clone(), col_prefix)) else {
                    continue;
                };
                let kind = if line.kind == LineKind::Grand || col_line.kind == LineKind::Grand {
                    PivotCellKind::GrandTotal
                } else if line.kind == LineKind::Subtotal
                    || col_line.kind == LineKind::Subtotal
                    || line.keys.len() < rows.len()
                {
                    PivotCellKind::Subtotal
                } else {
                    PivotCellKind::Data
                };
                let mut c = cell(data_left + j as u32, row, accs[d].result(df.function), kind);
                c.number_format = df.num_fmt_id.filter(|&id| id != 0);
                push(c);
            }
        }

        let width = label_cols + u32::try_from(col_lines.len()).unwrap_or(0);
        let height = header_rows + u32::try_from(row_lines.len()).unwrap_or(0);
        out.location = PivotLocation {
            area:             area(left, top, left + width.max(1) - 1, top + height.max(1) - 1)
                .into(),
            first_header_row: 1,
            first_data_row:   header_rows,
            first_data_col:   label_cols,
            row_page_count:   (page_count > 0).then_some(page_count),
            col_page_count:   (page_count > 0).then_some(1),
        };
        out.row_items = line_items(
            &row_lines,
            rows.contains(&DATA_FIELD)
                .then(|| rows.iter().position(|&f| f == DATA_FIELD))
                .flatten(),
        );
        out.col_items = line_items(&col_lines, cols.iter().position(|&f| f == DATA_FIELD));
        Ok(out)
    }
}

impl Axis<'_> {
    /// The lines of the axis: the items of its fields that have records
    /// (`tuples`, the items of its fields but that of values), all of them
    /// for a field that shows all, nested, with their subtotals, then the
    /// grand total (`grand`).
    fn lines(
        &self,
        cache: &PivotCache,
        tuples: &BTreeSet<Vec<u32>>,
        d_count: usize,
        grand: bool,
        japanese: bool,
    ) -> Vec<Line> {
        let mut out = Vec::new();
        if self.fields.is_empty() {
            return out;
        }
        self.walk(
            cache,
            tuples,
            d_count,
            0,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut out,
            japanese,
        );
        let real = self.fields.iter().any(|&f| f >= 0);
        if grand && real {
            if self.fields.contains(&DATA_FIELD) && d_count > 1 {
                for d in 0..d_count {
                    out.push(Line {
                        kind:   LineKind::Grand,
                        keys:   vec![],
                        data:   Some(d as u32),
                        repeat: 0,
                        level:  0,
                    });
                }
            } else {
                out.push(Line {
                    kind:   LineKind::Grand,
                    keys:   vec![],
                    data:   None,
                    repeat: 0,
                    level:  0,
                });
            }
        }
        // How much of each line is the line before's.
        let mut before: &[u32] = &[];
        let mut repeats = Vec::with_capacity(out.len());
        for line in &out {
            let same = before
                .iter()
                .zip(&line.keys)
                .take_while(|(a, b)| a == b)
                .count();
            repeats.push(if line.kind == LineKind::Item {
                same.min(line.keys.len().saturating_sub(1))
            } else {
                0
            });
            before = &line.keys;
        }
        for (line, r) in out.iter_mut().zip(repeats) {
            if line.kind == LineKind::Item {
                line.repeat = r;
            }
        }
        out
    }

    /// The items of the field at `level` under the items `prefix` (the
    /// items of the fields but that of values, `real`).
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &self,
        cache: &PivotCache,
        tuples: &BTreeSet<Vec<u32>>,
        d_count: usize,
        level: usize,
        prefix: &mut Vec<u32>,
        real: &mut Vec<u32>,
        out: &mut Vec<Line>,
        japanese: bool,
    ) {
        let last = level + 1 == self.fields.len();
        let f = self.fields[level];
        let children: Vec<u32> = if f == DATA_FIELD {
            (0..u32::try_from(d_count).unwrap_or(0)).collect()
        } else {
            self.children(cache, tuples, f as usize, real, japanese)
        };
        let data_below = self.fields[level + 1..].contains(&DATA_FIELD) && d_count > 1;
        for c in children {
            prefix.push(c);
            if f != DATA_FIELD {
                real.push(c);
            }
            let data = self.data_of(prefix);
            if last {
                out.push(Line {
                    kind: LineKind::Item,
                    keys: prefix.clone(),
                    data,
                    repeat: 0,
                    level,
                });
            } else {
                let field = (f >= 0).then(|| &self.table.fields[f as usize]);
                // (No subtotals when only the field of values is below.)
                let subtotals = field.is_some_and(super::PivotField::subtotals)
                    && self.fields[level + 1..].iter().any(|&g| g != DATA_FIELD);
                let form = field.map_or(self.form, |p| self.table.field_form(p));
                let top = self.rows
                    && form != "tabular"
                    && field.is_none_or(|p| p.flag("subtotalTop", true));
                if self.rows && form != "tabular" {
                    out.push(Line {
                        kind: LineKind::Item,
                        keys: prefix.clone(),
                        data,
                        repeat: 0,
                        level,
                    });
                }
                self.walk(
                    cache,
                    tuples,
                    d_count,
                    level + 1,
                    prefix,
                    real,
                    out,
                    japanese,
                );
                if subtotals && !top {
                    if data_below {
                        for d in 0..d_count {
                            out.push(Line {
                                kind: LineKind::Subtotal,
                                keys: prefix.clone(),
                                data: Some(d as u32),
                                repeat: 0,
                                level,
                            });
                        }
                    } else {
                        out.push(Line {
                            kind: LineKind::Subtotal,
                            keys: prefix.clone(),
                            data,
                            repeat: 0,
                            level,
                        });
                    }
                }
            }
            prefix.pop();
            if f != DATA_FIELD {
                real.pop();
            }
        }
    }

    /// The items of the field `f` shown under the items `real` of the
    /// fields before it: those with records, or all for a field that shows
    /// all; in the order of its items, or sorted.
    fn children(
        &self,
        cache: &PivotCache,
        tuples: &BTreeSet<Vec<u32>>,
        f: usize,
        real: &[u32],
        japanese: bool,
    ) -> Vec<u32> {
        let field = &self.table.fields[f];
        let mut list: Vec<u32> = if field.show_all.unwrap_or(true) && field.items.is_some() {
            field
                .items
                .iter()
                .flatten()
                .enumerate()
                .filter(|(_, i)| i.x.is_some() && !i.hidden)
                .map(|(p, _)| u32::try_from(p).unwrap_or(0))
                .collect()
        } else {
            let n = real.len();
            let mut found: Vec<u32> = tuples
                .range(real.to_vec()..)
                .take_while(|t| t.starts_with(real))
                .filter_map(|t| t.get(n).copied())
                .collect();
            found.dedup();
            found
        };
        list.sort_unstable();
        list.dedup();
        match field.sort() {
            "ascending" | "descending" => {
                let desc = field.sort() == "descending";
                list.sort_by(|&a, &b| {
                    let o = compare_values(
                        &self.table.item_value(cache, f, a),
                        &self.table.item_value(cache, f, b),
                        japanese,
                    );
                    if desc { o.reverse() } else { o }
                });
            }
            _ => {}
        }
        list
    }

    /// The field of values of a line of items (`keys`), when it is on this
    /// axis.
    fn data_of(&self, keys: &[u32]) -> Option<u32> {
        let at = self.fields.iter().position(|&f| f == DATA_FIELD)?;
        keys.get(at).copied()
    }

    /// The items of the fields but that of values a line sums up; none for
    /// a line that shows no values (an item of a field without subtotals,
    /// with lines below it).
    fn prefix(&self, line: &Line) -> Option<Vec<u32>> {
        match line.kind {
            LineKind::Grand => Some(Vec::new()),
            LineKind::Subtotal | LineKind::Item => {
                if line.kind == LineKind::Item && line.keys.len() < self.fields.len() {
                    // A parent line: its subtotal at the top, when its field
                    // has them.
                    let f = self.fields[line.keys.len() - 1];
                    if f >= 0 && !self.table.fields[f as usize].subtotals() {
                        return None;
                    }
                    // (The field of values with lines below: a line for each,
                    // with no values.)
                    if f == DATA_FIELD {
                        return None;
                    }
                }
                Some(
                    self.fields
                        .iter()
                        .zip(&line.keys)
                        .filter(|(f, _)| **f != DATA_FIELD)
                        .map(|(_, k)| *k)
                        .collect(),
                )
            }
        }
    }

    /// The label of the item `key` of the field at `level`.
    fn label(
        &self,
        cache: &PivotCache,
        level: usize,
        key: u32,
        words: &Words,
        japanese: bool,
    ) -> (PivotValue, Option<u32>) {
        match usize::try_from(self.fields[level]) {
            Ok(f) => self.table.item_label(cache, f, key, words),
            Err(_) => (
                PivotValue::Text(self.table.data_name(cache, key as usize, japanese).into()),
                None,
            ),
        }
    }

    fn subtotal_text(
        &self,
        cache: &PivotCache,
        line: &Line,
        words: &Words,
        japanese: bool,
    ) -> String {
        let f = self.fields[line.level];
        let item = match usize::try_from(f) {
            Ok(f) => self.table.item_text(cache, f, line.keys[line.level], words),
            Err(_) => String::new(),
        };
        let data = line
            .data
            .filter(|_| self.table.data_fields.len() > 1)
            .map(|d| self.table.data_name(cache, d as usize, japanese));
        words.subtotal(&item, data.as_deref())
    }
}

/// The lines as the file writes them (`rowItems`, `colItems`); `data_at`
/// is the place of the field of values among the fields of the axis.
fn line_items(lines: &[Line], data_at: Option<usize>) -> Vec<LineItem> {
    lines
        .iter()
        .map(|line| {
            let data = line.data.unwrap_or(0);
            match line.kind {
                LineKind::Item => LineItem {
                    kind:   None,
                    repeat: u32::try_from(line.repeat).unwrap_or(0),
                    data:   if data_at.is_some() { data } else { 0 },
                    x:      line.keys[line.repeat.min(line.keys.len())..].to_vec(),
                },
                LineKind::Subtotal => LineItem {
                    kind: Some("default".into()),
                    repeat: u32::try_from(line.level).unwrap_or(0),
                    data,
                    x: vec![line.keys[line.level]],
                },
                LineKind::Grand => LineItem {
                    kind: Some("grand".into()),
                    repeat: 0,
                    data,
                    x: vec![data],
                },
            }
        })
        .collect()
}

fn cell(col: u32, row: u32, value: PivotValue, kind: PivotCellKind) -> PivotCell {
    PivotCell {
        col,
        row,
        value,
        kind,
        indent: 0,
        number_format: None,
        button: false,
    }
}

fn area(c1: u32, r1: u32, c2: u32, r2: u32) -> String {
    use crate::helper::coordinate::coordinate_from_index;
    format!(
        "{}:{}",
        coordinate_from_index(c1, r1),
        coordinate_from_index(c2, r2)
    )
}
