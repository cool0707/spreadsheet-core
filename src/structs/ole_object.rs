use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::{
    EmbeddedObjectProperties,
    StringValue,
};
use crate::{
    helper::const_str::MC_NS,
    reader::driver::{
        get_attribute,
        set_string_from_xml,
        xml_read_loop,
    },
    structs::{
        drawing::spreadsheet::{
            AlternateContent,
            DrawingAnchor,
            TwoCellAnchor,
        },
        Relationships,
        vml::Shape,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct OleObject {
    requires:                   StringValue,
    prog_id:                    StringValue,
    /// How it is shown (`dvAspect`: `DVASPECT_ICON` as an icon), as read.
    dv_aspect:                  Option<Box<str>>,
    object_extension:           Box<str>,
    /// What it embeds (`xl/embeddings/oleObject1.bin`), kept as read.
    object_data:                Option<crate::structs::KeptPart>,
    embedded_object_properties: EmbeddedObjectProperties,
    two_cell_anchor:            TwoCellAnchor,
    shape:                      Shape,
    /// The number of its shape (`shapeId`) in the file read: what tells its
    /// shapes in the drawings from those of the controls of the sheet.
    shape_id_read:              u32,
}

impl OleObject {
    #[inline]
    #[must_use]
    pub fn requires(&self) -> &str {
        self.requires.value_str()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use requires()")]
    pub fn get_requires(&self) -> &str {
        self.requires()
    }

    #[inline]
    pub fn set_requires<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.requires.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn prog_id(&self) -> &str {
        self.prog_id.value_str()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use prog_id()")]
    pub fn get_prog_id(&self) -> &str {
        self.prog_id()
    }

    #[inline]
    pub fn set_prog_id<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.prog_id.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn object_extension(&self) -> &str {
        &self.object_extension
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use object_extension()")]
    pub fn get_object_extension(&self) -> &str {
        self.object_extension()
    }

    #[inline]
    pub fn set_object_extension<S: Into<String>>(&mut self, value: S) {
        self.object_extension = value.into().into_boxed_str();
        // (What it embeds is named by its extension.)
        if let Some(part) = self.object_data.take() {
            let same = part
                .path()
                .rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(&self.object_extension));
            self.object_data = Some(if same {
                part
            } else {
                self.part_of(part.data().into_owned())
            });
        }
    }

    /// The part of what it embeds, to write.
    pub(crate) fn object_part(&self) -> Option<&crate::structs::KeptPart> {
        self.object_data.as_ref()
    }

    /// A part of `data` under the name Excel gives what is embedded with
    /// the extension of the object (`oleObject1.bin`,
    /// `Microsoft_Excel_Worksheet1.xlsx`, `Microsoft_Word_Document1.docx`).
    fn part_of(&self, data: Vec<u8>) -> crate::structs::KeptPart {
        let ext = self.object_extension.to_ascii_lowercase();
        let (stem, content_type) = match ext.as_str() {
            "bin" | "" => ("oleObject", crate::helper::const_str::OLE_OBJECT_TYPE),
            "xlsx" => ("Microsoft_Excel_Worksheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
            "docx" => ("Microsoft_Word_Document", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            "docm" => ("Microsoft_Word_Macro-Enabled_Document", "application/vnd.ms-word.document.macroEnabled.12"),
            "pptx" => ("Microsoft_PowerPoint_Presentation", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
            "pptm" => ("Microsoft_PowerPoint_Macro-Enabled_Presentation", "application/vnd.ms-powerpoint.presentation.macroEnabled.12"),
            "sldx" => ("Microsoft_PowerPoint_Slide", "application/vnd.openxmlformats-officedocument.presentationml.slide"),
            "xlsm" => ("Microsoft_Excel_Macro-Enabled_Worksheet", "application/vnd.ms-excel.sheet.macroEnabled.12"),
            "xlsb" => ("Microsoft_Excel_Binary_Worksheet", "application/vnd.ms-excel.sheet.binary.macroEnabled.main"),
            _ => ("Package", "application/vnd.openxmlformats-officedocument.package"),
        };
        let ext = if ext.is_empty() { "bin" } else { &ext };
        crate::structs::KeptPart::binary(
            &format!("{}/{stem}1.{ext}", crate::helper::const_str::PKG_EMBEDDINGS),
            content_type,
            data,
        )
    }

    #[inline]
    #[must_use]
    pub fn object_data(&self) -> Option<&[u8]> {
        self.object_data.as_ref().and_then(crate::structs::KeptPart::bytes)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use object_data()")]
    pub fn get_object_data(&self) -> Option<&[u8]> {
        self.object_data()
    }

    #[inline]
    pub fn object_data_mut(&mut self) -> Option<&mut Vec<u8>> {
        self.object_data.as_mut().and_then(crate::structs::KeptPart::bytes_mut)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use object_data_mut()")]
    pub fn get_object_data_mut(&mut self) -> Option<&mut Vec<u8>> {
        self.object_data_mut()
    }

    #[inline]
    pub fn set_object_data(&mut self, value: impl Into<Vec<u8>>) -> &mut Self {
        self.object_data = Some(self.part_of(value.into()));
        self
    }

    #[inline]
    #[must_use]
    pub fn embedded_object_properties(&self) -> &EmbeddedObjectProperties {
        &self.embedded_object_properties
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use embedded_object_properties()")]
    pub fn get_embedded_object_properties(&self) -> &EmbeddedObjectProperties {
        self.embedded_object_properties()
    }

    #[inline]
    pub fn embedded_object_properties_mut(&mut self) -> &mut EmbeddedObjectProperties {
        &mut self.embedded_object_properties
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use embedded_object_properties_mut()")]
    pub fn get_embedded_object_properties_mut(&mut self) -> &mut EmbeddedObjectProperties {
        self.embedded_object_properties_mut()
    }

    #[inline]
    pub fn set_embedded_object_properties(&mut self, value: EmbeddedObjectProperties) -> &mut Self {
        self.embedded_object_properties = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn two_cell_anchor(&self) -> &TwoCellAnchor {
        &self.two_cell_anchor
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use two_cell_anchor()")]
    pub fn get_two_cell_anchor(&self) -> &TwoCellAnchor {
        self.two_cell_anchor()
    }

    #[inline]
    pub fn two_cell_anchor_mut(&mut self) -> &mut TwoCellAnchor {
        &mut self.two_cell_anchor
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use two_cell_anchor_mut()")]
    pub fn get_two_cell_anchor_mut(&mut self) -> &mut TwoCellAnchor {
        self.two_cell_anchor_mut()
    }

    #[inline]
    pub fn set_two_cell_anchor(&mut self, value: TwoCellAnchor) -> &mut Self {
        self.two_cell_anchor = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shape()")]
    pub fn get_shape(&self) -> &Shape {
        self.shape()
    }

    #[inline]
    pub fn shape_mut(&mut self) -> &mut Shape {
        &mut self.shape
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use shape_mut()")]
    pub fn get_shape_mut(&mut self) -> &mut Shape {
        self.shape_mut()
    }

    #[inline]
    pub fn set_shape(&mut self, value: Shape) -> &mut Self {
        self.shape = value;
        self
    }

    /// The hidden mirror of the object in the drawing, as Excel 2010 and
    /// later write it, of an object made with the model that has its anchor
    /// (`two_cell_anchor`; one read is among the objects of the drawing).
    pub(crate) fn mirror(&self) -> Option<AlternateContent> {
        let a = &self.two_cell_anchor;
        if a.shape().is_none() && a.picture().is_none() && a.group_shape().is_none() {
            return None;
        }
        Some(AlternateContent::mirror_of(DrawingAnchor::Two(a.clone())))
    }

    #[inline]
    /// The number of its shape in the file read (0 for a new one).
    pub(crate) fn shape_id_read(&self) -> u32 {
        self.shape_id_read
    }

    pub(crate) fn is_bin(&self) -> bool {
        &*self.object_extension == "bin"
    }

    /// Whether the object is a package (a workbook, a document of Word, a
    /// presentation...) rather than an OLE object (`.bin`).
    #[inline]
    pub(crate) fn is_package(&self) -> bool {
        !self.is_bin() && !self.object_extension.is_empty()
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        _e: &BytesStart,
        relationships: &Relationships<'_>,
    ) {
        let mut alternate_content: &str = "";

        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                match e.name().into_inner() {
                    b"mc:Choice" => {
                        alternate_content = "Choice";
                        set_string_from_xml!(self, e, requires, "Requires");
                    }
                    b"mc:Fallback" => {
                        alternate_content = "Fallback";
                    }
                    b"oleObject" => {
                        if let Some(id) = get_attribute(e, b"shapeId").and_then(|v| v.parse().ok()) {
                            self.shape_id_read = id;
                        }
                        if alternate_content == "Choice" {
                            self.prog_id
                                .set_value_string(get_attribute(e, b"progId").unwrap());
                            self.dv_aspect = get_attribute(e, b"dvAspect").map(Into::into);

                            let r_id = get_attribute(e, b"r:id").unwrap();
                            if let Some(related) = relationships.related(&r_id) {
                                self.object_extension = related.extension().into();
                                self.object_data = relationships.binary(&r_id);
                            }
                        }
                    }
                    b"objectPr" => {
                        let mut obj = EmbeddedObjectProperties::default();
                        obj.set_attributes(reader, e, relationships);
                        self.set_embedded_object_properties(obj);
                    }
                    _ => (),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"mc:AlternateContent" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "mc:AlternateContent")
        );
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        r_id: &str,
        image_r_id: &str,
        ole_id: usize,
    ) {
        // mc:AlternateContent
        write_start_tag(
            writer,
            "mc:AlternateContent",
            vec![("xmlns:mc", MC_NS).into()],
            false,
        );

        // mc:Choice
        write_start_tag(
            writer,
            "mc:Choice",
            vec![("Requires", self.requires.value_str()).into()],
            false,
        );

        // oleObject
        let shape_id_str = format!("{ole_id}");
        let mut attributes: crate::structs::AttrCollection =
            vec![("progId", self.prog_id.value_str()).into()];
        if let Some(aspect) = &self.dv_aspect {
            attributes.push(("dvAspect", &**aspect).into());
        }
        attributes.push(("shapeId", &shape_id_str).into());
        attributes.push(("r:id", r_id).into());
        write_start_tag(writer, "oleObject", attributes, false);

        // objectPr
        self.embedded_object_properties.write_to(writer, image_r_id);

        write_end_tag(writer, "oleObject");

        write_end_tag(writer, "mc:Choice");

        // mc:Fallback
        write_start_tag(writer, "mc:Fallback", vec![], false);

        // oleObject
        let mut attributes: crate::structs::AttrCollection =
            vec![("progId", self.prog_id.value_str()).into()];
        if let Some(aspect) = &self.dv_aspect {
            attributes.push(("dvAspect", &**aspect).into());
        }
        attributes.push(("shapeId", &shape_id_str).into());
        attributes.push(("r:id", r_id).into());
        write_start_tag(writer, "oleObject", attributes, true);

        write_end_tag(writer, "mc:Fallback");

        write_end_tag(writer, "mc:AlternateContent");
    }
}
