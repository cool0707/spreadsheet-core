//! The cache of pivot tables: the fields of the source, their values, and
//! the rows of the source.

use crate::tree::{
    Node,
    Tree,
    Unknown,
};

/// The namespace of the element that says whether a pivot cache is
/// refreshed when its source changes (MS-XLSX 2.4.106 `autoRefresh`).
pub const AUTO_REFRESH_NS: &str =
    "http://schemas.microsoft.com/office/spreadsheetml/2024/pivotAutoRefresh";

/// The `uri` of the `ext` the model puts that element in, when the cache
/// has none ([`PivotCache::set_auto_refresh`]).
pub const AUTO_REFRESH_EXT_URI: &str = "{B8D0F3C1-6E2A-4C55-9A57-3F1E2D7C4A90}";

/// The `autoRefresh` element of [`AUTO_REFRESH_NS`] in an `ext` of the
/// `extLst` kept, whatever the `uri` of the `ext`.
fn auto_refresh_node(ext_list: &Tree) -> Option<Node> {
    let list = ext_list.document_element()?;
    ext_list
        .child_elements(list)
        .flat_map(|ext| ext_list.child_elements(ext).collect::<Vec<_>>())
        .find(|&n| {
            ext_list.local_name(n) == Some("autoRefresh")
                && ext_list.node_namespace(n) == Some(AUTO_REFRESH_NS)
        })
}

/// A value of a field of a pivot cache: an item of the field
/// (`sharedItems`) or a value of a record.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PivotValue {
    /// No value (an empty cell: `m`).
    #[default]
    Missing,
    Number(f64),
    Text(Box<str>),
    Bool(bool),
    /// An error, as Excel shows it (`#N/A`).
    Error(Box<str>),
    /// A date as the file has it (`2026-01-01T00:00:00`).
    Date(Box<str>),
}

impl PivotValue {
    /// The date as a serial number of the 1900 system (with Excel's
    /// 1900-02-29), when it is one.
    #[must_use]
    pub fn date_serial(&self) -> Option<f64> {
        let Self::Date(text) = self else { return None };
        date_serial(text)
    }

    /// The date of the serial number `serial` (1900 system) as the file has
    /// it.
    #[must_use]
    pub fn date_of(serial: f64) -> Self {
        Self::Date(date_text(serial).into())
    }

    /// Whether it is a number or a date (what can be summed).
    #[must_use]
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            Self::Date(_) => self.date_serial(),
            _ => None,
        }
    }
}

/// The serial number (1900 system) of a date written as `yyyy-mm-ddThh:mm:ss`.
#[allow(
    clippy::many_single_char_names,
    reason = "year, month, day, hours, seconds"
)]
fn date_serial(text: &str) -> Option<f64> {
    let (date, time) = text.split_once('T').unwrap_or((text, ""));
    let mut parts = date.splitn(3, '-');
    let y: i32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    #[allow(clippy::cast_precision_loss)]
    let mut serial = (gridcraft_core::date::days_from_civil(y, m, d) + 25569) as f64;
    // (Excel's 1900-02-29: the days before March 1900 are one less.)
    if serial < 61.0 {
        serial -= 1.0;
    }
    if !time.is_empty() {
        let mut t = time.split(':');
        let h: f64 = t.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let min: f64 = t.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let s: f64 = t.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        serial += (h * 3600.0 + min * 60.0 + s) / 86400.0;
    }
    Some(serial)
}

