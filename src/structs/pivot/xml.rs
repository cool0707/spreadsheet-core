//! Reading and writing the parts of pivot caches and pivot tables
//! (`pivotCacheDefinition`, `pivotCacheRecords`, `pivotTableDefinition`).
//! What the model has no type for is kept ([`Unknown`]) and written back
//! where the schema puts it.

use std::io::Cursor;

use quick_xml::{
    Writer,
    events::{
        BytesDecl,
        Event,
    },
};

use super::{
    CacheField,
    CacheItem,
    CacheSource,
    DataField,
    DataFunction,
    LineItem,
    PageField,
    PivotAxis,
    PivotCache,
    PivotField,
    PivotItem,
    PivotLocation,
    PivotStyle,
    PivotTable,
    PivotValue,
    RecordValue,
};
use crate::{
    helper::const_str::{
        REL_OFC_NS,
        SHEET_MAIN_NS,
    },
    tree::{
        Node,
        Tree,
        Unknown,
        UnknownReader,
    },
    writer::driver::{
        write_end_tag,
        write_new_line,
        write_start_tag,
    },
};

type XmlWriter = Writer<Cursor<Vec<u8>>>;

// ---- reading ----

fn parse(data: &[u8]) -> Option<(Tree, Node)> {
    let data = crate::reader::driver::xml_as_utf8(data.to_vec());
    let tree = Tree::parse(&data).ok()?;
    let root = tree.document_element()?;
    Some((tree, root))
}

fn local(tree: &Tree, node: Node) -> &str {
    tree.local_name(node).unwrap_or_default()
}

fn attr<'t>(tree: &'t Tree, node: Node, name: &str) -> Option<&'t str> {
    tree.attribute(node, name)
}

fn attr_u32(tree: &Tree, node: Node, name: &str) -> Option<u32> {
    attr(tree, node, name).and_then(|v| v.parse().ok())
}

fn attr_i32(tree: &Tree, node: Node, name: &str) -> Option<i32> {
    attr(tree, node, name).and_then(|v| v.parse().ok())
}

