//! Rewriting what refers to cells: the formulas of the workbook (to rename a
//! sheet, or to follow rows and columns inserted and removed) and the XML of
//! the parts kept as they were read.

use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    escape::{
        partial_escape,
        unescape,
    },
    events::{
        BytesStart,
        BytesText,
        Event,
        attributes::Attribute,
    },
};

use crate::helper::coordinate::{
    column_index_from_string,
    string_from_column_index,
};

/// A function that rewrites formulas: given the sheet the references
/// without a sheet name refer to (`None` when they refer to none, as in the
/// names of the workbook and the series of charts) and a formula as the file
/// holds it (no `=`), it returns the new formula, or `None` to leave it as
/// it is.
pub type FormulaFn<'a> = dyn FnMut(Option<&str>, &str) -> Option<String> + 'a;

/// The attributes of the parts kept that hold a formula: those of form
/// controls (`ctrlProps`).
const FORMULA_ATTRIBUTES: [&[u8]; 4] = [b"fmlaLink", b"fmlaRange", b"fmlaGroup", b"fmlaTxbx"];

/// What [`rewrite_xml`] changes.
pub(crate) trait XmlRewrite {
    /// The text of an `f` element or a formula attribute of a form control.
    fn formula(&mut self, formula: &str) -> Option<String>;

    /// The `sheet` of a `worksheetSource` (the source of a pivot cache).
    fn source_sheet(&mut self, _sheet: &str) -> Option<String> {
        None
    }

    /// An area of cells: of the sheet `sheet` (the `ref` of a
    /// `worksheetSource`), or of the sheet of the XML when `None` (the text of
    /// an `sqref` element, then `sqref` is true, or the `ref` of the
    /// `location` of a pivot table).
    fn area(&mut self, _sheet: Option<&str>, _area: &str, _sqref: bool) -> Option<String> {
        None
    }

    /// An element starts (its local name), before its attributes.
    fn element(&mut self, _element: &[u8]) {}

    /// Any attribute (by the local names of its element and itself), before
    /// the others above: the new value, or `None` to leave it to them.
    fn attribute(&mut self, _element: &[u8], _name: &[u8], _value: &str) -> Option<String> {
        None
    }
}

/// XML (of a part, or an element) rewritten by `rw`; `None` when nothing
/// changed.
pub(crate) fn rewrite_xml(data: &[u8], rw: &mut dyn XmlRewrite) -> Option<Vec<u8>> {
    let mut reader = Reader::from_reader(data);
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let mut buf = Vec::new();
    let mut changed = false;
    // The text of the open `f` or `sqref` element (escaped), when one is open.
    let mut text: Option<(bool, String)> = None;
    loop {
        buf.clear();
        let event = match reader.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Ok(event) => event,
            Err(_) => return None,
        };
        if let Some((_, t)) = &mut text {
            match &event {
                Event::Text(e) => {
                    t.push_str(&String::from_utf8_lossy(e));
                    continue;
                }
                Event::GeneralRef(r) => {
                    t.push('&');
                    t.push_str(&String::from_utf8_lossy(r));
                    t.push(';');
                    continue;
                }
                _ => {
                    let (formula, raw) = text.take().unwrap_or_default();
                    let new = match &event {
                        Event::End(e) if matches!(e.local_name().into_inner(), b"f" | b"sqref") => {
                            unescape(&raw).ok().and_then(|plain| {
                                if formula {
                                    rw.formula(&plain)
                                } else {
                                    rw.area(None, &plain, true)
                                }
                            })
                        }
                        _ => None,
                    };
                    match new {
                        Some(new) => {
                            changed = true;
                            writer
                                .write_event(Event::Text(BytesText::from_escaped(partial_escape(
                                    &new,
                                ))))
                                .ok()?;
                        }
                        None if raw.is_empty() => {}
                        None => writer
                            .write_event(Event::Text(BytesText::from_escaped(raw)))
                            .ok()?,
                    }
                }
            }
        }
        let event = match event {
            Event::Start(e) => {
                match e.local_name().into_inner() {
                    b"f" => text = Some((true, String::new())),
                    b"sqref" => text = Some((false, String::new())),
                    _ => {}
                }
                match attributes(rw, &e) {
                    Some(e) => {
                        changed = true;
                        Event::Start(e)
                    }
                    None => Event::Start(e),
                }
            }
            Event::Empty(e) => match attributes(rw, &e) {
                Some(e) => {
                    changed = true;
                    Event::Empty(e)
                }
                None => Event::Empty(e),
            },
            event => event,
        };
        writer.write_event(event).ok()?;
    }
    changed.then(|| writer.into_inner().into_inner())
}

