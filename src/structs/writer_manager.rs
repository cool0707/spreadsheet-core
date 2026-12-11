use std::{
    fs::File,
    io,
    io::Cursor,
    path::Path,
};

use quick_xml::Writer;
use zip::result::ZipResult;

use crate::{
    helper::const_str::{
        CHART_TYPE,
        COMMENTS_TYPE,
        PERSON_TYPE,
        THREADED_COMMENTS_TYPE,
        CORE_PROPS_TYPE,
        CUSTOM_PROPS_TYPE,
        DRAWING_TYPE,
        OLE_OBJECT_TYPE,
        PIVOT_CACHE_DEF_TYPE,
        PIVOT_CACHE_REC_TYPE,
        PIVOT_TABLE_TYPE,
        PKG_CHARTS,
        PKG_DRAWINGS,
        PKG_EMBEDDINGS,
        PKG_PRNTR_SETTINGS,
        PKG_TABLES,
        SHARED_STRINGS_TYPE,
        SHEET_METADATA_TYPE,
        SHEET_TYPE,
        STYLES_TYPE,
        TABLE_TYPE,
        THEME_TYPE,
        VBA_TYPE,
        WORKBOOK_MACRO_TYPE,
        WORKBOOK_TYPE,
        XPROPS_TYPE,
    },
    reader::driver::zip_by_name,
    structs::{
        Workbook,
        XlsxError,
    },
    writer::driver::{
        make_file_from_bin,
        make_file_from_writer,
    },
};
pub struct WriterManager<W: io::Seek + io::Write> {
    files:                 Vec<String>,
    arv:                   zip::ZipWriter<W>,
    is_light:              bool,
    table_no:              i32,
    pivot_table_no:        i32,
    pivot_cache_hash_list: Vec<String>,
    /// Content types of parts written as they were read: part name -> type.
    content_types:         Vec<(String, String)>,
    /// Parts kept as read that more than one part refers to (a pivot cache:
    /// the workbook and its pivot tables): name read -> name written.
    shared_parts:          std::collections::HashMap<String, String>,
    /// Only what the drawings of the sheets need is written: the sheets
    /// without their rows and cells (`write_drawing_parts`).
    drawings_only:         bool,
}

impl<W: io::Seek + io::Write> WriterManager<W> {
    #[inline]
    pub fn new(arv: zip::ZipWriter<W>) -> Self {
        WriterManager {
            files: Vec::new(),
            arv,
            is_light: false,
            table_no: 0,
            pivot_table_no: 0,
            pivot_cache_hash_list: Vec::new(),
            content_types: Vec::new(),
            shared_parts: std::collections::HashMap::new(),
            drawings_only: false,
        }
    }

    /// The name a shared part read as `path` was written under, if it was.
    #[inline]
    pub(crate) fn shared_part(&self, path: &str) -> Option<&str> {
        self.shared_parts.get(path).map(String::as_str)
    }

    #[inline]
    pub(crate) fn set_shared_part(&mut self, path: &str, written: &str) {
        self.shared_parts.insert(path.to_string(), written.to_string());
    }

    #[inline]
    pub fn finish(self) -> ZipResult<W> {
        self.arv.finish()
    }

    #[inline]
    pub(crate) fn set_drawings_only(&mut self, value: bool) {
        self.drawings_only = value;
    }

    #[inline]
    pub(crate) fn drawings_only(&self) -> bool {
        self.drawings_only
    }

