// filterColumn
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::BytesStart,
};

use super::{
    BooleanValue,
    UInt32Value,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

/// What a column of a filter shows.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterCriteria {
    /// The rows whose cell shows one of the values (`filters`); `blank`:
    /// and those whose cell is empty.
    Values { values: Vec<String>, blank: bool },
    /// One or two comparisons (`customFilters`): the operator (`=`, `<>`,
    /// `>`, `>=`, `<`, `<=`) and what it compares with. `and`: both hold.
    Custom { tests: Vec<(String, String)>, and: bool },
    /// The largest (`top`) or smallest values (`top10`): `val` of them, or
    /// that percentage.
    Top10 { top: bool, percent: bool, val: f64 },
    /// The rows whose cell is filled with a color (`colorFilter`), or whose
    /// text has it (`cell_color` false): the color is the fill of the
    /// differential format `dxf_id` (`Workbook::differential_format`).
    Color { dxf_id: Option<u32>, cell_color: bool },
    /// The rows whose cell shows an icon of a conditional format
    /// (`iconFilter`): the set (`3Arrows`) and the icon in it (from 0); no
    /// icon when None.
    Icon { icon_set: String, icon_id: Option<u32> },
}

/// The operator of a `customFilter` as a comparison.
fn operator_symbol(operator: &str) -> &'static str {
    match operator {
        "lessThan" => "<",
        "lessThanOrEqual" => "<=",
        "notEqual" => "<>",
        "greaterThanOrEqual" => ">=",
        "greaterThan" => ">",
        _ => "=",
    }
}

fn operator_name(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "<" => "lessThan",
        "<=" => "lessThanOrEqual",
        "<>" => "notEqual",
        ">=" => "greaterThanOrEqual",
        ">" => "greaterThan",
        // `equal` is what a customFilter without an operator is.
        _ => return None,
    })
}

/// The value of an attribute as written (`A&amp;B`): unescaped, since the
/// writer escapes it again.
fn unescaped(v: &str) -> String {
    quick_xml::escape::unescape(v).map_or_else(|_| v.to_string(), std::borrow::Cow::into_owned)
}

fn is_true(v: Option<&str>) -> bool {
    matches!(v, Some("1" | "true"))
}

#[derive(Clone, Default, Debug)]
pub struct FilterColumn {
    column_id: UInt32Value,
    hidden_button: BooleanValue,
    /// `showButton="0"`: the button of the column is not shown (autofilters
    /// of sheets; tables say `hiddenButton`).
    show_button: BooleanValue,
    criteria: Option<FilterCriteria>,
    /// What is in the `filterColumn` as read, when it filters by something
    /// `criteria` cannot say (dates grouped by year, month, day: `dateGroupItem`;
    /// a dynamic filter such as "this month"): written back as it was until
    /// the criteria are set.
    kept: Option<Box<crate::tree::Tree>>,
}

impl FilterColumn {
    #[inline]
    #[must_use]
    pub fn column_id(&self) -> u32 {
        self.column_id.value()
    }

    /// The column, counted from the first of the filter (0).
    #[inline]
    pub fn set_column_id(&mut self, value: u32) -> &mut Self {
        self.column_id.set_value(value);
        self
    }

    #[inline]
    #[deprecated(note = "Use set_column_id()")]
    pub fn set_font(&mut self, value: u32) -> &mut Self {
        self.set_column_id(value)
    }

    #[inline]
    #[must_use]
    pub fn hidden_button(&self) -> bool {
        self.hidden_button.value()
    }

    #[inline]
    pub fn set_hidden_button(&mut self, value: bool) -> &mut Self {
        self.hidden_button.set_value(value);
        self
    }

    /// What the column shows: `None` when it filters nothing, or by
    /// something else (dates grouped, dynamic filters...).
    #[inline]
    #[must_use]
    pub fn criteria(&self) -> Option<&FilterCriteria> {
        self.criteria.as_ref()
    }

