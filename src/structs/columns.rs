// fills
use std::{
    collections::BTreeMap,
    io::Cursor,
};

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use crate::{
    reader::driver::{
        get_attribute,
        xml_read_loop,
    },
    structs::{
        Cells,
        Column,
        MergeCells,
        Stylesheet,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

/// The columns that have a width or a format of their own, by their number.
#[derive(Clone, Default, Debug)]
pub(crate) struct Columns {
    column: BTreeMap<u32, Column>,
}

impl Columns {
    /// The columns in order.
    #[inline]
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Column> {
        self.column.values()
    }

    #[inline]
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Column> {
        self.column.values_mut()
    }

    #[inline]
    pub(crate) fn column(&self, value: u32) -> Option<&Column> {
        self.column.get(&value)
    }

    #[inline]
    pub(crate) fn column_mut(&mut self, value: u32) -> &mut Column {
        self.column.entry(value).or_insert_with(|| {
            let mut obj = Column::default();
            obj.set_col_num(value);
            obj
        })
    }

    #[inline]
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&Column) -> bool) {
        self.column.retain(|_, column| keep(column));
    }

    /// Puts a column in place of the one with its number.
    #[inline]
    pub(crate) fn set_column(&mut self, value: Column) -> &mut Self {
        self.column.insert(value.col_num(), value);
        self
    }

    pub(crate) fn calculation_auto_width(
        &mut self,
        cells: &Cells,
        merge_cells: &MergeCells,
    ) -> &mut Self {
        for column in self.column.values_mut() {
            let has_horizontal = merge_cells.has_horizontal(column.col_num());
            if has_horizontal {
                continue;
            }
            column.calculation_auto_width(cells);
        }
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
        stylesheet: &Stylesheet,
    ) {
        xml_read_loop!(
            reader,
            Event::Empty(ref e) => {
                if e.name().into_inner() == b"col" {
                    let mut obj = Column::default();
                    obj.set_attributes(reader, e, stylesheet);
                    let min = get_attribute(e, b"min").unwrap().parse::<u32>().unwrap();
                    let max = get_attribute(e, b"max").unwrap().parse::<u32>().unwrap();
                    for i in min..=max {
                        obj.set_col_num(i);
                        self.set_column(obj.clone());
                    }
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"cols" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "cols")
        );
    }

    /// Writes `cols`, `default_width` the width a column without one of its
    /// own is written with (the sheet's default, as the file has it). The
    /// columns that give nothing are left out.
    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        stylesheet: &mut Stylesheet,
        default_width: f64,
    ) {
        if self.column.values().all(Column::is_plain) {
            return;
        }

        // cols
        write_start_tag(writer, "cols", vec![], false);

        // col

        let mut column_iter = self.column.values().filter(|c| !c.is_plain());
        let mut column_raw = column_iter.next();
        let mut obj = column_raw.unwrap();
        let mut min = obj.col_num();
        let mut max = min;

        loop {
            column_raw = column_iter.next();
            if let Some(column) = column_raw {
                if column.col_num() == max + 1
                    && column.same_attributes(obj)
                    && column.style() == obj.style()
                {
                    max += 1;
                } else {
                    Self::write_to_column(writer, min, max, obj, stylesheet, default_width);
                    obj = column;
                    min = obj.col_num();
                    max = min;
                }
            } else {
                Self::write_to_column(writer, min, max, obj, stylesheet, default_width);
                break;
            }
        }

        write_end_tag(writer, "cols");
    }

    pub(crate) fn write_to_column(
        writer: &mut Writer<Cursor<Vec<u8>>>,
        min: u32,
        max: u32,
        column: &Column,
        stylesheet: &mut Stylesheet,
        default_width: f64,
    ) {
        // col
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        let min_str = min.to_string();
        let max_str = max.to_string();
        attributes.push(("min", min_str).into());
        attributes.push(("max", max_str).into());
        let width = if column.width.has_value() {
            column.width.value_string()
        } else {
            default_width.to_string()
        };
        attributes.push(("width", &width).into());
        if column.hidden.value() {
            attributes.push(("hidden", column.hidden.value_string()).into());
        }
        if column.best_fit.value() {
            attributes.push(("bestFit", column.best_fit.value_string()).into());
        }
        let outline_level = column.outline_level.value_string();
        if column.outline_level.value() > 0 {
            attributes.push(("outlineLevel", &outline_level).into());
        }
        if column.collapsed.value() {
            attributes.push(("collapsed", "1").into());
        }
        if column.phonetic.value() {
            attributes.push(("phonetic", "1").into());
        }
        if column.custom_width && column.width.has_value() {
            attributes.push(("customWidth", "1").into());
        }
        let xf_index_str: String;
        let xf_index = stylesheet.set_style(column.style());
        if xf_index > 0 {
            xf_index_str = xf_index.to_string();
            attributes.push(("style", &xf_index_str).into());
        }
        write_start_tag(writer, "col", attributes, true);
    }
}
impl Columns {
    /// Moves the columns with the ones inserted or removed (those removed
    /// go).
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.column = std::mem::take(&mut self.column)
            .into_values()
            .filter(|x| !x.removed_by(edit))
            .map(|mut column| {
                column.shift_lines(edit);
                (column.col_num(), column)
            })
            .collect();
    }
}
