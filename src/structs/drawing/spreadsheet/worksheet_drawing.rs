// xdr:wsDr
use std::io::Cursor;

use quick_xml::Writer;

use super::{
    AbsoluteAnchor,
    AlternateContent,
    ConnectionShape,
    DrawingAnchor,
    KeptAnchor,
    OneCellAnchor,
    Picture,
    Shape,
    TwoCellAnchor,
};
use crate::{
    helper::const_str::{
        DRAWINGML_MAIN_NS,
        SHEET_DRAWING_NS,
    },
    structs::{
        OleObjects,
        WriterManager,
        XlsxError,
    },
    writer::{
        driver::{
            write_end_tag,
            write_start_tag,
        },
        relationships::PartRelationships,
    },
};

/// A child of the drawing: an anchor, or the `mc:AlternateContent` of
/// anchors for the readers that know what it holds and for the others.
#[derive(Clone, Debug)]
pub enum DrawingItem {
    Anchor(DrawingAnchor),
    Alternate(AlternateContent),
}

impl DrawingItem {
    /// The anchor it is (not an `mc:AlternateContent`).
    #[inline]
    #[must_use]
    pub fn anchor(&self) -> Option<&DrawingAnchor> {
        match self {
            Self::Anchor(a) => Some(a),
            Self::Alternate(_) => None,
        }
    }

    #[inline]
    pub fn anchor_mut(&mut self) -> Option<&mut DrawingAnchor> {
        match self {
            Self::Anchor(a) => Some(a),
            Self::Alternate(_) => None,
        }
    }

    /// The `mc:AlternateContent` it is.
    #[inline]
    #[must_use]
    pub fn alternate(&self) -> Option<&AlternateContent> {
        match self {
            Self::Alternate(a) => Some(a),
            Self::Anchor(_) => None,
        }
    }

    #[inline]
    pub fn alternate_mut(&mut self) -> Option<&mut AlternateContent> {
        match self {
            Self::Alternate(a) => Some(a),
            Self::Anchor(_) => None,
        }
    }

    /// The anchor that tells of its object: itself, or the first of an
    /// `mc:AlternateContent`.
    #[must_use]
    pub fn first(&self) -> Option<&DrawingAnchor> {
        match self {
            Self::Anchor(a) => Some(a),
            Self::Alternate(a) => a.first(),
        }
    }

    pub(crate) fn kept(&self) -> Option<&KeptAnchor> {
        match self {
            Self::Anchor(a) => a.kept(),
            Self::Alternate(a) => a.kept(),
        }
    }

    pub(crate) fn kept_mut(&mut self) -> Option<&mut KeptAnchor> {
        match self {
            Self::Anchor(a) => a.kept_mut(),
            Self::Alternate(a) => a.kept_mut(),
        }
    }

    /// The anchor as it was read, while the model has not been changed.
    pub(crate) fn kept_unchanged(&self) -> Option<&KeptAnchor> {
        match self {
            Self::Anchor(a) => a.kept_unchanged(),
            Self::Alternate(a) => a.kept_unchanged(),
        }
    }

    /// The anchor read whose relationships are written with it.
    pub(crate) fn kept_written(&self) -> Option<&KeptAnchor> {
        match self {
            Self::Anchor(a) => a.kept_unchanged().or_else(|| a.kept_changed()),
            Self::Alternate(a) => a.kept_unchanged().or_else(|| a.kept_changed()),
        }
    }

    fn forget_kept(&mut self) {
        match self {
            Self::Anchor(a) => a.forget_kept(),
            Self::Alternate(a) => a.forget_kept(),
        }
    }

    fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>, rels: &mut PartRelationships) {
        if let Some(kept) = self.kept_unchanged() {
            kept.write_to(writer);
            return;
        }
        match self {
            Self::Anchor(a) => a.write_to(writer, rels),
            Self::Alternate(a) => a.write_to(writer, rels),
        }
    }

    fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        match self {
            Self::Anchor(a) => a.shift_lines(edit),
            Self::Alternate(a) => a.shift_lines(edit),
        }
    }

    fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        match self {
            Self::Anchor(a) => a.removed_by(edit),
            Self::Alternate(a) => a.removed_by(edit),
        }
    }
}

/// The drawing of a sheet: its anchors in the order of the part, which is
/// the order they are drawn in (the last on top).
#[derive(Clone, Default, Debug)]
pub struct WorksheetDrawing {
    items: Vec<DrawingItem>,
}

impl WorksheetDrawing {
    /// The children of the drawing, in the order drawn (the last on top).
    #[inline]
    #[must_use]
    pub fn items(&self) -> &[DrawingItem] {
        &self.items
    }

    #[inline]
    pub fn items_mut(&mut self) -> &mut Vec<DrawingItem> {
        &mut self.items
    }

    /// Puts an anchor over the others.
    #[inline]
    pub fn add_anchor(&mut self, value: DrawingAnchor) -> &mut Self {
        self.items.push(DrawingItem::Anchor(value));
        self
    }

