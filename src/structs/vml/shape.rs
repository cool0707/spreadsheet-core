use std::io::Cursor;

use quick_xml::Writer;

use super::{
    Fill,
    ImageData,
    Path,
    Shadow,
    Stroke,
    TextBox,
    office::InsetMarginValues,
    spreadsheet::ClientData,
};
use crate::{
    structs::{
        EnumValue,
        Int32Value,
        Relationships,
        StringValue,
        TrueFalseValue,
    },
    tree::{
        Node,
        Tree,
        Unknown,
        UnknownReader,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct Shape {
    style:           StringValue,
    r_type:          StringValue,
    filled:          TrueFalseValue,
    fill_color:      StringValue,
    stroked:         TrueFalseValue,
    stroke_color:    StringValue,
    stroke_weight:   StringValue,
    inset_mode:      EnumValue<InsetMarginValues>,
    fill:            Option<Box<Fill>>,
    image_data:      Option<Box<ImageData>>,
    stroke:          Option<Box<Stroke>>,
    shadow:          Option<Box<Shadow>>,
    path:            Option<Box<Path>>,
    text_box:        Option<Box<TextBox>>,
    client_data:     ClientData,
    optional_number: Int32Value,
    coordinate_size: StringValue,
    /// Its number as read (4097 of `_x0000_s4097`): a frame of a note keeps
    /// it, which Excel names it by (`Comment 4`).
    shape_id_read:   Option<u32>,
    /// Whether it had its number in `o:spid` too.
    has_spid:        bool,
    /// The attributes and children it does not read (`o:allowincell`,
    /// `o:lock`...).
    unknown:         Unknown,
}

/// The attributes of a shape the model reads (`id` and `o:spid`: its number,
/// which the writer gives).
const KNOWN: [&str; 12] = [
    "id",
    "o:spid",
    "type",
    "style",
    "filled",
    "fillcolor",
    "stroked",
    "strokecolor",
    "strokeweight",
    "o:insetmode",
    "o:spt",
    "coordsize",
];

/// What the element `node` of `tree` has that its struct does not read, when
/// the struct reads attributes alone: the attributes not in `known`, and its
/// children.
pub(super) fn read_unknown(tree: &Tree, node: Node, known: &[&str]) -> Unknown {
    let mut unknown = Unknown::default();
    unknown.read_node_attributes(tree, node, known);
    let mut children = UnknownReader::default();
    for child in tree.child_elements(node) {
        children.seen_named(tree.node_qname(child).unwrap_or_default());
        children.keep_node(tree, child);
    }
    children.finish_into(&mut unknown);
    unknown
}

/// Writes an element whose struct reads attributes alone: `attributes`, and
/// what it does not read.
pub(super) fn write_leaf<'a>(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    mut attributes: crate::structs::AttrCollection<'a>,
    unknown: &'a Unknown,
) {
    unknown.write_attributes(&mut attributes);
    if unknown.children().next().is_none() {
        write_start_tag(writer, name, attributes, true);
        return;
    }
    write_start_tag(writer, name, attributes, false);
    let mut children = unknown.writer();
    children.start(writer);
    children.finish(writer);
    write_end_tag(writer, name);
}

impl Shape {
    #[must_use]
    pub fn style(&self) -> &str {
        self.style.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use style()")]
    pub fn get_style(&self) -> &str {
        self.style()
    }

    pub fn set_style<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.style.set_value(value);
        self
    }

    #[must_use]
    pub fn get_type(&self) -> &str {
        self.r_type.value_str()
    }

    pub fn set_type<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.r_type.set_value(value);
        self
    }

    #[must_use]
    pub fn filled(&self) -> bool {
        self.filled.value()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use filled()")]
    pub fn get_filled(&self) -> bool {
        self.filled()
    }

    pub fn set_filled(&mut self, value: bool) -> &mut Self {
        self.filled.set_value(value);
        self
    }

    #[must_use]
    pub fn fill_color(&self) -> &str {
        self.fill_color.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use fill_color()")]
    pub fn get_fill_color(&self) -> &str {
        self.fill_color()
    }

    pub fn set_fill_color<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.fill_color.set_value(value);
        self
    }

    #[must_use]
    pub fn stroked(&self) -> bool {
        self.stroked.value()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use stroked()")]
    pub fn get_stroked(&self) -> bool {
        self.stroked()
    }

    pub fn set_stroked(&mut self, value: bool) -> &mut Self {
        self.stroked.set_value(value);
        self
    }

    #[must_use]
    pub fn stroke_color(&self) -> &str {
        self.stroke_color.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use stroke_color()")]
    pub fn get_stroke_color(&self) -> &str {
        self.stroke_color()
    }

    pub fn set_stroke_color<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.stroke_color.set_value(value);
        self
    }

    #[must_use]
    pub fn stroke_weight(&self) -> &str {
        self.stroke_weight.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use stroke_weight()")]
    pub fn get_stroke_weight(&self) -> &str {
        self.stroke_weight()
    }

    pub fn set_stroke_weight<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.stroke_weight.set_value(value);
        self
    }

    #[must_use]
    pub fn inset_mode(&self) -> &InsetMarginValues {
        self.inset_mode.value()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use inset_mode()")]
    pub fn get_inset_mode(&self) -> &InsetMarginValues {
        self.inset_mode()
    }

    pub fn set_inset_mode(&mut self, value: InsetMarginValues) -> &mut Self {
        self.inset_mode.set_value(value);
        self
    }

    #[must_use]
    pub fn fill(&self) -> Option<&Fill> {
        self.fill.as_deref()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use fill()")]
    pub fn get_fill(&self) -> Option<&Fill> {
        self.fill()
    }

    pub fn fill_mut(&mut self) -> Option<&mut Fill> {
        self.fill.as_deref_mut()
    }

    #[deprecated(since = "3.0.0", note = "Use fill_mut()")]
    pub fn get_fill_mut(&mut self) -> Option<&mut Fill> {
        self.fill_mut()
    }

    pub fn set_fill(&mut self, value: Fill) -> &mut Self {
        self.fill = Some(Box::new(value));
        self
    }

    #[must_use]
    pub fn image_data(&self) -> Option<&ImageData> {
        self.image_data.as_deref()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use image_data()")]
    pub fn get_image_data(&self) -> Option<&ImageData> {
        self.image_data()
    }

    pub fn image_data_mut(&mut self) -> Option<&mut ImageData> {
        self.image_data.as_deref_mut()
    }

    #[deprecated(since = "3.0.0", note = "Use image_data_mut()")]
    pub fn get_image_data_mut(&mut self) -> Option<&mut ImageData> {
        self.image_data_mut()
    }

    pub fn set_image_data(&mut self, value: ImageData) -> &mut Self {
        self.image_data = Some(Box::new(value));
        self
    }

    #[must_use]
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_deref()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use stroke()")]
    pub fn get_stroke(&self) -> Option<&Stroke> {
        self.stroke()
    }

    pub fn stroke_mut(&mut self) -> Option<&mut Stroke> {
        self.stroke.as_deref_mut()
    }

    #[deprecated(since = "3.0.0", note = "Use stroke_mut()")]
    pub fn get_stroke_mut(&mut self) -> Option<&mut Stroke> {
        self.stroke_mut()
    }

    pub fn set_stroke(&mut self, value: Stroke) -> &mut Self {
        self.stroke = Some(Box::new(value));
        self
    }

    #[must_use]
    pub fn shadow(&self) -> Option<&Shadow> {
        self.shadow.as_deref()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shadow()")]
    pub fn get_shadow(&self) -> Option<&Shadow> {
        self.shadow()
    }

    pub fn shadow_mut(&mut self) -> Option<&mut Shadow> {
        self.shadow.as_deref_mut()
    }

    #[deprecated(since = "3.0.0", note = "Use shadow_mut()")]
    pub fn get_shadow_mut(&mut self) -> Option<&mut Shadow> {
        self.shadow_mut()
    }

    pub fn set_shadow(&mut self, value: Shadow) -> &mut Self {
        self.shadow = Some(Box::new(value));
        self
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use path()")]
    pub fn get_path(&self) -> Option<&Path> {
        self.path()
    }

    pub fn path_mut(&mut self) -> Option<&mut Path> {
        self.path.as_deref_mut()
    }

    #[deprecated(since = "3.0.0", note = "Use path_mut()")]
    pub fn get_path_mut(&mut self) -> Option<&mut Path> {
        self.path_mut()
    }

    pub fn set_path(&mut self, value: Path) -> &mut Self {
        self.path = Some(Box::new(value));
        self
    }

    #[must_use]
    pub fn text_box(&self) -> Option<&TextBox> {
        self.text_box.as_deref()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use text_box()")]
    pub fn get_text_box(&self) -> Option<&TextBox> {
        self.text_box()
    }

    pub fn text_box_mut(&mut self) -> Option<&mut TextBox> {
        self.text_box.as_deref_mut()
    }

    #[deprecated(since = "3.0.0", note = "Use text_box_mut()")]
    pub fn get_text_box_mut(&mut self) -> Option<&mut TextBox> {
        self.text_box_mut()
    }

    pub fn set_text_box(&mut self, value: TextBox) -> &mut Self {
        self.text_box = Some(Box::new(value));
        self
    }

    #[must_use]
    pub fn client_data(&self) -> &ClientData {
        &self.client_data
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use client_data()")]
    pub fn get_client_data(&self) -> &ClientData {
        self.client_data()
    }

    pub fn client_data_mut(&mut self) -> &mut ClientData {
        &mut self.client_data
    }

    #[deprecated(since = "3.0.0", note = "Use client_data_mut()")]
    pub fn get_client_data_mut(&mut self) -> &mut ClientData {
        self.client_data_mut()
    }

    pub fn set_client_data(&mut self, value: ClientData) -> &mut Self {
        self.client_data = value;
        self
    }

    #[must_use]
    pub fn optional_number(&self) -> i32 {
        self.optional_number.value()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use optional_number()")]
    pub fn get_optional_number(&self) -> i32 {
        self.optional_number()
    }

    pub fn set_optional_number(&mut self, value: i32) -> &mut Self {
        self.optional_number.set_value(value);
        self
    }

    #[must_use]
    pub fn coordinate_size(&self) -> &str {
        self.coordinate_size.value_str()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use coordinate_size()")]
    pub fn get_coordinate_size(&self) -> &str {
        self.coordinate_size()
    }

    pub fn set_coordinate_size<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.coordinate_size.set_value(value);
        self
    }

    /// The number of the shape `node` of `tree` (1025 of `_x0000_s1025`,
    /// its `o:spid` or else its `id`).
    pub(crate) fn shape_id_of(tree: &Tree, node: Node) -> Option<u32> {
        ["o:spid", "id"]
            .iter()
            .filter_map(|name| tree.attribute(node, name))
            .find_map(|v| v.strip_prefix("_x0000_s").and_then(|n| n.parse().ok()))
    }

    /// The shape read from the `v:shape` `node` of `tree` (`rels`: the
    /// relationships of the drawing, for its pictures).
    pub(crate) fn read_node(tree: &Tree, node: Node, rels: Option<&Relationships<'_>>) -> Self {
        let mut shape = Self::default();
        macro_rules! attribute {
            ($field:ident, $name:expr) => {
                if let Some(v) = tree.attribute(node, $name) {
                    shape.$field.set_value_string(v);
                }
            };
        }
        attribute!(r_type, "type");
        attribute!(style, "style");
        attribute!(filled, "filled");
        attribute!(fill_color, "fillcolor");
        attribute!(stroked, "stroked");
        attribute!(stroke_color, "strokecolor");
        attribute!(stroke_weight, "strokeweight");
        attribute!(inset_mode, "o:insetmode");
        attribute!(optional_number, "o:spt");
        attribute!(coordinate_size, "coordsize");
        shape.shape_id_read = Self::shape_id_of(tree, node);
        shape.has_spid = tree.attribute(node, "o:spid").is_some();
        shape.unknown.read_node_attributes(tree, node, &KNOWN);

        let mut unknown = UnknownReader::default();
        for child in tree.child_elements(node) {
            let name = tree.node_qname(child).unwrap_or_default();
            unknown.seen_named(name);
            match name {
                "v:fill" => {
                    let mut obj = Fill::default();
                    obj.read_node(tree, child, rels);
                    shape.set_fill(obj);
                }
                "v:stroke" => {
                    let mut obj = Stroke::default();
                    obj.read_node(tree, child);
                    shape.set_stroke(obj);
                }
                "v:shadow" => {
                    let mut obj = Shadow::default();
                    obj.read_node(tree, child);
                    shape.set_shadow(obj);
                }
                "v:path" => {
                    let mut obj = Path::default();
                    obj.read_node(tree, child);
                    shape.set_path(obj);
                }
                "v:textbox" => {
                    shape.set_text_box(TextBox::read_node(tree, child));
                }
                "v:imagedata" => {
                    let mut obj = ImageData::default();
                    obj.read_node(tree, child, rels);
                    shape.set_image_data(obj);
                }
                "x:ClientData" => {
                    let mut obj = ClientData::default();
                    obj.read_node(tree, child);
                    shape.set_client_data(obj);
                }
                _ => unknown.keep_node(tree, child),
            }
        }
        unknown.finish_into(&mut shape.unknown);
        shape
    }

    /// Its number as read (4097 of `_x0000_s4097`).
    pub(crate) fn shape_id_read(&self) -> Option<u32> {
        self.shape_id_read
    }

    /// Gives it the number `id` (written when no other shape has it).
    pub(crate) fn set_shape_id_read(&mut self, id: Option<u32>) {
        self.shape_id_read = id;
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        id: usize,
        rels: &mut crate::writer::relationships::PartRelationships,
    ) {
        // v:shape
        let id_str = format!("_x0000_s{id}");
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        attributes.push(("id", &id_str).into());
        if self.has_spid {
            attributes.push(("o:spid", &id_str).into());
        }
        if self.r_type.has_value() {
            attributes.push(("type", self.r_type.value_str()).into());
        }
        if self.style.has_value() {
            attributes.push(("style", self.style.value_str()).into());
        }
        if self.filled.has_value() {
            attributes.push(("filled", self.filled.value_string()).into());
        }
        if self.fill_color.has_value() {
            attributes.push(("fillcolor", self.fill_color.value_str()).into());
        }
        if self.stroked.has_value() {
            attributes.push(("stroked", self.stroked.value_string()).into());
        }
        if self.stroke_color.has_value() {
            attributes.push(("strokecolor", self.stroke_color.value_str()).into());
        }
        if self.stroke_weight.has_value() {
            attributes.push(("strokeweight", self.stroke_weight.value_str()).into());
        }
        if self.inset_mode.has_value() {
            attributes.push(("o:insetmode", self.inset_mode.value_string()).into());
        }
        let optional_number_str = self.optional_number.value_string();
        if self.optional_number.has_value() {
            attributes.push(("o:spt", &optional_number_str).into());
        }
        if self.coordinate_size.has_value() {
            attributes.push(("coordsize", self.coordinate_size.value_str()).into());
        }
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "v:shape", attributes, false);
        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // v:fill
        if let Some(v) = &self.fill {
            v.write_to(writer, rels);
            unknown.after(writer, "v:fill");
        }

        // v:stroke
        if let Some(v) = &self.stroke {
            v.write_to(writer);
            unknown.after(writer, "v:stroke");
        }

        // v:shadow
        if let Some(v) = &self.shadow {
            v.write_to(writer);
            unknown.after(writer, "v:shadow");
        }

        // v:path
        if let Some(v) = &self.path {
            v.write_to(writer);
            unknown.after(writer, "v:path");
        }

        // v:textbox
        if let Some(v) = &self.text_box {
            v.write_to(writer);
            unknown.after(writer, "v:textbox");
        }

        // v:imagedata
        if let Some(v) = &self.image_data {
            v.write_to(writer, rels);
            unknown.after(writer, "v:imagedata");
        }

        // x:ClientData
        self.client_data.write_to(writer);
        unknown.after(writer, "x:ClientData");

        unknown.finish(writer);
        write_end_tag(writer, "v:shape");
    }
}
impl Shape {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.client_data.shift_lines(edit);
    }
}