fn attr_bool(tree: &Tree, node: Node, name: &str) -> Option<bool> {
    attr(tree, node, name).map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// The attributes of `node` not in `known`, and its children the caller
/// does not read: `read` is given each child and says whether it read it.
fn unknown_of(
    tree: &Tree,
    node: Node,
    known: &[&str],
    mut read: impl FnMut(Node, &str) -> bool,
) -> Unknown {
    let mut reader = UnknownReader::default();
    for child in tree.child_elements(node).collect::<Vec<_>>() {
        let qname = tree.node_qname(child).unwrap_or_default().to_string();
        reader.seen_named(&qname);
        if !read(child, local(tree, child)) {
            reader.keep_node(tree, child);
        }
    }
    let mut unknown = Unknown::default();
    unknown.read_node_attributes(tree, node, known);
    reader.finish_into(&mut unknown);
    unknown
}

/// A value of `sharedItems` or of a record (`n`, `s`, `b`, `e`, `d`, `m`).
fn value_of(tree: &Tree, node: Node) -> Option<PivotValue> {
    let v = attr(tree, node, "v").unwrap_or_default();
    Some(match local(tree, node) {
        "m" => PivotValue::Missing,
        "n" => PivotValue::Number(v.parse().unwrap_or(0.0)),
        "s" => PivotValue::Text(v.into()),
        "b" => PivotValue::Bool(v == "1" || v.eq_ignore_ascii_case("true")),
        "e" => PivotValue::Error(v.into()),
        "d" => PivotValue::Date(v.into()),
        _ => return None,
    })
}

/// A cache read from its definition (`definition`) and its records
/// (`records`, when it has them). `id` is its `cacheId`; `external` the
/// workbook its source is in, when that is another.
pub(crate) fn read_cache(
    definition: &[u8],
    records: Option<&[u8]>,
    id: u32,
    external: Option<&str>,
) -> Option<PivotCache> {
    let (tree, root) = parse(definition)?;
    if local(&tree, root) != "pivotCacheDefinition" {
        return None;
    }
    let mut cache = PivotCache {
        id,
        ..PivotCache::default()
    };
    let mut source = None;
    let mut fields = Vec::new();
    cache.unknown = unknown_of(
        &tree,
        root,
        &["r:id", "recordCount"],
        |child, name| match name {
            "cacheSource" => {
                source = Some(read_source(&tree, child, external));
                true
            }
            "cacheFields" => {
                fields = tree
                    .child_elements(child)
                    .filter(|&f| local(&tree, f) == "cacheField")
                    .map(|f| read_cache_field(&tree, f))
                    .collect();
                true
            }
            _ => false,
        },
    );
    cache.source = source.unwrap_or_default();
    cache.fields = fields;
    if let Some(records) = records.and_then(parse) {
        let (tree, root) = records;
        let mut rows = Vec::new();
        cache.records_unknown = unknown_of(&tree, root, &["count"], |child, name| {
            if name != "r" {
                return false;
            }
            rows.push(
                tree.child_elements(child)
                    .map(|v| {
                        if local(&tree, v) == "x" {
                            RecordValue::Index(attr_u32(&tree, v, "v").unwrap_or(0))
                        } else {
                            RecordValue::Value(value_of(&tree, v).unwrap_or_default())
                        }
                    })
                    .collect(),
            );
            true
        });
        cache.records = Some(rows);
    }
    Some(cache)
}

fn read_source(tree: &Tree, node: Node, external: Option<&str>) -> CacheSource {
    let mut source = CacheSource {
        kind: attr(tree, node, "type").unwrap_or("worksheet").into(),
        external: external.map(Into::into),
        ..CacheSource::default()
    };
    let mut range = None;
    source.unknown = unknown_of(tree, node, &["type"], |child, name| {
        if name == "worksheetSource" {
            range = Some(child);
            true
        } else {
            false
        }
    });
    if let Some(ws) = range {
        source.sheet = attr(tree, ws, "sheet").map(Into::into);
        source.area = attr(tree, ws, "ref").map(Into::into);
        source.name = attr(tree, ws, "name").map(Into::into);
        source.range_unknown =
            unknown_of(tree, ws, &["sheet", "ref", "name", "r:id"], |_, _| false);
    }
    source
}

fn read_cache_field(tree: &Tree, node: Node) -> CacheField {
    let mut field = CacheField {
        name: attr(tree, node, "name").unwrap_or_default().into(),
        num_fmt_id: attr_u32(tree, node, "numFmtId"),
        ..CacheField::default()
    };
    let mut shared = None;
    field.unknown = unknown_of(tree, node, &["name", "numFmtId"], |child, name| {
        if name == "sharedItems" {
            shared = Some(child);
            true
        } else {
            false
        }
    });
    if let Some(shared) = shared {
        field.shared = true;
        let mut items = Vec::new();
        field.shared_unknown = unknown_of(tree, shared, &["count"], |child, _| {
            match value_of(tree, child) {
                Some(value) => {
                    items.push(CacheItem {
                        value,
                        unknown: unknown_of(tree, child, &["v"], |_, _| false),
                    });
                    true
                }
                None => false,
            }
        });
        field.items = items;
    }
    field
}

/// A pivot table read from its part.
pub(crate) fn read_table(data: &[u8]) -> Option<PivotTable> {
    let (tree, root) = parse(data)?;
    if local(&tree, root) != "pivotTableDefinition" {
        return None;
    }
    let mut t = PivotTable {
        name: attr(&tree, root, "name").unwrap_or_default().into(),
        cache_id: attr_u32(&tree, root, "cacheId").unwrap_or(0),
        data_caption: attr(&tree, root, "dataCaption").unwrap_or_default().into(),
        row_grand_totals: attr_bool(&tree, root, "rowGrandTotals").unwrap_or(true),
        col_grand_totals: attr_bool(&tree, root, "colGrandTotals").unwrap_or(true),
        data_on_rows: attr_bool(&tree, root, "dataOnRows").unwrap_or(false),
        ..PivotTable::default()
    };
    let known = [
        "name",
        "cacheId",
        "dataCaption",
        "rowGrandTotals",
        "colGrandTotals",
        "dataOnRows",
    ];
    let mut location = PivotLocation::default();
    let (mut fields, mut row_fields, mut col_fields) = (Vec::new(), Vec::new(), Vec::new());
    let (mut row_items, mut col_items, mut pages, mut data) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut style = None;
    let field_list = |node: Node| -> Vec<i32> {
        tree.child_elements(node)
            .filter(|&f| local(&tree, f) == "field")
            .map(|f| attr_i32(&tree, f, "x").unwrap_or(0))
            .collect()
    };
    let line_items = |node: Node| -> Vec<LineItem> {
        tree.child_elements(node)
            .filter(|&i| local(&tree, i) == "i")
            .map(|i| LineItem {
                kind:   attr(&tree, i, "t").map(Into::into),
                repeat: attr_u32(&tree, i, "r").unwrap_or(0),
                data:   attr_u32(&tree, i, "i").unwrap_or(0),
                x:      tree
                    .child_elements(i)
                    .filter(|&x| local(&tree, x) == "x")
                    .map(|x| attr_u32(&tree, x, "v").unwrap_or(0))
                    .collect(),
            })
            .collect()
    };
    t.unknown = unknown_of(&tree, root, &known, |child, name| {
        match name {
            "location" => {
                location = PivotLocation {
                    area:             attr(&tree, child, "ref").unwrap_or_default().into(),
                    first_header_row: attr_u32(&tree, child, "firstHeaderRow").unwrap_or(0),
                    first_data_row:   attr_u32(&tree, child, "firstDataRow").unwrap_or(0),
                    first_data_col:   attr_u32(&tree, child, "firstDataCol").unwrap_or(0),
                    row_page_count:   attr_u32(&tree, child, "rowPageCount"),
                    col_page_count:   attr_u32(&tree, child, "colPageCount"),
                };
            }
            "pivotFields" => {
                fields = tree
                    .child_elements(child)
                    .filter(|&f| local(&tree, f) == "pivotField")
                    .map(|f| read_pivot_field(&tree, f))
                    .collect();
            }
            "rowFields" => row_fields = field_list(child),
            "colFields" => col_fields = field_list(child),
            "rowItems" => row_items = line_items(child),
            "colItems" => col_items = line_items(child),
            "pageFields" => {
                pages = tree
                    .child_elements(child)
                    .filter(|&p| local(&tree, p) == "pageField")
                    .map(|p| PageField {
                        field:     attr_i32(&tree, p, "fld").unwrap_or(0),
                        item:      attr_u32(&tree, p, "item"),
                        hierarchy: attr_i32(&tree, p, "hier"),
                        unknown:   unknown_of(&tree, p, &["fld", "item", "hier"], |_, _| false),
                    })
                    .collect();
            }
            "dataFields" => {
                data = tree
                    .child_elements(child)
                    .filter(|&d| local(&tree, d) == "dataField")
                    .map(|d| DataField {
                        name:       attr(&tree, d, "name").map(Into::into),
                        field:      attr_u32(&tree, d, "fld").unwrap_or(0),
                        function:   attr(&tree, d, "subtotal")
                            .and_then(DataFunction::of_xml)
                            .unwrap_or_default(),
                        num_fmt_id: attr_u32(&tree, d, "numFmtId"),
                        unknown:    unknown_of(
                            &tree,
                            d,
                            &["name", "fld", "subtotal", "numFmtId"],
                            |_, _| false,
                        ),
                    })
                    .collect();
            }
            "pivotTableStyleInfo" => {
                let flag = |n: &str| attr_bool(&tree, child, n).unwrap_or(false);
                style = Some(PivotStyle {
                    name:             attr(&tree, child, "name").unwrap_or_default().into(),
                    show_row_headers: flag("showRowHeaders"),
                    show_col_headers: flag("showColHeaders"),
                    show_row_stripes: flag("showRowStripes"),
                    show_col_stripes: flag("showColStripes"),
                    show_last_column: flag("showLastColumn"),
                });
            }
            _ => return false,
        }
        true
    });
    t.location = location;
    t.fields = fields;
    t.row_fields = row_fields;
    t.col_fields = col_fields;
    t.row_items = row_items;
    t.col_items = col_items;
    t.page_fields = pages;
    t.data_fields = data;
    t.style = style;
    Some(t)
}

fn read_pivot_field(tree: &Tree, node: Node) -> PivotField {
    let mut field = PivotField {
        axis: attr(tree, node, "axis").and_then(PivotAxis::of_xml),
        data_field: attr_bool(tree, node, "dataField").unwrap_or(false),
        show_all: attr_bool(tree, node, "showAll"),
        ..PivotField::default()
    };
    let mut items = None;
    field.unknown = unknown_of(
        tree,
        node,
        &["axis", "dataField", "showAll"],
        |child, name| {
            if name != "items" {
                return false;
            }
            items = Some(
                tree.child_elements(child)
                    .filter(|&i| local(tree, i) == "item")
                    .map(|i| PivotItem {
                        x:       attr_u32(tree, i, "x"),
                        kind:    attr(tree, i, "t").map(Into::into),
                        hidden:  attr_bool(tree, i, "h").unwrap_or(false),
                        unknown: unknown_of(tree, i, &["x", "t", "h"], |_, _| false),
                    })
                    .collect(),
            );
            true
        },
    );
    field.items = items;
    field
}

// ---- writing ----

fn start(writer: &mut XmlWriter) {
    writer
        .write_event(Event::Decl(BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )))
        .unwrap();
    write_new_line(writer);
}