/// A serial number (1900 system) as the file writes a date.
#[allow(clippy::cast_possible_truncation)]
fn date_text(serial: f64) -> String {
    let day = serial.floor();
    let mut seconds = ((serial - day) * 86400.0).round() as i64;
    let mut days = day as i64;
    if seconds >= 86400 {
        days += 1;
        seconds -= 86400;
    }
    // (Excel's 1900-02-29 has no day of its own: it is written as March 1st.)
    let unix = if days < 61 {
        days + 1 - 25569
    } else {
        days - 25569
    };
    let (y, m, d) = gridcraft_core::date::civil_from_days(unix);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// An item of a field of a cache (`sharedItems`).
#[derive(Clone, Debug, Default)]
pub struct CacheItem {
    pub(crate) value:   PivotValue,
    /// Its attributes besides the value (`u`: no longer in the source, `c`,
    /// `f`...) and children (OLAP members), as read.
    pub(crate) unknown: Unknown,
}

impl CacheItem {
    #[must_use]
    pub fn new(value: PivotValue) -> Self {
        Self {
            value,
            unknown: Unknown::default(),
        }
    }

    #[must_use]
    pub fn value(&self) -> &PivotValue {
        &self.value
    }
}

/// A field of a cache: a column of the source.
#[derive(Clone, Debug, Default)]
pub struct CacheField {
    pub(crate) name:           Box<str>,
    pub(crate) num_fmt_id:     Option<u32>,
    /// Whether it has `sharedItems`.
    pub(crate) shared:         bool,
    /// The items (`sharedItems`) the records refer to by their place; none
    /// when the records hold the values themselves.
    pub(crate) items:          Vec<CacheItem>,
    /// The attributes of `sharedItems` (what types its values have, their
    /// least and greatest) and its children the model has nothing for, as
    /// read: made again from the values when the cache is refreshed.
    pub(crate) shared_unknown: Unknown,
    /// The other attributes (`caption`, `formula`, `databaseField`...) and
    /// children (`fieldGroup`, `extLst`), as read.
    pub(crate) unknown:        Unknown,
}

impl CacheField {
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.into();
    }

    /// The format of its numbers (`numFmtId`).
    #[must_use]
    pub fn number_format_id(&self) -> Option<u32> {
        self.num_fmt_id
    }

    /// Its items: the values the records refer to.
    #[must_use]
    pub fn items(&self) -> &[CacheItem] {
        &self.items
    }

    /// A formula of a calculated field (`formula`): its values are not the
    /// source's.
    #[must_use]
    pub fn formula(&self) -> Option<&str> {
        self.unknown.attribute("formula")
    }

    /// Its items are grouped (by dates, by ranges of numbers, by hand:
    /// `fieldGroup`).
    #[must_use]
    pub fn is_grouped(&self) -> bool {
        self.unknown
            .children()
            .any(|t| t.document_element().and_then(|e| t.local_name(e)) == Some("fieldGroup"))
    }
}

/// A value of a record: the place of an item of the field, or the value.
#[derive(Clone, Debug, PartialEq)]
pub enum RecordValue {
    Index(u32),
    Value(PivotValue),
}

/// Where the data of a cache comes from (`cacheSource`).
#[derive(Clone, Debug, Default)]
pub struct CacheSource {
    /// `worksheet`, `external`, `consolidation`, `scenario`.
    pub(crate) kind:          Box<str>,
    /// The sheet of a range (`worksheetSource@sheet`).
    pub(crate) sheet:         Option<Box<str>>,
    /// The range on `sheet` (`worksheetSource@ref`).
    pub(crate) area:          Option<Box<str>>,
    /// A name or table (`worksheetSource@name`).
    pub(crate) name:          Option<Box<str>>,
    /// The workbook of the source, when it is another one: the target of the
    /// relationship of `worksheetSource`.
    pub(crate) external:      Option<Box<str>>,
    /// What `cacheSource` has besides (`connectionId`, `consolidation`,
    /// `extLst`).
    pub(crate) unknown:       Unknown,
    /// What `worksheetSource` has besides.
    pub(crate) range_unknown: Unknown,
}

impl CacheSource {
    /// A range of a sheet.
    #[must_use]
    pub fn range(sheet: &str, area: &str) -> Self {
        Self {
            kind: "worksheet".into(),
            sheet: Some(sheet.into()),
            area: Some(area.into()),
            ..Self::default()
        }
    }

    /// A name of the workbook or a table.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            kind: "worksheet".into(),
            name: Some(name.into()),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn kind(&self) -> &str {
        &self.kind
    }

    #[must_use]
    pub fn sheet(&self) -> Option<&str> {
        self.sheet.as_deref()
    }

    #[must_use]
    pub fn area(&self) -> Option<&str> {
        self.area.as_deref()
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Whether it is cells of this workbook (a range, a name, a table).
    #[must_use]
    pub fn is_cells(&self) -> bool {
        &*self.kind == "worksheet" && self.external.is_none()
    }

    /// The source as Excel shows it (`売上!$A$1:$E$25`, `売上`).
    #[must_use]
    pub fn text(&self) -> String {
        match (&self.name, &self.sheet, &self.area) {
            (Some(name), ..) => name.to_string(),
            (None, Some(sheet), Some(area)) => {
                format!("{}!{}", gridcraft_core::quote_sheet(sheet), absolute(area))
            }
            _ => String::new(),
        }
    }
}

/// `A1:B2` as `$A$1:$B$2`.
fn absolute(area: &str) -> String {
    area.split(':')
        .map(|cell| {
            let cell = cell.replace('$', "");
            let split = cell
                .find(|c: char| c.is_ascii_digit())
                .unwrap_or(cell.len());
            format!("${}${}", &cell[..split], &cell[split..])
        })
        .collect::<Vec<_>>()
        .join(":")
}

/// A pivot cache: the fields and rows of the source of pivot tables.
#[derive(Clone, Debug, Default)]
pub struct PivotCache {
    /// Its `cacheId` (in the workbook's `pivotCaches`): pivot tables refer
    /// to it by that.
    pub(crate) id:              u32,
    pub(crate) source:          CacheSource,
    pub(crate) fields:          Vec<CacheField>,
    /// The rows of the source, a value for each field; none when the file
    /// saves no data with the cache (`saveData="0"`).
    pub(crate) records:         Option<Vec<Vec<RecordValue>>>,
    /// What the records part has besides its rows (`extLst`), as read.
    pub(crate) records_unknown: Unknown,
    /// The attributes of the definition besides those the model writes, and
    /// its children the model has nothing for, as read.
    pub(crate) unknown:         Unknown,
    /// Made or refreshed by the model: the attributes of `sharedItems` are
    /// made from the values when written.
    pub(crate) refreshed:       bool,
}

impl PivotCache {
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    #[must_use]
    pub fn source(&self) -> &CacheSource {
        &self.source
    }

