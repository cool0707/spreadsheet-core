
use crate::{
    StringValue,
    XlsxError,
    helper::{
        address::split_address,
        coordinate::column_index_from_string,
    },
    structs::{
        CalculationProperties,
        CellMetadata,
        RichData,
        CellValue,
        DefinedName,
        Properties,
        Stylesheet,
        WorkbookProtection,
        WorkbookView,
        Worksheet,
        drawing::Theme,
    },
};

/// A Workbook Object.
/// The starting point of all struct.
#[derive(Clone, Default, Debug)]
pub struct Workbook {
    properties:            Properties,
    work_sheet_collection: Vec<Worksheet>,
    macros_code:           Option<Vec<u8>>,
    /// The digital signatures of the VBA project read (the relationships of
    /// `xl/vbaProject.bin`): (relationship type, part name, content).
    vba_signatures:        Vec<(String, crate::structs::KeptPart)>,
    jsa_macros_code:       Option<Vec<u8>>,
    code_name:             StringValue,
    theme:                 Theme,
    stylesheet:            Stylesheet,
    workbook_view:         WorkbookView,
    /// The type the workbook part was read with.
    content_type_read:     Option<Box<str>>,
    /// The type the JSA macros were read with.
    jsa_content_type:      Option<Box<str>>,
    /// The types the file read gives by extension (`Default`): (extension,
    /// type).
    extension_types:  Vec<(Box<str>, Box<str>)>,
    workbook_protection:   Option<Box<WorkbookProtection>>,
    defined_names:         Vec<DefinedName>,
    date1904:              bool,
    calculation_properties: CalculationProperties,
    cell_metadata:         CellMetadata,
    /// The calculation chain of the file read.
    calc_chain:            super::CalcChain,
    rich_data:             RichData,
    /// Read without the cells of its sheets (not to be written).
    cells_left_out:        bool,
    kept_content:    crate::structs::KeptContent,
    persons:               Vec<crate::structs::office2019::person::Person>,
    /// The attributes of `workbookPr` read that the model has nothing for
    /// (`showObjects`, `backupFile`, `defaultThemeVersion`...), written back
    /// as read.
    workbook_pr_attributes: Vec<(Box<str>, Box<str>)>,
    /// The parts the package refers to (`_rels/.rels`) that the model has
    /// nothing for, kept as read: the sensitivity label, the customized
    /// ribbon, add-ins of the task pane...
    package_kept: crate::structs::KeptContent,
    /// The version of the application that wrote the file (`fileVersion`).
    file_version:          Option<crate::structs::FileVersion>,
    /// The password to modify and read-only recommended (`fileSharing`).
    file_sharing:          Option<crate::structs::FileSharing>,
}

impl Workbook {
    /// Puts the parts `parts` holds in place, and leaves in it those they
    /// replaced ([`crate::command`]).
    pub(crate) fn swap_book_parts(&mut self, parts: &mut crate::command::BookParts) {
        use std::mem::swap;
        if let Some(n) = parts.names.as_mut() {
            swap(&mut self.defined_names, n);
        }
        if let Some(p) = parts.protection.as_mut() {
            swap(&mut self.workbook_protection, p);
        }
        if let Some(v) = parts.views.as_mut() {
            swap(&mut self.workbook_view, v);
        }
        if let Some(k) = parts.kept.as_mut() {
            swap(&mut self.kept_content, k);
        }
        if let Some(m) = parts.macros.as_deref_mut() {
            swap(&mut self.macros_code, &mut m.code);
            swap(&mut self.vba_signatures, &mut m.signatures);
            swap(&mut self.code_name, &mut m.code_name);
        }
        if let Some(p) = parts.persons.as_mut() {
            swap(&mut self.persons, p);
        }
    }

    /// The protection of the workbook as it holds it ([`crate::command`]).
    pub(crate) fn workbook_protection_boxed(&self) -> Option<&Box<WorkbookProtection>> {
        self.workbook_protection.as_ref()
    }

    /// The VBA project as it holds it ([`crate::command`]).
    pub(crate) fn macro_parts(&self) -> crate::command::MacroParts {
        crate::command::MacroParts {
            code:       self.macros_code.clone(),
            signatures: self.vba_signatures.clone(),
            code_name:  self.code_name.clone(),
        }
    }

    /// Puts the sheet `sheet` at `at` as it is ([`crate::command::Command::InsertSheet`]): the
    /// names local to the sheets from `at` on keep their sheets.
    pub(crate) fn insert_sheet_as_is(&mut self, at: usize, sheet: Worksheet) {
        for d in &mut self.defined_names {
            if d.has_local_sheet_id() && d.local_sheet_id() as usize >= at {
                d.set_local_sheet_id(d.local_sheet_id() + 1);
            }
        }
        self.work_sheet_collection.insert(at, sheet);
    }

    /// Takes the sheet at `at` out as it is ([`crate::command::Command::TakeSheet`]): its
    /// names go with it, those local to the sheets after it keep their sheets.
    pub(crate) fn take_sheet_as_is(&mut self, at: usize) -> Result<Worksheet, XlsxError> {
        if at >= self.work_sheet_collection.len() {
            return Err(XlsxError::NotFound());
        }
        self.defined_names.retain_mut(|d| {
            if !d.has_local_sheet_id() {
                return true;
            }
            let i = d.local_sheet_id() as usize;
            if i > at {
                d.set_local_sheet_id(d.local_sheet_id() - 1);
            }
            i != at
        });
        Ok(self.work_sheet_collection.remove(at))
    }
}

impl Workbook {
    // ************************
    // update Coordinate
    // ************************