/// A number as the file writes it.
pub(crate) fn number(n: f64) -> String {
    #[allow(clippy::cast_possible_truncation)]
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn flag(v: bool) -> &'static str {
    if v { "1" } else { "0" }
}

fn write_value(writer: &mut XmlWriter, value: &PivotValue, unknown: &Unknown) {
    let (name, v) = match value {
        PivotValue::Missing => ("m", None),
        PivotValue::Number(n) => ("n", Some(number(*n))),
        PivotValue::Text(t) => ("s", Some(t.to_string())),
        PivotValue::Bool(b) => ("b", Some(flag(*b).to_string())),
        PivotValue::Error(e) => ("e", Some(e.to_string())),
        PivotValue::Date(d) => ("d", Some(d.to_string())),
    };
    let mut attributes: crate::structs::AttrCollection = Vec::new();
    if let Some(v) = &v {
        attributes.push(("v", v.as_str()).into());
    }
    unknown.write_attributes(&mut attributes);
    let has_children = unknown.children().next().is_some();
    write_start_tag(writer, name, attributes, !has_children);
    if has_children {
        let mut u = unknown.writer();
        u.finish(writer);
        write_end_tag(writer, name);
    }
}

/// The attributes of `sharedItems` made from the values of a field: what
/// types they are, their least and greatest.
fn shared_attributes(cache: &PivotCache, field: usize) -> Vec<(&'static str, String)> {
    let f = &cache.fields[field];
    let values: Vec<PivotValue> = if f.items.is_empty() {
        cache
            .records
            .iter()
            .flatten()
            .map(|r| cache.value(r, field))
            .collect()
    } else {
        f.items.iter().map(|i| i.value.clone()).collect()
    };
    let has = |p: fn(&PivotValue) -> bool| values.iter().any(p);
    let string = has(|v| matches!(v, PivotValue::Text(_)));
    let num = has(|v| matches!(v, PivotValue::Number(_)));
    let date = has(|v| matches!(v, PivotValue::Date(_)));
    let blank = has(|v| matches!(v, PivotValue::Missing));
    let other = has(|v| matches!(v, PivotValue::Bool(_) | PivotValue::Error(_)));
    let kinds = [string, num, date, other].iter().filter(|k| **k).count();
    let mut out = Vec::new();
    if !string && !blank && !other && (num || date) {
        out.push(("containsSemiMixedTypes", "0".to_string()));
    }
    if date && !num && !string && !other {
        out.push(("containsNonDate", "0".to_string()));
    }
    if date {
        out.push(("containsDate", "1".to_string()));
    }
    if !string {
        out.push(("containsString", "0".to_string()));
    }
    if blank {
        out.push(("containsBlank", "1".to_string()));
    }
    if kinds > 1 {
        out.push(("containsMixedTypes", "1".to_string()));
    }
    if num {
        out.push(("containsNumber", "1".to_string()));
        let numbers: Vec<f64> = values
            .iter()
            .filter_map(|v| {
                if let PivotValue::Number(n) = v {
                    Some(*n)
                } else {
                    None
                }
            })
            .collect();
        if numbers.iter().all(|n| n.fract() == 0.0) {
            out.push(("containsInteger", "1".to_string()));
        }
        let min = numbers.iter().copied().fold(f64::INFINITY, f64::min);
        let max = numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        out.push(("minValue", number(min)));
        out.push(("maxValue", number(max)));
    }
    if date {
        let mut dates: Vec<&str> = values
            .iter()
            .filter_map(|v| {
                if let PivotValue::Date(d) = v {
                    Some(&**d)
                } else {
                    None
                }
            })
            .collect();
        dates.sort_unstable();
        out.push(("minDate", dates[0].to_string()));
        out.push(("maxDate", dates[dates.len() - 1].to_string()));
    }
    if values
        .iter()
        .any(|v| matches!(v, PivotValue::Text(t) if t.chars().count() > 255))
    {
        out.push(("longText", "1".to_string()));
    }
    out
}

