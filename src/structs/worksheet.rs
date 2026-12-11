use std::collections::HashMap;
use quick_xml::{
    escape,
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
        const_str::PIVOT_CACHE_DEF_NS,
        coordinate::{
            CellCoordinates,
            column_index_from_string,
            coordinate_from_index,
            string_from_column_index,
        },
        range::{
            get_coordinate_list,
            get_start_and_end_point,
        },
    },
    reader::xlsx::worksheet::read_lite,
    structs::{
        AutoFilter,
        Cell,
        CellValue,
        Cells,
        Chart,
        Color,
        Column,
        ColumnBreaks,
        CellFormula,
        CellFormulaValues,
        Columns,
        Comment,
        ConditionalFormatting,
        DataValidations,
        DefinedName,
        EnumValue,
        HeaderFooter,
        Hyperlink,
        Image,
        MediaObject,
        MergeCells,
        OleObjects,
        PageMargins,
        PageSetup,
        PivotTable,
        PrintOptions,
        Range,
        Row,
        RowBreaks,
        Rows,
        SharedStringTable,
        SheetFormatProperties,
        SheetProtection,
        SheetStateValues,
        SheetViews,
        Style,
        Stylesheet,
        Table,
        drawing::spreadsheet::WorksheetDrawing,
        office2010::excel::DataValidations as DataValidations2010,
        office2019::threaded_comment::ThreadedComment,
        raw::RawWorksheet,
    },
    traits::{
        AdjustmentCoordinate,
        AdjustmentCoordinateWith2Sheet,
        AdjustmentCoordinateWithSheet,
        AdjustmentValue,
    },
};

