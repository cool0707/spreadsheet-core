use std::collections::HashMap;
use quick_xml::{
    Reader,
    events::BytesStart,
    events::Event,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
    },
    xml_read_loop,
};
use crate::{
    StringValue,
    helper::{
        coordinate::{
            CellCoordinates,
            column_index_from_string,
            string_from_column_index,
        },
        range::{
            get_coordinate_list,
            get_start_and_end_point,
        },
    },
    structs::{
        AutoFilter,
        Cell,
        CellRawValue,
        CellValue,
        Cells,
        Color,
        Column,
        ColumnBreaks,
        Columns,
        Comment,
        ConditionalFormatting,
        DataValidations,
        EnumValue,
        HeaderFooter,
        Hyperlink,
        MediaObject,
        MergeCells,
        OleObjects,
        PageMargins,
        PageSetup,
        PrintOptions,
        Range,
        Row,
        RowBreaks,
        Rows,
        SheetFormatProperties,
        SheetProtection,
        SheetStateValues,
        SheetViews,
        Style,
        Table,
        drawing::spreadsheet::WorksheetDrawing,
        office2010::excel::DataValidations as DataValidations2010,
        office2019::threaded_comment::ThreadedComment,
    },
};

/// A Worksheet Object.
#[derive(Clone, Debug, Default)]
pub struct Worksheet {
    kept_content:                crate::structs::KeptContent,
    /// The attributes of `sheetPr` read that the model has nothing for
    /// (`filterMode`, `enableFormatConditionsCalculation`...).
    sheet_pr_attributes:               Vec<(Box<str>, Box<str>)>,
    /// How the furigana of the sheet are shown (`phoneticPr`).
    phonetic_properties:               Option<crate::structs::PhoneticProperties>,
    /// Whether the sheet is calculated in full when the file is opened
    /// (`sheetCalcPr`).
    full_calc_on_load:                 Option<bool>,
    /// The errors not flagged in cells (`ignoredErrors`).
    ignored_errors:                    Vec<crate::structs::IgnoredError>,
    /// Where the summaries of the groups are (`sheetPr/outlinePr`).
    outline_properties:                Option<crate::structs::OutlineProperties>,
    r_id:                              Box<str>,
    sheet_id:                          Box<str>,
    title:                             Box<str>,
    state:                             EnumValue<SheetStateValues>,
    cells:                             Cells,
    /// What the array formulas of the sheet spill, while the workbook is
    /// calculated ([`Self::spills`]).
    spills:                            crate::structs::Spills,
    rows:                              Rows,
    columns:                           Columns,
    worksheet_drawing:                 WorksheetDrawing,
    page_setup:                        PageSetup,
    page_margins:                      PageMargins,
    header_footer:                     HeaderFooter,
    sheet_views:                       SheetViews,
    conditional_formatting_collection: Vec<ConditionalFormatting>,
    conditional_formatting_2010_collection: Vec<ConditionalFormatting>,
    merge_cells:                       MergeCells,
    hyperlinks:                        Vec<Hyperlink>,
    auto_filter:                       Option<AutoFilter>,
    comments:                          Vec<Comment>,
    threaded_comments:                 Vec<ThreadedComment>,
    tab_color:                         Option<Color>,
    code_name:                         StringValue,
    ole_objects:                       OleObjects,
    /// The form controls and `ActiveX` controls of its VML drawing, kept as
    /// read.
    vml_controls:                      Vec<crate::structs::vml::VmlControlShape>,
    /// The sheet's `<controls>`, with the parts of the controls.
    sheet_controls:                    crate::structs::SheetControls,
    print_options:                     PrintOptions,
    column_breaks:                     ColumnBreaks,
    row_breaks:                        RowBreaks,
    tables:                            Vec<Table>,
    data_validations:                  Option<DataValidations>,
    data_validations_2010:             Option<DataValidations2010>,
    sheet_format_properties:           SheetFormatProperties,
    sheet_protection:                  Option<SheetProtection>,
}

impl Worksheet {
    /// The parts `parts` as they are now ([`crate::command`]).
    pub(crate) fn parts_now(&self, parts: &[crate::command::SheetPart]) -> crate::command::SheetParts {
        use crate::command::{DrawingParts, LookParts, PageParts, SheetPart};
        let mut out = crate::command::SheetParts::default();
        for part in parts {
            match part {
                SheetPart::Drawing => {
                    out.drawing = Some(Box::new(DrawingParts {
                        drawing:  self.worksheet_drawing.clone(),
                        ole:      self.ole_objects.clone(),
                        vml:      self.vml_controls.clone(),
                        controls: self.sheet_controls.clone(),
                    }));
                }
                SheetPart::Comments => out.comments = Some((self.comments.clone(), self.threaded_comments.clone())),
                SheetPart::Conditional => {
                    out.conditional = Some((
                        self.conditional_formatting_collection.clone(),
                        self.conditional_formatting_2010_collection.clone(),
                    ));
                }
                SheetPart::Validations => {
                    out.validations = Some((self.data_validations.clone(), self.data_validations_2010.clone()));
                }
                SheetPart::Hyperlinks => out.hyperlinks = Some(self.hyperlinks.clone()),
                SheetPart::Tables => out.tables = Some(self.tables.clone()),
                SheetPart::Filter => out.filter = Some(self.auto_filter.clone()),
                SheetPart::Merges => out.merges = Some(self.merge_cells.clone()),
                SheetPart::Page => {
                    out.page = Some(Box::new(PageParts {
                        setup:         self.page_setup.clone(),
                        margins:       self.page_margins.clone(),
                        header_footer: self.header_footer.clone(),
                        options:       self.print_options.clone(),
                        column_breaks: self.column_breaks.clone(),
                        row_breaks:    self.row_breaks.clone(),
                    }));
                }
                SheetPart::Views => out.views = Some(self.sheet_views.clone()),
                SheetPart::Protection => out.protection = Some(self.sheet_protection.clone()),
                SheetPart::Look => {
                    out.look = Some(Box::new(LookParts {
                        tab_color:      self.tab_color.clone(),
                        state:          self.state.clone(),
                        code_name:      self.code_name.clone(),
                        outline:        self.outline_properties.clone(),
                        format:         self.sheet_format_properties.clone(),
                        pr_attributes:  self.sheet_pr_attributes.clone(),
                        phonetic:       self.phonetic_properties,
                        ignored_errors: self.ignored_errors.clone(),
                        full_calc:      self.full_calc_on_load,
                    }));
                }
                SheetPart::Kept => out.kept = Some(self.kept_content.clone()),
            }
        }
        out
    }

    /// Puts the parts `parts` holds in place, and leaves in it those they
    /// replaced ([`crate::command`]).
    pub(crate) fn swap_parts(&mut self, parts: &mut crate::command::SheetParts) {
        use std::mem::swap;
        if let Some(d) = parts.drawing.as_deref_mut() {
            swap(&mut self.worksheet_drawing, &mut d.drawing);
            swap(&mut self.ole_objects, &mut d.ole);
            swap(&mut self.vml_controls, &mut d.vml);
            swap(&mut self.sheet_controls, &mut d.controls);
        }
        if let Some((c, t)) = parts.comments.as_mut() {
            swap(&mut self.comments, c);
            swap(&mut self.threaded_comments, t);
        }
        if let Some((m, x)) = parts.conditional.as_mut() {
            swap(&mut self.conditional_formatting_collection, m);
            swap(&mut self.conditional_formatting_2010_collection, x);
        }
        if let Some((v, x)) = parts.validations.as_mut() {
            swap(&mut self.data_validations, v);
            swap(&mut self.data_validations_2010, x);
        }
        if let Some(h) = parts.hyperlinks.as_mut() {
            swap(&mut self.hyperlinks, h);
        }
        if let Some(t) = parts.tables.as_mut() {
            swap(&mut self.tables, t);
        }
        if let Some(f) = parts.filter.as_mut() {
            swap(&mut self.auto_filter, f);
        }
        if let Some(m) = parts.merges.as_mut() {
            swap(&mut self.merge_cells, m);
        }
        if let Some(p) = parts.page.as_deref_mut() {
            swap(&mut self.page_setup, &mut p.setup);
            swap(&mut self.page_margins, &mut p.margins);
            swap(&mut self.header_footer, &mut p.header_footer);
            swap(&mut self.print_options, &mut p.options);
            swap(&mut self.column_breaks, &mut p.column_breaks);
            swap(&mut self.row_breaks, &mut p.row_breaks);
        }
        if let Some(v) = parts.views.as_mut() {
            swap(&mut self.sheet_views, v);
        }
        if let Some(p) = parts.protection.as_mut() {
            swap(&mut self.sheet_protection, p);
        }
        if let Some(l) = parts.look.as_deref_mut() {
            swap(&mut self.tab_color, &mut l.tab_color);
            swap(&mut self.state, &mut l.state);
            swap(&mut self.code_name, &mut l.code_name);
            swap(&mut self.outline_properties, &mut l.outline);
            swap(&mut self.sheet_format_properties, &mut l.format);
            swap(&mut self.sheet_pr_attributes, &mut l.pr_attributes);
            swap(&mut self.phonetic_properties, &mut l.phonetic);
            swap(&mut self.ignored_errors, &mut l.ignored_errors);
            swap(&mut self.full_calc_on_load, &mut l.full_calc);
        }
        if let Some(k) = parts.kept.as_mut() {
            swap(&mut self.kept_content, k);
        }
    }
}

impl Worksheet {
    // ************************
    // Value
    // ************************

    /// Get value.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `String` - Value of the specified cell.
    /// # Examples
    /// ```
    /// let book = umya_spreadsheet::new_file();
    /// let worksheet = book.sheet(0).unwrap();
    /// let value = worksheet.value("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let value = worksheet.value((1, 1));
    /// ```
    #[inline]
    pub fn value<T>(&self, coordinate: T) -> String
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.cell((col, row))
            .map(|v| v.value().into())
            .unwrap_or_default()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use value()")]
    pub fn get_value<T>(&self, coordinate: T) -> String
    where
        T: Into<CellCoordinates>,
    {
        self.value(coordinate)
    }

    /// Get value number.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)`
    /// # Return value
    /// * `Option<f64>` - Value of the specified cell.
    /// # Examples
    /// ```
    /// let book = umya_spreadsheet::new_file();
    /// let worksheet = book.sheet(0).unwrap();
    /// let value = worksheet.value_number("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let value = worksheet.value_number((1, 1));
    /// ```
    #[inline]
    pub fn value_number<T>(&self, coordinate: T) -> Option<f64>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.cell((col, row)).and_then(Cell::value_number)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use value_number()")]
    pub fn get_value_number<T>(&self, coordinate: T) -> Option<f64>
    where
        T: Into<CellCoordinates>,
    {
        self.value_number(coordinate)
    }