/// The definition of a cache, its records referred to by `records_id` and
/// the workbook of its source by `source_id` (relationships of the part).
pub(crate) fn write_cache(
    cache: &PivotCache,
    records_id: Option<&str>,
    source_id: Option<&str>,
) -> XmlWriter {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let _scope = crate::tree::WrittenScope::enter(&[("", SHEET_MAIN_NS), ("r", REL_OFC_NS)]);
    start(&mut writer);
    let count = cache.records.as_ref().map(|r| r.len().to_string());
    let mut attributes: crate::structs::AttrCollection = vec![
        ("xmlns", SHEET_MAIN_NS).into(),
        ("xmlns:r", REL_OFC_NS).into(),
    ];
    if let Some(id) = records_id {
        attributes.push(("r:id", id).into());
    }
    cache.unknown.write_attributes(&mut attributes);
    if let Some(count) = &count {
        attributes.push(("recordCount", count.as_str()).into());
    }
    write_start_tag(&mut writer, "pivotCacheDefinition", attributes, false);
    let mut kept = cache.unknown.ordered(&[
        "cacheSource",
        "cacheFields",
        "cacheHierarchies",
        "kpis",
        "tupleCache",
        "calculatedItems",
        "calculatedMembers",
        "dimensions",
        "measureGroups",
        "maps",
        "extLst",
    ]);

    // cacheSource
    kept.before(&mut writer, "cacheSource");
    let s = &cache.source;
    let mut attributes: crate::structs::AttrCollection = vec![("type", &*s.kind).into()];
    s.unknown.write_attributes(&mut attributes);
    write_start_tag(&mut writer, "cacheSource", attributes, false);
    let mut inner = s
        .unknown
        .ordered(&["worksheetSource", "consolidation", "extLst"]);
    if s.sheet.is_some() || s.area.is_some() || s.name.is_some() || source_id.is_some() {
        inner.before(&mut writer, "worksheetSource");
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if let Some(area) = &s.area {
            attributes.push(("ref", &**area).into());
        }
        if let Some(name) = &s.name {
            attributes.push(("name", &**name).into());
        }
        if let Some(sheet) = &s.sheet {
            attributes.push(("sheet", &**sheet).into());
        }
        if let Some(id) = source_id {
            attributes.push(("r:id", id).into());
        }
        s.range_unknown.write_attributes(&mut attributes);
        write_start_tag(&mut writer, "worksheetSource", attributes, true);
    }
    inner.finish(&mut writer);
    write_end_tag(&mut writer, "cacheSource");

    // cacheFields
    kept.before(&mut writer, "cacheFields");
    let n = cache.fields.len().to_string();
    write_start_tag(
        &mut writer,
        "cacheFields",
        vec![("count", n.as_str()).into()],
        false,
    );
    for (i, f) in cache.fields.iter().enumerate() {
        let mut attributes: crate::structs::AttrCollection = vec![("name", &*f.name).into()];
        let fmt = f.num_fmt_id.map(|n| n.to_string());
        if let Some(fmt) = &fmt {
            attributes.push(("numFmtId", fmt.as_str()).into());
        }
        f.unknown.write_attributes(&mut attributes);
        write_start_tag(&mut writer, "cacheField", attributes, false);
        let mut fk = f
            .unknown
            .ordered(&["sharedItems", "fieldGroup", "mpMap", "extLst"]);
        if f.shared || cache.refreshed {
            fk.before(&mut writer, "sharedItems");
            let made = if cache.refreshed || f.shared_unknown.is_empty() && !f.items.is_empty() {
                shared_attributes(cache, i)
            } else {
                Vec::new()
            };
            let count = f.items.len().to_string();
            let mut attributes: crate::structs::AttrCollection = Vec::new();
            if cache.refreshed {
                for (k, v) in &made {
                    attributes.push((*k, v.as_str()).into());
                }
            } else {
                f.shared_unknown.write_attributes(&mut attributes);
                for (k, v) in &made {
                    if f.shared_unknown.attribute(k).is_none() {
                        attributes.push((*k, v.as_str()).into());
                    }
                }
            }
            if !f.items.is_empty() {
                attributes.push(("count", count.as_str()).into());
            }
            let children = !f.items.is_empty()
                || (!cache.refreshed && f.shared_unknown.children().next().is_some());
            write_start_tag(&mut writer, "sharedItems", attributes, !children);
            if children {
                for item in &f.items {
                    write_value(&mut writer, &item.value, &item.unknown);
                }
                if !cache.refreshed {
                    f.shared_unknown.writer().finish(&mut writer);
                }
                write_end_tag(&mut writer, "sharedItems");
            }
        }
        fk.finish(&mut writer);
        write_end_tag(&mut writer, "cacheField");
    }
    write_end_tag(&mut writer, "cacheFields");
    kept.finish(&mut writer);
    write_end_tag(&mut writer, "pivotCacheDefinition");
    writer
}