    /// Gets the cell value by specifying an address.
    /// # Arguments
    /// * `address` - address. ex) "Sheet1!A1:C5"
    /// # Return value
    /// *`Vec<&CellValue>` - `CellValue` List.
    /// # Examples
    /// ```rust
    /// let mut book = umya_spreadsheet::new_file();
    /// let mut cell_value_List = book.cell_value_by_address("Sheet1!A1:C5");
    /// ```
    #[inline]
    #[must_use]
    pub fn cell_value_by_address(&self, address: &str) -> Vec<&CellValue> {
        let (sheet_name, range) = split_address(address);
        self.sheet_by_name(sheet_name)
            .unwrap()
            .cell_value_by_range(range)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use cell_value_by_address()")]
    pub fn get_cell_value_by_address(&self, address: &str) -> Vec<&CellValue> {
        self.cell_value_by_address(address)
    }

    /// Get Theme.
    #[inline]
    #[must_use]
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use theme()")]
    pub fn get_theme(&self) -> &Theme {
        self.theme()
    }

    /// Get Theme in mutable.
    #[inline]
    pub fn theme_mut(&mut self) -> &mut Theme {
        &mut self.theme
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use theme_mut()")]
    pub fn get_theme_mut(&mut self) -> &mut Theme {
        self.theme_mut()
    }

    /// Set Theme.
    /// # Arguments
    /// * `value` - Theme
    #[inline]
    pub fn set_theme(&mut self, value: Theme) -> &mut Self {
        self.theme = value;
        self
    }

    /// Get Properties.
    #[inline]
    #[must_use]
    pub fn properties(&self) -> &Properties {
        &self.properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use properties()")]
    pub fn get_properties(&self) -> &Properties {
        self.properties()
    }

    /// Get Properties in mutable.
    #[inline]
    pub fn properties_mut(&mut self) -> &mut Properties {
        &mut self.properties
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use properties_mut()")]
    pub fn get_properties_mut(&mut self) -> &mut Properties {
        self.properties_mut()
    }

    /// Set Properties.
    /// # Arguments
    /// * `value` - Properties
    #[inline]
    pub fn set_properties(&mut self, value: Properties) -> &mut Self {
        self.properties = value;
        self
    }

    /// Get Macros Code.
    /// # Return value
    /// * `Option<&Vec<u8>>` - Macros Code Raw Data.
    #[inline]
    #[must_use]
    pub fn macros_code(&self) -> Option<&[u8]> {
        self.macros_code.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use macros_code()")]
    pub fn get_macros_code(&self) -> Option<&[u8]> {
        self.macros_code()
    }

    /// Set Macros Code.
    /// # Arguments
    /// * `value` - Macros Code Raw Data.
    ///
    /// The signatures of the project read are taken off: they sign that one.
    #[inline]
    pub fn set_macros_code(&mut self, value: impl Into<Vec<u8>>) -> &mut Self {
        self.macros_code = Some(value.into());
        self.vba_signatures.clear();
        self
    }

    /// Remove Macros Code
    #[inline]
    pub fn remove_macros_code(&mut self) -> &mut Self {
        self.macros_code = None;
        self.vba_signatures.clear();
        self
    }

    /// Whether the VBA project is signed (its signatures as read are kept
    /// while it is not replaced).
    #[inline]
    #[must_use]
    pub fn has_vba_signature(&self) -> bool {
        !self.vba_signatures.is_empty()
    }

    /// The signatures of the VBA project: (relationship type, part).
    #[inline]
    pub(crate) fn vba_signatures(&self) -> &[(String, crate::structs::KeptPart)] {
        &self.vba_signatures
    }

    #[inline]
    pub(crate) fn set_vba_signatures(&mut self, value: Vec<(String, crate::structs::KeptPart)>) {
        self.vba_signatures = value;
    }

    /// Has Macros Code
    #[inline]
    #[must_use]
    pub fn has_macros(&self) -> bool {
        self.macros_code.is_some()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use has_macros()")]
    pub fn get_has_macros(&self) -> bool {
        self.has_macros()
    }

    /// Get Macros Code.
    /// # Return value
    /// * `Option<&Vec<u8>>` - Macros Code Raw Data.
    #[inline]
    #[must_use]
    pub fn jsa_macros_code(&self) -> Option<&[u8]> {
        self.jsa_macros_code.as_deref()
    }

    /// Get Macros Code.
    /// # Return value
    /// * `Option<&Vec<u8>>` - Macros Code Raw Data.
    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use jsa_macros_code()")]
    pub fn get_jsa_macros_code(&self) -> Option<&[u8]> {
        self.jsa_macros_code()
    }

    /// Set Macros Code.
    /// # Arguments
    /// * `value` - Macros Code Raw Data.
    #[inline]
    pub fn set_jsa_macros_code(&mut self, value: impl Into<Vec<u8>>) -> &mut Self {
        self.jsa_macros_code = Some(value.into());
        self
    }

    /// Remove Macros Code
    #[inline]
    pub fn remove_jsa_macros_code(&mut self) -> &mut Self {
        self.jsa_macros_code = None;
        self
    }

    /// Has Macros Code
    #[inline]
    #[must_use]
    pub fn has_jsa_macros(&self) -> bool {
        self.jsa_macros_code.is_some()
    }

    /// Has Macros Code
    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use has_jsa_macros()")]
    pub fn get_has_jsa_macros(&self) -> bool {
        self.has_jsa_macros()
    }

    /// Set codeName property of workbook
    ///
    /// May be useful when importing VBA/macros code from another workbook
    /// and only used when writing book with macros code
    ///
    /// Default one is `ThisWorkbook`.
    ///
    /// Excel often uses `Workbook________` (8 underscores).
    #[inline]
    pub fn set_code_name<S: Into<String>>(&mut self, codename: S) -> &mut Self {
        self.code_name.set_value(codename);
        self
    }

    /// Get codeName property of workbook
    ///
    /// Must to be the same in workbook with VBA/macros code from this workbook
    /// for that code in Workbook object to work out of the box without
    /// adjustments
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

    /// The sizes the default font ([`Workbook::default_font`]) gives the
    /// columns and rows: the width of its digits and the height of a row of
    /// it ([`FontMetrics::of`](crate::metrics::FontMetrics::of); Calibri 11
    /// without a font).
    #[must_use]
    pub fn font_metrics(&self) -> crate::metrics::FontMetrics {
        self.default_font().map_or(crate::metrics::FontMetrics::CALIBRI_11, |(name, size)| {
            crate::metrics::FontMetrics::of(&name, size)
        })
    }

    /// The font of the Normal style (the first font of the stylesheet): its
    /// name and size. Cells without a font of their own show it.
    #[inline]
    #[must_use]
    pub fn default_font(&self) -> Option<(String, f64)> {
        self.stylesheet.default_font()
    }

    /// Sets the font of the Normal style. It is written as the first font of
    /// the stylesheet when the workbook is saved, as a font of its own (not
    /// the theme's), for every cell that shows the Normal style's font.
    #[inline]
    pub fn set_default_font(&mut self, name: &str, size: f64) -> &mut Self {
        self.stylesheet.set_default_font(name, size);
        self
    }

    /// The format of the first cell format (`cellXfs`): what a cell without a
    /// format of its own shows (its `style()` is empty then), such as the
    /// alignment of the Normal style.
    #[inline]
    #[must_use]
    pub fn normal_style(&self) -> crate::structs::Style {
        self.stylesheet.style(0)
    }

    /// The table styles the workbook defines (`tableStyles` in
    /// `styles.xml`). Their elements refer to `differential_format`.
    #[inline]
    #[must_use]
    pub fn table_styles(&self) -> Vec<crate::structs::CustomTableStyle> {
        self.stylesheet.table_styles().2
    }

    /// The style a new table gets, when the workbook sets one
    /// (`defaultTableStyle`).
    #[inline]
    #[must_use]
    pub fn default_table_style(&self) -> Option<String> {
        self.stylesheet.table_styles().0
    }

    /// The style a new pivot table gets, when the workbook sets one
    /// (`defaultPivotStyle`).
    #[inline]
    #[must_use]
    pub fn default_pivot_style(&self) -> Option<String> {
        self.stylesheet.table_styles().1
    }

    /// The differential format (`dxf`) with this id, as a style: what table
    /// styles, conditional formats and tables lay over the cells.
    #[inline]
    #[must_use]
    pub fn differential_format(&self, id: u32) -> Option<crate::structs::Style> {
        self.stylesheet.differential_formats().find_style(id as usize)
    }

    /// Adds the differential format (`dxf`) `style` (what a filter by a
    /// color filters by, what a conditional format lays over cells) and
    /// returns its id: that of the same format, when there is one.
    #[inline]
    pub fn add_differential_format(&mut self, style: &crate::structs::Style) -> u32 {
        self.stylesheet.differential_formats_mut().set_style(style)
    }

    /// The cell style ハイパーリンク (Excel's built-in Hyperlink style, number 8),
    /// added as Excel adds it when the workbook has none: the standard font
    /// underlined in the theme's color of links, the standard style's
    /// alignment. Returns its number among the styles' formats (`xfId`, what
    /// `Style::set_format_id` takes).
    pub fn hyperlink_style(&mut self) -> u32 {
        self.stylesheet.hyperlink_style()
    }

    /// (This method is crate only.)
    /// Get Stylesheet.
    #[inline]
    pub(crate) fn stylesheet(&self) -> &Stylesheet {
        &self.stylesheet
    }

    /// (This method is crate only.)
    /// Set Stylesheet.
    /// # Arguments
    /// * `value` - Stylesheet
    #[inline]
    pub(crate) fn set_stylesheet(&mut self, value: Stylesheet) -> &mut Self {
        self.stylesheet = value;
        self
    }

    /// (This method is crate only.)
    /// Set Default Value Stylesheet.
    #[inline]
    pub(crate) fn set_stylesheet_default_value(&mut self) -> &mut Self {
        self.stylesheet.set_defalut_value();
        self
    }

    /// A name for a new picture of the extension `ext` (`png`) in
    /// `xl/media/` that no picture of the workbook has: `image1.png`, or the
    /// next number free.
    #[must_use]
    pub fn free_media_name(&self, ext: &str) -> String {
        let mut taken = std::collections::HashSet::new();
        for ws in &self.work_sheet_collection {
            for m in ws.media_object_collection() {
                taken.insert(m.image_name().to_lowercase());
            }
            let mut add = |path: &str| {
                if let Some(name) = path.strip_prefix("xl/media/") {
                    taken.insert(name.to_lowercase());
                }
            };
            ws.worksheet_drawing().each_kept_path(&mut add);
            ws.kept_content().each_path(&mut add);
        }
        (1..=u32::MAX)
            .map(|n| format!("image{n}.{ext}"))
            .find(|n| !taken.contains(&n.to_lowercase()))
            .unwrap_or_default()
    }

    /// Get Work Sheet List.
    #[must_use]
    pub fn sheet_collection(&self) -> &[Worksheet] {
        &self.work_sheet_collection
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sheet_collection()")]
    pub fn get_sheet_collection(&self) -> &[Worksheet] {
        self.sheet_collection()
    }

    /// Get Work Sheet List in mutable.
    #[inline]
    pub fn sheet_collection_mut(&mut self) -> &mut [Worksheet] {
        &mut self.work_sheet_collection
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sheet_collection_mut()")]
    pub fn get_sheet_collection_mut(&mut self) -> &mut [Worksheet] {
        self.sheet_collection_mut()
    }

    /// Get Work Sheet Count.
    /// # Return value
    /// * `usize` - Work Sheet Count.
    #[inline]
    #[must_use]
    pub fn sheet_count(&self) -> usize {
        self.work_sheet_collection.len()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use sheet_count()")]
    pub fn get_sheet_count(&self) -> usize {
        self.sheet_count()
    }

    #[inline]
    pub(crate) fn find_sheet_index_by_name(&self, sheet_name: &str) -> Result<usize, XlsxError> {
        self.work_sheet_collection
            .iter()
            .position(|sheet| sheet.name() == sheet_name)
            .ok_or(XlsxError::NotFound())
    }

    /// Get Work Sheet.
    /// # Arguments
    /// * `index` - sheet index
    /// # Return value
    /// * `Result<&Worksheet, XlsxError>`.
    #[inline]
    pub fn sheet(&self, index: usize) -> Result<&Worksheet, XlsxError> {
        match self.work_sheet_collection.get(index) {
            Some(v) => Ok(v),
            None => Err(XlsxError::NotFound()),
        }
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sheet()")]
    pub fn get_sheet(&self, index: &usize) -> Result<&Worksheet, XlsxError> {
        self.sheet(*index)
    }

    /// Get Work Sheet.
    /// # Arguments
    /// * `sheet_name` - sheet name
    /// # Return value
    /// * `Result<&Worksheet, XlsxError>`.
    #[inline]
    pub fn sheet_by_name(&self, sheet_name: &str) -> Result<&Worksheet, XlsxError> {
        self.find_sheet_index_by_name(sheet_name)
            .and_then(|index| self.sheet(index))
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sheet_by_name()")]
    pub fn get_sheet_by_name(&self, sheet_name: &str) -> Result<&Worksheet, XlsxError> {
        self.sheet_by_name(sheet_name)
    }

    /// Get Work Sheet in mutable.
    /// # Arguments
    /// * `index` - sheet index
    /// # Return value
    /// * `Result<&mut Worksheet, XlsxError>`.
    pub fn sheet_mut(&mut self, index: usize) -> Result<&mut Worksheet, XlsxError> {
        self.work_sheet_collection
            .get_mut(index)
            .ok_or(XlsxError::NotFound())
    }

    #[deprecated(since = "3.0.0", note = "Use sheet_mut()")]
    pub fn get_sheet_mut(&mut self, index: &usize) -> Result<&mut Worksheet, XlsxError> {
        self.sheet_mut(*index)
    }

    /// Get Work Sheet in mutable.
    /// # Arguments
    /// * `sheet_name` - sheet name
    /// # Return value
    /// * `Result<&mut Worksheet, XlsxError>`.
    #[inline]
    pub fn sheet_by_name_mut(&mut self, sheet_name: &str) -> Result<&mut Worksheet, XlsxError> {
        self.find_sheet_index_by_name(sheet_name)
            .and_then(move |index| self.sheet_mut(index))
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use sheet_by_name_mut()")]
    pub fn get_sheet_by_name_mut(&mut self, sheet_name: &str) -> Result<&mut Worksheet, XlsxError> {
        self.sheet_by_name_mut(sheet_name)
    }

    #[inline]
    pub fn set_active_sheet(&mut self, index: u32) -> &mut Self {
        self.workbook_view_mut().set_active_tab(index);
        self
    }

    /// Get Active Work Sheet.
    /// # Return value
    /// * `&Worksheet` - Work sheet.
    #[inline]
    #[must_use]
    pub fn active_sheet(&self) -> &Worksheet {
        let index = self.workbook_view().active_tab();
        self.sheet(index as usize).unwrap()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use active_sheet()")]
    pub fn get_active_sheet(&self) -> &Worksheet {
        self.active_sheet()
    }

    /// Get Active Work Sheet in mutable.
    /// # Return value
    /// * `&mut Worksheet` - Work sheet.
    #[inline]
    pub fn active_sheet_mut(&mut self) -> &mut Worksheet {
        let index = self.workbook_view().active_tab();
        self.sheet_mut(index as usize).unwrap()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use active_sheet_mut()")]
    pub fn get_active_sheet_mut(&mut self) -> &mut Worksheet {
        self.active_sheet_mut()
    }

    /// Add Work Sheet.
    /// # Arguments
    /// * `value` - Work Sheet
    /// # Return value
    /// * `Result<&mut Worksheet, XlsxError>` - OK:added work sheet. Err:Error.
    #[inline]
    pub fn add_sheet(&mut self, value: Worksheet) -> Result<&mut Worksheet, XlsxError> {
        let title = value.name();
        Workbook::check_sheet_name(self, title)?;
        self.work_sheet_collection.push(value);
        Ok(self.work_sheet_collection.last_mut().unwrap())
    }

    /// Removes a sheet as Excel does: what referred to it refers to nothing
    /// (`#REF!`; a span of sheets that loses an end narrows), the names
    /// local to it go with it, and those local to the sheets after it keep
    /// their sheets.
    /// # Errors
    /// `NotFound` when there is no sheet at `index`.
    pub fn remove_sheet(&mut self, index: usize) -> Result<(), XlsxError> {
        if self.work_sheet_collection.len() <= index {
            return Err(XlsxError::NotFound());
        }
        let order: Vec<String> = self.work_sheet_collection.iter().map(|s| s.name().to_string()).collect();
        let removed = self.work_sheet_collection.remove(index);
        self.defined_names.retain_mut(|d| {
            if !d.has_local_sheet_id() {
                return true;
            }
            let at = d.local_sheet_id() as usize;
            if at > index {
                d.set_local_sheet_id(d.local_sheet_id() - 1);
            }
            at != index
        });
        self.rewrite_formulas(&mut crate::helper::formula::sheet_removed(removed.name(), &order));
        Ok(())
    }

    /// Remove Work Sheet.
    /// # Arguments
    /// * `sheet_name` - sheet name
    /// # Return value
    /// * `Result<(), XlsxError>` - OK:removed worksheet. Err:Error.
    pub fn remove_sheet_by_name(&mut self, sheet_name: &str) -> Result<(), XlsxError> {
        let index = self
            .work_sheet_collection
            .iter()
            .position(|x| x.name() == sheet_name)
            .ok_or(XlsxError::NotFound())?;
        self.remove_sheet(index)
    }

    /// Add New Work Sheet.
    /// # Arguments
    /// * `sheet_title` - sheet title
    /// # Return value
    /// * `Result<&mut Worksheet, XlsxError>` - OK:added work sheet. Err:Error.
    #[inline]
    pub fn new_sheet<S: Into<String>>(
        &mut self,
        sheet_title: S,
    ) -> Result<&mut Worksheet, XlsxError> {
        let v = sheet_title.into();
        Workbook::check_sheet_name(self, &v)?;
        let sheet_id = (self.work_sheet_collection.len() + 1).to_string();
        Ok(Workbook::add_sheet_as_read(self, sheet_id, v.clone()))
    }

    /// (This method is crate only.)
    /// Add New Work Sheet.
    /// # Arguments
    /// * `index` - sheet index
    /// * `sheet_title` - sheet title
    /// # Return value
    /// * `&mut Worksheet` - added work sheet.
    pub(crate) fn add_sheet_as_read<S: Into<String>>(
        &mut self,
        sheet_id: S,
        sheet_title: S,
    ) -> &mut Worksheet {
        let mut worksheet = Worksheet::default();
        worksheet.set_sheet_id(sheet_id);
        worksheet.set_name(sheet_title.into());
        worksheet.sheet_format_properties_mut().set_defalut_value();
        self.work_sheet_collection.push(worksheet);
        self.work_sheet_collection.last_mut().unwrap()
    }

    /// Rewrites every formula of the workbook: of the cells, the names, the
    /// data validations, the conditional formats, the tables, the charts and
    /// the parts kept as they were read (sparklines, form controls, external
    /// links aside). `f` gets the sheet the references without a sheet name
    /// refer to (`None` for the names of the workbook and what is kept with
    /// it) and the formula as a tree, and returns the new formula or `None`
    /// to leave it as it is ([`crate::helper::formula::FormulaFn`]). The
    /// formulas that do not parse are left as they are.
    pub fn rewrite_formulas(&mut self, f: &mut crate::helper::formula::FormulaFn<'_>) {
        let mut f = crate::helper::formula::Rewriter::new(f);
        let names: Vec<String> = self.work_sheet_collection.iter().map(|s| s.name().to_string()).collect();
        for defined_name in &mut self.defined_names {
            let host = if defined_name.has_local_sheet_id() {
                names.get(defined_name.local_sheet_id() as usize).map(String::as_str)
            } else {
                None
            };
            defined_name.rewrite_formulas(host, &mut f);
        }
        self.kept_content.rewrite_xml(&mut crate::helper::rewrite::FormulaXml { host: None, f: &mut f });
        for sheet in &mut self.work_sheet_collection {
            sheet.rewrite_formulas_with(&mut f);
        }
    }

    /// Inserts or removes rows or columns of a sheet as Excel does. What is
    /// on the sheet moves (cells, sizes, merged cells, filters, the ranges of
    /// data validations, conditional formats, tables, sparklines and pivot
    /// tables, page breaks, comments, drawings), and the references to its
    /// cells in every formula of the workbook follow (those to the cells
    /// removed become `#REF!`). The sources of pivot caches on the sheet
    /// move too.
    /// # Errors
    /// `NotFound` when there is no such sheet.
    pub fn edit_lines(&mut self, sheet_name: &str, edit: &crate::helper::rewrite::LineEdit) -> Result<(), XlsxError> {
        let index = self
            .work_sheet_collection
            .iter()
            .position(|s| s.name() == sheet_name)
            .ok_or(XlsxError::NotFound())?;
        let title = self.work_sheet_collection[index].name().to_string();
        self.rewrite_formulas(&mut crate::helper::formula::lines_edited(&title, edit));
        let mut others = crate::helper::rewrite::AreaXml { sheet: &title, edit, own: false };
        self.kept_content.rewrite_xml(&mut others);
        for (i, sheet) in self.work_sheet_collection.iter_mut().enumerate() {
            if i != index {
                sheet.kept_content_mut().rewrite_xml(&mut others);
            }
        }
        self.work_sheet_collection[index].shift_lines(edit);
        Ok(())
    }

    /// Copies a sheet as Excel does, giving the copy the name `sheet_name`
    /// and the place `position` (0 = first). The copy has the names local
    /// to the original (and, local to it, those of the workbook that refer
    /// to the original), referring to it; so do its charts, sparklines and
    /// form controls, while its formulas keep the sheets they name. Its
    /// tables get names of their own (the name and `_2`, `_3`...), in the
    /// order of the original's, and its formulas refer to them.
    /// # Errors
    /// `NotFound` when there is no sheet at `index`, or an error when the
    /// name can not be a sheet's.
    pub fn copy_sheet(&mut self, index: usize, sheet_name: &str, position: usize) -> Result<&mut Worksheet, XlsxError> {
        use crate::helper::formula;
        Workbook::check_sheet_name(self, sheet_name)?;
        let source = self.work_sheet_collection.get(index).ok_or(XlsxError::NotFound())?;
        let old = source.name().to_string();
        let mut copy = source.clone();
        copy.set_name(sheet_name);
        copy.make_copy_of(&old);
        let position = position.min(self.work_sheet_collection.len());
        // The names local to sheets refer to them by place.
        let place = u32::try_from(position).unwrap_or(u32::MAX);
        let mut copies = Vec::new();
        for d in &mut self.defined_names {
            let of_source = d.has_local_sheet_id() && d.local_sheet_id() as usize == index;
            let refers = !d.has_local_sheet_id()
                && formula::parse_name(d.text()).is_some_and(|e| formula::names_sheet(&e, &old));
            if of_source || refers {
                let mut c = d.clone();
                let mut renamed = formula::sheet_renamed(&old, sheet_name);
                c.rewrite_formulas(Some(sheet_name), &mut formula::Rewriter::new(&mut renamed));
                c.set_local_sheet_id(place);
                copies.push(c);
            }
            if d.has_local_sheet_id() && d.local_sheet_id() as usize >= position {
                d.set_local_sheet_id(d.local_sheet_id() + 1);
            }
        }
        self.defined_names.extend(copies);
        // Tables have names of their own in the workbook.
        let mut taken: Vec<String> = self
            .work_sheet_collection
            .iter()
            .flat_map(|s| s.tables().iter().flat_map(|t| [t.name().to_lowercase(), t.display_name().to_lowercase()]))
            .collect();
        let mut renamed = Vec::new();
        for table in copy.tables_mut() {
            let base = if table.display_name().is_empty() { table.name().to_string() } else { table.display_name().to_string() };
            let mut n = 2;
            let name = loop {
                let name = format!("{base}_{n}");
                if !taken.contains(&name.to_lowercase()) {
                    break name;
                }
                n += 1;
            };
            taken.push(name.to_lowercase());
            renamed.push((base, name.clone()));
            table.set_name(&name);
            table.set_display_name(&name);
        }
        if !renamed.is_empty() {
            copy.rewrite_formulas(&mut formula::tables_renamed(&renamed));
        }
        let active = self.workbook_view.active_tab() as usize;
        if active >= position && active < self.work_sheet_collection.len() {
            self.workbook_view.set_active_tab(u32::try_from(active + 1).unwrap_or(u32::MAX));
        }
        self.work_sheet_collection.insert(position, copy);
        Ok(&mut self.work_sheet_collection[position])
    }

    /// Renames a sheet, and with it what refers to it, as Excel does: the
    /// formulas of the cells, names, data validations, conditional formats
    /// and tables, the charts, the parts kept as they were read (sparklines,
    /// form controls...) and the sources of pivot caches. Hyperlinks are
    /// left as they are.
    /// # Errors
    /// `NameDuplicate` when another sheet has the name, `NotFound` when
    /// there is no sheet at `index`.
    pub fn set_sheet_name<S: Into<String>>(&mut self, index: usize, sheet_name: S) -> Result<(), XlsxError> {
        let new = sheet_name.into();
        Workbook::check_sheet_name(self, &new)?;
        if index >= self.work_sheet_collection.len() {
            return Err(XlsxError::NotFound());
        }
        let old = self.work_sheet_collection[index].name().to_string();
        self.work_sheet_collection[index].set_name(new.as_str());
        self.rewrite_formulas(&mut crate::helper::formula::sheet_renamed(&old, &new));
        let mut sources = crate::helper::rewrite::SourceSheetXml { old: &old, new: &new };
        self.kept_content.rewrite_xml(&mut sources);
        for sheet in &mut self.work_sheet_collection {
            sheet.kept_content_mut().rewrite_xml(&mut sources);
        }
        Ok(())
    }

    /// (This method is crate only.)
    /// Check for duplicate sheet name.
    pub(crate) fn check_sheet_name(&self, value: &str) -> Result<(), XlsxError> {
        if self
            .work_sheet_collection
            .iter()
            .any(|work_sheet| value == work_sheet.name())
        {
            Err(XlsxError::NameDuplicate())
        } else {
            Ok(())
        }
    }

    /// Get Workbook View.
    #[inline]
    #[must_use]
    pub fn workbook_view(&self) -> &WorkbookView {
        &self.workbook_view
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use workbook_view()")]
    pub fn get_workbook_view(&self) -> &WorkbookView {
        self.workbook_view()
    }

    /// Get Workbook View in mutable.
    #[inline]
    pub fn workbook_view_mut(&mut self) -> &mut WorkbookView {
        &mut self.workbook_view
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use workbook_view_mut()")]
    pub fn get_workbook_view_mut(&mut self) -> &mut WorkbookView {
        self.workbook_view_mut()
    }

    /// Set Workbook View.
    /// # Arguments
    /// * `value` - `WorkbookView`
    #[inline]
    pub fn set_workbook_view(&mut self, value: WorkbookView) -> &mut Self {
        self.workbook_view = value;
        self
    }

    #[inline]
    pub(crate) fn has_defined_names(&self) -> bool {
        !self.defined_names.is_empty()
    }

    /// The type the workbook part was read with.
    #[inline]
    pub(crate) fn content_type_read(&self) -> Option<&str> {
        self.content_type_read.as_deref()
    }

    /// The type the file read gives the JSA macros by their name (none:
    /// that of their extension).
    #[inline]
    pub(crate) fn jsa_content_type(&self) -> Option<&str> {
        self.jsa_content_type.as_deref()
    }

    /// The types the file read gives the workbook part and the JSA macros.
    pub(crate) fn set_types_read(&mut self, workbook: Option<String>, jsa: Option<String>) {
        self.content_type_read = workbook.map(String::into_boxed_str);
        self.jsa_content_type = jsa.map(String::into_boxed_str);
    }

    #[inline]
    pub(crate) fn extension_types(&self) -> &[(Box<str>, Box<str>)] {
        &self.extension_types
    }

    #[inline]
    pub(crate) fn set_extension_types(&mut self, value: Vec<(String, String)>) {
        self.extension_types = value
            .into_iter()
            .map(|(a, b)| (a.into_boxed_str(), b.into_boxed_str()))
            .collect();
    }

    #[inline]
    #[must_use]
    pub fn workbook_protection(&self) -> Option<&WorkbookProtection> {
        self.workbook_protection.as_deref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use workbook_protection()")]
    pub fn get_workbook_protection(&self) -> Option<&WorkbookProtection> {
        self.workbook_protection()
    }

    #[inline]
    pub fn workbook_protection_mut(&mut self) -> &mut WorkbookProtection {
        self.workbook_protection
            .get_or_insert(Box::new(WorkbookProtection::default()))
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use workbook_protection_mut()")]
    pub fn get_workbook_protection_mut(&mut self) -> &mut WorkbookProtection {
        self.workbook_protection_mut()
    }

    #[inline]
    pub fn set_workbook_protection(&mut self, value: WorkbookProtection) -> &mut Self {
        self.workbook_protection = Some(Box::new(value));
        self
    }

    #[inline]
    pub fn remove_workbook_protection(&mut self) -> &mut Self {
        self.workbook_protection = None;
        self
    }

    /// Whether the workbook uses the 1904 date system (`workbookPr/@date1904`).
    ///
    /// In the 1904 system, serial 0 is 1904-01-01 and serial 1 is 1904-01-02;
    /// in the default 1900 system, serial 1 is 1900-01-01. From 1900-03-01 on
    /// (past Excel's fictitious 1900-02-29), the same serial is a date 1,462
    /// days later in the 1904 system than in the 1900 system.
    #[inline]
    #[must_use]
    pub fn date1904(&self) -> bool {
        self.date1904
    }

    /// An attribute of `workbookPr` read that the model has no setting for
    /// (`showObjects`, `backupFile`...), as read.
    #[must_use]
    pub fn workbook_pr_attribute(&self, name: &str) -> Option<&str> {
        self.workbook_pr_attributes.iter().find(|(k, _)| &**k == name).map(|(_, v)| &**v)
    }

    /// Sets (`Some`) or removes (`None`) an attribute of `workbookPr` the
    /// model has no setting for (`showObjects="placeholders"`...).
    pub fn set_workbook_pr_attribute(&mut self, name: &str, value: Option<&str>) -> &mut Self {
        self.workbook_pr_attributes.retain(|(k, _)| &**k != name);
        if let Some(value) = value {
            self.workbook_pr_attributes.push((name.into(), value.into()));
        }
        self
    }

    /// The version of the application that wrote the file (`fileVersion`);
    /// None for a new workbook, which is written with Excel's
    /// ([`crate::structs::FileVersion::excel`]).
    #[must_use]
    pub fn file_version(&self) -> Option<&crate::structs::FileVersion> {
        self.file_version.as_ref()
    }

    pub fn set_file_version(&mut self, value: Option<crate::structs::FileVersion>) -> &mut Self {
        self.file_version = value;
        self
    }

    /// The password to modify the file and whether Excel recommends opening
    /// it read-only (`fileSharing`: "General Options" of "Save As").
    #[must_use]
    pub fn file_sharing(&self) -> Option<&crate::structs::FileSharing> {
        self.file_sharing.as_ref()
    }

    /// The sharing of the file, made when there is none.
    pub fn file_sharing_mut(&mut self) -> &mut crate::structs::FileSharing {
        self.file_sharing.get_or_insert_with(Default::default)
    }

    pub fn set_file_sharing(&mut self, value: Option<crate::structs::FileSharing>) -> &mut Self {
        self.file_sharing = value;
        self
    }

    pub(crate) fn package_kept(&self) -> &crate::structs::KeptContent {
        &self.package_kept
    }

    pub(crate) fn package_kept_mut(&mut self) -> &mut crate::structs::KeptContent {
        &mut self.package_kept
    }

    pub(crate) fn workbook_pr_attributes(&self) -> &[(Box<str>, Box<str>)] {
        &self.workbook_pr_attributes
    }

    /// Set whether the workbook uses the 1904 date system.
    ///
    /// This only changes how serial numbers are interpreted as dates; the
    /// stored cell values are not converted.
    #[inline]
    pub fn set_date1904(&mut self, value: bool) -> &mut Self {
        self.date1904 = value;
        self
    }

    /// Get the calculation properties of the workbook (`calcPr`).
    #[inline]
    #[must_use]
    pub fn calculation_properties(&self) -> &CalculationProperties {
        &self.calculation_properties
    }

    /// Get the calculation properties of the workbook in mutable.
    #[inline]
    pub fn calculation_properties_mut(&mut self) -> &mut CalculationProperties {
        &mut self.calculation_properties
    }

    /// Set the calculation properties of the workbook.
    /// # Arguments
    /// * `value` - `CalculationProperties`
    #[inline]
    pub fn set_calculation_properties(&mut self, value: CalculationProperties) -> &mut Self {
        self.calculation_properties = value;
        self
    }

    /// The calculation chain of the file the workbook was read from.
    #[inline]
    pub(crate) fn calc_chain(&self) -> &super::CalcChain {
        &self.calc_chain
    }

    #[inline]
    pub(crate) fn set_calc_chain(&mut self, value: super::CalcChain) {
        self.calc_chain = value;
    }

    /// The cell metadata of the file the workbook was read from (what the
    /// `cm` of its cells means).
    #[inline]
    pub(crate) fn cell_metadata(&self) -> &CellMetadata {
        &self.cell_metadata
    }

    #[inline]
    pub(crate) fn set_cell_metadata(&mut self, value: CellMetadata) -> &mut Self {
        self.cell_metadata = value;
        self
    }

    /// The rich values of the file the workbook was read from (what the
    /// value metadata of its cells, `vm`, refers to).
    #[inline]
    /// The pictures placed in cells, by the index of their rich value
    /// ([`Workbook::rich_value_of`]); None for a rich value that is no
    /// picture.
    #[must_use]
    pub fn cell_pictures(&self) -> Vec<Option<crate::structs::CellPicture>> {
        self.rich_data.pictures()
    }

    /// The rich value (its index) the value metadata of `cell` (`vm`)
    /// refers to: a picture placed in the cell ([`Workbook::cell_pictures`]).
    #[must_use]
    pub fn rich_value_of(&self, cell: &crate::structs::Cell) -> Option<usize> {
        self.cell_metadata
            .rich_value(cell.value_meta_index())
            .map(|i| i as usize)
    }

    /// Whether the workbook was read without the cells of its sheets
    /// ([`crate::reader::xlsx::read_reader_without_cells`]): it cannot be
    /// written.
    #[inline]
    #[must_use]
    pub fn cells_left_out(&self) -> bool {
        self.cells_left_out
    }

    pub(crate) fn set_cells_left_out(&mut self) {
        self.cells_left_out = true;
    }

    pub(crate) fn rich_data(&self) -> &RichData {
        &self.rich_data
    }

    #[inline]
    pub(crate) fn set_rich_data(&mut self, value: RichData) -> &mut Self {
        self.rich_data = value;
        self
    }

    /// The authors of the threaded comments (`ThreadedComment::person_id`).
    #[inline]
    #[must_use]
    pub fn persons(&self) -> &[crate::structs::office2019::person::Person] {
        &self.persons
    }

    #[inline]
    pub fn persons_mut(&mut self) -> &mut Vec<crate::structs::office2019::person::Person> {
        &mut self.persons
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

    /// The defined names of the workbook: those of the workbook and those
    /// local to a sheet ([`DefinedName::local_sheet_id`], the place of the
    /// sheet).
    #[inline]
    #[must_use]
    pub fn defined_names(&self) -> &[DefinedName] {
        &self.defined_names
    }

    #[inline]
    pub fn defined_names_mut(&mut self) -> &mut Vec<DefinedName> {
        &mut self.defined_names
    }

    #[inline]
    pub fn set_defined_names(&mut self, value: impl Into<Vec<DefinedName>>) {
        self.defined_names = value.into();
    }

    /// The scope of a name: None for the workbook, or the place of the sheet
    /// whose name `scope` is. `Err` when there is no such sheet.
    fn name_scope(&self, scope: Option<&str>) -> Result<Option<usize>, XlsxError> {
        match scope {
            None => Ok(None),
            Some(sheet) => self
                .work_sheet_collection
                .iter()
                .position(|s| s.name().eq_ignore_ascii_case(sheet) || s.name() == sheet)
                .map(Some)
                .ok_or(XlsxError::NotFound()),
        }
    }

    /// Whether `d` has the name `name` in the scope `scope` (None: the
    /// workbook's; the place of a sheet). Names are compared as Excel does,
    /// without case.
    fn is_name(d: &DefinedName, name: &str, scope: Option<usize>) -> bool {
        let same_scope = match scope {
            None => !d.has_local_sheet_id(),
            Some(i) => d.has_local_sheet_id() && d.local_sheet_id() as usize == i,
        };
        same_scope && d.name().to_lowercase() == name.to_lowercase()
    }

    /// Every defined name of the workbook, with its scope: None for the
    /// workbook's, or the name of the sheet it is local to.
    #[must_use]
    pub fn all_defined_names(&self) -> Vec<(Option<&str>, &DefinedName)> {
        let scope_of = |d: &DefinedName| {
            d.has_local_sheet_id()
                .then(|| self.work_sheet_collection.get(d.local_sheet_id() as usize).map(Worksheet::name))
                .flatten()
        };
        self.defined_names.iter().map(|d| (scope_of(d), d)).collect()
    }

    /// The defined name `name` of the scope `scope` (None: the workbook's;
    /// the name of a sheet: local to it).
    #[must_use]
    pub fn defined_name(&self, name: &str, scope: Option<&str>) -> Option<&DefinedName> {
        let scope = self.name_scope(scope).ok()?;
        self.defined_names.iter().find(|d| Self::is_name(d, name, scope))
    }

    /// The defined name `name` of the scope `scope`, to change.
    pub fn defined_name_mut(&mut self, name: &str, scope: Option<&str>) -> Option<&mut DefinedName> {
        let scope = self.name_scope(scope).ok()?;
        self.defined_names.iter_mut().find(|d| Self::is_name(d, name, scope))
    }

    /// Adds the defined name `name` referring to `refers_to` (`Sheet1!$A$1:$B$5`,
    /// a formula, a constant) in the scope `scope` (None: the workbook's; the
    /// name of a sheet: local to it, as Excel's "Scope" in New Name).
    /// # Errors
    /// `InvalidName` for a name Excel does not take, `NameDuplicate` when the
    /// scope has the name already, `NotFound` when there is no such sheet.
    pub fn add_defined_name(&mut self, name: &str, refers_to: &str, scope: Option<&str>) -> Result<&mut DefinedName, XlsxError> {
        if !is_valid_defined_name(name) {
            return Err(XlsxError::InvalidName(name.to_string()));
        }
        let index = self.name_scope(scope)?;
        if self.defined_name(name, scope).is_some() {
            return Err(XlsxError::NameDuplicate());
        }
        let mut defined = DefinedName::default();
        defined.set_name(name).set_text(refers_to);
        if let Some(i) = index {
            defined.set_local_sheet_id(u32::try_from(i).unwrap_or(u32::MAX));
        }
        self.defined_names.push(defined);
        Ok(self.defined_names.last_mut().unwrap())
    }

    /// Removes the defined name `name` of the scope `scope`; whether there
    /// was one.
    pub fn remove_defined_name(&mut self, name: &str, scope: Option<&str>) -> bool {
        let Ok(scope) = self.name_scope(scope) else { return false };
        let before = self.defined_names.len();
        self.defined_names.retain(|d| !Self::is_name(d, name, scope));
        self.defined_names.len() != before
    }

    /// Has `ThreadedComments`.
    #[inline]
    #[must_use]
    pub fn has_threaded_comments(&self) -> bool {
        for worksheet in &self.work_sheet_collection {
            if worksheet.has_threaded_comments() {
                return true;
            }
        }
        false
    }
}

/// Whether Excel takes `name` as a defined name: 255 characters at most,
/// beginning with a letter, `_` or `\\`, with no spaces nor characters of
/// operators, not `R`, `C`, nor a cell reference (`A1`, `R1C1`).
#[must_use]
pub fn is_valid_defined_name(name: &str) -> bool {
    let Some(first) = name.chars().next() else { return false };
    if name.chars().count() > 255 || !(first.is_alphabetic() || first == '_' || first == '\\') {
        return false;
    }
    if name.chars().any(|c| c.is_whitespace() || "!\"#$%&'()*+,-/:;<=>@[]^`{|}~".contains(c)) {
        return false;
    }
    let upper = name.to_ascii_uppercase();
    if upper == "R" || upper == "C" {
        return false;
    }
    // A1 (up to XFD and row 1048576)
    let letters: String = upper.chars().take_while(char::is_ascii_alphabetic).collect();
    let rest = &upper[letters.len()..];
    if (1..=3).contains(&letters.len()) && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
        let col = column_index_from_string(&letters);
        if col <= 16_384 && rest.parse::<u32>().is_ok_and(|r| (1..=1_048_576).contains(&r)) {
            return false;
        }
    }
    // R1C1, R1, C1
    let r1c1 = |s: &str| {
        let s = s.strip_prefix('R').map_or(s, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
        let s = s.strip_prefix('C').map_or(s, |c| c.trim_start_matches(|c: char| c.is_ascii_digit()));
        s.is_empty()
    };
    if (upper.starts_with('R') || upper.starts_with('C')) && r1c1(&upper) {
        return false;
    }
    true
}