    #[inline]
    pub fn set_criteria(&mut self, value: Option<FilterCriteria>) -> &mut Self {
        self.criteria = value;
        self.kept = None;
        self
    }

    /// Whether the column filters the rows: by `criteria`, or by something
    /// else the file has (dates grouped, a dynamic filter).
    #[inline]
    #[must_use]
    pub fn is_filtered(&self) -> bool {
        self.criteria.is_some() || self.kept.is_some()
    }

    /// Shows the rows whose cell shows one of `values` (and the empty
    /// ones, with `blank`).
    #[inline]
    pub fn set_values(&mut self, values: Vec<String>, blank: bool) -> &mut Self {
        self.set_criteria(Some(FilterCriteria::Values { values, blank }))
    }

    /// Shows the rows that pass one or two comparisons (operator, value).
    #[inline]
    pub fn set_custom(&mut self, tests: Vec<(String, String)>, and: bool) -> &mut Self {
        self.set_criteria(Some(FilterCriteria::Custom { tests, and }))
    }

    #[inline]
    pub fn set_top10(&mut self, top: bool, percent: bool, val: f64) -> &mut Self {
        self.set_criteria(Some(FilterCriteria::Top10 { top, percent, val }))
    }

    /// Shows the rows whose cell is filled with (`cell_color`), or whose text
    /// has, the color of the differential format `dxf_id`
    /// (`Workbook::add_differential_format`).
    #[inline]
    pub fn set_color(&mut self, dxf_id: Option<u32>, cell_color: bool) -> &mut Self {
        self.set_criteria(Some(FilterCriteria::Color { dxf_id, cell_color }))
    }