    #[inline]
    pub fn set_is_light(&mut self, value: bool) -> &mut Self {
        self.is_light = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn get_is_light(&self) -> bool {
        self.is_light
    }

    #[inline]
    #[must_use]
    pub fn get_num_tables(&self) -> i32 {
        self.table_no
    }

    #[inline]
    pub fn next_table_no(&mut self) -> i32 {
        self.table_no += 1;
        self.table_no
    }

    #[inline]
    pub fn next_pivot_table_no(&mut self) -> i32 {
        self.pivot_table_no += 1;
        self.pivot_table_no
    }

    #[inline]
    pub fn get_pivot_cache_no(&mut self, hash: &str) -> (bool, i32) {
        if let Some(v) = self.pivot_cache_hash_list.iter().position(|x| x == hash) {
            (true, i32::try_from(v + 1).unwrap())
        } else {
            self.pivot_cache_hash_list.push(hash.to_string());
            (
                false,
                i32::try_from(self.pivot_cache_hash_list.len()).unwrap(),
            )
        }
    }

    #[inline]
    pub(crate) fn add_writer(
        &mut self,
        target: &str,
        writer: Writer<Cursor<Vec<u8>>>,
    ) -> Result<(), XlsxError> {
        if !self.check_file_exist(target) {
            make_file_from_writer(target, &mut self.arv, writer, None, self.is_light)?;
            self.files.push(target.to_string());
        }
        Ok(())
    }

    /// The content type of a part written (one this crate does not know
    /// the type of from its name).
    pub(crate) fn add_content_type(&mut self, part: &str, content_type: &str) {
        let name = format!("/{part}");
        if !self.content_types.iter().any(|(n, _)| *n == name) {
            self.content_types.push((name, content_type.to_string()));
        }
    }

    #[inline]
    pub(crate) fn add_bin(&mut self, target: &str, data: &[u8]) -> Result<(), XlsxError> {
        if !self.check_file_exist(target) {
            make_file_from_bin(target, &mut self.arv, data, None, self.is_light)?;
            self.files.push(target.to_string());
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn add_raw_copy<P: AsRef<Path>>(
        &mut self,
        target: &str,
        source_path: P,
        source_target: &str,
    ) -> Result<(), XlsxError> {
        if !self.check_file_exist(target) {
            let file = File::open(source_path)?;
            let mut archive = zip::read::ZipArchive::new(file)?;
            let source = zip_by_name(&mut archive, source_target)?;
            self.arv.raw_copy_file_rename(source, target)?;
            self.files.push(target.to_string());
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn get_arv_mut(&mut self) -> &mut zip::ZipWriter<W> {
        &mut self.arv
    }

    #[inline]
    pub(crate) fn file_list_sort(&mut self) -> &mut Self {
        self.files.sort();
        self
    }

    #[inline]
    pub(crate) fn check_file_exist(&mut self, file_path: &str) -> bool {
        self.file_list_sort();
        self.files.iter().any(|file| file == file_path)
    }

    pub(crate) fn add_file_at_drawing(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
    ) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("{PKG_DRAWINGS}/drawing{index}.xml");
            if !self.check_file_exist(&file_path) {
                self.add_writer(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    pub(crate) fn add_file_at_vml_drawing(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
    ) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("{PKG_DRAWINGS}/vmlDrawing{index}.vml");
            if !self.check_file_exist(&file_path) {
                self.add_writer(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    pub(crate) fn add_file_at_comment(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
    ) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("xl/comments{index}.xml");
            if !self.check_file_exist(&file_path) {
                self.add_writer(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    pub(crate) fn add_file_at_threaded_comment(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
    ) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("xl/threadedComments/threadedComment{index}.xml");
            if !self.check_file_exist(&file_path) {
                self.add_writer(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    pub(crate) fn add_file_at_chart(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
    ) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("{PKG_CHARTS}/chart{index}.xml");
            if !self.check_file_exist(&file_path) {
                self.add_writer(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    pub(crate) fn add_file_at_ole_object(&mut self, writer: &[u8]) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("{PKG_EMBEDDINGS}/oleObject{index}.bin");
            if !self.check_file_exist(&file_path) {
                self.add_bin(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    pub(crate) fn add_file_at_excel(&mut self, writer: &[u8]) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("{PKG_EMBEDDINGS}/Microsoft_Excel_Worksheet{index}.xlsx");
            if !self.check_file_exist(&file_path) {
                self.add_bin(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    /// Writes an embedded package other than a workbook (`.docx`, `.pptx`,
    /// `.xlsm`...) under the next free name Excel would give it; returns the
    /// name (`Microsoft_Word_Document1.docx`).
    pub(crate) fn add_file_at_package(&mut self, data: &[u8], extension: &str) -> Result<String, XlsxError> {
        let ext = extension.to_ascii_lowercase();
        let (stem, content_type) = match ext.as_str() {
            "docx" => ("Microsoft_Word_Document", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            "docm" => ("Microsoft_Word_Macro-Enabled_Document", "application/vnd.ms-word.document.macroEnabled.12"),
            "pptx" => ("Microsoft_PowerPoint_Presentation", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
            "pptm" => ("Microsoft_PowerPoint_Macro-Enabled_Presentation", "application/vnd.ms-powerpoint.presentation.macroEnabled.12"),
            "sldx" => ("Microsoft_PowerPoint_Slide", "application/vnd.openxmlformats-officedocument.presentationml.slide"),
            "xlsm" => ("Microsoft_Excel_Macro-Enabled_Worksheet", "application/vnd.ms-excel.sheet.macroEnabled.12"),
            "xlsb" => ("Microsoft_Excel_Binary_Worksheet", "application/vnd.ms-excel.sheet.binary.macroEnabled.main"),
            _ => ("Package", "application/vnd.openxmlformats-officedocument.package"),
        };
        let mut index = 0;
        loop {
            index += 1;
            let name = format!("{stem}{index}.{ext}");
            let file_path = format!("{PKG_EMBEDDINGS}/{name}");
            if !self.check_file_exist(&file_path) {
                self.add_bin(&file_path, data)?;
                self.add_content_type(&file_path, content_type);
                return Ok(name);
            }
        }
    }

    pub(crate) fn add_file_at_printer_settings(&mut self, writer: &[u8]) -> Result<i32, XlsxError> {
        let mut index = 0;
        loop {
            index += 1;
            let file_path = format!("{PKG_PRNTR_SETTINGS}/printerSettings{index}.bin");
            if !self.check_file_exist(&file_path) {
                self.add_bin(&file_path, writer)?;
                return Ok(index);
            }
        }
    }

    #[inline]
    pub(crate) fn add_file_at_table(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
        table_no: i32,
    ) -> Result<i32, XlsxError> {
        let file_path = format!("{PKG_TABLES}/table{table_no}.xml");
        self.add_writer(&file_path, writer)?;
        Ok(table_no)
    }

    #[inline]
    pub(crate) fn add_file_at_pivot_table(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
        pivot_table_no: i32,
    ) -> Result<i32, XlsxError> {
        let file_path = format!("xl/pivotTables/pivotTable{pivot_table_no}.xml");
        self.add_writer(&file_path, writer)?;
        Ok(pivot_table_no)
    }

    #[inline]
    pub(crate) fn add_file_at_pivot_cache(
        &mut self,
        writer: Writer<Cursor<Vec<u8>>>,
        pivot_cache_no: i32,
    ) -> Result<i32, XlsxError> {
        let file_path = format!("xl/pivotCache/pivotCacheDefinition{pivot_cache_no}.xml");
        self.add_writer(&file_path, writer)?;
        Ok(pivot_cache_no)
    }

    #[inline]
    pub(crate) fn add_file_at_pivot_cache_records(
        &mut self,
        data: &[u8],
        pivot_cache_no: i32,
    ) -> Result<(), XlsxError> {
        let file_path = format!("xl/pivotCache/pivotCacheRecords{pivot_cache_no}.xml");
        if !self.check_file_exist(&file_path) {
            self.add_bin(&file_path, data)?;
        }
        Ok(())
    }

    /// The extension `extension` as a part written has it (extensions are
    /// matched without regard to case: Excel keeps `image1.JPG` as the
    /// picture inserted was named, and declares `JPG`).
    pub(crate) fn extension_written(&self, extension: &str) -> Option<&str> {
        self.files.iter().find_map(|file| {
            let (_, ext) = file.rsplit_once('.')?;
            (!ext.contains('/') && ext.eq_ignore_ascii_case(extension)).then_some(ext)
        })
    }

    pub(crate) fn make_context_type_override(&mut self, wb: &Workbook) -> Vec<(String, String)> {
        /// The type of the workbook part: the one it was read with (it is
        /// that of the file's extension: Excel does not open an `.xlsm`
        /// without a VBA project written as an `.xlsx`, nor a template
        /// written as a workbook), its macro-enabled form when it has a VBA
        /// project.
        fn workbook_type(wb: &Workbook) -> &str {
            const TEMPLATE: &str =
                "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml";
            const TEMPLATE_MACRO: &str = "application/vnd.ms-excel.template.macroEnabled.main+xml";
            const ADDIN: &str = "application/vnd.ms-excel.addin.macroEnabled.main+xml";
            let read = wb
                .backup_context_types()
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("/xl/workbook.xml"))
                .map(|(_, t)| &**t)
                .filter(|t| {
                    [
                        WORKBOOK_TYPE,
                        WORKBOOK_MACRO_TYPE,
                        TEMPLATE,
                        TEMPLATE_MACRO,
                        ADDIN,
                    ]
                    .contains(t)
                });
            match (read, wb.has_macros()) {
                (Some(TEMPLATE | TEMPLATE_MACRO), true) => TEMPLATE_MACRO,
                (Some(t @ ADDIN), true) | (Some(t), false) => t,
                (_, true) => WORKBOOK_MACRO_TYPE,
                (None, false) => WORKBOOK_TYPE,
            }
        }

        self.file_list_sort();

        let mut list: Vec<(String, String)> = Vec::new();
        for file in &self.files {
            let file = format!("/{file}");
            // Parts written as they were read, with the types they had.
            if let Some((_, t)) = self.content_types.iter().find(|(n, _)| *n == file) {
                list.push((file, t.clone()));
                continue;
            }
            let mut content_type = "";

            // Override workbook
            if file.starts_with("/xl/workbook.xml") {
                content_type = workbook_type(wb);
            }

            // Override sheet
            if file.starts_with("/xl/worksheets/sheet") {
                content_type = SHEET_TYPE;
            }

            // Override table
            if file.starts_with("/xl/tables/table") {
                content_type = TABLE_TYPE;
            }

            // Override pivot table
            if file.starts_with("/xl/pivotTables/pivotTable") {
                content_type = PIVOT_TABLE_TYPE;
            }

            // Override pivot cache definition
            if file.starts_with("/xl/pivotCache/pivotCacheDefinition") {
                content_type = PIVOT_CACHE_DEF_TYPE;
            }

            // Override pivot cache records
            if file.starts_with("/xl/pivotCache/pivotCacheRecords") {
                content_type = PIVOT_CACHE_REC_TYPE;
            }

            // Override comments
            if file.starts_with("/xl/comments") {
                content_type = COMMENTS_TYPE;
            }

            // Override threaded comments and their authors
            if file.starts_with("/xl/threadedComments/threadedComment") {
                content_type = THREADED_COMMENTS_TYPE;
            }
            if file == "/xl/persons/person.xml" {
                content_type = PERSON_TYPE;
            }

            // Override theme
            if file.starts_with("/xl/theme/theme") {
                content_type = THEME_TYPE;
            }

            // Override styles
            if file.starts_with("/xl/styles.xml") {
                content_type = STYLES_TYPE;
            }

            // Override sharedStrings
            if file.starts_with("/xl/sharedStrings.xml") {
                content_type = SHARED_STRINGS_TYPE;
            }

            // Override metadata
            if file == "/xl/metadata.xml" {
                content_type = SHEET_METADATA_TYPE;
            }

            if file.starts_with("/xl/calcChain.xml") {
                content_type = crate::helper::const_str::CALC_CHAIN_TYPE;
            }

            // Override drawing
            if file.starts_with("/xl/drawings/drawing") {
                content_type = DRAWING_TYPE;
            }

            // Override chart
            if file.starts_with("/xl/charts/chart") {
                content_type = CHART_TYPE;
            }

            // Override embeddings
            if file.starts_with("/xl/embeddings/oleObject") {
                content_type = OLE_OBJECT_TYPE;
            }

            // Override xl/vbaProject.bin
            if file.starts_with("/xl/vbaProject.bin") {
                content_type = VBA_TYPE;
            }

            // Override docProps/core
            if file.starts_with("/docProps/core.xml") {
                content_type = CORE_PROPS_TYPE;
            }

            // Override docProps/app
            if file.starts_with("/docProps/app.xml") {
                content_type = XPROPS_TYPE;
            }

            // Override docProps/custom
            if file.starts_with("/docProps/custom.xml") {
                content_type = CUSTOM_PROPS_TYPE;
            }

            // Override Unsupported
            if content_type.is_empty() {
                for (old_part_name, old_content_type) in wb.backup_context_types() {
                    if **old_part_name == file {
                        content_type = old_content_type;
                    }
                }
            }

            if !content_type.is_empty() {
                list.push((file, content_type.to_string()));
            }
        }
        list
    }
}