    /// The anchors (those of `mc:AlternateContent` aside).
    pub fn anchors(&self) -> impl Iterator<Item = &DrawingAnchor> {
        self.items.iter().filter_map(DrawingItem::anchor)
    }

    pub fn anchors_mut(&mut self) -> impl Iterator<Item = &mut DrawingAnchor> {
        self.items.iter_mut().filter_map(DrawingItem::anchor_mut)
    }

    /// The anchors that hold a picture or a group.
    #[must_use]
    pub fn image_collection(&self) -> Vec<&DrawingAnchor> {
        self.anchors().filter(|a| a.is_image()).collect()
    }

    pub fn image_collection_mut(&mut self) -> Vec<&mut DrawingAnchor> {
        self.anchors_mut().filter(|a| a.is_image()).collect()
    }

    /// Puts a picture over the others ([`DrawingAnchor::new_image`]).
    #[inline]
    pub fn add_image(&mut self, value: DrawingAnchor) -> &mut Self {
        self.add_anchor(value)
    }

    /// The first picture whose top left corner is in the cell.
    #[must_use]
    pub fn image(&self, col: u32, row: u32) -> Option<&DrawingAnchor> {
        self.images(col, row).into_iter().next()
    }

    pub fn image_mut(&mut self, col: u32, row: u32) -> Option<&mut DrawingAnchor> {
        self.images_mut(col, row).into_iter().next()
    }

    /// The pictures whose top left corner is in the cell.
    #[must_use]
    pub fn images(&self, col: u32, row: u32) -> Vec<&DrawingAnchor> {
        self.anchors()
            .filter(|a| a.is_image() && a.from_marker().is_some_and(|m| m.col() == col - 1 && m.row() == row - 1))
            .collect()
    }

    pub fn images_mut(&mut self, col: u32, row: u32) -> Vec<&mut DrawingAnchor> {
        self.anchors_mut()
            .filter(|a| a.is_image() && a.from_marker().is_some_and(|m| m.col() == col - 1 && m.row() == row - 1))
            .collect()
    }