/// The start tag with its attributes rewritten, or `None` when they are not.
fn attributes(rw: &mut dyn XmlRewrite, e: &BytesStart<'_>) -> Option<BytesStart<'static>> {
    let element = e.local_name().into_inner();
    rw.element(element);
    let source = element == b"worksheetSource";
    let location = element == b"location";
    let mut values: Vec<(Vec<u8>, String)> = Vec::new();
    for a in e.attributes().with_checks(false) {
        let a = a.ok()?;
        let raw = crate::reader::driver::get_attribute_value(&a).ok()?;
        values.push((
            a.key.local_name().into_inner().to_vec(),
            unescape(&raw).ok()?.into_owned(),
        ));
    }
    let sheet = values
        .iter()
        .find(|(k, _)| k == b"sheet")
        .map(|(_, v)| v.clone());
    let mut changed = false;
    let mut news: Vec<Option<String>> = Vec::with_capacity(values.len());
    for (local, value) in &values {
        let new = if let Some(new) = rw.attribute(element, local, value) {
            (new != *value).then_some(new)
        } else if source && local == b"sheet" {
            rw.source_sheet(value)
        } else if source && local == b"ref" {
            sheet
                .as_deref()
                .and_then(|sheet| rw.area(Some(sheet), value, false))
        } else if location && local == b"ref" {
            rw.area(None, value, false)
        } else if FORMULA_ATTRIBUTES.contains(&local.as_slice()) {
            rw.formula(value)
        } else {
            None
        };
        changed |= new.is_some();
        news.push(new);
    }
    if !changed {
        return None;
    }
    let mut out = BytesStart::new(String::from_utf8_lossy(e.name().into_inner()).into_owned());
    for (a, new) in e.attributes().with_checks(false).flatten().zip(news) {
        match new {
            Some(new) => {
                let value = partial_escape(&new).replace('"', "&quot;");
                out.push_attribute(Attribute {
                    key:   a.key,
                    value: value.into_bytes().into(),
                });
            }
            None => out.push_attribute(a),
        }
    }
    Some(out)
}

/// A tree (the XML of an element kept as read) rewritten by `rw`, as
/// [`rewrite_xml`] rewrites XML; whether something changed.
pub(crate) fn rewrite_tree(tree: &mut crate::tree::Tree, rw: &mut dyn XmlRewrite) -> bool {
    let mut changed = false;
    let nodes: Vec<_> = tree
        .descendants(tree.root())
        .filter(|&n| tree.is_element(n))
        .collect();
    for node in nodes {
        let element = tree.local_name(node).unwrap_or_default().to_string();
        rw.element(element.as_bytes());
        let values: Vec<(String, String, String)> = tree
            .attributes(node)
            .map(|(name, value)| {
                (
                    tree.qname(name).to_string(),
                    tree.local(name).to_string(),
                    value.to_string(),
                )
            })
            .collect();
        let source = element == "worksheetSource";
        let location = element == "location";
        let sheet = values
            .iter()
            .find(|(_, local, _)| local == "sheet")
            .map(|(_, _, v)| v.clone());
        for (qname, local, value) in &values {
            let new = if let Some(new) = rw.attribute(element.as_bytes(), local.as_bytes(), value) {
                (new != *value).then_some(new)
            } else if source && local == "sheet" {
                rw.source_sheet(value)
            } else if source && local == "ref" {
                sheet
                    .as_deref()
                    .and_then(|sheet| rw.area(Some(sheet), value, false))
            } else if location && local == "ref" {
                rw.area(None, value, false)
            } else if FORMULA_ATTRIBUTES.contains(&local.as_bytes()) {
                rw.formula(value)
            } else {
                None
            };
            if let Some(new) = new {
                tree.set_attribute(node, qname, new);
                changed = true;
            }
        }
        if matches!(element.as_str(), "f" | "sqref")
            && tree.child_elements(node).next().is_none()
        {
            let text = tree.text(node).into_owned();
            let new = if element == "f" {
                rw.formula(&text)
            } else {
                rw.area(None, &text, true)
            };
            if let Some(new) = new {
                tree.set_text(node, new);
                changed = true;
            }
        }
    }
    changed
}

/// A tree with the elements [`KeptAreaXml`] emptied taken away, and the
/// counts of the page breaks left; whether it
/// changed.
pub(crate) fn remove_marked_tree(tree: &mut crate::tree::Tree) -> bool {
    const MARKED: [(&str, &str); 6] = [
        ("protectedRange", "sqref"),
        ("ignoredError", "sqref"),
        ("cellWatch", "r"),
        ("cellSmartTags", "r"),
        ("filterColumn", "colId"),
        ("brk", "id"),
    ];
    let gone: Vec<_> = tree
        .descendants(tree.root())
        .filter(|&n| {
            let Some(local) = tree.local_name(n) else {
                return false;
            };
            MARKED.iter().any(|(name, attr)| {
                *name == local
                    && tree
                        .attributes(n)
                        .any(|(a, v)| tree.local(a) == *attr && v.is_empty())
            })
        })
        .collect();
    if gone.is_empty() {
        return false;
    }
    for node in gone {
        tree.remove(node);
    }
    // The counts of the page breaks.
    let lists: Vec<_> = tree
        .descendants(tree.root())
        .filter(|&n| matches!(tree.local_name(n), Some("rowBreaks" | "colBreaks")))
        .collect();
    for list in lists {
        let breaks: Vec<_> = tree
            .child_elements(list)
            .filter(|&b| tree.local_name(b) == Some("brk"))
            .collect();
        let manual = breaks
            .iter()
            .filter(|&&b| matches!(tree.attribute(b, "man"), Some("1" | "true")))
            .count();
        for (attr, n) in [("count", breaks.len()), ("manualBreakCount", manual)] {
            if tree.attribute(list, attr).is_some() {
                tree.set_attribute(list, attr, n.to_string());
            }
        }
    }
    true
}

/// A tree kept with the sparklines whose cells are all removed (an empty
/// `sqref`) taken away, and the groups left with none; whether it changed.
pub(crate) fn remove_emptied_tree(tree: &mut crate::tree::Tree) -> bool {
    let empty_sparklines: Vec<_> = tree
        .descendants(tree.root())
        .filter(|&n| tree.local_name(n) == Some("sparkline"))
        .filter(|&n| {
            tree.child_elements(n).any(|c| {
                tree.local_name(c) == Some("sqref") && tree.text(c).trim().is_empty()
            })
        })
        .collect();
    if empty_sparklines.is_empty() {
        return false;
    }
    for node in empty_sparklines {
        tree.remove(node);
    }
    let empty_groups: Vec<_> = tree
        .descendants(tree.root())
        .filter(|&n| tree.local_name(n) == Some("sparklineGroup"))
        .filter(|&n| {
            tree.child_elements(n).any(|c| {
                tree.local_name(c) == Some("sparklines") && tree.child_elements(c).next().is_none()
            })
        })
        .collect();
    for node in empty_groups {
        tree.remove(node);
    }
    true
}

/// Formulas rewritten in XML by a [`FormulaFn`], the references without a
/// sheet name referring to `host`.
pub(crate) struct FormulaXml<'a, 'b> {
    pub(crate) host: Option<&'a str>,
    pub(crate) f:    &'a mut FormulaFn<'b>,
}

impl XmlRewrite for FormulaXml<'_, '_> {
    fn formula(&mut self, formula: &str) -> Option<String> {
        (self.f)(self.host, formula)
    }
}

// ---- rows and columns inserted and removed ----

/// Rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineAxis {
    Rows,
    Columns,
}