    /// Get formatted value.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `String` - Formatted value of the specified cell.
    /// # Examples
    /// ```
    /// let book = umya_spreadsheet::new_file();
    /// let worksheet = book.sheet(0).unwrap();
    /// let value = worksheet.formatted_value("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let value = worksheet.formatted_value((1, 1));
    /// ```
    #[inline]
    pub fn formatted_value<T>(&self, coordinate: T) -> String
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.cells.formatted_value_by_column_and_row(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use formatted_value()")]
    pub fn get_formatted_value<T>(&self, coordinate: T) -> String
    where
        T: Into<CellCoordinates>,
    {
        self.formatted_value(coordinate)
    }

    // ************************
    // Cell
    // ************************
    /// Every cell with its place, by row and then by column: (column, row,
    /// cell). A cell does not hold its place: the sheet does.
    #[inline]
    pub fn cells(&self) -> impl Iterator<Item = (u32, u32, &Cell)> {
        self.cells.iter()
    }

    /// Every cell with its place, to change what it holds.
    #[inline]
    pub fn cells_mut(&mut self) -> impl Iterator<Item = (u32, u32, &mut Cell)> {
        self.cells.iter_mut()
    }

    /// The cells as the sheet holds them, by row and then by column: to
    /// walk a block or a column in order ([`Cells::iter_block`]) without
    /// collecting the cells.
    #[inline]
    #[must_use]
    pub fn cell_collection(&self) -> &Cells {
        &self.cells
    }

    /// (This method is crate only.)
    /// Get Cells in mutable.
    #[inline]
    pub(crate) fn cell_collection_mut(&mut self) -> &mut Cells {
        &mut self.cells
    }

    /// Get cell.
    /// # Note
    /// Cells with unset Value and Style will return None.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `Option` - Cell in the Some.
    /// # Examples
    /// ```
    /// let book = umya_spreadsheet::new_file();
    /// let worksheet = book.sheet(0).unwrap();
    /// let cell = worksheet.cell("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let cell = worksheet.cell((1, 1));
    /// ```
    #[inline]
    pub fn cell<T>(&self, coordinate: T) -> Option<&Cell>
    where
        T: Into<CellCoordinates>,
    {
        self.cells.get(coordinate)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use cell()")]
    pub fn get_cell<T>(&self, coordinate: T) -> Option<&Cell>
    where
        T: Into<CellCoordinates>,
    {
        self.cell(coordinate)
    }

    /// Get cell with mutable.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `&mut Cell` - Cell with mutable.
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// let cell = worksheet.cell_mut("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let cell = worksheet.cell_mut((1, 1));
    /// ```
    pub fn cell_mut<T>(&mut self, coordinate: T) -> &mut Cell
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        if self.cells.get((col, row)).is_none() {
            return self.cell_mut_as_read((col, row));
        }
        self.cells
            .get_existing_mut(col, row)
            .expect("the cell is there")
    }

    /// The cell at `coordinate` when the sheet has one, to change what it
    /// holds: nothing is made (no cell, and no dimension of its row or its
    /// column).
    #[inline]
    pub fn existing_cell_mut<T>(&mut self, coordinate: T) -> Option<&mut Cell>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.cells.get_existing_mut(col, row)
    }