    /// The anchors at one cell (`xdr:oneCellAnchor`).
    #[must_use]
    pub fn one_cell_anchor_collection(&self) -> Vec<&OneCellAnchor> {
        self.anchors()
            .filter_map(|a| match a {
                DrawingAnchor::One(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    pub fn one_cell_anchor_collection_mut(&mut self) -> Vec<&mut OneCellAnchor> {
        self.anchors_mut()
            .filter_map(|a| match a {
                DrawingAnchor::One(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    #[inline]
    pub fn add_one_cell_anchor_collection(&mut self, value: OneCellAnchor) -> &mut Self {
        self.add_anchor(DrawingAnchor::One(value))
    }

    /// The anchors over two cells (`xdr:twoCellAnchor`).
    #[must_use]
    pub fn two_cell_anchor_collection(&self) -> Vec<&TwoCellAnchor> {
        self.anchors()
            .filter_map(|a| match a {
                DrawingAnchor::Two(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    pub fn two_cell_anchor_collection_mut(&mut self) -> Vec<&mut TwoCellAnchor> {
        self.anchors_mut()
            .filter_map(|a| match a {
                DrawingAnchor::Two(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    #[inline]
    pub fn add_two_cell_anchor_collection(&mut self, value: TwoCellAnchor) -> &mut Self {
        self.add_anchor(DrawingAnchor::Two(value))
    }

    #[inline]
    #[must_use]
    pub fn has_drawing_object(&self) -> bool {
        !self.items.is_empty()
    }

    /// The `mc:AlternateContent` elements of anchors: the hidden mirrors of
    /// the controls and of the embedded objects, the charts of the newer
    /// kinds, the slicers...
    #[must_use]
    pub fn alternate_content_collection(&self) -> Vec<&AlternateContent> {
        self.items.iter().filter_map(DrawingItem::alternate).collect()
    }

    pub fn alternate_content_collection_mut(&mut self) -> Vec<&mut AlternateContent> {
        self.items
            .iter_mut()
            .filter_map(DrawingItem::alternate_mut)
            .collect()
    }

    #[inline]
    pub fn add_alternate_content(&mut self, value: AlternateContent) -> &mut Self {
        self.items.push(DrawingItem::Alternate(value));
        self
    }

    /// The objects placed at a point of the sheet (`xdr:absoluteAnchor`).
    #[must_use]
    pub fn absolute_anchor_collection(&self) -> Vec<&AbsoluteAnchor> {
        self.anchors()
            .filter_map(|a| match a {
                DrawingAnchor::Absolute(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    pub fn absolute_anchor_collection_mut(&mut self) -> Vec<&mut AbsoluteAnchor> {
        self.anchors_mut()
            .filter_map(|a| match a {
                DrawingAnchor::Absolute(a) => Some(a),
                _ => None,
            })
            .collect()
    }

    /// The pictures the model writes for the anchors (of pictures, of the
    /// picture fills of shapes, of groups).
    pub(crate) fn anchor_images(&self) -> Vec<&crate::structs::MediaObject> {
        let mut out = Vec::new();
        for item in &self.items {
            match item {
                DrawingItem::Anchor(a) => a.content().images(&mut out),
                DrawingItem::Alternate(alternate) => {
                    for a in alternate.anchors() {
                        a.content().images(&mut out);
                    }
                }
            }
        }
        out
    }

    /// Rewrites the parts kept of the anchors.
    pub(crate) fn rewrite_xml(&mut self, rw: &mut dyn crate::helper::rewrite::XmlRewrite) {
        for anchor in self.items.iter_mut().filter_map(DrawingItem::kept_mut) {
            anchor.rewrite_xml(rw);
        }
    }

    /// Lets go of the anchors of shapes and pictures kept as read, so that
    /// they are written from the model: for testing what the model leaves
    /// out.
    #[doc(hidden)]
    pub fn forget_kept_shapes(&mut self) {
        for item in &mut self.items {
            item.forget_kept();
        }
    }

    /// The shapes of the anchors of two cells.
    #[must_use]
    pub fn shape_collection(&self) -> Vec<&Shape> {
        self.two_cell_anchor_collection()
            .into_iter()
            .filter_map(TwoCellAnchor::shape)
            .collect()
    }

    pub fn shape_collection_mut(&mut self) -> Vec<&mut Shape> {
        self.two_cell_anchor_collection_mut()
            .into_iter()
            .filter_map(TwoCellAnchor::shape_mut)
            .collect()
    }

    /// The connectors of the anchors of two cells.
    #[must_use]
    pub fn connection_shape_collection(&self) -> Vec<&ConnectionShape> {
        self.two_cell_anchor_collection()
            .into_iter()
            .filter_map(TwoCellAnchor::connection_shape)
            .collect()
    }

    pub fn connection_shape_collection_mut(&mut self) -> Vec<&mut ConnectionShape> {
        self.two_cell_anchor_collection_mut()
            .into_iter()
            .filter_map(TwoCellAnchor::connection_shape_mut)
            .collect()
    }

    /// The pictures of the anchors of two cells.
    #[must_use]
    pub fn picture_collection(&self) -> Vec<&Picture> {
        self.two_cell_anchor_collection()
            .into_iter()
            .filter_map(TwoCellAnchor::picture)
            .collect()
    }

    pub fn picture_collection_mut(&mut self) -> Vec<&mut Picture> {
        self.two_cell_anchor_collection_mut()
            .into_iter()
            .filter_map(TwoCellAnchor::picture_mut)
            .collect()
    }

    /// Adds the relationships of the anchors read that are written (as
    /// they were read, or those of the anchors the model writes) to those
    /// of the drawing (`rels`), before any other: with the ids read when
    /// they are free. Returns, for each anchor `write_to` writes, the ids
    /// read written with others.
    pub(crate) fn add_kept_relationships<W: std::io::Seek + std::io::Write>(
        &self,
        rels: &mut PartRelationships,
        writer_mng: &mut WriterManager<W>,
    ) -> Result<Vec<crate::writer::relationships::Renamed>, XlsxError> {
        self.items
            .iter()
            .map(|item| match item.kept_written() {
                Some(kept) => kept.add_relationships(rels, writer_mng),
                None => Ok(Vec::new()),
            })
            .collect()
    }

    /// Writes the drawing; `renamed`: what [`Self::add_kept_relationships`]
    /// returned.
    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        ole_objects: &OleObjects,
        rels: &mut PartRelationships,
        renamed: &[crate::writer::relationships::Renamed],
    ) {
        // xdr:wsDr
        let _declared = crate::tree::WrittenScope::enter(&[
            ("xdr", SHEET_DRAWING_NS),
            ("a", DRAWINGML_MAIN_NS),
        ]);
        write_start_tag(
            writer,
            "xdr:wsDr",
            vec![
                ("xmlns:xdr", SHEET_DRAWING_NS).into(),
                ("xmlns:a", DRAWINGML_MAIN_NS).into(),
            ],
            false,
        );

        for (n, item) in self.items.iter().enumerate() {
            // What is written as it was read refers to the relationships of
            // the anchor read by their ids read.
            let _ids =
                crate::tree::RelationshipIds::enter(renamed.get(n).cloned().unwrap_or_default());
            item.write_to(writer, rels);
        }

        // The mirrors of the embedded objects made with the model (those
        // read are among the objects above).
        for ole_object in ole_objects.ole_object() {
            if let Some(mirror) = ole_object.mirror() {
                mirror.write_to(writer, rels);
            }
        }

        write_end_tag(writer, "xdr:wsDr");
    }

    /// Moves the drawings with the rows or columns inserted or removed;
    /// those on the ones removed go.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        self.items.retain(|k| !k.removed_by(edit));
        for item in &mut self.items {
            item.shift_lines(edit);
        }
    }
}