/// Rows or columns inserted into or removed from a sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEdit {
    pub axis:         LineAxis,
    /// The first row or column (1-based) inserted (the ones there move
    /// down or right) or removed.
    pub at:           u32,
    pub count:        u32,
    pub insert:       bool,
    /// The names columns inserted into a table get: this and a number
    /// (`Column1`, `Column2`...).
    pub table_column: String,
    /// The columns (of rows inserted or removed) or rows (of columns) the
    /// edit is limited to, 1-based and inclusive: cells inserted or removed
    /// with the ones below or to the right of them moving only there, as
    /// Excel's "shift cells down" and the like do. `None`: whole rows or
    /// columns.
    pub band:         Option<(u32, u32)>,
}

pub(crate) const MAX_ROWS: u32 = 1_048_576;
pub(crate) const MAX_COLS: u32 = 16_384;

impl LineEdit {
    #[must_use]
    pub fn insert_rows(at: u32, count: u32) -> Self {
        Self::new(LineAxis::Rows, at, count, true)
    }

    #[must_use]
    pub fn remove_rows(at: u32, count: u32) -> Self {
        Self::new(LineAxis::Rows, at, count, false)
    }

    #[must_use]
    pub fn insert_columns(at: u32, count: u32) -> Self {
        Self::new(LineAxis::Columns, at, count, true)
    }

