use std::io::Cursor;

use quick_xml::Writer;

use super::{
    Anchor,
    AutoFill,
    AutoSizePicture,
    ClipboardFormat,
    CommentColumnTarget,
    CommentRowTarget,
    MoveWithCells,
    ObjectValues,
    ResizeWithCells,
    Visible,
};
use crate::{
    structs::EnumValue,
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
pub struct ClientData {
    object_type:           EnumValue<ObjectValues>,
    move_with_cells:       Option<MoveWithCells>,
    resize_with_cells:     Option<ResizeWithCells>,
    anchor:                Anchor,
    auto_fill:             Option<AutoFill>,
    comment_row_target:    Option<CommentRowTarget>,
    comment_column_target: Option<CommentColumnTarget>,
    visible:               Option<Visible>,
    clipboard_format:      Option<ClipboardFormat>,
    auto_size_picture:     Option<AutoSizePicture>,
    /// The attributes and children it does not read (the alignment of the
    /// text of a note, what a control has...).
    unknown:               Unknown,
}

impl ClientData {
    #[inline]
    #[must_use]
    pub fn object_type(&self) -> &ObjectValues {
        self.object_type.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use object_type()")]
    pub fn get_object_type(&self) -> &ObjectValues {
        self.object_type()
    }

    #[inline]
    pub fn set_object_type(&mut self, value: ObjectValues) -> &mut Self {
        self.object_type.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn move_with_cells(&self) -> Option<&MoveWithCells> {
        self.move_with_cells.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use move_with_cells()")]
    pub fn get_move_with_cells(&self) -> Option<&MoveWithCells> {
        self.move_with_cells()
    }

    #[inline]
    pub fn move_with_cells_mut(&mut self) -> Option<&mut MoveWithCells> {
        self.move_with_cells.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use move_with_cells_mut()")]
    pub fn get_move_with_cells_mut(&mut self) -> Option<&mut MoveWithCells> {
        self.move_with_cells_mut()
    }

    #[inline]
    pub fn set_move_with_cells(&mut self, value: MoveWithCells) -> &mut Self {
        self.move_with_cells = Some(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn resize_with_cells(&self) -> Option<&ResizeWithCells> {
        self.resize_with_cells.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use resize_with_cells()")]
    pub fn get_resize_with_cells(&self) -> Option<&ResizeWithCells> {
        self.resize_with_cells()
    }

    #[inline]
    pub fn resize_with_cells_mut(&mut self) -> Option<&mut ResizeWithCells> {
        self.resize_with_cells.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use resize_with_cells_mut()")]
    pub fn get_resize_with_cells_mut(&mut self) -> Option<&mut ResizeWithCells> {
        self.resize_with_cells_mut()
    }

    #[inline]
    pub fn set_resize_with_cells(&mut self, value: ResizeWithCells) -> &mut Self {
        self.resize_with_cells = Some(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn anchor(&self) -> &Anchor {
        &self.anchor
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use anchor()")]
    pub fn get_anchor(&self) -> &Anchor {
        self.anchor()
    }

    #[inline]
    pub fn anchor_mut(&mut self) -> &mut Anchor {
        &mut self.anchor
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use anchor_mut()")]
    pub fn get_anchor_mut(&mut self) -> &mut Anchor {
        self.anchor_mut()
    }

    #[inline]
    pub fn set_anchor(&mut self, value: Anchor) -> &mut Self {
        self.anchor = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn auto_fill(&self) -> Option<&AutoFill> {
        self.auto_fill.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use auto_fill()")]
    pub fn get_auto_fill(&self) -> Option<&AutoFill> {
        self.auto_fill()
    }

    #[inline]
    pub fn auto_fill_mut(&mut self) -> Option<&mut AutoFill> {
        self.auto_fill.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use auto_fill_mut()")]
    pub fn get_auto_fill_mut(&mut self) -> Option<&mut AutoFill> {
        self.auto_fill_mut()
    }

    #[inline]
    pub fn set_auto_fill(&mut self, value: AutoFill) -> &mut Self {
        self.auto_fill = Some(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn comment_row_target(&self) -> Option<&CommentRowTarget> {
        self.comment_row_target.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use value()")]
    pub fn get_comment_row_target(&self) -> Option<&CommentRowTarget> {
        self.comment_row_target()
    }

    #[inline]
    pub fn comment_row_target_mut(&mut self) -> Option<&mut CommentRowTarget> {
        self.comment_row_target.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use comment_row_target_mut()")]
    pub fn get_comment_row_target_mut(&mut self) -> Option<&mut CommentRowTarget> {
        self.comment_row_target_mut()
    }

    #[inline]
    pub fn set_comment_row_target(&mut self, value: CommentRowTarget) -> &mut Self {
        self.comment_row_target = Some(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn comment_column_target(&self) -> Option<&CommentColumnTarget> {
        self.comment_column_target.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use comment_column_target()")]
    pub fn get_comment_column_target(&self) -> Option<&CommentColumnTarget> {
        self.comment_column_target()
    }

    #[inline]
    pub fn comment_column_target_mut(&mut self) -> Option<&mut CommentColumnTarget> {
        self.comment_column_target.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use comment_column_target_mut()")]
    pub fn get_comment_column_target_mut(&mut self) -> Option<&mut CommentColumnTarget> {
        self.comment_column_target_mut()
    }

    #[inline]
    pub fn set_comment_column_target(&mut self, value: CommentColumnTarget) -> &mut Self {
        self.comment_column_target = Some(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn visible(&self) -> Option<&Visible> {
        self.visible.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use visible()")]
    pub fn get_visible(&self) -> Option<&Visible> {
        self.visible()
    }

    #[inline]
    pub fn visible_mut(&mut self) -> Option<&mut Visible> {
        self.visible.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use visible_mut()")]
    pub fn get_visible_mut(&mut self) -> Option<&mut Visible> {
        self.visible_mut()
    }

    #[inline]
    pub fn set_visible(&mut self, value: Visible) -> &mut Self {
        self.visible = Some(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn clipboard_format(&self) -> Option<&ClipboardFormat> {
        self.clipboard_format.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use clipboard_format()")]
    pub fn get_clipboard_format(&self) -> Option<&ClipboardFormat> {
        self.clipboard_format()
    }

    #[inline]
    pub fn clipboard_format_mut(&mut self) -> Option<&mut ClipboardFormat> {
        self.clipboard_format.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use clipboard_format_mut()")]
    pub fn get_clipboard_format_mut(&mut self) -> Option<&mut ClipboardFormat> {
        self.clipboard_format_mut()
    }

    #[inline]
    pub fn set_clipboard_format(&mut self, value: ClipboardFormat) -> &mut Self {
        self.clipboard_format = Some(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn auto_size_picture(&self) -> Option<&AutoSizePicture> {
        self.auto_size_picture.as_ref()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use auto_size_picture()")]
    pub fn get_auto_size_picture(&self) -> Option<&AutoSizePicture> {
        self.auto_size_picture()
    }

    #[inline]
    pub fn auto_size_picture_mut(&mut self) -> Option<&mut AutoSizePicture> {
        self.auto_size_picture.as_mut()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use auto_size_picture_mut()")]
    pub fn get_auto_size_picture_mut(&mut self) -> Option<&mut AutoSizePicture> {
        self.auto_size_picture_mut()
    }

    #[inline]
    pub fn set_auto_size_picture(&mut self, value: AutoSizePicture) -> &mut Self {
        self.auto_size_picture = Some(value);
        self
    }

    /// Reads the element `node` of `tree`.
    pub(crate) fn read_node(&mut self, tree: &Tree, node: Node) {
        if let Some(v) = tree.attribute(node, "ObjectType") {
            self.object_type.set_value_string(v);
        }
        self.unknown
            .read_node_attributes(tree, node, &["ObjectType"]);
        let mut unknown = UnknownReader::default();
        for child in tree.child_elements(node) {
            let name = tree.node_qname(child).unwrap_or_default();
            unknown.seen_named(name);
            match name {
                "x:MoveWithCells" => {
                    let mut obj = MoveWithCells::default();
                    obj.read_node(tree, child);
                    self.set_move_with_cells(obj);
                }
                "x:SizeWithCells" => {
                    let mut obj = ResizeWithCells::default();
                    obj.read_node(tree, child);
                    self.set_resize_with_cells(obj);
                }
                "x:Anchor" => {
                    let mut obj = Anchor::default();
                    obj.read_node(tree, child);
                    self.set_anchor(obj);
                }
                "x:AutoFill" => {
                    let mut obj = AutoFill::default();
                    obj.read_node(tree, child);
                    self.set_auto_fill(obj);
                }
                "x:Row" => {
                    let mut obj = CommentRowTarget::default();
                    obj.read_node(tree, child);
                    self.set_comment_row_target(obj);
                }
                "x:Column" => {
                    let mut obj = CommentColumnTarget::default();
                    obj.read_node(tree, child);
                    self.set_comment_column_target(obj);
                }
                "x:Visible" => {
                    let mut obj = Visible::default();
                    obj.read_node(tree, child);
                    self.set_visible(obj);
                }
                "x:CF" => {
                    let mut obj = ClipboardFormat::default();
                    obj.read_node(tree, child);
                    self.set_clipboard_format(obj);
                }
                "x:AutoPict" => {
                    let mut obj = AutoSizePicture::default();
                    obj.read_node(tree, child);
                    self.set_auto_size_picture(obj);
                }
                _ => unknown.keep_node(tree, child),
            }
        }
        unknown.finish_into(&mut self.unknown);
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // x:ClientData
        let mut attributes: crate::structs::AttrCollection =
            vec![("ObjectType", self.object_type.value_string()).into()];
        self.unknown.write_attributes(&mut attributes);
        write_start_tag(writer, "x:ClientData", attributes, false);
        let mut unknown = self.unknown.writer();
        unknown.start(writer);

        // x:MoveWithCells
        if let Some(v) = &self.move_with_cells {
            v.write_to(writer);
            unknown.after(writer, "x:MoveWithCells");
        }

        // x:SizeWithCells
        if let Some(v) = &self.resize_with_cells {
            v.write_to(writer);
            unknown.after(writer, "x:SizeWithCells");
        }

        // x:Anchor
        self.anchor.write_to(writer);
        unknown.after(writer, "x:Anchor");

        // x:AutoFill
        if let Some(v) = &self.auto_fill {
            v.write_to(writer);
            unknown.after(writer, "x:AutoFill");
        }

        // x:Row
        if let Some(v) = &self.comment_row_target {
            v.write_to(writer);
            unknown.after(writer, "x:Row");
        }

        // x:Column
        if let Some(v) = &self.comment_column_target {
            v.write_to(writer);
            unknown.after(writer, "x:Column");
        }

        // x:Visible
        if let Some(v) = &self.visible {
            v.write_to(writer);
            unknown.after(writer, "x:Visible");
        }

        // x:CF
        if let Some(v) = &self.clipboard_format {
            v.write_to(writer);
            unknown.after(writer, "x:CF");
        }

        // x:AutoPict
        if let Some(v) = &self.auto_size_picture {
            v.write_to(writer);
            unknown.after(writer, "x:AutoPict");
        }

        unknown.finish(writer);
        write_end_tag(writer, "x:ClientData");
    }
}
impl ClientData {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.anchor.shift_lines(edit);
        if let Some(v) = &mut self.comment_column_target {
            v.shift_lines(edit);
        }
        if let Some(v) = &mut self.comment_row_target {
            v.shift_lines(edit);
        }
    }
}