/// The records of a cache, when it has them.
pub(crate) fn write_records(cache: &PivotCache) -> Option<XmlWriter> {
    let records = cache.records.as_ref()?;
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let _scope = crate::tree::WrittenScope::enter(&[("", SHEET_MAIN_NS), ("r", REL_OFC_NS)]);
    start(&mut writer);
    let count = records.len().to_string();
    let mut attributes: crate::structs::AttrCollection = vec![
        ("xmlns", SHEET_MAIN_NS).into(),
        ("xmlns:r", REL_OFC_NS).into(),
    ];
    cache.records_unknown.write_attributes(&mut attributes);
    attributes.push(("count", count.as_str()).into());
    write_start_tag(&mut writer, "pivotCacheRecords", attributes, false);
    let mut kept = cache.records_unknown.ordered(&["r", "extLst"]);
    kept.before(&mut writer, "r");
    let none = Unknown::default();
    for record in records {
        write_start_tag(&mut writer, "r", Vec::new(), false);
        for v in record {
            match v {
                RecordValue::Index(i) => {
                    let i = i.to_string();
                    write_start_tag(&mut writer, "x", vec![("v", i.as_str()).into()], true);
                }
                RecordValue::Value(v) => write_value(&mut writer, v, &none),
            }
        }
        write_end_tag(&mut writer, "r");
    }
    kept.finish(&mut writer);
    write_end_tag(&mut writer, "pivotCacheRecords");
    Some(writer)
}