    #[must_use]
    pub fn remove_columns(at: u32, count: u32) -> Self {
        Self::new(LineAxis::Columns, at, count, false)
    }

    fn new(axis: LineAxis, at: u32, count: u32, insert: bool) -> Self {
        Self {
            axis,
            at: at.max(1),
            count,
            insert,
            table_column: "Column".to_string(),
            band: None,
        }
    }

    /// Limits the edit to the columns `lo..=hi` (of rows inserted or
    /// removed) or the rows `lo..=hi` (of columns): cells are inserted or
    /// removed, and only the cells below (to the right of) them in that
    /// band move. What does not lie within the band stays where it is:
    /// the sizes of rows and columns, drawings, page breaks, and the
    /// merged cells, filters, tables and other ranges that reach out of it.
    #[must_use]
    pub fn within(mut self, lo: u32, hi: u32) -> Self {
        self.band = Some((lo.min(hi).max(1), lo.max(hi)));
        self
    }

    /// Whether the edit moves what is in column (row) `other` of the axis
    /// it is not on.
    pub(crate) fn reaches(&self, other: u32) -> bool {
        self.band.is_none_or(|(lo, hi)| lo <= other && other <= hi)
    }

    /// Whether the edit moves an area that spans `lo..=hi` on the axis it
    /// is not on: all of it lies within the band.
    pub(crate) fn holds(&self, lo: u32, hi: u32) -> bool {
        self.band
            .is_none_or(|(a, b)| a <= lo.min(hi) && lo.max(hi) <= b)
    }

    #[must_use]
    pub fn with_table_column(mut self, name: &str) -> Self {
        self.table_column = name.to_string();
        self
    }

    pub(crate) fn max(&self) -> u32 {
        match self.axis {
            LineAxis::Rows => MAX_ROWS,
            LineAxis::Columns => MAX_COLS,
        }
    }

    /// The new place of a row or column (`None`: removed, or pushed off the
    /// sheet).
    #[allow(clippy::cast_possible_truncation, reason = "bounded by max(), a u32")]
    pub(crate) fn index(&self, v: u32) -> Option<u32> {
        if self.insert {
            if v < self.at {
                Some(v)
            } else {
                let n = u64::from(v) + u64::from(self.count);
                (n <= u64::from(self.max())).then_some(n as u32)
            }
        } else if v < self.at {
            Some(v)
        } else if u64::from(v) >= u64::from(self.at) + u64::from(self.count) {
            Some(v - self.count)
        } else {
            None
        }
    }