    /// Shows the rows whose cell shows the icon `icon_id` (from 0) of the set
    /// `icon_set`, or no icon (None).
    #[inline]
    pub fn set_icon(&mut self, icon_set: impl Into<String>, icon_id: Option<u32>) -> &mut Self {
        self.set_criteria(Some(FilterCriteria::Icon { icon_set: icon_set.into(), icon_id }))
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flg: bool,
    ) {
        set_string_from_xml!(self, e, column_id, "colId");
        set_string_from_xml!(self, e, hidden_button, "hiddenButton");
        set_string_from_xml!(self, e, show_button, "showButton");
        if empty_flg {
            return;
        }
        // (Read as a tree: kept as it is when it filters by something the
        // criteria cannot say.)
        let Some(tree) = crate::tree::read_kept(reader, e, false) else {
            return;
        };
        let Some(column) = tree.document_element() else {
            return;
        };
        let mut known = true;
        let attribute = |node, name: &str| tree.attribute(node, name).map(str::to_string);
        for node in tree.descendants(column).skip(1) {
            let Some(name) = tree.local_name(node) else {
                continue;
            };
            match name {
                "filters" => {
                    self.criteria = Some(FilterCriteria::Values {
                        values: Vec::new(),
                        blank:  is_true(attribute(node, "blank").as_deref()),
                    });
                }
                "filter" => {
                    if let (Some(FilterCriteria::Values { values, .. }), Some(v)) =
                        (&mut self.criteria, attribute(node, "val"))
                    {
                        values.push(v);
                    }
                }
                "customFilters" => {
                    self.criteria = Some(FilterCriteria::Custom {
                        tests: Vec::new(),
                        and:   is_true(attribute(node, "and").as_deref()),
                    });
                }
                "customFilter" => {
                    if let Some(FilterCriteria::Custom { tests, .. }) = &mut self.criteria {
                        let op = attribute(node, "operator").unwrap_or_default();
                        tests.push((
                            operator_symbol(&op).to_string(),
                            attribute(node, "val").unwrap_or_default(),
                        ));
                    }
                }
                "colorFilter" => {
                    self.criteria = Some(FilterCriteria::Color {
                        dxf_id:     attribute(node, "dxfId").and_then(|v| v.parse().ok()),
                        cell_color: attribute(node, "cellColor")
                            .is_none_or(|v| v == "1" || v == "true"),
                    });
                }
                "iconFilter" => {
                    self.criteria = Some(FilterCriteria::Icon {
                        icon_set: attribute(node, "iconSet")
                            .unwrap_or_else(|| "3Arrows".to_string()),
                        icon_id:  attribute(node, "iconId").and_then(|v| v.parse().ok()),
                    });
                }
                "top10" => {
                    let top = attribute(node, "top").is_none_or(|v| v == "1" || v == "true");
                    self.criteria = Some(FilterCriteria::Top10 {
                        top,
                        percent: is_true(attribute(node, "percent").as_deref()),
                        val: attribute(node, "val")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(10.0),
                    });
                }
                _ => known = false,
            }
        }
        if !known {
            self.kept = Some(Box::new(tree));
        }
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.column_id.has_value() {
            attributes.push(("colId", self.column_id.value_string()).into());
        }
        if self.hidden_button.has_value() {
            attributes.push(("hiddenButton", self.hidden_button.value_string()).into());
        }
        if self.show_button.has_value() {
            attributes.push(("showButton", self.show_button.value_string()).into());
        }

        // filterColumn
        if let Some(kept) = &self.kept {
            write_start_tag(writer, "filterColumn", attributes, false);
            if let Some(column) = kept.document_element() {
                for child in kept.child_elements(column) {
                    kept.write_node(writer, child, true).unwrap();
                }
            }
            write_end_tag(writer, "filterColumn");
            return;
        }
        write_start_tag(writer, "filterColumn", attributes, self.criteria.is_none());
        let Some(criteria) = &self.criteria else { return };
        match criteria {
            FilterCriteria::Values { values, blank } => {
                let mut attributes: crate::structs::AttrCollection = Vec::new();
                if *blank {
                    attributes.push(("blank", "1").into());
                }
                write_start_tag(writer, "filters", attributes, values.is_empty());
                for v in values {
                    write_start_tag(writer, "filter", vec![("val", v.as_str()).into()], true);
                }
                if !values.is_empty() {
                    write_end_tag(writer, "filters");
                }
            }
            FilterCriteria::Custom { tests, and } => {
                let mut attributes: crate::structs::AttrCollection = Vec::new();
                if *and {
                    attributes.push(("and", "1").into());
                }
                write_start_tag(writer, "customFilters", attributes, tests.is_empty());
                for (op, val) in tests {
                    let mut attributes: crate::structs::AttrCollection = Vec::new();
                    if let Some(name) = operator_name(op) {
                        attributes.push(("operator", name).into());
                    }
                    attributes.push(("val", val.as_str()).into());
                    write_start_tag(writer, "customFilter", attributes, true);
                }
                if !tests.is_empty() {
                    write_end_tag(writer, "customFilters");
                }
            }
            FilterCriteria::Top10 { top, percent, val } => {
                let val = val.to_string();
                let mut attributes: crate::structs::AttrCollection = Vec::new();
                if !*top {
                    attributes.push(("top", "0").into());
                }
                if *percent {
                    attributes.push(("percent", "1").into());
                }
                attributes.push(("val", val.as_str()).into());
                write_start_tag(writer, "top10", attributes, true);
            }
            FilterCriteria::Color { dxf_id, cell_color } => {
                let id = dxf_id.map(|i| i.to_string());
                let mut attributes: crate::structs::AttrCollection = Vec::new();
                if let Some(id) = &id {
                    attributes.push(("dxfId", id.as_str()).into());
                }
                if !*cell_color {
                    attributes.push(("cellColor", "0").into());
                }
                write_start_tag(writer, "colorFilter", attributes, true);
            }
            FilterCriteria::Icon { icon_set, icon_id } => {
                let id = icon_id.map(|i| i.to_string());
                let mut attributes: crate::structs::AttrCollection =
                    vec![("iconSet", icon_set.as_str()).into()];
                if let Some(id) = &id {
                    attributes.push(("iconId", id.as_str()).into());
                }
                write_start_tag(writer, "iconFilter", attributes, true);
            }
        }
        write_end_tag(writer, "filterColumn");
    }
}