fn write_fields(writer: &mut XmlWriter, name: &str, fields: &[i32]) {
    if fields.is_empty() {
        return;
    }
    let n = fields.len().to_string();
    write_start_tag(writer, name, vec![("count", n.as_str()).into()], false);
    for f in fields {
        let x = f.to_string();
        write_start_tag(writer, "field", vec![("x", x.as_str()).into()], true);
    }
    write_end_tag(writer, name);
}

fn write_lines(writer: &mut XmlWriter, name: &str, lines: &[LineItem]) {
    if lines.is_empty() {
        return;
    }
    let n = lines.len().to_string();
    write_start_tag(writer, name, vec![("count", n.as_str()).into()], false);
    for line in lines {
        let (r, i) = (line.repeat.to_string(), line.data.to_string());
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if let Some(t) = &line.kind {
            attributes.push(("t", &**t).into());
        }
        if line.repeat > 0 {
            attributes.push(("r", r.as_str()).into());
        }
        if line.data > 0 {
            attributes.push(("i", i.as_str()).into());
        }
        write_start_tag(writer, "i", attributes, line.x.is_empty());
        if !line.x.is_empty() {
            for x in &line.x {
                let v = x.to_string();
                let attributes: crate::structs::AttrCollection = if *x == 0 {
                    Vec::new()
                } else {
                    vec![("v", v.as_str()).into()]
                };
                write_start_tag(writer, "x", attributes, true);
            }
            write_end_tag(writer, "i");
        }
    }
    write_end_tag(writer, name);
}