    pub fn source_mut(&mut self) -> &mut CacheSource {
        &mut self.source
    }

    #[must_use]
    pub fn fields(&self) -> &[CacheField] {
        &self.fields
    }

    /// The rows of the source as the cache saved them.
    #[must_use]
    pub fn records(&self) -> Option<&[Vec<RecordValue>]> {
        self.records.as_deref()
    }

    /// Whether the cache is refreshed when the workbook is opened
    /// (`refreshOnLoad`: ピボットテーブル オプションの「ファイルを開くときに
    /// データを更新する」, `PivotCache.RefreshOnFileOpen`).
    #[must_use]
    pub fn refresh_on_load(&self) -> bool {
        self.unknown
            .attribute("refreshOnLoad")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    }

    pub fn set_refresh_on_load(&mut self, on: bool) {
        self.unknown
            .set_attribute("refreshOnLoad", on.then_some("1"));
    }

    /// Whether the cache can be refreshed at all (`enableRefresh`, on unless
    /// the file says otherwise): Excel refreshes it on opening only then.
    #[must_use]
    pub fn enable_refresh(&self) -> bool {
        self.unknown
            .attribute("enableRefresh")
            .is_none_or(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    }

    /// Whether the cache is refreshed when its source changes (Excel's
    /// 自動更新, Auto Refresh): the `autoRefresh` element of
    /// [`AUTO_REFRESH_NS`] in an `ext` of the definition's `extLst`, as read
    /// (None: the file says nothing of it, and the cache is refreshed only
    /// when it is told to).
    #[must_use]
    pub fn auto_refresh(&self) -> Option<bool> {
        let ext_list = self.unknown.child("extLst")?;
        let node = auto_refresh_node(ext_list)?;
        let text = ext_list.text(node);
        let text = text.trim();
        Some(text == "1" || text.eq_ignore_ascii_case("true"))
    }

    /// Sets whether the cache is refreshed when its source changes: the
    /// element read is given the value, or an `ext` that has it is added
    /// to the `extLst` (made when there is none). (MS-XLSX gives the
    /// element and its namespace but not the `uri` of the `ext` Excel puts
    /// it in: the one added has [`AUTO_REFRESH_EXT_URI`], which an
    /// application that does not know it passes over.)
    pub fn set_auto_refresh(&mut self, on: bool) {
        let value = if on { "1" } else { "0" };
        if self.unknown.child("extLst").is_none() {
            let mut tree = Tree::new();
            let root = tree.root();
            let list = tree.new_element("extLst");
            tree.append(root, list);
            self.unknown.add_child(tree);
        }
        let Some(ext_list) = self
            .unknown
            .children_mut()
            .find(|t| t.document_element().is_some_and(|e| t.is(e, "extLst")))
        else {
            return;
        };
        if let Some(node) = auto_refresh_node(ext_list) {
            ext_list.set_text(node, value);
            return;
        }
        let Some(list) = ext_list.document_element() else {
            return;
        };
        let ext = ext_list.new_element("ext");
        ext_list.set_attribute(ext, "uri", AUTO_REFRESH_EXT_URI);
        ext_list.set_attribute(ext, "xmlns:xlpar", AUTO_REFRESH_NS);
        let element = ext_list.new_element("xlpar:autoRefresh");
        ext_list.append(ext, element);
        ext_list.set_text(element, value);
        ext_list.append(list, ext);
    }

    /// The place of the field named `name` (case ignored).
    #[must_use]
    pub fn field_index(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.fields
            .iter()
            .position(|f| f.name.to_lowercase() == name)
    }

    /// The value of the field `field` in the record `record`.
    #[must_use]
    pub fn value(&self, record: &[RecordValue], field: usize) -> PivotValue {
        match record.get(field) {
            Some(RecordValue::Index(i)) => self
                .fields
                .get(field)
                .and_then(|f| f.items.get(*i as usize))
                .map(|item| item.value.clone())
                .unwrap_or_default(),
            Some(RecordValue::Value(v)) => v.clone(),
            None => PivotValue::Missing,
        }
    }

    /// Fills the cache from the rows of a source: the first row has the
    /// names of the fields, the others the values. Every field gets its
    /// items: the different values of a field of texts, and the records
    /// refer to them (as Excel saves fields of numbers only with their
    /// values in the records, the fields where all are numbers or dates keep
    /// theirs there, and get their items when they go on an axis:
    /// [`PivotCache::share_field`]). Fields keep their formats and what was
    /// read of them when their names are the same.
    pub fn fill(&mut self, header: &[String], rows: &[Vec<PivotValue>]) {
        let old = std::mem::take(&mut self.fields);
        let shared_before: Vec<bool> = header
            .iter()
            .map(|h| {
                old.iter()
                    .find(|f| &*f.name == h.as_str())
                    .is_some_and(|f| !f.items.is_empty())
            })
            .collect();
        let mut taken: Vec<String> = Vec::new();
        for (i, name) in header.iter().enumerate() {
            // (Excel names a field without a name, and one named as another, as
            // it numbers columns.)
            let mut name = if name.trim().is_empty() {
                format!("Column{}", i + 1)
            } else {
                name.clone()
            };
            if taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
                let base = name.clone();
                let mut n = 2;
                while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
                    name = format!("{base}{n}");
                    n += 1;
                }
            }
            taken.push(name.clone());
            let mut field = old
                .iter()
                .find(|f| *f.name == *name)
                .cloned()
                .unwrap_or_else(|| CacheField::new(&name));
            field.name = name.into();
            field.shared = true;
            field.items.clear();
            field.shared_unknown = Unknown::default();
            field.unknown.remove_children("fieldGroup");
            self.fields.push(field);
        }
        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            records.push(
                (0..header.len())
                    .map(|i| RecordValue::Value(row.get(i).cloned().unwrap_or_default()))
                    .collect::<Vec<_>>(),
            );
        }
        self.records = Some(records);
        for (i, shared) in shared_before.iter().enumerate() {
            let texts = rows.iter().any(|r| {
                matches!(
                    r.get(i),
                    Some(PivotValue::Text(_) | PivotValue::Bool(_) | PivotValue::Error(_))
                )
            });
            if texts || *shared {
                self.share_field(i);
            }
        }
        self.refreshed = true;
    }

    /// Gives the field `field` its items, the different values of its
    /// records in the order they come, and makes its records refer to them
    /// (a field on an axis of a pivot table has them).
    pub fn share_field(&mut self, field: usize) {
        let Some(records) = self.records.as_mut() else {
            return;
        };
        let Some(f) = self.fields.get_mut(field) else {
            return;
        };
        let mut items: Vec<PivotValue> = f.items.iter().map(|i| i.value.clone()).collect();
        let mut index: std::collections::HashMap<String, u32> = items
            .iter()
            .enumerate()
            .map(|(i, v)| (value_key(v), u32::try_from(i).unwrap_or(u32::MAX)))
            .collect();
        for record in records.iter_mut() {
            let Some(slot) = record.get_mut(field) else {
                continue;
            };
            let value = match slot {
                RecordValue::Index(_) => continue,
                RecordValue::Value(v) => v.clone(),
            };
            let key = value_key(&value);
            let at = *index.entry(key).or_insert_with(|| {
                items.push(value.clone());
                u32::try_from(items.len() - 1).unwrap_or(u32::MAX)
            });
            *slot = RecordValue::Index(at);
        }
        f.shared = true;
        if f.items.len() != items.len() {
            f.items = items.into_iter().map(CacheItem::new).collect();
            self.refreshed = true;
        }
    }
}

/// What makes two values the same item of a field: texts whatever their
/// case, as Excel takes them.
pub(crate) fn value_key(v: &PivotValue) -> String {
    match v {
        PivotValue::Missing => "m".to_string(),
        PivotValue::Number(n) => format!("n{n}"),
        PivotValue::Text(t) => format!("s{}", t.to_lowercase()),
        PivotValue::Bool(b) => format!("b{b}"),
        PivotValue::Error(e) => format!("e{e}"),
        PivotValue::Date(d) => format!("d{d}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_go_both_ways() {
        for text in [
            "2026-01-01T00:00:00",
            "1900-01-01T00:00:00",
            "1900-03-01T00:00:00",
            "2024-02-29T12:30:15",
        ] {
            let serial = date_serial(text).unwrap();
            assert_eq!(date_text(serial), text);
        }
        assert_eq!(date_serial("2026-01-01T00:00:00"), Some(46023.0));
        assert_eq!(date_serial("1900-01-01T00:00:00"), Some(1.0));
        assert_eq!(date_serial("1900-03-01T00:00:00"), Some(61.0));
    }
}