    /// The new span `lo..=hi` of rows or columns, as Excel moves the
    /// references to it: inserting inside widens it, removing narrows it;
    /// `None` when all of it is removed.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "bounded by max() and the u32 given"
    )]
    pub(crate) fn span(&self, lo: u32, hi: u32) -> Option<(u32, u32)> {
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        if self.insert {
            let shift = |v: u32| {
                if v >= self.at {
                    u64::from(v) + u64::from(self.count)
                } else {
                    u64::from(v)
                }
            };
            let max = u64::from(self.max());
            let (lo, hi) = (shift(lo), shift(hi).min(max));
            (lo <= hi).then_some((lo as u32, hi as u32))
        } else {
            let end = u64::from(self.at) + u64::from(self.count); // exclusive
            let (l, h) = (u64::from(lo), u64::from(hi));
            if l >= u64::from(self.at) && h < end {
                return None;
            }
            let lo2 = if l < u64::from(self.at) {
                l
            } else if l >= end {
                l - u64::from(self.count)
            } else {
                u64::from(self.at)
            };
            let hi2 = if h < u64::from(self.at) {
                h
            } else if h >= end {
                h - u64::from(self.count)
            } else {
                u64::from(self.at) - 1
            };
            Some((lo2 as u32, hi2.max(lo2) as u32))
        }
    }

    /// An area (`A1`, `A1:C5`, `A:C`, `1:3`, with or without `$`) moved;
    /// `None` when it is removed (or not an area).
    pub(crate) fn area(&self, area: &str) -> Option<String> {
        let (a, b) = area.split_once(':').unwrap_or((area, area));
        let (a, b) = (parse_point(a)?, parse_point(b)?);
        let (c0, r0) = (a.0.unwrap_or(1), a.1.unwrap_or(1));
        let (c1, r1) = (b.0.unwrap_or(MAX_COLS), b.1.unwrap_or(MAX_ROWS));
        // Cells inserted or removed in a band: what reaches out of it stays.
        let inside = match self.axis {
            LineAxis::Rows => self.holds(c0, c1),
            LineAxis::Columns => self.holds(r0, r1),
        };
        if !inside {
            return Some(area.to_string());
        }
        let ((c0, c1), (r0, r1)) = match self.axis {
            LineAxis::Rows if a.1.is_some() => ((c0, c1), self.span(r0, r1)?),
            LineAxis::Columns if a.0.is_some() => (self.span(c0, c1)?, (r0, r1)),
            _ => ((c0, c1), (r0, r1)),
        };
        let point = |c: Option<u32>, r: Option<u32>| {
            format!(
                "{}{}",
                c.map(string_from_column_index).unwrap_or_default(),
                r.map(|r| r.to_string()).unwrap_or_default()
            )
        };
        let (pa, pb) = (
            point(a.0.map(|_| c0), a.1.map(|_| r0)),
            point(b.0.map(|_| c1), b.1.map(|_| r1)),
        );
        Some(if pa == pb && !area.contains(':') {
            pa
        } else {
            format!("{pa}:{pb}")
        })
    }

    /// Areas separated by spaces (an `sqref`) moved; `None` when all of
    /// them are removed.
    pub(crate) fn areas(&self, sqref: &str) -> Option<String> {
        let list: Vec<String> = sqref
            .split_whitespace()
            .filter_map(|a| self.area(a))
            .collect();
        (!list.is_empty()).then(|| list.join(" "))
    }
}