/// The part of a pivot table.
#[allow(
    clippy::many_single_char_names,
    reason = "the attributes of `location`"
)]
pub(crate) fn write_table(t: &PivotTable) -> XmlWriter {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    let _scope = crate::tree::WrittenScope::enter(&[("", SHEET_MAIN_NS)]);
    start(&mut writer);
    let cache_id = t.cache_id.to_string();
    let mut attributes: crate::structs::AttrCollection = vec![
        ("xmlns", SHEET_MAIN_NS).into(),
        ("name", &*t.name).into(),
        ("cacheId", cache_id.as_str()).into(),
    ];
    // (Required by the schema, empty or not.)
    attributes.push(("dataCaption", &*t.data_caption).into());
    if !t.row_grand_totals {
        attributes.push(("rowGrandTotals", "0").into());
    }
    if !t.col_grand_totals {
        attributes.push(("colGrandTotals", "0").into());
    }
    if t.data_on_rows {
        attributes.push(("dataOnRows", "1").into());
    }
    t.unknown.write_attributes(&mut attributes);
    write_start_tag(&mut writer, "pivotTableDefinition", attributes, false);
    let mut kept = t.unknown.ordered(&[
        "location",
        "pivotFields",
        "rowFields",
        "rowItems",
        "colFields",
        "colItems",
        "pageFields",
        "dataFields",
        "formats",
        "conditionalFormats",
        "chartFormats",
        "pivotHierarchies",
        "pivotTableStyleInfo",
        "filters",
        "rowHierarchiesUsage",
        "colHierarchiesUsage",
        "extLst",
    ]);

    kept.before(&mut writer, "location");
    let l = &t.location;
    let (h, r, c) = (
        l.first_header_row.to_string(),
        l.first_data_row.to_string(),
        l.first_data_col.to_string(),
    );
    let (rp, cp) = (
        l.row_page_count.map(|v| v.to_string()),
        l.col_page_count.map(|v| v.to_string()),
    );
    let mut attributes: crate::structs::AttrCollection = vec![
        ("ref", &*l.area).into(),
        ("firstHeaderRow", h.as_str()).into(),
        ("firstDataRow", r.as_str()).into(),
        ("firstDataCol", c.as_str()).into(),
    ];
    if let Some(v) = &rp {
        attributes.push(("rowPageCount", v.as_str()).into());
    }
    if let Some(v) = &cp {
        attributes.push(("colPageCount", v.as_str()).into());
    }
    write_start_tag(&mut writer, "location", attributes, true);

    kept.before(&mut writer, "pivotFields");
    let n = t.fields.len().to_string();
    write_start_tag(
        &mut writer,
        "pivotFields",
        vec![("count", n.as_str()).into()],
        false,
    );
    for f in &t.fields {
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if let Some(axis) = f.axis {
            attributes.push(("axis", axis.xml()).into());
        }
        if f.data_field {
            attributes.push(("dataField", "1").into());
        }
        f.unknown.write_attributes(&mut attributes);
        if let Some(all) = f.show_all {
            attributes.push(("showAll", flag(all)).into());
        }
        let empty = f.items.is_none() && f.unknown.children().next().is_none();
        write_start_tag(&mut writer, "pivotField", attributes, empty);
        if empty {
            continue;
        }
        let mut fk = f.unknown.ordered(&["items", "autoSortScope", "extLst"]);
        if let Some(items) = &f.items {
            fk.before(&mut writer, "items");
            let n = items.len().to_string();
            write_start_tag(
                &mut writer,
                "items",
                vec![("count", n.as_str()).into()],
                false,
            );
            for item in items {
                let x = item.x.map(|x| x.to_string());
                let mut attributes: crate::structs::AttrCollection = Vec::new();
                item.unknown.write_attributes(&mut attributes);
                if item.hidden {
                    attributes.push(("h", "1").into());
                }
                if let Some(x) = &x {
                    attributes.push(("x", x.as_str()).into());
                }
                if let Some(kind) = &item.kind {
                    attributes.push(("t", &**kind).into());
                }
                write_start_tag(&mut writer, "item", attributes, true);
            }
            write_end_tag(&mut writer, "items");
        }
        fk.finish(&mut writer);
        write_end_tag(&mut writer, "pivotField");
    }
    write_end_tag(&mut writer, "pivotFields");

    kept.before(&mut writer, "rowFields");
    write_fields(&mut writer, "rowFields", &t.row_fields);
    kept.before(&mut writer, "rowItems");
    write_lines(&mut writer, "rowItems", &t.row_items);
    kept.before(&mut writer, "colFields");
    write_fields(&mut writer, "colFields", &t.col_fields);
    kept.before(&mut writer, "colItems");
    write_lines(&mut writer, "colItems", &t.col_items);

    kept.before(&mut writer, "pageFields");
    if !t.page_fields.is_empty() {
        let n = t.page_fields.len().to_string();
        write_start_tag(
            &mut writer,
            "pageFields",
            vec![("count", n.as_str()).into()],
            false,
        );
        for p in &t.page_fields {
            let (fld, item, hier) = (
                p.field.to_string(),
                p.item.map(|v| v.to_string()),
                p.hierarchy.map(|v| v.to_string()),
            );
            let mut attributes: crate::structs::AttrCollection = vec![("fld", fld.as_str()).into()];
            if let Some(v) = &item {
                attributes.push(("item", v.as_str()).into());
            }
            if let Some(v) = &hier {
                attributes.push(("hier", v.as_str()).into());
            }
            p.unknown.write_attributes(&mut attributes);
            write_start_tag(&mut writer, "pageField", attributes, true);
        }
        write_end_tag(&mut writer, "pageFields");
    }

    kept.before(&mut writer, "dataFields");
    if !t.data_fields.is_empty() {
        let n = t.data_fields.len().to_string();
        write_start_tag(
            &mut writer,
            "dataFields",
            vec![("count", n.as_str()).into()],
            false,
        );
        for d in &t.data_fields {
            let (fld, fmt) = (d.field.to_string(), d.num_fmt_id.map(|v| v.to_string()));
            let mut attributes: crate::structs::AttrCollection = Vec::new();
            if let Some(name) = &d.name {
                attributes.push(("name", &**name).into());
            }
            attributes.push(("fld", fld.as_str()).into());
            if d.function != DataFunction::Sum {
                attributes.push(("subtotal", d.function.xml()).into());
            }
            d.unknown.write_attributes(&mut attributes);
            if let Some(fmt) = &fmt {
                attributes.push(("numFmtId", fmt.as_str()).into());
            }
            let children = d.unknown.children().next().is_some();
            write_start_tag(&mut writer, "dataField", attributes, !children);
            if children {
                d.unknown.writer().finish(&mut writer);
                write_end_tag(&mut writer, "dataField");
            }
        }
        write_end_tag(&mut writer, "dataFields");
    }

    kept.before(&mut writer, "pivotTableStyleInfo");
    if let Some(s) = &t.style {
        let attributes: crate::structs::AttrCollection = vec![
            ("name", &*s.name).into(),
            ("showRowHeaders", flag(s.show_row_headers)).into(),
            ("showColHeaders", flag(s.show_col_headers)).into(),
            ("showRowStripes", flag(s.show_row_stripes)).into(),
            ("showColStripes", flag(s.show_col_stripes)).into(),
            ("showLastColumn", flag(s.show_last_column)).into(),
        ];
        write_start_tag(&mut writer, "pivotTableStyleInfo", attributes, true);
    }
    kept.finish(&mut writer);
    write_end_tag(&mut writer, "pivotTableDefinition");
    writer
}