    /// The cell at `coordinate`, made when the sheet has none: a new cell
    /// takes the style of its row or its column. The row and the column get
    /// no dimensions of their own for it.
    pub(crate) fn cell_mut_as_read<T>(&mut self, coordinate: T) -> &mut Cell
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        let style = Self::style_of_lines(&self.rows, &self.columns, col, row);
        self.cells.get_mut((col, row), style)
    }

    /// The style a new cell takes: its row's, else its column's.
    fn style_of_lines<'a>(rows: &'a Rows, columns: &'a Columns, col: u32, row: u32) -> Option<&'a Style> {
        rows.row_dimension(row)
            .filter(|row| row.has_style())
            .map(Row::style)
            .or_else(|| columns.column(col).filter(|column| column.has_style()).map(Column::style))
    }

    /// What the array formulas of the sheet spill, while the workbook is
    /// calculated ([`Spills`](crate::structs::Spills)): empty for a sheet as
    /// it is read, where the cells hold what was spilled into them.
    #[inline]
    #[must_use]
    pub fn spills(&self) -> &crate::structs::Spills {
        &self.spills
    }

    #[inline]
    pub fn spills_mut(&mut self) -> &mut crate::structs::Spills {
        &mut self.spills
    }

    /// The cells written for the spilled values ([`Self::spills`]), row by
    /// row, as (column, row, cell): the cell of the sheet with the value,
    /// when it holds nothing of its own, or a new one with the style of its
    /// row or column. A spilled value where a cell holds a value or a
    /// formula is not written (the cell is), and neither is an empty one.
    #[must_use]
    pub fn spilled_cells(&self) -> Vec<(u32, u32, Cell)> {
        let mut out = Vec::new();
        for (at, value) in self.spills.values() {
            let raw = match value {
                gridcraft_core::Value::Empty | gridcraft_core::Value::Array(_) => continue,
                gridcraft_core::Value::Number(n) => CellRawValue::Numeric(*n),
                gridcraft_core::Value::Bool(b) => CellRawValue::Bool(*b),
                gridcraft_core::Value::Text(s) => CellRawValue::String(s.clone()),
                gridcraft_core::Value::Error(e) => CellRawValue::of_error(*e),
            };
            let (col, row) = (at.col + 1, at.row + 1);
            let mut cell = match self.cells.get((col, row)) {
                Some(cell) if !cell.cell_value().is_empty() => continue,
                Some(cell) => cell.clone(),
                None => {
                    let mut cell = Cell::default();
                    if let Some(style) = Self::style_of_lines(&self.rows, &self.columns, col, row) {
                        cell.set_style(style.clone());
                    }
                    cell
                }
            };
            cell.cell_value_mut().set_raw_value(raw);
            out.push((col, row, cell));
        }
        out
    }

    #[deprecated(since = "3.0.0", note = "Use cell_mut()")]
    pub fn get_cell_mut<T>(&mut self, coordinate: T) -> &mut Cell
    where
        T: Into<CellCoordinates>,
    {
        self.cell_mut(coordinate)
    }

    /// Puts `cell` at `coordinate`, in place of the cell there. The cell
    /// brings its own style (its row and column give it none) and its
    /// formula as it is: a cell copied from another place has its formula
    /// moved with [`Cell::move_formula`].
    pub fn set_cell<T>(&mut self, coordinate: T, cell: Cell) -> &mut Self
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.cells.add(col, row, cell);
        self
    }

    /// Remove Cell
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Examples
    /// ```rust
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.remove_cell("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// worksheet.remove_cell((1, 1));
    /// ```
    #[inline]
    pub fn remove_cell<T>(&mut self, coordinate: T) -> bool
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.cells.remove(col, row)
    }

    /// Get cell value.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `&CellValue` - `CellValue`.
    /// # Examples
    /// ```
    /// let book = umya_spreadsheet::new_file();
    /// let worksheet = book.sheet(0).unwrap();
    /// let cell_value = worksheet.cell_value("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let cell_value = worksheet.cell_value((1, 1));
    /// ```
    #[inline]
    pub fn cell_value<T>(&self, coordinate: T) -> &CellValue
    where
        T: Into<CellCoordinates>,
    {
        self.cells.cell_value(coordinate)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use cell_value()")]
    pub fn get_cell_value<T>(&self, coordinate: T) -> &CellValue
    where
        T: Into<CellCoordinates>,
    {
        self.cell_value(coordinate)
    }

    /// Get cell value with mutable.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `&mut CellValue` - `CellValue` with mutable.
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// let cell_value = worksheet.cell_value_mut("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let cell_value = worksheet.cell_value_mut((1, 1));
    /// ```
    #[inline]
    pub fn cell_value_mut<T>(&mut self, coordinate: T) -> &mut CellValue
    where
        T: Into<CellCoordinates>,
    {
        self.cell_mut(coordinate).cell_value_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use cell_value_mut()")]
    pub fn get_cell_value_mut<T>(&mut self, coordinate: T) -> &mut CellValue
    where
        T: Into<CellCoordinates>,
    {
        self.cell_value_mut(coordinate)
    }

    /// Gets the cell value by specifying an range.
    /// # Arguments
    /// * `range` - range. ex) "A1:C5"
    /// # Return value
    /// *`Vec<&CellValue>` - `CellValue` List.
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// let mut cell_value_List = worksheet.cell_value_by_range("A1:C5");
    /// ```
    #[inline]
    #[must_use]
    pub fn cell_value_by_range(&self, range: &str) -> Vec<&CellValue> {
        self.cells
            .iter_all_cell_values_by_range_sorted_by_row(range)
            .collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cell_value_by_range()")]
    pub fn get_cell_value_by_range(&self, range: &str) -> Vec<&CellValue> {
        self.cell_value_by_range(range)
    }

    /// Get the upper-left corner cell of a cell inside a merged cell range (if
    /// any).
    pub fn map_merged_cell<T>(&self, coordinate: T) -> (u32, u32)
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.merge_cells
            .range_collection()
            .iter()
            .find_map(|range| {
                let start_col = range.coordinate_start_col()?;
                let start_row = range.coordinate_start_row()?;
                let end_col = range.coordinate_end_col()?;
                let end_row = range.coordinate_end_row()?;
                if col >= start_col.num()
                    && col <= end_col.num()
                    && row >= start_row.num()
                    && row <= end_row.num()
                {
                    Some((start_col.num(), start_row.num()))
                } else {
                    None
                }
            })
            .unwrap_or((col, row))
    }

    /// Get style.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `&Style` - Style.
    /// # Examples
    /// ```
    /// let book = umya_spreadsheet::new_file();
    /// let worksheet = book.sheet(0).unwrap();
    /// let style = worksheet.style("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let style = worksheet.style((1, 1));
    /// ```
    #[inline]
    pub fn style<T>(&self, coordinate: T) -> &Style
    where
        T: Into<CellCoordinates>,
    {
        self.cells.style(coordinate)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use style()")]
    pub fn get_style<T>(&self, coordinate: T) -> &Style
    where
        T: Into<CellCoordinates>,
    {
        self.style(coordinate)
    }

    /// Get style with mutable.
    /// # Arguments
    /// * `coordinate` - Specify the coordinates. ex) `"A1"` or `(1, 1)` or `(1,
    ///   1)`
    /// # Return value
    /// * `&mut Style` - Style with mutable.
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// let style = worksheet.style_mut("A1");
    /// // or pass in a tuple `(col, row)`, both col and row starting at `1`
    /// let style = worksheet.style_mut((1, 1));
    /// ```
    #[inline]
    pub fn style_mut<T>(&mut self, coordinate: T) -> &mut Style
    where
        T: Into<CellCoordinates>,
    {
        self.cell_mut(coordinate).style_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use style_mut()")]
    pub fn get_style_mut<T>(&mut self, coordinate: T) -> &mut Style
    where
        T: Into<CellCoordinates>,
    {
        self.style_mut(coordinate)
    }

    #[inline]
    pub fn set_style<T>(&mut self, coordinate: T, style: Style) -> &mut Self
    where
        T: Into<CellCoordinates>,
    {
        self.cell_mut(coordinate).set_style(style);
        self
    }

    /// Set style by range.
    /// # Arguments
    /// * `range` - Specify the range. ex) "A1:B2"
    /// * `style` - Style
    /// # Return value
    /// * `&mut Self` - Self.
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// let mut style = umya_spreadsheet::Style::default();
    /// style
    ///     .borders_mut()
    ///     .bottom_mut()
    ///     .set_border_style(umya_spreadsheet::Border::BORDER_MEDIUM);
    /// worksheet.set_style_by_range("A1:A3", &style);
    /// ```
    pub fn set_style_by_range(&mut self, range: &str, style: &Style) -> &mut Self {
        let coordinate_list = get_coordinate_list(range);

        let (col_num_start, row_num_start) = coordinate_list[0];
        if col_num_start == 0 {
            let (_, row_num_end) = coordinate_list[1];
            for row_num in row_num_start..=row_num_end {
                self.row_dimension_mut(row_num).set_style(style.clone());
            }
            return self;
        }
        if row_num_start == 0 {
            let (col_num_end, _) = coordinate_list[1];
            for col_num in col_num_start..=col_num_end {
                self.column_dimension_by_number_mut(col_num)
                    .set_style(style.clone());
            }
            return self;
        }

        for (col_num, row_num) in coordinate_list {
            self.set_style((col_num, row_num), style.clone());
        }
        self
    }

    // ************************
    // Comment
    // ************************
    /// Get Comments
    #[inline]
    #[must_use]
    pub fn comments(&self) -> &[Comment] {
        &self.comments
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use comments()")]
    pub fn get_comments(&self) -> &[Comment] {
        self.comments()
    }

    /// Get Comments in mutable.
    #[inline]
    pub fn comments_mut(&mut self) -> &mut Vec<Comment> {
        &mut self.comments
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use comments_mut()")]
    pub fn get_comments_mut(&mut self) -> &mut Vec<Comment> {
        self.comments_mut()
    }

    /// Get Comments convert to hashmap.
    #[inline]
    #[must_use]
    pub fn comments_to_hashmap(&self) -> HashMap<String, &Comment> {
        let mut result = HashMap::default();
        for comment in &self.comments {
            result.insert(comment.coordinate().to_string(), comment);
        }
        result
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use comments_to_hashmap()")]
    pub fn get_comments_to_hashmap(&self) -> HashMap<String, &Comment> {
        self.comments_to_hashmap()
    }

    /// Set Comments.
    /// # Arguments
    /// * `value` - Comment List (Vec)
    #[inline]
    pub fn set_comments(&mut self, value: impl Into<Vec<Comment>>) {
        self.comments = value.into();
    }

    /// Add Comments.
    /// # Arguments
    /// * `value` - Comment
    #[inline]
    pub fn add_comments(&mut self, value: Comment) {
        self.comments.push(value);
    }

    /// Has Comments.
    #[inline]
    #[must_use]
    pub fn has_comments(&self) -> bool {
        !self.comments.is_empty()
    }

    // ************************
    // ThreadedComment
    // ************************
    /// Get `ThreadedComments`
    #[inline]
    #[must_use]
    pub fn threaded_comments(&self) -> &[ThreadedComment] {
        &self.threaded_comments
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use threaded_comments()")]
    pub fn get_threaded_comments(&self) -> &[ThreadedComment] {
        self.threaded_comments()
    }

    /// Get `ThreadedComments` in mutable.
    #[inline]
    pub fn threaded_comments_mut(&mut self) -> &mut Vec<ThreadedComment> {
        &mut self.threaded_comments
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use threaded_comments_mut()")]
    pub fn get_threaded_comments_mut(&mut self) -> &mut Vec<ThreadedComment> {
        self.threaded_comments_mut()
    }

    /// Get `ThreadedComments` convert to hashmap.
    #[inline]
    #[must_use]
    pub fn threaded_comments_to_hashmap(&self) -> HashMap<String, &ThreadedComment> {
        let mut result = HashMap::default();
        for threaded_comment in &self.threaded_comments {
            result.insert(threaded_comment.coordinate().to_string(), threaded_comment);
        }
        result
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use threaded_comments_to_hashmap()")]
    pub fn get_threaded_comments_to_hashmap(&self) -> HashMap<String, &ThreadedComment> {
        self.threaded_comments_to_hashmap()
    }

    /// Set `ThreadedComment`.
    /// # Arguments
    /// * `value` - `ThreadedComment` List (Vec)
    #[inline]
    pub fn set_threaded_comments(&mut self, value: impl Into<Vec<ThreadedComment>>) {
        self.threaded_comments = value.into();
    }

    /// Add `ThreadedComment`.
    /// # Arguments
    /// * `value` - `ThreadedComment`
    #[inline]
    pub fn add_threaded_comments(&mut self, value: ThreadedComment) {
        self.threaded_comments.push(value);
    }

    /// Has `ThreadedComments`.
    #[inline]
    #[must_use]
    pub fn has_threaded_comments(&self) -> bool {
        !self.threaded_comments.is_empty()
    }

    // ************************
    // Conditional
    // ************************
    /// Get `ConditionalFormatting` list.
    #[inline]
    #[must_use]
    pub fn conditional_formatting_collection(&self) -> &[ConditionalFormatting] {
        &self.conditional_formatting_collection
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use conditional_formatting_collection()")]
    pub fn get_conditional_formatting_collection(&self) -> &[ConditionalFormatting] {
        self.conditional_formatting_collection()
    }

    /// Set `ConditionalFormatting`.
    /// # Arguments
    /// * `value` - `ConditionalSet` List (Vec)
    #[inline]
    pub fn set_conditional_formatting_collection(
        &mut self,
        value: impl Into<Vec<ConditionalFormatting>>,
    ) {
        self.conditional_formatting_collection = value.into();
    }

    /// Add `ConditionalFormatting`.
    /// # Arguments
    /// * `value` - `ConditionalFormatting`
    #[inline]
    pub fn add_conditional_formatting_collection(&mut self, value: ConditionalFormatting) {
        self.conditional_formatting_collection.push(value);
    }

    /// The Excel 2010 conditional formatting (`x14:conditionalFormattings` in
    /// the worksheet's extLst): data bars with negative values, borders and an
    /// axis, more icon sets and icons chosen one by one. A data bar written
    /// in both places is joined by `ConditionalFormattingRule::ext_id` and
    /// `ConditionalFormattingRule::id`.
    #[inline]
    #[must_use]
    pub fn conditional_formatting_2010_collection(&self) -> &[ConditionalFormatting] {
        &self.conditional_formatting_2010_collection
    }

    #[inline]
    pub fn set_conditional_formatting_2010_collection(
        &mut self,
        value: impl Into<Vec<ConditionalFormatting>>,
    ) {
        self.conditional_formatting_2010_collection = value.into();
    }

    #[inline]
    pub fn add_conditional_formatting_2010_collection(&mut self, value: ConditionalFormatting) {
        self.conditional_formatting_2010_collection.push(value);
    }

    // ************************
    // Hyperlink
    // ************************
    /// The hyperlinks of the sheet, each with its cells
    /// ([`Hyperlink::range`]), in the order of the file.
    #[inline]
    #[must_use]
    pub fn hyperlinks(&self) -> &[Hyperlink] {
        &self.hyperlinks
    }

    #[inline]
    pub fn hyperlinks_mut(&mut self) -> &mut Vec<Hyperlink> {
        &mut self.hyperlinks
    }

    /// The hyperlink of the cell `coordinate`: the one whose range holds it.
    #[must_use]
    pub fn hyperlink<T>(&self, coordinate: T) -> Option<&Hyperlink>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        let at = gridcraft_core::CellRef::new(row.checked_sub(1)?, col.checked_sub(1)?);
        self.hyperlinks.iter().find(|h| h.range().contains(at))
    }

    /// Gives the cells of `link`'s range the link, as Excel's "リンクの挿入"
    /// does: the links that meet the range are taken away first (all of
    /// each, as Excel keeps a link to its whole range).
    pub fn set_hyperlink(&mut self, link: Hyperlink) -> &mut Self {
        self.remove_hyperlinks(link.range());
        self.hyperlinks.push(link);
        self
    }

    /// Takes away the hyperlinks that meet `range` (all of each), as Excel's
    /// "ハイパーリンクの削除" does; returns how many there were.
    pub fn remove_hyperlinks(&mut self, range: gridcraft_core::RangeRef) -> usize {
        let before = self.hyperlinks.len();
        self.hyperlinks.retain(|h| !h.range().intersects(&range));
        before - self.hyperlinks.len()
    }

    #[inline]
    pub(crate) fn has_hyperlink(&self) -> bool {
        !self.hyperlinks.is_empty()
    }

    // ************************
    // Merge Cells
    // ************************
    // Get Merge Cells
    #[inline]
    #[must_use]
    pub fn merge_cells(&self) -> &[Range] {
        self.merge_cells.range_collection()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use merge_cells()")]
    pub fn get_merge_cells(&self) -> &[Range] {
        self.merge_cells()
    }

    // Get Merge Cells in mutable.
    #[inline]
    pub fn merge_cells_mut(&mut self) -> &mut Vec<Range> {
        self.merge_cells.range_collection_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use merge_cells_mut()")]
    pub fn get_merge_cells_mut(&mut self) -> &mut Vec<Range> {
        self.merge_cells_mut()
    }

    // Add Merge Cells.
    /// # Arguments
    /// * `range` - Range. ex) "A1:C5"
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.add_merge_cells("A1:C5");
    /// ```
    #[inline]
    pub fn add_merge_cells<S: Into<String>>(&mut self, range: S) -> &mut Self {
        self.merge_cells.add_range(range);
        self
    }

    /// (This method is crate only.)
    // Get Merge Cells Object
    #[inline]
    pub(crate) fn merged_ranges(&self) -> &MergeCells {
        &self.merge_cells
    }

    /// (This method is crate only.)
    // Get Merge Cells Object in mutable.
    #[inline]
    pub(crate) fn merged_ranges_mut(&mut self) -> &mut MergeCells {
        &mut self.merge_cells
    }

    // ************************
    // Auto Filter
    // ************************
    // Get Auto Filter (Option).
    #[inline]
    #[must_use]
    pub fn auto_filter(&self) -> Option<&AutoFilter> {
        self.auto_filter.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use auto_filter()")]
    pub fn get_auto_filter(&self) -> Option<&AutoFilter> {
        self.auto_filter()
    }

    // Get Auto Filter (Option) in mutable.
    #[inline]
    pub fn auto_filter_mut(&mut self) -> Option<&mut AutoFilter> {
        self.auto_filter.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use auto_filter_mut()")]
    pub fn get_auto_filter_mut(&mut self) -> Option<&mut AutoFilter> {
        self.auto_filter_mut()
    }

    // Set Auto Filter.
    /// # Arguments
    /// * `range` - Range. ex) "A2:K2"
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.set_auto_filter("A2:K2");
    /// ```
    #[inline]
    pub fn set_auto_filter<S: Into<String>>(&mut self, range: S) {
        let mut auto_filter = AutoFilter::default();
        auto_filter.set_range(range);
        self.auto_filter = Some(auto_filter);
    }

    #[inline]
    pub(crate) fn set_auto_filter_obj(&mut self, value: AutoFilter) {
        self.auto_filter = Some(value);
    }

    // Remove Auto Filter.
    #[inline]
    pub fn remove_auto_filter(&mut self) {
        self.auto_filter = None;
    }

    // ************************
    // Column Dimensions
    // ************************
    /// Get Column Dimension List.
    #[inline]
    #[must_use]
    pub fn column_dimensions(&self) -> Vec<&Column> {
        self.columns.iter().collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use column_dimensions()")]
    pub fn get_column_dimensions(&self) -> Vec<&Column> {
        self.column_dimensions()
    }

    /// Get Column Dimension List in mutable.
    #[inline]
    pub fn column_dimensions_mut(&mut self) -> impl Iterator<Item = &mut Column> {
        self.columns.iter_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_dimensions_mut()")]
    pub fn get_column_dimensions_mut(&mut self) -> impl Iterator<Item = &mut Column> {
        self.column_dimensions_mut()
    }

    /// Calculation Auto Width.
    #[inline]
    pub fn calculation_auto_width(&mut self) -> &mut Self {
        let cells = self.cell_collection().clone();
        let merge_cells = self.merged_ranges().clone();
        self.columns
            .calculation_auto_width(&cells, &merge_cells);
        self
    }

    /// Get Column Dimension.
    /// # Arguments
    /// * `column` - Column Char. ex) "A"
    #[inline]
    #[must_use]
    pub fn column_dimension(&self, column: &str) -> Option<&Column> {
        self.column_dimension_by_number(column_index_from_string(column))
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use column_dimension()")]
    pub fn get_column_dimension(&self, column: &str) -> Option<&Column> {
        self.column_dimension(column)
    }

    /// Get Column Dimension in mutable.
    /// # Arguments
    /// * `column` - Column Char. ex) "A"
    #[inline]
    pub fn column_dimension_mut(&mut self, column: &str) -> &mut Column {
        self.column_dimension_by_number_mut(column_index_from_string(column))
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_dimension_mut()")]
    pub fn get_column_dimension_mut(&mut self, column: &str) -> &mut Column {
        self.column_dimension_mut(column)
    }

    /// Get Column Dimension.
    /// # Arguments
    /// * `col` - Column Number.
    #[inline]
    #[must_use]
    pub fn column_dimension_by_number(&self, col: u32) -> Option<&Column> {
        self.columns.column(col)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use column_dimension_by_number()")]
    pub fn get_column_dimension_by_number(&self, col: &u32) -> Option<&Column> {
        self.column_dimension_by_number(*col)
    }

    /// Get Column Dimension in mutable.
    /// # Arguments
    /// * `col` - Column Number.
    #[inline]
    pub fn column_dimension_by_number_mut(&mut self, col: u32) -> &mut Column {
        self.columns.column_mut(col)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_dimension_by_number_mut()")]
    pub fn get_column_dimension_by_number_mut(&mut self, col: &u32) -> &mut Column {
        self.column_dimension_by_number_mut(*col)
    }

    /// (This method is crate only.)
    /// Set Column Dimension.
    #[inline]
    pub(crate) fn columns(&self) -> &Columns {
        &self.columns
    }

    #[inline]
    pub(crate) fn set_columns(&mut self, value: Columns) -> &mut Self {
        self.columns = value;
        self
    }

    /// Replaces the columns that have a width or a format of their own.
    pub fn set_column_dimensions(&mut self, value: impl IntoIterator<Item = Column>) -> &mut Self {
        self.columns = Columns::default();
        for column in value {
            self.columns.set_column(column);
        }
        self
    }

    /// Keeps the columns `keep` says to, of those that have a width or a
    /// format of their own.
    pub fn retain_column_dimensions(&mut self, keep: impl FnMut(&Column) -> bool) -> &mut Self {
        self.columns.retain(keep);
        self
    }

    /// Puts a column in place of the one with its number.
    #[inline]
    pub fn set_column_dimension(&mut self, value: Column) -> &mut Self {
        self.columns.set_column(value);
        self
    }

    // ************************
    // Row Dimensions
    // ************************
    #[inline]
    #[must_use]
    pub fn has_sheet_data(&self) -> bool {
        self.rows.has_sheet_data() || !self.cells.is_empty() || !self.spills.values().is_empty()
    }

    /// Get Row Dimension List.
    #[inline]
    #[must_use]
    pub fn row_dimensions(&self) -> Vec<&Row> {
        self.rows.row_dimensions()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use row_dimensions()")]
    pub fn get_row_dimensions(&self) -> Vec<&Row> {
        self.row_dimensions()
    }

    /// Get Row Dimension List in mutable.
    #[inline]
    pub fn row_dimensions_mut(&mut self) -> Vec<&mut Row> {
        self.rows.row_dimensions_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use row_dimensions_mut()")]
    pub fn get_row_dimensions_mut(&mut self) -> Vec<&mut Row> {
        self.row_dimensions_mut()
    }

    /// Get Row Dimension convert Hashmap.
    #[inline]
    #[must_use]
    pub fn row_dimensions_to_hashmap(&self) -> &HashMap<u32, Box<Row>> {
        self.rows.row_dimensions_to_hashmap()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use row_dimensions_to_hashmap()")]
    pub fn get_row_dimensions_to_hashmap(&self) -> &HashMap<u32, Box<Row>> {
        self.row_dimensions_to_hashmap()
    }

    #[inline]
    pub fn row_dimensions_to_hashmap_mut(&mut self) -> &mut HashMap<u32, Box<Row>> {
        self.rows.row_dimensions_to_hashmap_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use row_dimensions_to_hashmap_mut()")]
    pub fn get_row_dimensions_to_hashmap_mut(&mut self) -> &mut HashMap<u32, Box<Row>> {
        self.row_dimensions_to_hashmap_mut()
    }

    /// Get Row Dimension.
    #[inline]
    #[must_use]
    pub fn row_dimension(&self, row: u32) -> Option<&Row> {
        self.rows.row_dimension(row)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use row_dimension()")]
    pub fn get_row_dimension(&self, row: &u32) -> Option<&Row> {
        self.row_dimension(*row)
    }

    /// Get Row Dimension in mutable.
    #[inline]
    pub fn row_dimension_mut(&mut self, row: u32) -> &mut Row {
        self.rows.row_dimension_mut(row)
    }

    /// Get Row Dimension in mutable.
    #[inline]
    #[deprecated(since = "3.0.0", note = "Use row_dimension_mut()")]
    pub fn get_row_dimension_mut(&mut self, row: &u32) -> &mut Row {
        self.row_dimension_mut(*row)
    }

    /// (This method is crate only.)
    /// Set Row Dimension.
    #[inline]
    pub(crate) fn set_row_dimension(&mut self, value: Row) -> &mut Self {
        self.rows.set_row_dimension(value);
        self
    }

    // ************************
    // WorksheetDrawing
    // ************************
    /// Get `WorksheetDrawing`.
    #[inline]
    #[must_use]
    pub fn worksheet_drawing(&self) -> &WorksheetDrawing {
        &self.worksheet_drawing
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use worksheet_drawing()")]
    pub fn get_worksheet_drawing(&self) -> &WorksheetDrawing {
        self.worksheet_drawing()
    }

    /// Get `WorksheetDrawing` in mutable.
    #[inline]
    pub fn worksheet_drawing_mut(&mut self) -> &mut WorksheetDrawing {
        &mut self.worksheet_drawing
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use worksheet_drawing_mut()")]
    pub fn get_worksheet_drawing_mut(&mut self) -> &mut WorksheetDrawing {
        self.worksheet_drawing_mut()
    }

    /// Set `WorksheetDrawing`.
    /// # Arguments
    /// * `value` - `WorksheetDrawing`
    #[inline]
    pub fn set_worksheet_drawing(&mut self, value: WorksheetDrawing) {
        self.worksheet_drawing = value;
    }

    /// Has `WorksheetDrawing`.
    #[inline]
    #[must_use]
    pub fn has_drawing_object(&self) -> bool {
        self.worksheet_drawing.has_drawing_object()
    }

    // ************************
    // update Coordinate
    // ************************

    /// Get Code Name.
    #[inline]
    #[must_use]
    pub fn code_name(&self) -> Option<&str> {
        self.code_name.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use code_name()")]
    pub fn get_code_name(&self) -> Option<&str> {
        self.code_name()
    }

    /// Set Code Name.
    /// # Arguments
    /// * `value` - Code Name
    #[inline]
    pub fn set_code_name<S: Into<String>>(&mut self, value: S) {
        self.code_name.set_value(value);
    }

    /// Get Header Footer.
    #[inline]
    #[must_use]
    pub fn header_footer(&self) -> &HeaderFooter {
        &self.header_footer
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use header_footer()")]
    pub fn get_header_footer(&self) -> &HeaderFooter {
        self.header_footer()
    }

    /// Get Header Footer in mutable.
    #[inline]
    pub fn header_footer_mut(&mut self) -> &mut HeaderFooter {
        &mut self.header_footer
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use header_footer_mut()")]
    pub fn get_header_footer_mut(&mut self) -> &mut HeaderFooter {
        self.header_footer_mut()
    }

    /// Set Header Footer.
    /// # Arguments
    /// * `value` - Header Footer
    #[inline]
    pub fn set_header_footer(&mut self, value: HeaderFooter) -> &mut Self {
        self.header_footer = value;
        self
    }

    /// Get R Id.
    #[inline]
    pub(crate) fn r_id(&self) -> &str {
        &self.r_id
    }

    /// (This method is crate only.)
    /// Set r Id.
    #[inline]
    pub(crate) fn set_r_id<S: Into<String>>(&mut self, value: S) {
        self.r_id = value.into().into_boxed_str();
    }

    /// Get Sheet Id.
    #[inline]
    #[must_use]
    pub fn sheet_id(&self) -> &str {
        &self.sheet_id
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sheet_id()")]
    pub fn get_sheet_id(&self) -> &str {
        self.sheet_id()
    }

    /// (This method is crate only.)
    /// Set Sheet Id.
    #[inline]
    pub(crate) fn set_sheet_id<S: Into<String>>(&mut self, value: S) {
        self.sheet_id = value.into().into_boxed_str();
    }

    /// How the furigana of the sheet are shown (Excel's "Phonetic Settings"
    /// for the sheet: the default of what is typed); None when the file does
    /// not say (the default: full-width katakana, left).
    #[must_use]
    pub fn phonetic_properties(&self) -> Option<&crate::structs::PhoneticProperties> {
        self.phonetic_properties.as_ref()
    }

    pub fn set_phonetic_properties(&mut self, value: Option<crate::structs::PhoneticProperties>) -> &mut Self {
        self.phonetic_properties = value;
        self
    }

    /// Whether the sheet is calculated in full when the file is opened
    /// (`sheetCalcPr/@fullCalcOnLoad`); None when the file does not say.
    #[must_use]
    pub fn full_calc_on_load(&self) -> Option<bool> {
        self.full_calc_on_load
    }

    pub fn set_full_calc_on_load(&mut self, value: Option<bool>) -> &mut Self {
        self.full_calc_on_load = value;
        self
    }

    /// How the outline of the groups is laid out (`sheetPr/outlinePr`):
    /// where the summary rows and columns are. None when the file does not
    /// say (the summaries are below and right).
    #[must_use]
    pub fn outline_properties(&self) -> Option<&crate::structs::OutlineProperties> {
        self.outline_properties.as_ref()
    }

    pub fn outline_properties_mut(&mut self) -> &mut crate::structs::OutlineProperties {
        self.outline_properties.get_or_insert_with(Default::default)
    }

    pub fn set_outline_properties(
        &mut self,
        value: Option<crate::structs::OutlineProperties>,
    ) -> &mut Self {
        self.outline_properties = value;
        self
    }

    /// The errors not flagged in cells (Excel's "Ignore Error" of the error
    /// checking: the green triangle of a number stored as text and the like).
    #[must_use]
    pub fn ignored_errors(&self) -> &[crate::structs::IgnoredError] {
        &self.ignored_errors
    }

    pub fn ignored_errors_mut(&mut self) -> &mut Vec<crate::structs::IgnoredError> {
        &mut self.ignored_errors
    }

    /// Ignores the errors `errors` in the cells `sqref` (`A1 B2:C5`).
    pub fn add_ignored_error(&mut self, error: crate::structs::IgnoredError) -> &mut Self {
        self.ignored_errors.push(error);
        self
    }

    /// Moves the cells of the errors not flagged; takes away those all of
    /// whose cells are removed.
    pub(crate) fn shift_ignored_errors(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.ignored_errors.retain_mut(|e| match edit.areas(e.sqref()) {
            Some(new) => {
                e.set_sqref(new);
                true
            }
            None => false,
        });
    }

    pub(crate) fn sheet_pr_attributes(&self) -> &[(Box<str>, Box<str>)] {
        &self.sheet_pr_attributes
    }

    pub(crate) fn add_sheet_pr_attribute(&mut self, name: &str, value: &str) {
        self.sheet_pr_attributes.retain(|(k, _)| &**k != name);
        self.sheet_pr_attributes.push((name.into(), value.into()));
    }

    /// Whether the sheet is shown filtered (`sheetPr/@filterMode`): rows an
    /// auto filter or an advanced filter hid.
    #[must_use]
    pub fn filter_mode(&self) -> bool {
        self.sheet_pr_attributes
            .iter()
            .any(|(k, v)| &**k == "filterMode" && matches!(&**v, "1" | "true"))
    }

    /// Puts the sheet in filter mode (`sheetPr/@filterMode`) or takes it out.
    pub fn set_filter_mode(&mut self, on: bool) {
        self.sheet_pr_attributes.retain(|(k, _)| &**k != "filterMode");
        if on {
            self.sheet_pr_attributes.push(("filterMode".into(), "1".into()));
        }
    }

    /// Has Code Name.
    #[inline]
    #[must_use]
    pub fn has_code_name(&self) -> bool {
        self.code_name.has_value()
    }

    /// Get Tab Color.
    #[inline]
    #[must_use]
    pub fn tab_color(&self) -> Option<&Color> {
        self.tab_color.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use tab_color()")]
    pub fn get_tab_color(&self) -> Option<&Color> {
        self.tab_color()
    }

    /// Get Tab Color in mutable.
    #[inline]
    #[allow(clippy::unnecessary_unwrap)]
    pub fn tab_color_mut(&mut self) -> &mut Color {
        if self.tab_color.is_some() {
            return self.tab_color.as_mut().unwrap();
        }
        self.set_tab_color(Color::default());
        self.tab_color.as_mut().unwrap()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use tab_color_mut()")]
    pub fn get_tab_color_mut(&mut self) -> &mut Color {
        self.tab_color_mut()
    }

    /// Set Tab Color.
    /// # Arguments
    /// * `value` - Color
    #[inline]
    pub fn set_tab_color(&mut self, value: Color) -> &mut Self {
        self.tab_color = Some(value);
        self
    }

    /// Remove Tab Color.
    #[inline]
    pub fn remove_tab_color(&mut self) -> &mut Self {
        self.tab_color = None;
        self
    }

    /// Calculate Worksheet Dimension.
    #[must_use]
    pub fn calculate_worksheet_dimension(&self) -> String {
        let (mut column, mut row) = self.cells.highest_column_and_row();
        // (The cells written for what the arrays spill.)
        for (at, _) in self.spills.values().iter().filter(|(_, value)| !value.is_empty()) {
            column = column.max(at.col + 1);
            row = row.max(at.row + 1);
        }
        if row == 0 {
            return "A1".to_string();
        }
        let column_str = string_from_column_index(column);
        format!("A1:{column_str}{row}")
    }

    // Get Highest Column and Row Index
    /// # Return value
    /// *`(u32, u32)` - (column, row)
    #[inline]
    #[must_use]
    pub fn highest_column_and_row(&self) -> (u32, u32) {
        self.cells.highest_column_and_row()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use highest_column_and_row()")]
    pub fn get_highest_column_and_row(&self) -> (u32, u32) {
        self.highest_column_and_row()
    }

    // Get Highest Column Index
    #[inline]
    #[must_use]
    pub fn highest_column(&self) -> u32 {
        let (column, _row) = self.cells.highest_column_and_row();
        column
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use highest_column()")]
    pub fn get_highest_column(&self) -> u32 {
        self.highest_column()
    }

    // Get Highest Row Index
    #[inline]
    #[must_use]
    pub fn highest_row(&self) -> u32 {
        let (_column, row) = self.cells.highest_column_and_row();
        row
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use highest_row()")]
    pub fn get_highest_row(&self) -> u32 {
        self.highest_row()
    }

    /// Get `SheetName`.
    #[inline]
    #[must_use]
    pub fn name(&self) -> &str {
        &self.title
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use name()")]
    pub fn get_name(&self) -> &str {
        self.name()
    }

    /// Sets the name of the sheet alone. To rename a sheet of a workbook
    /// with what refers to it, use [`crate::Workbook::set_sheet_name`].
    pub fn set_name<S: Into<String>>(&mut self, sheet_name: S) -> &mut Self {
        self.title = sheet_name.into().into_boxed_str();
        self
    }

    #[inline]
    pub(crate) fn has_state(&self) -> bool {
        self.state.has_value()
    }

    #[inline]
    #[must_use]
    pub fn state(&self) -> &SheetStateValues {
        self.state.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use state()")]
    pub fn get_state(&self) -> &SheetStateValues {
        self.state()
    }

    #[inline]
    pub(crate) fn state_str(&self) -> &str {
        self.state.value_string()
    }

    pub fn set_state(&mut self, value: SheetStateValues) -> &mut Self {
        // (The default is not written, as Excel writes it: one read from a file is kept.)
        if matches!(value, SheetStateValues::Visible) {
            self.state.remove_value();
            return self;
        }
        self.state.set_value(value);
        self
    }

    // Get Sheet State

    // Get Page Setup.
    #[inline]
    #[must_use]
    pub fn page_setup(&self) -> &PageSetup {
        &self.page_setup
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use page_setup()")]
    pub fn get_page_setup(&self) -> &PageSetup {
        self.page_setup()
    }

    // Get Page Setup in mutable.
    #[inline]
    pub fn page_setup_mut(&mut self) -> &mut PageSetup {
        &mut self.page_setup
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use page_setup_mut()")]
    pub fn get_page_setup_mut(&mut self) -> &mut PageSetup {
        self.page_setup_mut()
    }

    /// Set Page Setup.
    /// # Arguments
    /// * `value` - `PageSetup`.
    #[inline]
    pub fn set_page_setup(&mut self, value: PageSetup) -> &mut Self {
        self.page_setup = value;
        self
    }

    // Get Page Margins.
    #[inline]
    #[must_use]
    pub fn page_margins(&self) -> &PageMargins {
        &self.page_margins
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use page_margins()")]
    pub fn get_page_margins(&self) -> &PageMargins {
        self.page_margins()
    }

    // Get Page Margins in mutable.
    #[inline]
    pub fn page_margins_mut(&mut self) -> &mut PageMargins {
        &mut self.page_margins
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use page_margins_mut()")]
    pub fn get_page_margins_mut(&mut self) -> &mut PageMargins {
        self.page_margins_mut()
    }

    /// Set Page Margins.
    /// # Arguments
    /// * `value` - `PageMargins`.
    #[inline]
    pub fn set_page_margins(&mut self, value: PageMargins) -> &mut Self {
        self.page_margins = value;
        self
    }

    // Get SheetViews.
    #[inline]
    #[must_use]
    pub fn sheets_views(&self) -> &SheetViews {
        &self.sheet_views
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sheets_views()")]
    pub fn get_sheets_views(&self) -> &SheetViews {
        self.sheets_views()
    }

    // Get SheetViews in mutable.
    #[inline]
    pub fn sheet_views_mut(&mut self) -> &mut SheetViews {
        &mut self.sheet_views
    }

    // Get SheetViews in mutable.
    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sheet_views_mut()")]
    pub fn get_sheet_views_mut(&mut self) -> &mut SheetViews {
        self.sheet_views_mut()
    }

    /// Set `SheetViews`.
    /// # Arguments
    /// * `value` - `SheetViews`.
    #[inline]
    pub fn set_sheets_views(&mut self, value: SheetViews) -> &mut Self {
        self.sheet_views = value;
        self
    }

    // Get Ole Objects.
    #[inline]
    #[must_use]
    pub fn ole_objects(&self) -> &OleObjects {
        &self.ole_objects
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use get_ole_objects()")]
    pub fn get_ole_objects(&self) -> &OleObjects {
        self.ole_objects()
    }

    // Get Ole Objects in mutable.
    #[inline]
    pub fn ole_objects_mut(&mut self) -> &mut OleObjects {
        &mut self.ole_objects
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use ole_objects_mut()")]
    pub fn get_ole_objects_mut(&mut self) -> &mut OleObjects {
        self.ole_objects_mut()
    }

    /// Set Ole Objects.
    /// # Arguments
    /// * `value` - `OleObjects`.
    #[inline]
    pub fn set_ole_objects(&mut self, value: OleObjects) -> &mut Self {
        self.ole_objects = value;
        self
    }

    /// Get Print Options.
    #[inline]
    #[must_use]
    pub fn print_options(&self) -> &PrintOptions {
        &self.print_options
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use print_options()")]
    pub fn get_print_options(&self) -> &PrintOptions {
        self.print_options()
    }

    /// Get Print Options in mutable.
    #[inline]
    pub fn print_options_mut(&mut self) -> &mut PrintOptions {
        &mut self.print_options
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use print_options_mut()")]
    pub fn get_print_options_mut(&mut self) -> &mut PrintOptions {
        self.print_options_mut()
    }

    /// Set Print Options.
    /// # Arguments
    /// * `value` - `PrintOptions`.
    #[inline]
    pub fn set_print_options(&mut self, value: PrintOptions) -> &mut Self {
        self.print_options = value;
        self
    }

    /// Get Column Breaks.
    #[inline]
    #[must_use]
    pub fn column_breaks(&self) -> &ColumnBreaks {
        &self.column_breaks
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use column_breaks()")]
    pub fn get_column_breaks(&self) -> &ColumnBreaks {
        self.column_breaks()
    }

    /// Get Column Breaks in mutable.
    #[inline]
    pub fn column_breaks_mut(&mut self) -> &mut ColumnBreaks {
        &mut self.column_breaks
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_breaks_mut()")]
    pub fn get_column_breaks_mut(&mut self) -> &mut ColumnBreaks {
        self.column_breaks_mut()
    }

    /// Set Column Breaks.
    /// # Arguments
    /// * `value` - `ColumnBreaks`.
    #[inline]
    pub fn set_column_breaks(&mut self, value: ColumnBreaks) -> &mut Self {
        self.column_breaks = value;
        self
    }

    /// Get Row Breaks.
    #[inline]
    #[must_use]
    pub fn row_breaks(&self) -> &RowBreaks {
        &self.row_breaks
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use row_breaks()")]
    pub fn get_row_breaks(&self) -> &RowBreaks {
        self.row_breaks()
    }

    /// Get Row Breaks in mutable.
    #[inline]
    pub fn row_breaks_mut(&mut self) -> &mut RowBreaks {
        &mut self.row_breaks
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use row_breaks_mut()")]
    pub fn get_row_breaks_mut(&mut self) -> &mut RowBreaks {
        self.row_breaks_mut()
    }

    /// Set Row Breaks.
    /// # Arguments
    /// * `value` - `RowBreaks`.
    #[inline]
    pub fn set_row_breaks(&mut self, value: RowBreaks) -> &mut Self {
        self.row_breaks = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn has_table(&self) -> bool {
        !self.tables.is_empty()
    }

    #[inline]
    pub fn add_table(&mut self, table: Table) {
        self.tables.push(table);
    }

    #[inline]
    #[must_use]
    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use tables()")]
    pub fn get_tables(&self) -> &[Table] {
        self.tables()
    }

    #[inline]
    pub fn tables_mut(&mut self) -> &mut Vec<Table> {
        &mut self.tables
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use tables_mut()")]
    pub fn get_tables_mut(&mut self) -> &mut Vec<Table> {
        self.tables_mut()
    }

    #[inline]
    #[must_use]
    pub fn data_validations(&self) -> Option<&DataValidations> {
        self.data_validations.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use data_validations()")]
    pub fn get_data_validations(&self) -> Option<&DataValidations> {
        self.data_validations()
    }

    #[inline]
    pub fn data_validations_mut(&mut self) -> Option<&mut DataValidations> {
        self.data_validations.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use data_validations_mut()")]
    pub fn get_data_validations_mut(&mut self) -> Option<&mut DataValidations> {
        self.data_validations_mut()
    }

    #[inline]
    pub fn set_data_validations(&mut self, value: DataValidations) -> &mut Self {
        self.data_validations = Some(value);
        self
    }

    #[inline]
    pub fn remove_data_validations(&mut self) -> &mut Self {
        self.data_validations = None;
        self
    }

    #[inline]
    #[must_use]
    pub fn data_validations_2010(&self) -> Option<&DataValidations2010> {
        self.data_validations_2010.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use data_validations_mut()")]
    pub fn get_data_validations_2010(&self) -> Option<&DataValidations2010> {
        self.data_validations_2010()
    }

    #[inline]
    pub fn data_validations_2010_mut(&mut self) -> Option<&mut DataValidations2010> {
        self.data_validations_2010.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use data_validations_2010_mut()")]
    pub fn get_data_validations_2010_mut(&mut self) -> Option<&mut DataValidations2010> {
        self.data_validations_2010_mut()
    }

    #[inline]
    pub fn set_data_validations_2010(&mut self, value: DataValidations2010) -> &mut Self {
        self.data_validations_2010 = Some(value);
        self
    }

    #[inline]
    pub fn remove_data_validations_2010(&mut self) -> &mut Self {
        self.data_validations_2010 = None;
        self
    }

    /// The pixels at 100% of a column of the sheet that has no width of its
    /// own, with `font` the metrics of the workbook's default font: the
    /// sheet's `defaultColWidth`, or the width ECMA-376 works out of its
    /// `baseColWidth` (72 with 游ゴシック 11, 64 with Calibri 11).
    #[must_use]
    pub fn default_column_px(&self, font: crate::metrics::FontMetrics) -> f64 {
        let fmt = self.sheet_format_properties();
        if fmt.default_column_width() > 0.0 {
            font.width_px(fmt.default_column_width())
        } else {
            font.default_width_px(fmt.base_column_width())
        }
    }

    /// The width of the column `col` (1-based) as Excel's 列の幅 shows it
    /// (VBA's `ColumnWidth`: digits without the padding of the cell), with
    /// `font` the metrics of the workbook's default font
    /// ([`Workbook::font_metrics`](crate::structs::Workbook::font_metrics)):
    /// the sheet's default for one without a width. A hidden column keeps
    /// its width here (Excel's `ColumnWidth` reads 0 for it: callers check
    /// [`Column::hidden`](crate::structs::Column::hidden)).
    #[must_use]
    pub fn column_width(&self, col: u32, font: crate::metrics::FontMetrics) -> f64 {
        match self.column_dimension_by_number(col) {
            Some(c) if c.width() > 0.0 => font.column_width(c.width()),
            _ => font.column_width_of_px(self.default_column_px(font)),
        }
    }

    /// Makes the column `col` (1-based) `chars` wide as Excel's 列の幅 has it
    /// (VBA's `ColumnWidth`), with `font` the metrics of the workbook's
    /// default font: the file gives it the digits with the padding.
    pub fn set_column_width(
        &mut self,
        col: u32,
        chars: f64,
        font: crate::metrics::FontMetrics,
    ) -> &mut Self {
        self.column_dimension_by_number_mut(col)
            .set_width(font.file_width(chars));
        self
    }

    /// The height of a row of the sheet without a height of its own, in
    /// points, with `font` the metrics of the workbook's default font: the
    /// sheet's `defaultRowHeight` when it is given by hand
    /// (`customHeight`), else the font's (Excel shows the rows as high as
    /// the font, whatever height the file says).
    #[must_use]
    pub fn default_row_height(&self, font: crate::metrics::FontMetrics) -> f64 {
        let fmt = self.sheet_format_properties();
        if fmt.custom_height() && fmt.default_row_height() > 0.0 {
            fmt.default_row_height()
        } else {
            font.row_height
        }
    }

    #[inline]
    #[must_use]
    pub fn sheet_format_properties(&self) -> &SheetFormatProperties {
        &self.sheet_format_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sheet_format_properties()")]
    pub fn get_sheet_format_properties(&self) -> &SheetFormatProperties {
        self.sheet_format_properties()
    }

    #[inline]
    pub fn sheet_format_properties_mut(&mut self) -> &mut SheetFormatProperties {
        &mut self.sheet_format_properties
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sheet_format_properties_mut()")]
    pub fn get_sheet_format_properties_mut(&mut self) -> &mut SheetFormatProperties {
        self.sheet_format_properties_mut()
    }

    #[inline]
    pub fn set_sheet_format_properties(&mut self, value: SheetFormatProperties) -> &mut Self {
        self.sheet_format_properties = value;
        self
    }

    /// Outputs all images contained in the worksheet.
    /// # Return value
    /// * `Vec<&crate::structs::drawing::spreadsheet::DrawingAnchor>` - the anchors that hold a picture.
    #[inline]
    #[must_use]
    pub fn image_collection(&self) -> Vec<&crate::structs::drawing::spreadsheet::DrawingAnchor> {
        self.worksheet_drawing().image_collection()
    }

    /// The anchors that hold a picture, to be changed.
    #[inline]
    pub fn image_collection_mut(&mut self) -> Vec<&mut crate::structs::drawing::spreadsheet::DrawingAnchor> {
        self.worksheet_drawing_mut().image_collection_mut()
    }


    #[inline]
    pub fn add_image(&mut self, value: crate::structs::drawing::spreadsheet::DrawingAnchor) -> &mut Self {
        self.worksheet_drawing_mut().add_image(value);
        self
    }

    #[inline]
    pub fn image<T>(&self, coordinate: T) -> Option<&crate::structs::drawing::spreadsheet::DrawingAnchor>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing().image(col, row)
    }


    #[inline]
    pub fn image_mut<T>(&mut self, coordinate: T) -> Option<&mut crate::structs::drawing::spreadsheet::DrawingAnchor>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing_mut().image_mut(col, row)
    }


    #[inline]
    pub fn image_by_column_and_row_mut(&mut self, col: u32, row: u32) -> Option<&mut crate::structs::drawing::spreadsheet::DrawingAnchor> {
        self.worksheet_drawing_mut().image_mut(col, row)
    }


    #[inline]
    pub fn images<T>(&self, coordinate: T) -> Vec<&crate::structs::drawing::spreadsheet::DrawingAnchor>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing().images(col, row)
    }


    #[inline]
    pub fn images_mut<T>(&mut self, coordinate: T) -> Vec<&mut crate::structs::drawing::spreadsheet::DrawingAnchor>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing_mut().images_mut(col, row)
    }


    /// Outputs all media contained in the worksheet.
    /// # Return value
    /// * `Vec<&MediaObject>` - Media Object List.
    pub(crate) fn media_object_collection(&self) -> Vec<&MediaObject> {
        let mut list: Vec<&MediaObject> = Vec::new();
        for media_object in self.worksheet_drawing().anchor_images() {
            if !list.iter().any(|v| v.image_name() == media_object.image_name()) {
                list.push(media_object);
            }
        }
        for ole_objects in self.ole_objects().ole_object() {
            let media_object = ole_objects.embedded_object_properties().image();
            let is_new = !list
                .iter()
                .any(|v| v.image_name() == media_object.image_name());
            if is_new {
                list.push(media_object);
            }
        }
        for ole_objects in self.ole_objects().ole_object() {
            if let Some(fill) = ole_objects.shape().fill() {
                if let Some(media_object) = fill.image() {
                    let is_new = !list
                        .iter()
                        .any(|v| v.image_name() == media_object.image_name());
                    if is_new {
                        list.push(media_object);
                    }
                }
            }
        }
        for control in &self.vml_controls {
            for media_object in control.images() {
                if !list.iter().any(|v| v.image_name() == media_object.image_name()) {
                    list.push(media_object);
                }
            }
        }
        for comment in self.comments() {
            if let Some(fill) = comment.shape().fill() {
                if let Some(media_object) = fill.image() {
                    let is_new = !list
                        .iter()
                        .any(|v| v.image_name() == media_object.image_name());
                    if is_new {
                        list.push(media_object);
                    }
                }
            }
        }

        list
    }

    /// Rewrites every formula of the sheet: of the cells, the data
    /// validations, the conditional formats, the tables, the charts and the
    /// parts kept as they were read (sparklines, form controls...). `f`
    /// gets the sheet the references without a sheet name refer to (this
    /// one) and the formula as a tree ([`crate::helper::formula::FormulaFn`]).
    pub fn rewrite_formulas(&mut self, f: &mut crate::helper::formula::FormulaFn<'_>) {
        self.rewrite_formulas_with(&mut crate::helper::formula::Rewriter::new(f));
    }

    pub(crate) fn rewrite_formulas_with(&mut self, f: &mut crate::helper::formula::Rewriter<'_>) {
        let title = self.title.to_string();
        let host = Some(title.as_str());
        for (_, _, cell) in self.cells.iter_mut() {
            if let Some(formula) = cell.cell_value_mut().formula.as_deref_mut() {
                f.cell(host, formula);
            }
        }
        for control in &mut self.vml_controls {
            control.rewrite_formulas(&mut |formula| f.text(host, formula));
        }
        if let Some(v) = &mut self.data_validations {
            for dv in v.data_validation_list_mut() {
                dv.rewrite_formulas(host, f);
            }
        }
        if let Some(v) = &mut self.data_validations_2010 {
            for dv in v.data_validation_list_mut() {
                dv.rewrite_formulas(host, f);
            }
        }
        for cf in self
            .conditional_formatting_collection
            .iter_mut()
            .chain(self.conditional_formatting_2010_collection.iter_mut())
        {
            cf.rewrite_formulas(host, f);
        }
        for table in &mut self.tables {
            for column in table.columns_mut() {
                column.rewrite_formulas(host, f);
            }
        }
        self.sheet_controls.rewrite_formulas(&mut |formula| f.text(host, formula));
        let mut rw = crate::helper::rewrite::FormulaXml { host, f };
        self.worksheet_drawing.rewrite_xml(&mut rw);
        self.kept_content.rewrite_xml(&mut rw);
        self.sheet_controls.rewrite_xml(&mut rw);
    }

    /// Moves what the sheet has where rows or columns are inserted or
    /// removed, as Excel does, but the formulas (those are rewritten by the
    /// workbook, [`crate::Workbook::edit_lines`]): the cells, the sizes of the
    /// rows and columns, merged cells, the filter, the ranges of data
    /// validations, conditional formats, tables, sparklines and pivot
    /// tables, page breaks, comments and drawings.
    #[allow(clippy::items_after_statements)]
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        use crate::helper::rewrite::LineAxis;
        if edit.count == 0 {
            return;
        }
        if edit.band.is_some() {
            self.shift_cells_within(edit);
            return;
        }
        match edit.axis {
            LineAxis::Rows => self.rows.shift_lines(edit),
            LineAxis::Columns => self.columns.shift_lines(edit),
        }
        if edit.insert {
            // Cells pushed off the sheet are dropped.
            let max = edit.max();
            self.cells.retain(|col, row, _| match edit.axis {
                LineAxis::Rows => row + edit.count <= max,
                LineAxis::Columns => col + edit.count <= max,
            });
        }
        self.cells.shift_lines(edit);
        self.shift_spills(edit);
        self.worksheet_drawing.shift_lines(edit);
        self.comments.retain(|x| !x.removed_by(edit));
        for comment in &mut self.comments {
            comment.shift_lines(edit);
        }
        self.threaded_comments.retain(|x| !x.removed_by(edit));
        for comment in &mut self.threaded_comments {
            comment.shift_lines(edit);
        }
        // The controls of the VML drawing and the anchors of the sheet's
        // `controls` (their shapes in the drawing move with it).
        for control in &mut self.vml_controls {
            control.move_position(edit);
        }
        self.sheet_controls.move_anchors(edit);
        // Ranges: moved, narrowed or removed.
        self.shift_ranges(edit);
        let mut headers = Vec::new();
        self.tables.retain_mut(|t| match t.shift_lines(edit) {
            Some(h) => {
                headers.extend(h);
                true
            }
            None => false,
        });
        for (col, row, name) in headers {
            self.cell_mut((col, row)).set_value_string(name);
        }
        // A manual page break is after the row (column) of its id.
        let breaks = match edit.axis {
            LineAxis::Rows => self.row_breaks.break_list_mut(),
            LineAxis::Columns => self.column_breaks.break_list_mut(),
        };
        breaks.retain_mut(|b| {
            let id = b.id();
            let new = if edit.insert {
                edit.index(id)
            } else if id + 1 >= edit.at + edit.count {
                // After the last row removed (or below): before the first row left.
                Some(id - edit.count)
            } else if id < edit.at {
                Some(id)
            } else {
                None
            };
            match new {
                Some(n) if n > 0 => {
                    b.set_id(n);
                    true
                }
                _ => false,
            }
        });
        let title = self.title.to_string();
        let mut rw = crate::helper::rewrite::AreaXml { sheet: &title, edit, own: true };
        self.kept_content.rewrite_xml(&mut rw);
        self.kept_content.shift_elements(edit);
        self.shift_ignored_errors(edit);
    }

    /// What the arrays spill moves with the cells ([`Spills`](crate::structs::Spills)).
    fn shift_spills(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        use crate::helper::rewrite::LineAxis;
        self.spills.shift(|at| {
            let (col, row) = (at.col + 1, at.row + 1);
            let (col, row) = match edit.axis {
                LineAxis::Rows if edit.reaches(col) => (col, edit.index(row)?),
                LineAxis::Columns if edit.reaches(row) => (edit.index(col)?, row),
                _ => (col, row),
            };
            Some(gridcraft_core::CellRef::new(row - 1, col - 1))
        });
    }

    /// The ranges of the sheet moved, narrowed or removed: the merged
    /// cells, the hyperlinks, the filter, the conditional formats and the
    /// data validations.
    fn shift_ranges(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        fn ranges(list: &mut Vec<Range>, edit: &crate::helper::rewrite::LineEdit) {
            list.retain_mut(|r| match edit.area(&r.range()) {
                Some(new) => {
                    r.set_range(new);
                    true
                }
                None => false,
            });
        }
        ranges(self.merge_cells.range_collection_mut(), edit);
        self.hyperlinks.retain_mut(|h| {
            match edit.area(&h.range().a1()).and_then(|a| gridcraft_core::RangeRef::parse(&a)) {
                Some(new) => {
                    h.set_range(new);
                    true
                }
                None => false,
            }
        });
        if let Some(filter) = &self.auto_filter {
            match edit.area(&filter.range().range()) {
                Some(new) => self.auto_filter.as_mut().unwrap().set_range(new),
                None => self.auto_filter = None,
            }
        }
        for list in [&mut self.conditional_formatting_collection, &mut self.conditional_formatting_2010_collection] {
            list.retain_mut(|cf| {
                ranges(cf.sequence_of_references_mut().range_collection_mut(), edit);
                !cf.sequence_of_references().range_collection().is_empty()
            });
        }
        if let Some(v) = &mut self.data_validations {
            v.data_validation_list_mut().retain_mut(|dv| {
                ranges(dv.sequence_of_references_mut().range_collection_mut(), edit);
                !dv.sequence_of_references().range_collection().is_empty()
            });
            if v.data_validation_list().is_empty() {
                self.data_validations = None;
            }
        }
        if let Some(v) = &mut self.data_validations_2010 {
            v.data_validation_list_mut().retain_mut(|dv| {
                ranges(dv.reference_sequence_mut().value_mut(), edit);
                !dv.reference_sequence().value().is_empty()
            });
            if v.data_validation_list().is_empty() {
                self.data_validations_2010 = None;
            }
        }
    }

    /// [`Self::shift_lines`] for an edit limited to a band (cells inserted
    /// or removed): the cells and comments of the band move, and the ranges
    /// that lie within it. The sizes of the rows and columns, the drawings
    /// and the page breaks stay, and so does what reaches out of the band.
    #[allow(
        clippy::items_after_statements,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the moves of the notes are within the sheet"
    )]
    fn shift_cells_within(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        use crate::helper::rewrite::{
            LineAxis,
            LineEdit,
        };
        self.cells.shift_within(edit);
        self.shift_spills(edit);
        // The new place of a cell: `None` when it is removed.
        let place = |c: &crate::structs::Coordinate| -> Option<(u32, u32)> {
            let (col, row) = (c.col_num(), c.row_num());
            match edit.axis {
                LineAxis::Rows if edit.reaches(col) => edit.index(row).map(|r| (col, r)),
                LineAxis::Columns if edit.reaches(row) => edit.index(col).map(|c| (c, row)),
                _ => Some((col, row)),
            }
        };
        self.comments.retain_mut(|c| match place(c.coordinate()) {
            Some((col, row)) => {
                // The note's box moves with its cell.
                let (was_col, was_row) = (c.coordinate().col_num(), c.coordinate().row_num());
                let moved = match edit.axis {
                    LineAxis::Rows if row > was_row => Some(LineEdit::insert_rows(1, row - was_row)),
                    LineAxis::Rows if row < was_row => Some(LineEdit::remove_rows(row, was_row - row)),
                    LineAxis::Columns if col > was_col => Some(LineEdit::insert_columns(1, col - was_col)),
                    LineAxis::Columns if col < was_col => Some(LineEdit::remove_columns(col, was_col - col)),
                    _ => None,
                };
                if let Some(moved) = moved {
                    c.shift_lines(&moved);
                }
                c.coordinate_mut().set_col_num(col).set_row_num(row);
                true
            }
            None => false,
        });
        self.threaded_comments.retain_mut(|c| match place(c.coordinate()) {
            Some((col, row)) => {
                c.coordinate_mut().set_col_num(col).set_row_num(row);
                true
            }
            None => false,
        });
        self.shift_ranges(edit);
        // Tables move when all of them lies within the band.
        let mut headers = Vec::new();
        self.tables.retain_mut(|t| {
            let (a, z) = t.area();
            let inside = match edit.axis {
                LineAxis::Rows => edit.holds(a.col_num(), z.col_num()),
                LineAxis::Columns => edit.holds(a.row_num(), z.row_num()),
            };
            if !inside {
                return true;
            }
            match t.shift_lines(edit) {
                Some(h) => {
                    headers.extend(h);
                    true
                }
                None => false,
            }
        });
        for (col, row, name) in headers {
            self.cell_mut((col, row)).set_value_string(name);
        }
        let title = self.title.to_string();
        let mut rw = crate::helper::rewrite::AreaXml { sheet: &title, edit, own: true };
        self.kept_content.rewrite_xml(&mut rw);
        self.kept_content.shift_elements(edit);
        self.shift_ignored_errors(edit);
    }

    /// Makes a copy of the sheet `old` (already given its own name) one of
    /// its own, as Excel does: its charts, sparklines and form controls
    /// refer to the copy (formulas keep the sheets they name, and pivot
    /// tables their source), it is not selected, has no code name, and its
    /// threaded comments get ids of their own.
    pub(crate) fn make_copy_of(&mut self, old: &str) {
        let new = self.title.to_string();
        let mut renamed = crate::helper::formula::sheet_renamed(old, &new);
        let mut f = crate::helper::formula::Rewriter::new(&mut renamed);
        let mut rw = crate::helper::rewrite::FormulaXml { host: None, f: &mut f };
        self.worksheet_drawing.rewrite_xml(&mut rw);
        self.kept_content.rewrite_xml(&mut rw);
        self.sheet_controls.rewrite_xml(&mut rw);
        for control in &mut self.vml_controls {
            control.rewrite_formulas(&mut |formula| f.text(None, formula));
        }
        self.sheet_controls.rewrite_formulas(&mut |formula| f.text(None, formula));
        self.code_name.remove_value();
        for view in self.sheet_views.sheet_view_list_mut() {
            view.set_tab_selected(false);
        }
        let mut ids: HashMap<String, String> = HashMap::new();
        for c in &self.threaded_comments {
            let mut b = [0u8; 16];
            rand::fill(&mut b[..]);
            let h = b.iter().fold(String::new(), |mut h, x| {
                let _ = std::fmt::Write::write_fmt(&mut h, format_args!("{x:02X}"));
                h
            });
            let id = format!("{{{}-{}-{}-{}-{}}}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]);
            ids.insert(c.id().to_string(), id);
        }
        for c in &mut self.threaded_comments {
            if let Some(id) = ids.get(c.id()).cloned() {
                c.set_id(id);
            }
            if let Some(id) = ids.get(c.parent_id()).cloned() {
                c.set_parent_id(id);
            }
        }
        // The notes Excel writes for threaded comments name them.
        for c in &mut self.comments {
            if let Some(id) = c.author().strip_prefix("tc=").and_then(|id| ids.get(id)).cloned() {
                c.set_author(format!("tc={id}"));
            }
        }
    }

    /// The areas of the pivot tables on the sheet (`F10:G15`), of those
    /// read from the file.
    #[must_use]
    pub fn pivot_table_areas(&self) -> Vec<String> {
        self.kept_content.pivot_locations()
    }

    /// The relationships to parts the model has nothing for, kept with those
    /// parts and the elements that refer to them.
    #[inline]
    pub(crate) fn kept_content(&self) -> &crate::structs::KeptContent {
        &self.kept_content
    }

    #[inline]
    pub(crate) fn kept_content_mut(&mut self) -> &mut crate::structs::KeptContent {
        &mut self.kept_content
    }

    #[inline]
    #[must_use]
    pub fn sheet_protection(&self) -> Option<&SheetProtection> {
        self.sheet_protection.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sheet_protection()")]
    pub fn get_sheet_protection(&self) -> Option<&SheetProtection> {
        self.sheet_protection()
    }

    #[inline]
    pub fn sheet_protection_mut(&mut self) -> &mut SheetProtection {
        self.sheet_protection
            .get_or_insert(SheetProtection::default())
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sheet_protection_mut()")]
    pub fn get_sheet_protection_mut(&mut self) -> &mut SheetProtection {
        self.sheet_protection_mut()
    }

    #[inline]
    pub fn set_sheet_protection(&mut self, value: SheetProtection) -> &mut Self {
        self.sheet_protection = Some(value);
        self
    }

    #[inline]
    pub fn remove_sheet_protection(&mut self) -> &mut Self {
        self.sheet_protection = None;
        self
    }

    /// (This method is crate only.)
    /// Has Ole Objects.
    #[inline]
    pub(crate) fn has_ole_objects(&self) -> bool {
        !self.ole_objects.ole_object().is_empty()
    }

    /// The form controls and `ActiveX` controls of the sheet's VML drawing, as
    /// they were read (and written back). Excel 2010 and later read the
    /// controls from the sheet's `controls` (kept as read), the parts of
    /// their properties (`xl/ctrlProps`) and their shapes in the drawing;
    /// Excel 2007 and earlier and `LibreOffice` from these.
    #[must_use]
    pub fn vml_controls(&self) -> &[crate::structs::vml::VmlControlShape] {
        &self.vml_controls
    }

    /// The controls of the VML drawing, to take some away (with their
    /// other parts, which are the caller's to take away as well).
    pub fn vml_controls_mut(&mut self) -> &mut Vec<crate::structs::vml::VmlControlShape> {
        &mut self.vml_controls
    }

    /// The sheet's `<controls>` (Excel 2010 and later): each control's
    /// name, settings and properties.
    #[must_use]
    pub fn sheet_controls(&self) -> &crate::structs::SheetControls {
        &self.sheet_controls
    }

    pub fn sheet_controls_mut(&mut self) -> &mut crate::structs::SheetControls {
        &mut self.sheet_controls
    }

    /// Whether what the model keeps of the sheet as read, or its controls,
    /// refer to the relationship `id`.
    pub(crate) fn refers_to_kept(&self, id: &str) -> bool {
        self.kept_content.refers_to(id) || self.sheet_controls.refers_to(id)
    }

    /// (This method is crate only.)
    /// Has Legacy Drawing.
    #[inline]
    pub(crate) fn has_legacy_drawing(&self) -> bool {
        self.has_comments() || self.has_ole_objects() || !self.vml_controls.is_empty()
    }

    /// Moving a section of the sheet
    /// # Arguments
    /// 'range' - Specify like "A1:G8"
    /// 'row' - The number of rows to move by (negative numbers mean move
    /// 'left') 'column' - the number of columns to move by (negative
    /// numbers mean move 'up')
    #[inline]
    pub fn move_range(&mut self, range: &str, row: i32, column: i32) -> &mut Self {
        self.move_or_copy_range(range, row, column, true)
    }

    /// Copying a section of the sheet
    /// # Arguments
    /// 'range' - Specify like "A1:G8"
    /// 'row' - The number of rows to move by (negative numbers mean move
    /// 'left') 'column' - the number of columns to move by (negative
    /// numbers mean move 'up')
    #[inline]
    pub fn copy_range(&mut self, range: &str, row: i32, column: i32) -> &mut Self {
        self.move_or_copy_range(range, row, column, false)
    }

    // Moving or copying a section of the sheet
    #[inline]
    #[allow(clippy::cast_sign_loss)]
    fn move_or_copy_range(
        &mut self,
        range: &str,
        row: i32,
        column: i32,
        is_move: bool,
    ) -> &mut Self {
        // Check to ensure coordinates to move are within range (eg: moving A1 cells to
        // the left is impossible)
        let (row_start, row_end, col_start, col_end) = get_start_and_end_point(range);
        if (i32::try_from(col_start).unwrap() + column) < 1
            || (i32::try_from(row_start).unwrap() + row) < 1
            || (i32::try_from(col_end).unwrap() + column) > 16384
            || (i32::try_from(row_end).unwrap() + row) > 1_048_576
        {
            panic!("Out of Range.");
        }

        // Iterate row by row, collecting cell information (do I copy)
        let copy_cells: Vec<(u32, u32, Cell)> = self
            .cells
            .iter_block(row_start, row_end, col_start, col_end)
            .map(|(col, row, cell)| (col, row, cell.clone()))
            .collect();

        // Delete cell information as iterating through in move mode
        if is_move {
            for (col_num, row_num) in &get_coordinate_list(range) {
                self.cells.remove(*col_num, *row_num);
                self.cells.remove(
                    *col_num + u32::try_from(column).unwrap(),
                    *row_num + u32::try_from(row).unwrap(),
                );
            }
        }

        // repaste by setting cell values
        for (col_num, row_num, cell) in copy_cells {
            let to = (col_num.saturating_add_signed(column), row_num.saturating_add_signed(row));
            self.cells.add(to.0, to.1, cell);
        }

        // The hyperlinks of the cells go with them (those all within the
        // range), in place of those where they land.
        let from = gridcraft_core::RangeRef::new(
            gridcraft_core::CellRef::new(row_start - 1, col_start - 1),
            gridcraft_core::CellRef::new(row_end - 1, col_end - 1),
        );
        let shifted = |r: gridcraft_core::RangeRef| {
            Some(gridcraft_core::RangeRef::new(
                r.start.offset(i64::from(row), i64::from(column))?,
                r.end.offset(i64::from(row), i64::from(column))?,
            ))
        };
        let to = shifted(from);
        let carried: Vec<Hyperlink> = self
            .hyperlinks
            .iter()
            .filter(|h| from.contains_range(&h.range()))
            .cloned()
            .collect();
        if is_move {
            self.hyperlinks.retain(|h| !from.contains_range(&h.range()));
        }
        if let Some(to) = to {
            self.remove_hyperlinks(to);
            for mut h in carried {
                if let Some(r) = shifted(h.range()) {
                    h.set_range(r);
                    self.hyperlinks.push(h);
                }
            }
        }

        self
    }

    /// Remove invisible garbage data.
    /// Doing so may reduce file size.
    /// Processing may take some time.
    #[inline]
    pub fn cleanup(&mut self) {
        let (_, max_row) = self.highest_column_and_row();
        for row in (1..=max_row).rev() {
            if self.rows.row_dimension(row).is_some() {
                let mut indexes: Vec<(u32, u32)> = Vec::new();
                {
                    let cells = self.cells.iter_cells_by_row(row);
                    for (col, row, cell) in cells {
                        if !cell.is_visually_empty() {
                            return;
                        }
                        indexes.push((row, col));
                    }
                }

                self.rows.row_dimensions_to_hashmap_mut().remove(&row);
                for (i_row, i_col) in indexes {
                    self.cells.remove(i_col, i_row);
                }
            }
        }
    }

    #[inline]
    pub fn copy_cell_styling<T>(&mut self, source: T, target: T)
    where
        T: Into<CellCoordinates>,
    {
        let style = self.cells.style(source).clone();
        self.cell_mut(target).set_style(style);
    }

    /// Copy the style of a given Row to the target.
    /// # Arguments
    /// * `source_row_no` - Source Row Number.
    /// * `target_row_no` - Target Row Number.
    /// * `start_col` - Start Column Number. If None, minimum value
    /// * `end_col` - End Column Number. If None, maximum value
    #[inline]
    pub fn copy_row_styling(
        &mut self,
        source_row_no: u32,
        target_row_no: u32,
        start_col: Option<u32>,
        end_col: Option<u32>,
    ) {
        let start_no = start_col.unwrap_or(1);
        let end_no = end_col.unwrap_or(self.highest_column());

        if let Some(row_style) = self
            .rows
            .row_dimension(source_row_no)
            .map(Row::style)
            .cloned()
        {
            self.rows
                .row_dimension_mut(target_row_no)
                .set_style(row_style);
        }

        for col_no in start_no..=end_no {
            self.copy_cell_styling((col_no, source_row_no), (col_no, target_row_no));
        }
    }

    /// Copy the style of a given Column to the target.
    /// # Arguments
    /// * `source_col_no` - Source Column Number.
    /// * `target_col_no` - Target Column Number.
    /// * `start_row` - Start Row Number. If None, minimum value
    /// * `end_row` - End Row Number. If None, maximum value
    #[inline]
    pub fn copy_col_styling(
        &mut self,
        source_col_no: u32,
        target_col_no: u32,
        start_row: Option<u32>,
        end_row: Option<u32>,
    ) {
        let start_no = start_row.unwrap_or(1);
        let end_no = end_row.unwrap_or(self.highest_row());

        if let Some(col_style) = self
            .columns
            .column(source_col_no)
            .map(Column::style)
            .cloned()
        {
            self.columns
                .column_mut(target_col_no)
                .set_style(col_style);
        }

        for row_no in start_no..=end_no {
            self.copy_cell_styling((source_col_no, row_no), (target_col_no, row_no));
        }
    }

    pub(crate) fn set_attributes_from_wookbook<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flag: bool,
    ) {
        let r_id_value = get_attribute(e, b"r:id").unwrap();
        self.set_r_id(r_id_value);
        let sheet_id_value = get_attribute(e, b"sheetId").unwrap();
        self.set_sheet_id(sheet_id_value);
        let name_value = get_attribute(e, b"name").unwrap();
        self.set_name(name_value);
        set_string_from_xml!(self, e, state, "state");

        if empty_flag {
            return;
        }

        xml_read_loop!(
            reader,
            Event::End(ref e) => {
                if e.name().into_inner() == b"sheet" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "sheet")
        );
    }

}