/// `B3` → (Some(2), Some(3)), `B` → (Some(2), None), `3` → (None, Some(3)).
fn parse_point(s: &str) -> Option<(Option<u32>, Option<u32>)> {
    let s = s.replace('$', "");
    let letters = s.chars().take_while(char::is_ascii_alphabetic).count();
    let (l, d) = s.split_at(letters);
    if (l.is_empty() && d.is_empty()) || !d.chars().all(|c| c.is_ascii_digit()) || letters > 3 {
        return None;
    }
    let col = (!l.is_empty()).then(|| column_index_from_string(l));
    let row = if d.is_empty() {
        None
    } else {
        Some(d.parse::<u32>().ok().filter(|r| *r >= 1)?)
    };
    Some((col, row))
}

/// The areas of the sheet edited rewritten in XML.
pub(crate) struct AreaXml<'a> {
    pub(crate) sheet: &'a str,
    pub(crate) edit:  &'a LineEdit,
    /// Whether the XML is the sheet's (its `sqref` and the `location` of its
    /// pivot tables are on it); otherwise only the sources of pivot caches
    /// that name the sheet move.
    pub(crate) own:   bool,
}

impl XmlRewrite for AreaXml<'_> {
    fn formula(&mut self, _formula: &str) -> Option<String> {
        None
    }

    fn area(&mut self, sheet: Option<&str>, area: &str, sqref: bool) -> Option<String> {
        match sheet {
            Some(s) if !s.eq_ignore_ascii_case(self.sheet) => return None,
            None if !self.own => return None,
            _ => {}
        }
        match self.edit.areas(area) {
            Some(new) => (new != area).then_some(new),
            // An sqref all removed is left empty (remove_emptied takes what
            // has it away); other areas are left as they are.
            None => sqref.then(String::new),
        }
    }
}

/// The areas and cells of the elements of the sheet edited kept as read
/// (custom views, the ranges users may edit, the errors not to flag, the
/// sort, scenarios, watches, smart tags) rewritten in their XML. What is all
/// removed gets an empty value, for [`remove_marked`] to take it away.
pub(crate) struct KeptAreaXml<'a> {
    pub(crate) edit: &'a LineEdit,
    /// The autoFilter being read: its first column before and after.
    filter:          Option<(u32, Option<u32>)>,
    /// The page breaks being read are of rows (`true`) or columns.
    breaks:          Option<bool>,
}

impl<'a> KeptAreaXml<'a> {
    pub(crate) fn new(edit: &'a LineEdit) -> Self {
        Self {
            edit,
            filter: None,
            breaks: None,
        }
    }

    /// A cell or area moved; `Some("")` when it is removed and `gone` (it
    /// goes with it), `None` when it is left as it is.
    fn moved(&self, value: &str, sqref: bool, gone: bool) -> Option<String> {
        let new = if sqref {
            self.edit.areas(value)
        } else {
            self.edit.area(value)
        };
        match new {
            Some(new) => Some(new),
            None => gone.then(String::new),
        }
    }
}