/// A Worksheet Object.
#[derive(Clone, Debug, Default)]
pub struct Worksheet {
    raw_data_of_worksheet:             Option<RawWorksheet>,
    kept_relationships:                crate::structs::KeptRelationships,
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
    rows:                              Rows,
    columns:                           Columns,
    worksheet_drawing:                 WorksheetDrawing,
    sheet_state:                       Box<str>,
    page_setup:                        PageSetup,
    page_margins:                      PageMargins,
    header_footer:                     HeaderFooter,
    sheet_views:                       SheetViews,
    conditional_formatting_collection: Vec<ConditionalFormatting>,
    conditional_formatting_2010_collection: Vec<ConditionalFormatting>,
    merge_cells:                       MergeCells,
    auto_filter:                       Option<AutoFilter>,
    comments:                          Vec<Comment>,
    threaded_comments:                 Vec<ThreadedComment>,
    active_cell:                       Box<str>,
    tab_color:                         Option<Color>,
    code_name:                         StringValue,
    ole_objects:                       OleObjects,
    /// The form controls and `ActiveX` controls of its VML drawing, kept as
    /// read.
    vml_controls:                      Vec<crate::structs::vml::KeptVmlShape>,
    /// The sheet's `<controls>`, with the parts of the controls.
    sheet_controls:                    crate::structs::SheetControls,
    defined_names:                     Vec<DefinedName>,
    print_options:                     PrintOptions,
    column_breaks:                     ColumnBreaks,
    row_breaks:                        RowBreaks,
    tables:                            Vec<Table>,
    pivot_tables:                      Vec<PivotTable>,
    data_validations:                  Option<DataValidations>,
    data_validations_2010:             Option<DataValidations2010>,
    sheet_format_properties:           SheetFormatProperties,
    sheet_protection:                  Option<SheetProtection>,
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
    /// Get Cell List.
    #[inline]
    #[must_use]
    pub fn cells(&self) -> Vec<&Cell> {
        self.cells.iter_collection().collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cells()")]
    pub fn get_cells(&self) -> Vec<&Cell> {
        self.cells()
    }

    #[inline]
    #[must_use]
    pub fn cells_sorted(&self) -> Vec<&Cell> {
        self.cells.iter_cells_sorted_by_row_column().collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cells_sorted()")]
    pub fn get_cells_sorted(&self) -> Vec<&Cell> {
        self.cells_sorted()
    }

    /// Get Cell List in mutable.
    #[inline]
    pub fn cells_mut(&mut self) -> Vec<&mut Cell> {
        self.cells.collection_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use cells_mut()")]
    pub fn get_cells_mut(&mut self) -> Vec<&mut Cell> {
        self.cells_mut()
    }

    pub(crate) fn cells_stream(
        &self,
        shared_string_table: &SharedStringTable,
        stylesheet: &Stylesheet,
    ) -> Cells {
        assert!(!self.is_deserialized(), "This Worksheet is Deserialized.");

        read_lite(
            self.raw_data_of_worksheet.as_ref().unwrap(),
            shared_string_table,
            stylesheet,
        )
    }

    #[deprecated(since = "3.0.0", note = "Use cells_stream()")]
    pub(crate) fn get_cells_stream(
        &self,
        shared_string_table: &SharedStringTable,
        stylesheet: &Stylesheet,
    ) -> Cells {
        self.cells_stream(shared_string_table, stylesheet)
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
    /// Get Cells.
    #[inline]
    pub(crate) fn cells_crate(&self) -> &Cells {
        &self.cells
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use cells_crate()")]
    pub(crate) fn get_cells_crate(&self) -> &Cells {
        self.cells_crate()
    }

    /// (This method is crate only.)
    /// Get Cells in mutable.
    #[inline]
    pub(crate) fn cells_crate_mut(&mut self) -> &mut Cells {
        &mut self.cells
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use cells_crate_mut()")]
    pub(crate) fn get_cells_crate_mut(&mut self) -> &mut Cells {
        self.cells_crate_mut()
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
        // (The row and the column get dimensions of their own either way.)
        self.row_dimension_mut(row);
        self.column_dimension_by_number_mut(col);
        if self.cells.get((col, row)).is_none() {
            // A new cell takes the style of its row or its column.
            let row_dimension = self.row_dimension_mut(row).clone();
            let col_dimension = self.column_dimension_by_number_mut(col).clone();
            return self
                .cells
                .get_mut((col, row), &row_dimension, &col_dimension);
        }
        self.cells
            .get_existing_mut(col, row)
            .expect("the cell is there")
    }

    /// The cell at `coordinate` when the sheet has one, to change what it
    /// holds: nothing is made (no cell, and no dimension of its row or its
    /// column, which [`Self::cell_mut`] makes).
    #[inline]
    pub fn existing_cell_mut<T>(&mut self, coordinate: T) -> Option<&mut Cell>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.cells.get_existing_mut(col, row)
    }

    /// The cell at `coordinate` for what a reader finds of it outside the
    /// sheet's data (a hyperlink): made, when the sheet has none, without
    /// giving its row or its column dimensions of their own, which
    /// [`Self::cell_mut`] does (a column not in the file would get a width).
    pub(crate) fn cell_mut_as_read<T>(&mut self, coordinate: T) -> &mut Cell
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        let row_dimension = self.rows.row_dimension(row).cloned().unwrap_or_default();
        let col_dimension = self.columns.column(col).cloned().unwrap_or_default();
        self.cells.get_mut((col, row), &row_dimension, &col_dimension)
    }

    #[deprecated(since = "3.0.0", note = "Use cell_mut()")]
    pub fn get_cell_mut<T>(&mut self, coordinate: T) -> &mut Cell
    where
        T: Into<CellCoordinates>,
    {
        self.cell_mut(coordinate)
    }

    #[inline]
    #[must_use]
    pub fn collection_by_column(&self, column_num: u32) -> Vec<&Cell> {
        self.cells.iter_cells_by_column(column_num).collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_column()")]
    pub fn get_collection_by_column(&self, column_num: &u32) -> Vec<&Cell> {
        self.collection_by_column(*column_num)
    }

    #[inline]
    #[must_use]
    pub fn collection_by_row(&self, row_num: u32) -> Vec<&Cell> {
        self.cells.iter_cells_by_row(row_num).collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_row()")]
    pub fn get_collection_by_row(&self, row_num: &u32) -> Vec<&Cell> {
        self.collection_by_row(*row_num)
    }

    #[inline]
    #[must_use]
    pub fn collection_by_column_to_hashmap(&self, column_num: u32) -> HashMap<u32, &Cell> {
        self.cells.collection_by_column_to_hashmap(column_num)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_column_to_hashmap()")]
    pub fn get_collection_by_column_to_hashmap(&self, column_num: &u32) -> HashMap<u32, &Cell> {
        self.collection_by_column_to_hashmap(*column_num)
    }

    #[inline]
    #[must_use]
    pub fn collection_by_row_to_hashmap(&self, row_num: u32) -> HashMap<u32, &Cell> {
        self.cells.collection_by_row_to_hashmap(row_num)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use collection_by_row_to_hashmap()")]
    pub fn get_collection_by_row_to_hashmap(&self, row_num: &u32) -> HashMap<u32, &Cell> {
        self.collection_by_row_to_hashmap(*row_num)
    }

    /// Set Cell
    /// # Arguments
    /// * `cell` - Cell
    pub fn set_cell(&mut self, cell: Cell) -> &mut Self {
        let row_dimension = self.row_dimension_mut(cell.coordinate().row_num()).clone();
        let col_dimension = self
            .column_dimension_by_number_mut(cell.coordinate().col_num())
            .clone();
        self.cells.set(cell, &row_dimension, &col_dimension);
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
    /// (This method is crate only.)
    /// Get Hyperlink convert to vec.
    pub(crate) fn hyperlink_collection(&self) -> Vec<(String, &Hyperlink)> {
        let mut result: Vec<(String, &Hyperlink)> = Vec::new();
        for cell in self.cells.collection_sorted() {
            if let Some(hyperlink) = cell.hyperlink() {
                let coordition =
                    coordinate_from_index(cell.coordinate().col_num(), cell.coordinate().row_num());
                result.push((coordition, hyperlink));
            }
        }
        result
    }

    #[deprecated(since = "3.0.0", note = "Use hyperlink_collection()")]
    pub(crate) fn get_hyperlink_collection(&self) -> Vec<(String, &Hyperlink)> {
        self.hyperlink_collection()
    }

    /// (This method is crate only.)
    /// Has Hyperlink
    #[inline]
    pub(crate) fn has_hyperlink(&self) -> bool {
        self.cells.has_hyperlink()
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
    pub(crate) fn merge_cells_crate(&self) -> &MergeCells {
        &self.merge_cells
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use merge_cells_crate()")]
    pub(crate) fn get_merge_cells_crate(&self) -> &MergeCells {
        self.merge_cells_crate()
    }

    /// (This method is crate only.)
    // Get Merge Cells Object in mutable.
    #[inline]
    pub(crate) fn merge_cells_crate_mut(&mut self) -> &mut MergeCells {
        &mut self.merge_cells
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use merge_cells_crate_mut()")]
    pub(crate) fn get_merge_cells_crate_mut(&mut self) -> &mut MergeCells {
        self.merge_cells_crate_mut()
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
    pub fn column_dimensions(&self) -> &[Column] {
        self.columns.column_collection()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use column_dimensions()")]
    pub fn get_column_dimensions(&self) -> &[Column] {
        self.column_dimensions()
    }

    /// Get Column Dimension List in mutable.
    #[inline]
    pub fn column_dimensions_mut(&mut self) -> &mut Vec<Column> {
        self.columns.column_collection_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_dimensions_mut()")]
    pub fn get_column_dimensions_mut(&mut self) -> &mut Vec<Column> {
        self.column_dimensions_mut()
    }

    /// Calculation Auto Width.
    #[inline]
    pub fn calculation_auto_width(&mut self) -> &mut Self {
        let cells = self.cells_crate().clone();
        let merge_cells = self.merge_cells_crate().clone();
        self.column_dimensions_crate_mut()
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
        self.column_dimensions_crate().column(col)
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
        self.column_dimensions_crate_mut().column_mut(col)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_dimension_by_number_mut()")]
    pub fn get_column_dimension_by_number_mut(&mut self, col: &u32) -> &mut Column {
        self.column_dimension_by_number_mut(*col)
    }

    /// (This method is crate only.)
    /// Get Column Dimension.
    #[inline]
    pub(crate) fn column_dimensions_crate(&self) -> &Columns {
        &self.columns
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_dimensions_crate()")]
    pub(crate) fn get_column_dimensions_crate(&self) -> &Columns {
        self.column_dimensions_crate()
    }

    /// (This method is crate only.)
    /// Get Column Dimension in mutable.
    #[inline]
    pub(crate) fn column_dimensions_crate_mut(&mut self) -> &mut Columns {
        &mut self.columns
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use column_dimensions_crate_mut()")]
    pub(crate) fn get_column_dimensions_crate_mut(&mut self) -> &mut Columns {
        self.column_dimensions_crate_mut()
    }

    /// (This method is crate only.)
    /// Set Column Dimension.
    #[inline]
    pub(crate) fn set_column_dimensions_crate(&mut self, value: Columns) -> &mut Self {
        self.columns = value;
        self
    }

    // ************************
    // Row Dimensions
    // ************************
    #[inline]
    #[must_use]
    pub fn has_sheet_data(&self) -> bool {
        self.rows.has_sheet_data()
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

    /// (This method is crate only.)
    /// Get Row Dimension in mutable.
    #[inline]
    pub(crate) fn row_dimensions_crate_mut(&mut self) -> &mut Rows {
        &mut self.rows
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use row_dimensions_crate_mut()")]
    pub(crate) fn get_row_dimensions_crate_mut(&mut self) -> &mut Rows {
        self.row_dimensions_crate_mut()
    }

    /// (This method is crate only.)
    /// Get Row Dimension.
    #[inline]
    pub(crate) fn row_dimensions_crate(&self) -> &Rows {
        &self.rows
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use row_dimensions_crate()")]
    pub(crate) fn get_row_dimensions_crate(&self) -> &Rows {
        self.row_dimensions_crate()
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
    /// Insert new rows.
    /// # Arguments
    /// * `row_index` - Specify point of insert. ex) 1
    /// * `num_rows` - Specify number to insert. ex) 2
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.insert_new_row(2, 3);
    /// ```
    #[inline]
    pub fn insert_new_row(&mut self, row_index: u32, num_rows: u32) {
        let title = self.title.clone();
        self.adjustment_insert_coordinate(0, 0, row_index, num_rows);
        self.adjustment_insert_coordinate_with_sheet(&title, 0, 0, row_index, num_rows);
    }

    /// Adjust for references to other sheets.
    #[inline]
    pub fn insert_new_row_from_other_sheet(
        &mut self,
        sheet_name: &str,
        row_index: u32,
        num_rows: u32,
    ) {
        self.adjustment_insert_coordinate(0, 0, row_index, num_rows);
        self.adjustment_insert_coordinate_with_sheet(sheet_name, 0, 0, row_index, num_rows);
    }

    /// Insert new columns.
    /// # Arguments
    /// * `column` - Specify point of insert. ex) "B"
    /// * `num_columns` - Specify number to insert. ex) 3
    /// # Examples
    /// ```rust
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.insert_new_column("B", 3);
    /// ```
    #[inline]
    pub fn insert_new_column(&mut self, column: &str, num_columns: u32) {
        self.insert_new_column_by_index(column_index_from_string(column), num_columns);
    }

    /// Adjust for references to other sheets.
    #[inline]
    pub fn insert_new_column_from_other_sheet(
        &mut self,
        sheet_name: &str,
        column: &str,
        num_columns: u32,
    ) {
        self.insert_new_column_by_index_from_other_sheet(
            sheet_name,
            column_index_from_string(column),
            num_columns,
        );
    }

    /// Insert new columns.
    /// # Arguments
    /// * `column_index` - Specify point of insert. ex) 2
    /// * `num_columns` - Specify number to insert. ex) 3
    /// # Examples
    /// ```rust
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.insert_new_column_by_index(2, 3);
    /// ```
    #[inline]
    pub fn insert_new_column_by_index(&mut self, column_index: u32, num_columns: u32) {
        let title = self.title.clone();
        self.adjustment_insert_coordinate(column_index, num_columns, 0, 0);
        self.adjustment_insert_coordinate_with_sheet(&title, column_index, num_columns, 0, 0);
    }

    /// Adjust for references to other sheets.
    #[inline]
    pub fn insert_new_column_by_index_from_other_sheet(
        &mut self,
        sheet_name: &str,
        column_index: u32,
        num_columns: u32,
    ) {
        self.adjustment_insert_coordinate(column_index, num_columns, 0, 0);
        self.adjustment_insert_coordinate_with_sheet(sheet_name, column_index, num_columns, 0, 0);
    }

    /// Remove rows.
    /// # Arguments
    /// * `row_index` - Specify point of remove. ex) 1
    /// * `num_rows` - Specify number to remove. ex) 2
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.remove_row(2, 3);
    /// ```
    #[inline]
    pub fn remove_row(&mut self, row_index: u32, num_rows: u32) {
        let title = self.title.clone();
        self.adjustment_remove_coordinate(0, 0, row_index, num_rows);
        self.adjustment_remove_coordinate_with_sheet(&title, 0, 0, row_index, num_rows);
    }

    /// Adjust for references to other sheets.
    #[inline]
    pub fn remove_row_from_other_sheet(&mut self, sheet_name: &str, row_index: u32, num_rows: u32) {
        self.adjustment_remove_coordinate(0, 0, row_index, num_rows);
        self.adjustment_remove_coordinate_with_sheet(sheet_name, 0, 0, row_index, num_rows);
    }

    /// Remove columns.
    /// # Arguments
    /// * `sheet_name` - Specify the sheet name. ex) "Sheet1"
    /// * `column` - Specify point of remove. ex) "B"
    /// * `num_columns` - Specify number to remove. ex) 3
    /// # Examples
    /// ```
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.remove_column("B", 3);
    /// ```
    #[inline]
    pub fn remove_column(&mut self, column: &str, num_columns: u32) {
        self.remove_column_by_index(column_index_from_string(column), num_columns);
    }

    /// Adjust for references to other sheets.
    #[inline]
    pub fn remove_column_from_other_sheet(
        &mut self,
        sheet_name: &str,
        column: &str,
        num_columns: u32,
    ) {
        self.remove_column_by_index_from_other_sheet(
            sheet_name,
            column_index_from_string(column),
            num_columns,
        );
    }

    /// Remove columns.
    /// # Arguments
    /// * `column_index` - Specify point of remove. ex) 2
    /// * `num_columns` - Specify number to remove. ex) 3
    /// # Examples
    /// ```rust
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut worksheet = book.sheet_mut(0).unwrap();
    /// worksheet.remove_column_by_index(2, 3);
    /// ```
    #[inline]
    pub fn remove_column_by_index(&mut self, column_index: u32, num_columns: u32) {
        let title = self.title.clone();
        self.adjustment_remove_coordinate(column_index, num_columns, 0, 0);
        self.adjustment_remove_coordinate_with_sheet(&title, column_index, num_columns, 0, 0);
    }

    /// Adjust for references to other sheets.
    #[inline]
    pub fn remove_column_by_index_from_other_sheet(
        &mut self,
        sheet_name: &str,
        column_index: u32,
        num_columns: u32,
    ) {
        self.adjustment_remove_coordinate(column_index, num_columns, 0, 0);
        self.adjustment_remove_coordinate_with_sheet(sheet_name, column_index, num_columns, 0, 0);
    }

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

    /// Get Active Cell.
    #[inline]
    #[must_use]
    pub fn active_cell(&self) -> &str {
        &self.active_cell
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use active_cell()")]
    pub fn get_active_cell(&self) -> &str {
        self.active_cell()
    }

    /// Set Active Cell.
    /// # Arguments
    /// * `cell` - Cell ex) "A1"
    #[inline]
    pub fn set_active_cell<S: Into<String>>(&mut self, cell: S) {
        self.active_cell = cell.into().into_boxed_str();
    }

    /// Get R Id.
    #[inline]
    pub(crate) fn r_id(&self) -> &str {
        &self.r_id
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use r_id()")]
    pub(crate) fn get_r_id(&self) -> &str {
        self.r_id()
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

    /// Moves the elements kept as read for rows or columns inserted or
    /// removed as `adjustment_*_coordinate` gives them.
    /// Moves the controls of the VML drawing and the anchors of the sheet's
    /// `controls` (their shapes in the drawing move with it).
    fn move_controls(&mut self, shift: &crate::structs::kept_parts::Shift) {
        for control in &mut self.vml_controls {
            control.move_position(shift);
        }
        self.sheet_controls.move_anchors(shift);
    }

    fn shift_kept_elements(&mut self, root_col: u32, cols: u32, root_row: u32, rows: u32, insert: bool) {
        use crate::helper::rewrite::LineEdit;
        self.move_controls(&crate::structs::kept_parts::Shift { root_col, col: cols, root_row, row: rows, remove: !insert });
        if cols != 0 && root_col != 0 {
            let edit = if insert { LineEdit::insert_columns(root_col, cols) } else { LineEdit::remove_columns(root_col, cols) };
            self.kept_relationships.shift_elements(&edit);
            self.shift_ignored_errors(&edit);
        }
        if rows != 0 && root_row != 0 {
            let edit = if insert { LineEdit::insert_rows(root_row, rows) } else { LineEdit::remove_rows(root_row, rows) };
            self.kept_relationships.shift_elements(&edit);
            self.shift_ignored_errors(&edit);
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
        let (column, row) = self.cells.highest_column_and_row();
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

    /// Set `SheetName`.
    /// # Arguments
    /// * `sheet_name` - Sheet Name. [Caution] no duplicate other worksheet.
    pub fn set_name<S: Into<String>>(&mut self, sheet_name: S) -> &mut Self {
        let old = std::mem::replace(&mut self.title, sheet_name.into().into_boxed_str());
        let rename = crate::helper::sheet_rename::SheetRename::new(&old, &self.title);
        for defined_name in &mut self.defined_names {
            defined_name.rename_sheet(&rename, true);
        }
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

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use state_str()")]
    pub(crate) fn get_state_str(&self) -> &str {
        self.state_str()
    }

    pub fn set_state(&mut self, value: SheetStateValues) -> &mut Self {
        self.state.set_value(value);
        self
    }

    #[inline]
    pub(crate) fn set_state_str(&mut self, value: &str) -> &mut Self {
        self.state.set_value_string(value);
        self
    }

    // Get Sheet State
    #[inline]
    #[must_use]
    pub fn sheet_state(&self) -> &str {
        &self.sheet_state
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sheet_state()")]
    pub fn get_sheet_state(&self) -> &str {
        self.sheet_state()
    }

    /// Set Sheet State.
    /// # Arguments
    /// * `value` - Sheet State.
    #[inline]
    pub fn set_sheet_state(&mut self, value: String) -> &mut Self {
        self.sheet_state = value.into_boxed_str();
        self
    }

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

    /// Get Defined Name (Vec).
    #[inline]
    #[must_use]
    pub fn defined_names(&self) -> &[DefinedName] {
        &self.defined_names
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use defined_names()")]
    pub fn get_defined_names(&self) -> &[DefinedName] {
        self.defined_names()
    }

    /// Get Defined Name (Vec) in mutable.
    #[inline]
    pub fn defined_names_mut(&mut self) -> &mut Vec<DefinedName> {
        &mut self.defined_names
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use defined_names_mut()")]
    pub fn get_defined_names_mut(&mut self) -> &mut Vec<DefinedName> {
        self.defined_names_mut()
    }

    /// Set Defined Name (Vec).
    /// # Arguments
    /// * `value` - Vec<DefinedName>.
    #[inline]
    pub fn set_defined_names(&mut self, value: impl Into<Vec<DefinedName>>) {
        self.defined_names = value.into();
    }

    /// Add Defined Name.
    /// # Arguments
    /// * `value` - `DefinedName`.
    #[inline]
    pub fn add_defined_names(&mut self, value: DefinedName) {
        self.defined_names.push(value);
    }

    /// Add Defined Name.
    /// # Arguments
    /// * `name` - Name. ex) "`DefinedName01`"
    /// * `address` - Address. ex) "A1:A2"
    #[inline]
    pub fn add_defined_name<S: Into<String>>(&mut self, name: S, address: S) -> Result<(), &str> {
        let mut defined_name = DefinedName::default();
        defined_name.set_name(name.into());
        defined_name.set_address(address.into());
        self.add_defined_names(defined_name);
        Ok(())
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
    pub fn has_pivot_table(&self) -> bool {
        !self.pivot_tables.is_empty()
    }

    #[inline]
    pub fn add_pivot_table(&mut self, pivot_table: PivotTable) {
        self.pivot_tables.push(pivot_table);
    }

    #[inline]
    #[must_use]
    pub fn pivot_tables(&self) -> &[PivotTable] {
        &self.pivot_tables
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use pivot_tables()")]
    pub fn get_pivot_tables(&self) -> &[PivotTable] {
        self.pivot_tables()
    }

    #[inline]
    pub fn pivot_tables_mut(&mut self) -> &mut Vec<PivotTable> {
        &mut self.pivot_tables
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use pivot_tables_mut()")]
    pub fn get_pivot_tables_mut(&mut self) -> &mut Vec<PivotTable> {
        self.pivot_tables_mut()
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
    /// * `&Vec<Image>` - Image Object List.
    #[inline]
    #[must_use]
    pub fn image_collection(&self) -> &[Image] {
        self.worksheet_drawing().image_collection()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use image_collection()")]
    pub fn get_image_collection(&self) -> &[Image] {
        self.image_collection()
    }

    /// Outputs all images contained in the worksheet.
    /// # Return value
    /// * `&mut Vec<Image>` - Image Object List.
    #[inline]
    pub fn image_collection_mut(&mut self) -> &mut Vec<Image> {
        self.worksheet_drawing_mut().image_collection_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_collection_mut()")]
    pub fn get_image_collection_mut(&mut self) -> &mut Vec<Image> {
        self.image_collection_mut()
    }

    #[inline]
    pub fn add_image(&mut self, value: Image) -> &mut Self {
        self.worksheet_drawing_mut().add_image(value);
        self
    }

    #[inline]
    pub fn image<T>(&self, coordinate: T) -> Option<&Image>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing().image(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image()")]
    pub fn get_image<T>(&self, coordinate: T) -> Option<&Image>
    where
        T: Into<CellCoordinates>,
    {
        self.image(coordinate)
    }

    #[inline]
    pub fn image_mut<T>(&mut self, coordinate: T) -> Option<&mut Image>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing_mut().image_mut(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_mut()")]
    pub fn get_image_mut<T>(&mut self, coordinate: T) -> Option<&mut Image>
    where
        T: Into<CellCoordinates>,
    {
        self.image_mut(coordinate)
    }

    #[inline]
    pub fn image_by_column_and_row_mut(&mut self, col: u32, row: u32) -> Option<&mut Image> {
        self.worksheet_drawing_mut().image_mut(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_by_column_and_row_mut()")]
    pub fn get_image_by_column_and_row_mut(&mut self, col: &u32, row: &u32) -> Option<&mut Image> {
        self.image_by_column_and_row_mut(*col, *row)
    }

    #[inline]
    pub fn images<T>(&self, coordinate: T) -> Vec<&Image>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing().images(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use images()")]
    pub fn get_images<T>(&self, coordinate: T) -> Vec<&Image>
    where
        T: Into<CellCoordinates>,
    {
        self.images(coordinate)
    }

    #[inline]
    pub fn images_mut<T>(&mut self, coordinate: T) -> Vec<&mut Image>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing_mut().images_mut(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use images_mut()")]
    pub fn get_images_mut<T>(&mut self, coordinate: T) -> Vec<&mut Image>
    where
        T: Into<CellCoordinates>,
    {
        self.images_mut(coordinate)
    }

    /// Outputs all Charts contained in the worksheet.
    /// # Return value
    /// * `&Vec<Chart>` - Chart Object List.
    #[inline]
    #[must_use]
    pub fn chart_collection(&self) -> &[Chart] {
        self.worksheet_drawing().chart_collection()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use chart_collection()")]
    pub fn get_chart_collection(&self) -> &[Chart] {
        self.chart_collection()
    }

    /// Outputs all Charts contained in the worksheet.
    /// # Return value
    /// * `&mut Vec<Chart>` - Chart Object List.
    #[inline]
    pub fn chart_collection_mut(&mut self) -> &mut Vec<Chart> {
        self.worksheet_drawing_mut().chart_collection_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use chart_collection_mut()")]
    pub fn get_chart_collection_mut(&mut self) -> &mut Vec<Chart> {
        self.chart_collection_mut()
    }

    #[inline]
    pub fn add_chart(&mut self, value: Chart) -> &mut Self {
        self.worksheet_drawing_mut().add_chart_collection(value);
        self
    }

    #[inline]
    pub fn chart<T>(&self, coordinate: T) -> Option<&Chart>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing().chart(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use chart()")]
    pub fn get_chart<T>(&self, coordinate: T) -> Option<&Chart>
    where
        T: Into<CellCoordinates>,
    {
        self.chart(coordinate)
    }

    #[inline]
    pub fn chart_mut<T>(&mut self, coordinate: T) -> Option<&mut Chart>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing_mut().chart_mut(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use chart_mut()")]
    pub fn get_chart_mut<T>(&mut self, coordinate: T) -> Option<&mut Chart>
    where
        T: Into<CellCoordinates>,
    {
        self.chart_mut(coordinate)
    }

    #[inline]
    pub fn charts<T>(&self, coordinate: T) -> Vec<&Chart>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing().charts(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use charts()")]
    pub fn get_charts<T>(&self, coordinate: T) -> Vec<&Chart>
    where
        T: Into<CellCoordinates>,
    {
        self.charts(coordinate)
    }

    #[inline]
    pub fn charts_mut<T>(&mut self, coordinate: T) -> Vec<&mut Chart>
    where
        T: Into<CellCoordinates>,
    {
        let CellCoordinates { col, row } = coordinate.into();
        self.worksheet_drawing_mut().charts_mut(col, row)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use charts_mut()")]
    pub fn get_charts_mut<T>(&mut self, coordinate: T) -> Vec<&mut Chart>
    where
        T: Into<CellCoordinates>,
    {
        self.charts_mut(coordinate)
    }

    /// Outputs all media contained in the worksheet.
    /// # Return value
    /// * `Vec<&MediaObject>` - Media Object List.
    pub(crate) fn media_object_collection(&self) -> Vec<&MediaObject> {
        let mut list: Vec<&MediaObject> = Vec::new();
        for image in self.worksheet_drawing().image_collection() {
            for media_object in image.media_object() {
                let is_new = !list
                    .iter()
                    .any(|v| v.image_name() == media_object.image_name());
                if is_new {
                    list.push(media_object);
                }
            }
        }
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

    #[deprecated(since = "3.0.0", note = "Use media_object_collection()")]
    pub(crate) fn get_media_object_collection(&self) -> Vec<&MediaObject> {
        self.media_object_collection()
    }

    pub(crate) fn pivot_cache_definition_collection(&self) -> Vec<&str> {
        let mut result: Vec<&str> = Vec::new();
        if let Some(raw_data) = &self.raw_data_of_worksheet {
            for relationships in raw_data.relationships_list() {
                for row in relationships.relationship_list() {
                    if row.get_type() == PIVOT_CACHE_DEF_NS {
                        result.push(row.raw_file().file_target());
                    }
                }
            }
        }
        result
    }

    #[deprecated(since = "3.0.0", note = "Use pivot_cache_definition_collection()")]
    pub(crate) fn get_pivot_cache_definition_collection(&self) -> Vec<&str> {
        self.pivot_cache_definition_collection()
    }

    /// (This method is crate only.)
    /// Has Defined Names.
    #[inline]
    pub(crate) fn has_defined_names(&self) -> bool {
        !self.defined_names().is_empty()
    }

    #[inline]
    pub(crate) fn is_deserialized(&self) -> bool {
        self.raw_data_of_worksheet.is_none()
    }

    /// Rewrites every formula of the sheet: of the cells, the names, the
    /// data validations, the conditional formats, the tables, the charts and
    /// the parts kept as they were read (sparklines, form controls...). `f`
    /// gets the sheet the references without a sheet name refer to (this
    /// one) and the formula as the file holds it (no `=`). A shared formula
    /// whose cells change is written as a formula in each cell.
    pub fn rewrite_formulas(&mut self, f: &mut crate::helper::rewrite::FormulaFn<'_>) {
        self.rewrite_formulas_inner(f, false);
    }

    /// [`Self::rewrite_formulas`]; `unshare` writes every shared formula as a
    /// formula in each cell (the cells are about to move).
    pub(crate) fn rewrite_formulas_inner(&mut self, f: &mut crate::helper::rewrite::FormulaFn<'_>, unshare: bool) {
        let title = self.title.to_string();
        let host = Some(title.as_str());
        // shared index -> whether its cells are written each with its formula
        let mut groups: HashMap<u32, bool> = HashMap::new();
        let mut shared: HashMap<(u32, u32), Option<String>> = HashMap::new();
        for cell in self.cells.collection_mut() {
            let at = (cell.coordinate().col_num(), cell.coordinate().row_num());
            let Some(formula) = cell.cell_value_mut().formula.as_deref_mut() else { continue };
            let text = formula.text().to_string();
            if text.is_empty() {
                continue;
            }
            // (The program that keeps something with a formula rewrites it.)
            let new = if formula.has_parsed() { None } else { f(host, &text) };
            if formula.formula_type() == &CellFormulaValues::Shared && formula.shared_index_has_value() {
                *groups.entry(formula.shared_index()).or_insert(false) |= unshare || new.is_some();
                shared.insert(at, new);
            } else if let Some(new) = new {
                formula.set_text(new);
            }
        }
        if groups.values().any(|v| *v) {
            for cell in self.cells.collection_mut() {
                let at = (cell.coordinate().col_num(), cell.coordinate().row_num());
                let Some(new) = shared.remove(&at) else { continue };
                let Some(formula) = cell.cell_value_mut().formula.as_deref_mut() else { continue };
                if groups.get(&formula.shared_index()) != Some(&true) {
                    continue;
                }
                let text = new.unwrap_or_else(|| formula.text().to_string());
                let mut normal = CellFormula::default();
                normal.set_text(text);
                normal.set_parsed(formula.parsed_any());
                *formula = normal;
            }
        }
        for defined_name in &mut self.defined_names {
            let host = defined_name.has_local_sheet_id().then_some(title.as_str());
            defined_name.rewrite_formulas(host, f);
        }
        for control in &mut self.vml_controls {
            control.rewrite_formulas(&mut |formula| f(host, formula));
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
        self.sheet_controls.rewrite_formulas(&mut |formula| f(host, formula));
        let mut rw = crate::helper::rewrite::FormulaXml { host, f };
        self.worksheet_drawing.rewrite_xml(&mut rw);
        self.kept_relationships.rewrite_xml(&mut rw);
        self.sheet_controls.rewrite_parts(&mut rw);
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
        let (rc, oc, rr, or) = match edit.axis {
            LineAxis::Rows => (0, 0, edit.at, edit.count),
            LineAxis::Columns => (edit.at, edit.count, 0, 0),
        };
        if edit.insert {
            if oc != 0 {
                self.columns.adjustment_insert_value(rc, oc);
            }
            if or != 0 {
                self.rows.adjustment_insert_value(rr, or);
            }
            // Cells pushed off the sheet are dropped.
            let max = edit.max();
            let over = |c: &Cell| match edit.axis {
                LineAxis::Rows => c.coordinate().row_num() + edit.count > max,
                LineAxis::Columns => c.coordinate().col_num() + edit.count > max,
            };
            let gone: Vec<(u32, u32)> = self.cells.collection_mut().into_iter().filter(|c| over(c)).map(|c| (c.coordinate().col_num(), c.coordinate().row_num())).collect();
            for at in gone {
                self.remove_cell(at);
            }
            self.cells.adjustment_insert_coordinate(rc, oc, rr, or);
            self.worksheet_drawing.adjustment_insert_coordinate(rc, oc, rr, or);
            for comment in &mut self.comments {
                comment.adjustment_insert_coordinate(rc, oc, rr, or);
            }
            for comment in &mut self.threaded_comments {
                comment.adjustment_insert_coordinate(rc, oc, rr, or);
            }
        } else {
            if oc != 0 {
                self.columns.adjustment_remove_value(rc, oc);
            }
            if or != 0 {
                self.rows.adjustment_remove_value(rr, or);
            }
            self.cells.adjustment_remove_coordinate(rc, oc, rr, or);
            self.worksheet_drawing.adjustment_remove_coordinate(rc, oc, rr, or);
            self.comments.retain(|x| !x.is_remove_coordinate(rc, oc, rr, or));
            for comment in &mut self.comments {
                comment.adjustment_remove_coordinate(rc, oc, rr, or);
            }
            self.threaded_comments.retain(|x| !x.is_remove_coordinate(rc, oc, rr, or));
            for comment in &mut self.threaded_comments {
                comment.adjustment_remove_coordinate(rc, oc, rr, or);
            }
        }
        self.move_controls(&crate::structs::kept_parts::Shift { root_col: rc, col: oc, root_row: rr, row: or, remove: !edit.insert });
        // Ranges: moved, narrowed or removed.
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
        self.kept_relationships.rewrite_xml(&mut rw);
        self.kept_relationships.shift_elements(edit);
        self.shift_ignored_errors(edit);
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
        use crate::helper::rewrite::LineAxis;
        self.cells.shift_within(edit);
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
                let (dc, dr) = (i64::from(col) - i64::from(c.coordinate().col_num()), i64::from(row) - i64::from(c.coordinate().row_num()));
                // The note's box moves with its cell.
                match (dc, dr) {
                    (0, 0) => {}
                    (0, d) if d > 0 => c.adjustment_insert_coordinate(0, 0, 1, d as u32),
                    (0, d) => {
                        let at = c.coordinate().row_num() - (-d) as u32;
                        c.adjustment_remove_coordinate(0, 0, at, (-d) as u32);
                    }
                    (d, _) if d > 0 => c.adjustment_insert_coordinate(1, d as u32, 0, 0),
                    (d, _) => {
                        let at = c.coordinate().col_num() - (-d) as u32;
                        c.adjustment_remove_coordinate(at, (-d) as u32, 0, 0);
                    }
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
        self.kept_relationships.rewrite_xml(&mut rw);
        self.kept_relationships.shift_elements(edit);
        self.shift_ignored_errors(edit);
    }

    /// Makes a copy of the sheet `old` (already given its own name) one of
    /// its own, as Excel does: its charts, sparklines and form controls
    /// refer to the copy (formulas keep the sheets they name, and pivot
    /// tables their source), it is not selected, has no code name, and its
    /// threaded comments get ids of their own.
    pub(crate) fn make_copy_of(&mut self, old: &str) {
        struct NotSources<'a>(&'a crate::helper::sheet_rename::SheetRename);
        impl crate::helper::rewrite::XmlRewrite for NotSources<'_> {
            fn formula(&mut self, formula: &str) -> Option<String> {
                self.0.formula(formula)
            }
        }
        let rename = crate::helper::sheet_rename::SheetRename::new(old, &self.title);
        let mut rw = NotSources(&rename);
        self.worksheet_drawing.rewrite_xml(&mut rw);
        self.kept_relationships.rewrite_xml(&mut rw);
        self.sheet_controls.rewrite_parts(&mut rw);
        for control in &mut self.vml_controls {
            control.rewrite_formulas(&mut |f| rename.formula(f));
        }
        self.sheet_controls.rewrite_formulas(&mut |f| rename.formula(f));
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
        self.kept_relationships.pivot_locations()
    }

    /// The names of the sheet (local or not).
    pub(crate) fn defined_names_crate_mut(&mut self) -> &mut Vec<DefinedName> {
        &mut self.defined_names
    }

    /// Renames a sheet (this one or another) in what the sheet has that
    /// refers to it: the formulas of the cells, names, data validations,
    /// conditional formats, tables and pivot tables, and the charts and the
    /// parts kept as they were read (sparklines, form controls...). As in
    /// Excel, hyperlinks are left as they are.
    pub(crate) fn rename_sheet_references(&mut self, rename: &crate::helper::sheet_rename::SheetRename) {
        for cell in self.cells.collection_mut() {
            if let Some(formula) = cell.cell_value_mut().formula.as_deref_mut() {
                formula.rename_sheet(rename);
            }
        }
        for defined_name in &mut self.defined_names {
            defined_name.rename_sheet(rename, false);
        }
        if let Some(v) = &mut self.data_validations {
            for dv in v.data_validation_list_mut() {
                dv.rename_sheet(rename);
            }
        }
        if let Some(v) = &mut self.data_validations_2010 {
            for dv in v.data_validation_list_mut() {
                dv.rename_sheet(rename);
            }
        }
        for cf in self
            .conditional_formatting_collection
            .iter_mut()
            .chain(self.conditional_formatting_2010_collection.iter_mut())
        {
            cf.rename_sheet(rename);
        }
        for table in &mut self.tables {
            for column in table.columns_mut() {
                column.rename_sheet(rename);
            }
        }
        for pivot in &mut self.pivot_tables {
            if let Some(source) = pivot.pivot_cache_definition_mut().cache_source_mut().worksheet_source_mut() {
                if rename.matches(source.address().sheet_name()) {
                    source.address_mut().set_sheet_name(rename.new_name());
                }
            }
        }
        self.worksheet_drawing.rename_sheet(rename);
        self.kept_relationships.rename_sheet(rename);
        for control in &mut self.vml_controls {
            control.rewrite_formulas(&mut |f| rename.formula(f));
        }
        self.sheet_controls.rewrite_formulas(&mut |f| rename.formula(f));
    }

    /// The relationships to parts the model has nothing for, kept with those
    /// parts and the elements that refer to them.
    #[inline]
    pub(crate) fn kept_relationships(&self) -> &crate::structs::KeptRelationships {
        &self.kept_relationships
    }

    #[inline]
    pub(crate) fn kept_relationships_mut(&mut self) -> &mut crate::structs::KeptRelationships {
        &mut self.kept_relationships
    }


    #[inline]
    pub(crate) fn raw_data_of_worksheet(&self) -> &RawWorksheet {
        self.raw_data_of_worksheet
            .as_ref()
            .expect("Not found at raw data of worksheet.")
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use raw_data_of_worksheet()")]
    pub(crate) fn get_raw_data_of_worksheet(&self) -> &RawWorksheet {
        self.raw_data_of_worksheet()
    }

    #[inline]
    pub(crate) fn set_raw_data_of_worksheet(&mut self, value: RawWorksheet) -> &mut Self {
        self.raw_data_of_worksheet = Some(value);
        self
    }

    #[inline]
    pub(crate) fn take_raw_data_of_worksheet(&mut self) -> RawWorksheet {
        self.raw_data_of_worksheet
            .take()
            .expect("Not found at raw data of worksheet.")
    }

    #[inline]
    pub(crate) fn remove_raw_data_of_worksheet(&mut self) -> &mut Self {
        self.raw_data_of_worksheet = None;
        self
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
    pub fn vml_controls(&self) -> &[crate::structs::vml::KeptVmlShape] {
        &self.vml_controls
    }

    /// The controls of the VML drawing, to take some away (with their
    /// other parts, which are the caller's to take away as well).
    pub fn vml_controls_mut(&mut self) -> &mut Vec<crate::structs::vml::KeptVmlShape> {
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
        self.kept_relationships.refers_to(id) || self.sheet_controls.refers_to(id)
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
        if (num_traits::cast::<_, i32>(col_start).unwrap() + column) < 1
            || (num_traits::cast::<_, i32>(row_start).unwrap() + row) < 1
            || (num_traits::cast::<_, i32>(col_end).unwrap() + column) > 16384
            || (num_traits::cast::<_, i32>(row_end).unwrap() + row) > 1_048_576
        {
            panic!("Out of Range.");
        }

        // Iterate row by row, collecting cell information (do I copy)
        let mut copy_cells: Vec<Cell> = self
            .cells
            .iter_all_cells_by_range_sorted_by_row(range)
            .flatten()
            .cloned()
            .collect();

        // Delete cell information as iterating through in move mode
        if is_move {
            for (col_num, row_num) in &get_coordinate_list(range) {
                self.cells.remove(*col_num, *row_num);
                self.cells.remove(
                    *col_num + num_traits::cast::<_, u32>(column).unwrap(),
                    *row_num + num_traits::cast::<_, u32>(row).unwrap(),
                );
            }
        }

        // repaste by setting cell values
        for cell in &mut copy_cells {
            cell.coordinate_mut().offset_col_num(column);
            cell.coordinate_mut().offset_row_num(row);
            self.set_cell(cell.clone());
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
                    for cell in cells {
                        if !cell.is_visually_empty() {
                            return;
                        }
                        indexes.push((cell.coordinate().row_num(), cell.coordinate().col_num()));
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
            .row_dimensions_crate()
            .row_dimension(source_row_no)
            .map(Row::style)
            .cloned()
        {
            self.row_dimensions_crate_mut()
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
            .column_dimensions_crate()
            .column(source_col_no)
            .map(Column::style)
            .cloned()
        {
            self.column_dimensions_crate_mut()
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
        self.set_name(escape::unescape(&name_value).unwrap());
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
/// What of a sheet inserting and removing rows and columns moves, narrows or
/// takes away besides its cells and the sizes of its rows and columns: the
/// merged cells, the filter, the conditional formats, the data validations,
/// the tables, the page breaks, the notes, the drawings and the controls, the
/// pivot tables, the errors not flagged and the elements kept as read. Taken
/// with [`Worksheet::areas`] before such an edit and given back with
/// [`Worksheet::restore_areas`] after the opposite one, it undoes the edit
/// for them: removing rows narrows a range (or takes it away) that inserting
/// them again does not widen back.
#[derive(Clone, Debug, Default)]
pub struct SheetAreas {
    merge_cells:           MergeCells,
    auto_filter:           Option<AutoFilter>,
    conditional_formats:   Vec<ConditionalFormatting>,
    conditional_formats_2010: Vec<ConditionalFormatting>,
    data_validations:      Option<DataValidations>,
    data_validations_2010: Option<DataValidations2010>,
    tables:                Vec<Table>,
    row_breaks:            RowBreaks,
    column_breaks:         ColumnBreaks,
    comments:              Vec<Comment>,
    threaded_comments:     Vec<ThreadedComment>,
    worksheet_drawing:     WorksheetDrawing,
    vml_controls:          Vec<crate::structs::vml::KeptVmlShape>,
    sheet_controls:        crate::structs::SheetControls,
    pivot_tables:          Vec<PivotTable>,
    ignored_errors:        Vec<crate::structs::IgnoredError>,
    kept_relationships:    crate::structs::KeptRelationships,
}

impl SheetAreas {
    /// The conditional formats as they were.
    #[must_use]
    pub fn conditional_formats(&self) -> &[ConditionalFormatting] {
        &self.conditional_formats
    }

    /// The data validations as they were.
    #[must_use]
    pub fn data_validations(&self) -> Option<&DataValidations> {
        self.data_validations.as_ref()
    }

    /// The tables as they were.
    #[must_use]
    pub fn tables(&self) -> &[Table] {
        &self.tables
    }
}

impl Worksheet {
    /// What inserting and removing rows and columns changes of the sheet
    /// besides its cells and the sizes of its rows and columns (see
    /// [`SheetAreas`]), to give back with [`Self::restore_areas`].
    #[must_use]
    pub fn areas(&self) -> SheetAreas {
        SheetAreas {
            merge_cells:           self.merge_cells.clone(),
            auto_filter:           self.auto_filter.clone(),
            conditional_formats:   self.conditional_formatting_collection.clone(),
            conditional_formats_2010: self.conditional_formatting_2010_collection.clone(),
            data_validations:      self.data_validations.clone(),
            data_validations_2010: self.data_validations_2010.clone(),
            tables:                self.tables.clone(),
            row_breaks:            self.row_breaks.clone(),
            column_breaks:         self.column_breaks.clone(),
            comments:              self.comments.clone(),
            threaded_comments:     self.threaded_comments.clone(),
            worksheet_drawing:     self.worksheet_drawing.clone(),
            vml_controls:          self.vml_controls.clone(),
            sheet_controls:        self.sheet_controls.clone(),
            pivot_tables:          self.pivot_tables.clone(),
            ignored_errors:        self.ignored_errors.clone(),
            kept_relationships:    self.kept_relationships.clone(),
        }
    }

    /// Gives the sheet back what [`Self::areas`] took of it (an insertion or
    /// a removal of rows or columns undone: after the opposite edit, which
    /// puts the cells back where they were). Returns what it had, to make
    /// the edit again with.
    pub fn restore_areas(&mut self, areas: SheetAreas) -> SheetAreas {
        let now = self.areas();
        self.merge_cells = areas.merge_cells;
        self.auto_filter = areas.auto_filter;
        self.conditional_formatting_collection = areas.conditional_formats;
        self.conditional_formatting_2010_collection = areas.conditional_formats_2010;
        self.data_validations = areas.data_validations;
        self.data_validations_2010 = areas.data_validations_2010;
        self.tables = areas.tables;
        self.row_breaks = areas.row_breaks;
        self.column_breaks = areas.column_breaks;
        self.comments = areas.comments;
        self.threaded_comments = areas.threaded_comments;
        self.worksheet_drawing = areas.worksheet_drawing;
        self.vml_controls = areas.vml_controls;
        self.sheet_controls = areas.sheet_controls;
        self.pivot_tables = areas.pivot_tables;
        self.ignored_errors = areas.ignored_errors;
        self.kept_relationships = areas.kept_relationships;
        now
    }
}

impl AdjustmentCoordinate for Worksheet {
    fn adjustment_insert_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        if offset_col_num != 0 {
            // column dimensions
            self.columns
                .adjustment_insert_value(root_col_num, offset_col_num);
        }
        if offset_row_num != 0 {
            // row dimensions
            self.row_dimensions_crate_mut()
                .adjustment_insert_value(root_row_num, offset_row_num);
        }
        if offset_col_num == 0 && offset_row_num == 0 {
            return;
        }

        // the elements kept as read
        self.shift_kept_elements(root_col_num, offset_col_num, root_row_num, offset_row_num, true);

        // defined_names
        for defined_name in &mut self.defined_names {
            defined_name.adjustment_insert_coordinate_with_sheet(
                &self.title,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // cell
        self.cells.adjustment_insert_coordinate(
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );

        // worksheet_drawing
        self.worksheet_drawing.adjustment_insert_coordinate(
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );

        // comments
        for comment in &mut self.comments {
            comment.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        for comment in &mut self.threaded_comments {
            comment.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // conditional styles
        for conditional_styles in self
            .conditional_formatting_collection
            .iter_mut()
            .chain(self.conditional_formatting_2010_collection.iter_mut())
        {
            conditional_styles.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // merge cells
        for merge_cell in self.merge_cells_mut() {
            merge_cell.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // auto filter
        if let Some(v) = self.auto_filter_mut() {
            v.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }

    fn adjustment_remove_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        if offset_col_num != 0 {
            // column dimensions
            self.columns
                .adjustment_remove_value(root_col_num, offset_col_num);
        }
        if offset_row_num != 0 {
            // row dimensions
            self.rows
                .adjustment_remove_value(root_row_num, offset_row_num);
        }
        if offset_col_num == 0 && offset_row_num == 0 {
            return;
        }

        // the elements kept as read
        self.shift_kept_elements(root_col_num, offset_col_num, root_row_num, offset_row_num, false);

        // defined_names
        let title = &self.title;
        self.defined_names.retain(|defined_name| {
            !defined_name.is_remove_coordinate_with_sheet(
                title,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            )
        });

        for defined_name in &mut self.defined_names {
            defined_name.adjustment_remove_coordinate_with_sheet(
                &self.title,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // cell
        self.cells.adjustment_remove_coordinate(
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );

        // worksheet_drawing
        self.worksheet_drawing_mut().adjustment_remove_coordinate(
            root_col_num,
            offset_col_num,
            root_row_num,
            offset_row_num,
        );

        // comments
        self.comments.retain(|x| {
            !(x.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num))
        });
        for comment in &mut self.comments {
            comment.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        self.threaded_comments.retain(|x| {
            !(x.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num))
        });
        for comment in &mut self.threaded_comments {
            comment.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // conditional styles
        self.conditional_formatting_collection.retain(|x| {
            !x.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num)
        });
        self.conditional_formatting_2010_collection.retain(|x| {
            !x.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num)
        });
        for conditional_styles in self
            .conditional_formatting_collection
            .iter_mut()
            .chain(self.conditional_formatting_2010_collection.iter_mut())
        {
            conditional_styles.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // merge cells
        self.merge_cells_mut().retain(|x| {
            !(x.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num))
        });
        for merge_cell in self.merge_cells_mut() {
            merge_cell.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }

        // auto filter
        let is_remove = match self.auto_filter() {
            Some(v) => v.range().is_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            ),
            None => false,
        };
        if is_remove {
            self.remove_auto_filter();
        }
        if let Some(v) = self.auto_filter_mut() {
            v.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }
}
impl AdjustmentCoordinateWithSheet for Worksheet {
    fn adjustment_insert_coordinate_with_sheet(
        &mut self,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        if offset_col_num == 0 && offset_row_num == 0 {
            return;
        }

        // cell formula coordinate
        let title = self.title.clone();
        self.cells_crate_mut()
            .adjustment_insert_coordinate_with_2sheet(
                &title,
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );

        // worksheet_drawing
        self.worksheet_drawing
            .adjustment_insert_coordinate_with_sheet(
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
    }

    fn adjustment_remove_coordinate_with_sheet(
        &mut self,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        if offset_col_num == 0 && offset_row_num == 0 {
            return;
        }

        // cell formula coordinate
        let title = self.title.clone();
        self.cells_crate_mut()
            .adjustment_remove_coordinate_with_2sheet(
                &title,
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );

        // worksheet_drawing
        self.worksheet_drawing
            .adjustment_remove_coordinate_with_sheet(
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
    }
}
