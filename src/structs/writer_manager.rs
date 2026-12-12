use std::{
    io,
    io::Cursor,
};

use quick_xml::Writer;
use zip::result::ZipResult;

use crate::{
    helper::const_str::{
        CHART_TYPE,
        COMMENTS_TYPE,
        THREADED_COMMENTS_TYPE,
        DRAWING_TYPE,
        OLE_OBJECT_TYPE,
        PKG_CHARTS,
        PKG_DRAWINGS,
        PKG_EMBEDDINGS,
        PKG_PRNTR_SETTINGS,
        PKG_TABLES,
        TABLE_TYPE,
    },
    structs::XlsxError,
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
    /// Content types of parts written as they were read: part name -> type.
    content_types:         Vec<(String, String)>,
    /// Parts kept as read that more than one part refers to (a pivot cache:
    /// the workbook and its pivot tables): name read -> name written.
    shared_parts:          std::collections::HashMap<String, String>,
    /// Only what the drawings of the sheets need is written: the sheets
    /// without their rows and cells (`write_drawing_parts`).
    drawings_only:         bool,
    sheets_written:        bool,
}

impl<W: io::Seek + io::Write> WriterManager<W> {
    #[inline]
    pub fn new(arv: zip::ZipWriter<W>) -> Self {
        WriterManager {
            files: Vec::new(),
            arv,
            is_light: false,
            table_no: 0,
            content_types: Vec::new(),
            shared_parts: std::collections::HashMap::new(),
            drawings_only: false,
            sheets_written: false,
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
    pub(crate) fn sheets_written(&self) -> bool {
        self.sheets_written
    }

    /// The sheets and the pictures of their drawings are written: the names
    /// in `xl/media/` that are free stay free.
    pub(crate) fn set_sheets_written(&mut self) {
        self.sheets_written = true;
    }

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

    /// Adds a part written here, of the type `content_type`.
    pub(crate) fn add_part(
        &mut self,
        target: &str,
        content_type: &str,
        writer: Writer<Cursor<Vec<u8>>>,
    ) -> Result<(), XlsxError> {
        self.add_writer(target, writer)?;
        self.add_content_type(target, content_type);
        Ok(())
    }

    /// As [`Self::add_part`], of bytes.
    pub(crate) fn add_bin_part(
        &mut self,
        target: &str,
        content_type: &str,
        data: &[u8],
    ) -> Result<(), XlsxError> {
        self.add_bin(target, data)?;
        self.add_content_type(target, content_type);
        Ok(())
    }

    /// Adds a part whose type is that of its extension (a picture, the
    /// relationships of a part).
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
                self.add_part(&file_path, DRAWING_TYPE, writer)?;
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
                self.add_part(&file_path, COMMENTS_TYPE, writer)?;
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
                self.add_part(&file_path, THREADED_COMMENTS_TYPE, writer)?;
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
                self.add_part(&file_path, CHART_TYPE, writer)?;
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
                self.add_bin_part(&file_path, OLE_OBJECT_TYPE, writer)?;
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
        self.add_part(&file_path, TABLE_TYPE, writer)?;
        Ok(table_no)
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

    /// The parts written that have a type of their own, in the order of
    /// their names: (name, type).
    pub(crate) fn content_type_overrides(&mut self) -> Vec<(String, String)> {
        self.file_list_sort();
        self.files
            .iter()
            .filter_map(|file| {
                let name = format!("/{file}");
                let (_, t) = self.content_types.iter().find(|(n, _)| *n == name)?;
                Some((name, t.clone()))
            })
            .collect()
    }
}