impl XmlRewrite for KeptAreaXml<'_> {
    fn formula(&mut self, _formula: &str) -> Option<String> {
        None
    }

    fn element(&mut self, element: &[u8]) {
        match element {
            b"rowBreaks" => self.breaks = Some(true),
            b"colBreaks" => self.breaks = Some(false),
            b"autoFilter" => self.filter = None,
            _ => {}
        }
    }

    fn attribute(&mut self, element: &[u8], name: &[u8], value: &str) -> Option<String> {
        match (element, name) {
            (b"protectedRange" | b"ignoredError", b"sqref") => self.moved(value, true, true),
            (b"selection" | b"scenarios", b"sqref") => self.moved(value, true, false),
            (b"cellWatch" | b"cellSmartTags", b"r") => self.moved(value, false, true),
            (b"selection", b"activeCell") | (b"pane", b"topLeftCell") | (b"inputCells", b"r") => {
                self.moved(value, false, false)
            }
            (b"sortState" | b"sortCondition", b"ref") => self.moved(value, false, false),
            (b"autoFilter", b"ref") => {
                let new = self.edit.area(value);
                let first = |area: &str| parse_point(area.split(':').next()?)?.0;
                if let Some(old) = first(value) {
                    self.filter = Some((old, new.as_deref().and_then(first)));
                }
                new
            }
            // The column of a filter counts from the first of the autoFilter.
            (b"filterColumn", b"colId") => {
                let (old_first, new_first) = self.filter?;
                if self.edit.axis != LineAxis::Columns || self.edit.band.is_some() {
                    return None;
                }
                let column = old_first + value.parse::<u32>().ok()?;
                match (self.edit.index(column), new_first) {
                    (Some(column), Some(first)) if column >= first => {
                        Some((column - first).to_string())
                    }
                    _ => Some(String::new()),
                }
            }
            // A manual page break is after the row (column) of its id.
            (b"brk", b"id") => {
                let rows = self.breaks?;
                if rows != (self.edit.axis == LineAxis::Rows) || self.edit.band.is_some() {
                    return None;
                }
                let id = value.parse::<u32>().ok()?;
                let edit = self.edit;
                let new = if edit.insert {
                    edit.index(id)
                } else if id + 1 >= edit.at + edit.count {
                    Some(id - edit.count)
                } else if id < edit.at {
                    Some(id)
                } else {
                    None
                };
                Some(
                    new.filter(|n| *n > 0)
                        .map(|n| n.to_string())
                        .unwrap_or_default(),
                )
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_move_as_in_excel() {
        let ins = LineEdit::insert_rows(3, 2);
        assert_eq!(ins.area("A1:B2").as_deref(), Some("A1:B2"));
        assert_eq!(ins.area("A2:B3").as_deref(), Some("A2:B5"));
        assert_eq!(ins.area("A3:B4").as_deref(), Some("A5:B6"));
        assert_eq!(ins.area("C7").as_deref(), Some("C9"));
        assert_eq!(ins.area("A:B").as_deref(), Some("A:B"));
        assert_eq!(ins.area("$2:$3").as_deref(), Some("2:5"));
        let del = LineEdit::remove_rows(3, 2);
        assert_eq!(del.area("A3:B4"), None);
        assert_eq!(del.area("A2:B5").as_deref(), Some("A2:B3"));
        assert_eq!(del.area("A4:B8").as_deref(), Some("A3:B6"));
        assert_eq!(del.area("A6").as_deref(), Some("A4"));
        assert_eq!(del.areas("A3 B1:B10 C4").as_deref(), Some("B1:B8"));
        let cols = LineEdit::remove_columns(2, 1);
        assert_eq!(cols.area("A1:C3").as_deref(), Some("A1:B3"));
        assert_eq!(cols.area("B:B"), None);
        assert_eq!(cols.area("1:1").as_deref(), Some("1:1"));
        assert_eq!(LineEdit::insert_columns(1, 1).area("XFD1"), None);
    }

    #[test]
    fn xml_areas_and_sources_move() {
        let edit = LineEdit::insert_rows(2, 1);
        let mut rw = AreaXml {
            sheet: "元",
            edit:  &edit,
            own:   true,
        };
        let xml = r"<x14:sparkline><xm:f>元!A1:A5</xm:f><xm:sqref>B1:B5</xm:sqref></x14:sparkline>";
        assert_eq!(
            String::from_utf8(rewrite_xml(xml.as_bytes(), &mut rw).unwrap()).unwrap(),
            r"<x14:sparkline><xm:f>元!A1:A5</xm:f><xm:sqref>B1:B6</xm:sqref></x14:sparkline>"
        );
        let xml = r#"<worksheetSource ref="A1:B5" sheet="元"/>"#;
        assert_eq!(
            String::from_utf8(rewrite_xml(xml.as_bytes(), &mut rw).unwrap()).unwrap(),
            r#"<worksheetSource ref="A1:B6" sheet="元"/>"#
        );
        assert!(rewrite_xml(br#"<worksheetSource ref="A1:B5" sheet="Other"/>"#, &mut rw).is_none());
    }
}
