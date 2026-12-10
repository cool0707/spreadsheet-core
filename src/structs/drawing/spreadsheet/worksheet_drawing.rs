// xdr:wsDr
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::Event,
};

use super::{
    AbsoluteAnchor,
    ConnectionShape,
    GraphicFrame,
    KeptAnchor,
    OneCellAnchor,
    Picture,
    Place,
    Shape,
    TwoCellAnchor,
};
use crate::{
    helper::const_str::{
        DRAWINGML_MAIN_NS,
        SHEET_DRAWING_NS,
    },
    structs::{
        Chart,
        Image,
        OleObjects,
        WriterManager,
        XlsxError,
        kept_parts::Shift,
        raw::RawRelationships,
    },
    traits::{
        AdjustmentCoordinate,
        AdjustmentCoordinateWithSheet,
    },
    writer::{
        driver::{
            write_end_tag,
            write_start_tag,
        },
        relationships::PartRelationships,
    },
};

/// A thing the drawing writes.
pub(crate) enum ToWrite<'a> {
    /// A chart from the model.
    Chart(&'a Chart),
    /// An anchor as it was read.
    Kept(&'a KeptAnchor),
    /// Anchors from the model, with the anchor read when it was changed
    /// since (whose relationships what the model keeps as read refers to).
    Image(&'a Image, Option<&'a KeptAnchor>),
    Two(&'a TwoCellAnchor, Option<&'a KeptAnchor>),
    One(&'a OneCellAnchor, Option<&'a KeptAnchor>),
    Absolute(&'a AbsoluteAnchor, Option<&'a KeptAnchor>),
}

impl<'a> ToWrite<'a> {
    /// The anchor read whose relationships are written with it.
    pub(crate) fn kept(&self) -> Option<&'a KeptAnchor> {
        match *self {
            Self::Kept(kept) => Some(kept),
            Self::Image(_, kept)
            | Self::Two(_, kept)
            | Self::One(_, kept)
            | Self::Absolute(_, kept) => kept,
            Self::Chart(_) => None,
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct WorksheetDrawing {
    image_collection:           Vec<Image>,
    chart_collection:           Vec<Chart>,
    one_cell_anchor_collection: Vec<OneCellAnchor>,
    two_cell_anchor_collection: Vec<TwoCellAnchor>,
    /// The objects placed at a point of the sheet.
    absolute_anchor_collection: Vec<AbsoluteAnchor>,
    /// The anchors that hold charts, as they were read.
    kept_anchor_collection:     Vec<KeptAnchor>,
}

impl WorksheetDrawing {
    #[inline]
    #[must_use]
    pub fn image_collection(&self) -> &[Image] {
        &self.image_collection
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use image_collection()")]
    pub fn get_image_collection(&self) -> &[Image] {
        self.image_collection()
    }

    #[inline]
    pub fn image_collection_mut(&mut self) -> &mut Vec<Image> {
        &mut self.image_collection
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_collection_mut()")]
    pub fn get_image_collection_mut(&mut self) -> &mut Vec<Image> {
        self.image_collection_mut()
    }

    #[inline]
    pub fn add_image(&mut self, value: Image) -> &mut Self {
        self.image_collection.push(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn image(&self, col: u32, row: u32) -> Option<&Image> {
        self.image_collection
            .iter()
            .find(|&image| image.col() == col - 1 && image.row() == row - 1)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use image()")]
    pub fn get_image(&self, col: &u32, row: &u32) -> Option<&Image> {
        self.image(*col, *row)
    }

    #[inline]
    pub fn image_mut(&mut self, col: u32, row: u32) -> Option<&mut Image> {
        self.image_collection
            .iter_mut()
            .find(|image| image.col() == col - 1 && image.row() == row - 1)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use image_mut()")]
    pub fn get_image_mut(&mut self, col: &u32, row: &u32) -> Option<&mut Image> {
        self.image_mut(*col, *row)
    }

    #[inline]
    #[must_use]
    pub fn images(&self, col: u32, row: u32) -> Vec<&Image> {
        self.image_collection
            .iter()
            .filter(|image| image.col() == col - 1 && image.row() == row - 1)
            .collect()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use images()")]
    pub fn get_images(&self, col: &u32, row: &u32) -> Vec<&Image> {
        self.images(*col, *row)
    }

    #[inline]
    pub fn images_mut(&mut self, col: u32, row: u32) -> Vec<&mut Image> {
        self.image_collection
            .iter_mut()
            .filter(|image| image.col() == col - 1 && image.row() == row - 1)
            .collect()
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use images_mut()")]
    pub fn get_images_mut(&mut self, col: &u32, row: &u32) -> Vec<&mut Image> {
        self.images_mut(*col, *row)
    }

    #[inline]
    #[must_use]
    pub fn chart_collection(&self) -> &[Chart] {
        &self.chart_collection
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use chart_collection()")]
    pub fn get_chart_collection(&self) -> &[Chart] {
        self.chart_collection()
    }

    #[inline]
    pub fn chart_collection_mut(&mut self) -> &mut Vec<Chart> {
        &mut self.chart_collection
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use chart_collection_mut()")]
    pub fn get_chart_collection_mut(&mut self) -> &mut Vec<Chart> {
        self.chart_collection_mut()
    }

    #[inline]
    pub fn add_chart_collection(&mut self, value: Chart) -> &mut Self {
        self.chart_collection.push(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn chart(&self, col: u32, row: u32) -> Option<&Chart> {
        self.chart_collection
            .iter()
            .find(|&chart| chart.col() == col - 1 && chart.row() == row - 1)
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use chart()")]
    pub fn get_chart(&self, col: &u32, row: &u32) -> Option<&Chart> {
        self.chart(*col, *row)
    }

    #[inline]
    pub fn chart_mut(&mut self, col: u32, row: u32) -> Option<&mut Chart> {
        self.chart_collection
            .iter_mut()
            .find(|chart| chart.col() == col - 1 && chart.row() == row - 1)
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use chart_mut()")]
    pub fn get_chart_mut(&mut self, col: &u32, row: &u32) -> Option<&mut Chart> {
        self.chart_mut(*col, *row)
    }

    #[must_use]
    pub fn charts(&self, col: u32, row: u32) -> Vec<&Chart> {
        self.chart_collection
            .iter()
            .filter(|chart| chart.col() == col - 1 && chart.row() == row - 1)
            .collect()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use charts()")]
    pub fn get_charts(&self, col: &u32, row: &u32) -> Vec<&Chart> {
        self.charts(*col, *row)
    }

    pub fn charts_mut(&mut self, col: u32, row: u32) -> Vec<&mut Chart> {
        self.chart_collection
            .iter_mut()
            .filter(|chart| chart.col() == col - 1 && chart.row() == row - 1)
            .collect()
    }

    #[deprecated(since = "3.0.0", note = "Use charts_mut()")]
    pub fn get_charts_mut(&mut self, col: &u32, row: &u32) -> Vec<&mut Chart> {
        self.charts_mut(*col, *row)
    }

    #[inline]
    #[must_use]
    pub fn one_cell_anchor_collection(&self) -> &[OneCellAnchor] {
        &self.one_cell_anchor_collection
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use one_cell_anchor_collection()")]
    pub fn get_one_cell_anchor_collection(&self) -> &[OneCellAnchor] {
        self.one_cell_anchor_collection()
    }

    #[inline]
    pub fn one_cell_anchor_collection_mut(&mut self) -> &mut Vec<OneCellAnchor> {
        &mut self.one_cell_anchor_collection
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use one_cell_anchor_collection_mut()")]
    pub fn get_one_cell_anchor_collection_mut(&mut self) -> &mut Vec<OneCellAnchor> {
        self.one_cell_anchor_collection_mut()
    }

    #[inline]
    pub fn add_one_cell_anchor_collection(&mut self, value: OneCellAnchor) -> &mut Self {
        self.one_cell_anchor_collection.push(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn two_cell_anchor_collection(&self) -> &[TwoCellAnchor] {
        &self.two_cell_anchor_collection
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use two_cell_anchor_collection()")]
    pub fn get_two_cell_anchor_collection(&self) -> &[TwoCellAnchor] {
        self.two_cell_anchor_collection()
    }

    #[inline]
    pub fn two_cell_anchor_collection_mut(&mut self) -> &mut Vec<TwoCellAnchor> {
        &mut self.two_cell_anchor_collection
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use two_cell_anchor_collection_mut()")]
    pub fn get_two_cell_anchor_collection_mut(&mut self) -> &mut Vec<TwoCellAnchor> {
        self.two_cell_anchor_collection_mut()
    }

    #[inline]
    pub fn add_two_cell_anchor_collection(&mut self, value: TwoCellAnchor) -> &mut Self {
        self.two_cell_anchor_collection.push(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn has_drawing_object(&self) -> bool {
        !self.chart_collection.is_empty()
            || !self.kept_anchor_collection.is_empty()
            || !self.image_collection.is_empty()
            || !self.one_cell_anchor_collection.is_empty()
            || !self.two_cell_anchor_collection.is_empty()
            || !self.absolute_anchor_collection.is_empty()
    }

    /// The objects placed at a point of the sheet (`xdr:absoluteAnchor`).
    #[inline]
    #[must_use]
    pub fn absolute_anchor_collection(&self) -> &[AbsoluteAnchor] {
        &self.absolute_anchor_collection
    }

    #[inline]
    pub fn absolute_anchor_collection_mut(&mut self) -> &mut Vec<AbsoluteAnchor> {
        &mut self.absolute_anchor_collection
    }

    /// The pictures the model writes for the anchors of shapes (of picture
    /// fills) and those at a point of the sheet (the pictures of images
    /// are those of `image_collection`).
    pub(crate) fn anchor_images(&self) -> Vec<&crate::structs::MediaObject> {
        let mut out = Vec::new();
        for a in &self.two_cell_anchor_collection {
            a.content.images(&mut out);
        }
        for a in &self.one_cell_anchor_collection {
            a.content.images(&mut out);
        }
        for a in &self.absolute_anchor_collection {
            a.content.images(&mut out);
        }
        out
    }

    /// The anchors as read: those kept alone, and those the model's
    /// anchors keep (with the parts they refer to: the charts and diagrams
    /// of their objects the model does not read).
    fn all_kept_mut(&mut self) -> Vec<&mut KeptAnchor> {
        let mut out: Vec<&mut KeptAnchor> = self.kept_anchor_collection.iter_mut().collect();
        for image in &mut self.image_collection {
            let k = if image.two_cell_anchor().is_some() {
                image
                    .two_cell_anchor_mut()
                    .and_then(TwoCellAnchor::kept_mut)
            } else {
                image
                    .one_cell_anchor_mut()
                    .and_then(OneCellAnchor::kept_mut)
            };
            out.extend(k);
        }
        out.extend(
            self.two_cell_anchor_collection
                .iter_mut()
                .filter_map(TwoCellAnchor::kept_mut),
        );
        out.extend(
            self.one_cell_anchor_collection
                .iter_mut()
                .filter_map(OneCellAnchor::kept_mut),
        );
        out.extend(
            self.absolute_anchor_collection
                .iter_mut()
                .filter_map(AbsoluteAnchor::kept_mut),
        );
        out
    }

    /// Renames a sheet in the references of the charts.
    pub(crate) fn rename_sheet(&mut self, rename: &crate::helper::sheet_rename::SheetRename) {
        for anchor in self.all_kept_mut() {
            anchor.rename_sheet(rename);
        }
        for chart in &mut self.chart_collection {
            chart.rename_sheet(rename);
        }
    }

    /// Rewrites the parts kept of the anchors and the charts.
    pub(crate) fn rewrite_xml(&mut self, rw: &mut dyn crate::helper::rewrite::XmlRewrite) {
        for anchor in self.all_kept_mut() {
            anchor.rewrite_xml(rw);
        }
        for chart in &mut self.chart_collection {
            chart.rewrite_kept(rw);
        }
    }

    /// The anchors holding the charts read from the file, kept as they were
    /// (with the parts of the charts) and written back as they were.
    #[inline]
    #[must_use]
    pub fn kept_anchor_collection(&self) -> &[KeptAnchor] {
        &self.kept_anchor_collection
    }

    #[inline]
    /// Lets go of the anchors of shapes and pictures kept as read, so that
    /// they are written from the model: for testing what the model leaves
    /// out.
    #[doc(hidden)]
    pub fn forget_kept_shapes(&mut self) {
        for image in &mut self.image_collection {
            if let Some(a) = image.two_cell_anchor_mut() {
                a.forget_kept();
            }
            if let Some(a) = image.one_cell_anchor_mut() {
                a.forget_kept();
            }
        }
        for a in &mut self.two_cell_anchor_collection {
            a.forget_kept();
        }
        for a in &mut self.one_cell_anchor_collection {
            a.forget_kept();
        }
        for a in &mut self.absolute_anchor_collection {
            a.forget_kept();
        }
    }

    pub(crate) fn kept_anchor_collection_mut(&mut self) -> &mut Vec<KeptAnchor> {
        &mut self.kept_anchor_collection
    }

    /// What the drawing writes, in the order it writes them: the order of
    /// the drawing read (the order drawn in, the last on top), then what was
    /// added since (charts, images, shapes of two cells, of one cell).
    pub(crate) fn to_write(&self) -> Vec<ToWrite<'_>> {
        let mut list: Vec<(Place, ToWrite<'_>)> = Vec::new();
        for chart in &self.chart_collection {
            let place = chart.two_cell_anchor().place;
            list.push((
                place,
                match chart.kept_unchanged() {
                    Some(kept) => ToWrite::Kept(kept),
                    None => ToWrite::Chart(chart),
                },
            ));
        }
        for kept in &self.kept_anchor_collection {
            list.push((kept.place, ToWrite::Kept(kept)));
        }
        for image in &self.image_collection {
            let place = image
                .two_cell_anchor()
                .map(|a| a.place)
                .or_else(|| image.one_cell_anchor().map(|a| a.place))
                .unwrap_or_default();
            list.push((
                place,
                match image.kept_unchanged() {
                    Some(kept) => ToWrite::Kept(kept),
                    None => ToWrite::Image(image, image.kept_changed()),
                },
            ));
        }
        for anchor in &self.two_cell_anchor_collection {
            list.push((
                anchor.place,
                match anchor.kept_unchanged() {
                    Some(kept) => ToWrite::Kept(kept),
                    None => ToWrite::Two(anchor, anchor.kept_changed()),
                },
            ));
        }
        for anchor in &self.one_cell_anchor_collection {
            list.push((
                anchor.place,
                match anchor.kept_unchanged() {
                    Some(kept) => ToWrite::Kept(kept),
                    None => ToWrite::One(anchor, anchor.kept_changed()),
                },
            ));
        }
        for anchor in &self.absolute_anchor_collection {
            list.push((
                anchor.place,
                match anchor.kept_unchanged() {
                    Some(kept) => ToWrite::Kept(kept),
                    None => ToWrite::Absolute(anchor, anchor.kept_changed()),
                },
            ));
        }
        // (Stable: those of no place in the order above.)
        list.sort_by_key(|(place, _)| place.0.unwrap_or(u32::MAX));
        list.into_iter().map(|(_, w)| w).collect()
    }

    /// The charts written from the model (those not read from a file, and
    /// those changed since), in the order `write_to` writes them.
    pub(crate) fn charts_to_write(&self) -> impl Iterator<Item = &Chart> {
        self.to_write().into_iter().filter_map(|w| match w {
            ToWrite::Chart(chart) => Some(chart),
            _ => None,
        })
    }

    #[must_use]
    pub fn graphic_frame_collection(&self) -> Vec<&GraphicFrame> {
        self.two_cell_anchor_collection
            .iter()
            .filter_map(|two_cell_anchor| two_cell_anchor.graphic_frame())
            .collect()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use graphic_frame_collection()")]
    pub fn get_graphic_frame_collection(&self) -> Vec<&GraphicFrame> {
        self.graphic_frame_collection()
    }

    pub fn graphic_frame_collection_mut(&mut self) -> Vec<&mut GraphicFrame> {
        self.two_cell_anchor_collection
            .iter_mut()
            .filter_map(|two_cell_anchor| two_cell_anchor.graphic_frame_mut())
            .collect()
    }

    #[deprecated(since = "3.0.0", note = "Use graphic_frame_collection_mut()")]
    pub fn get_graphic_frame_collection_mut(&mut self) -> Vec<&mut GraphicFrame> {
        self.graphic_frame_collection_mut()
    }

    #[must_use]
    pub fn shape_collection(&self) -> Vec<&Shape> {
        self.two_cell_anchor_collection
            .iter()
            .filter_map(|two_cell_anchor| two_cell_anchor.shape())
            .collect()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shape_collection()")]
    pub fn get_shape_collection(&self) -> Vec<&Shape> {
        self.shape_collection()
    }

    pub fn shape_collection_mut(&mut self) -> Vec<&mut Shape> {
        self.two_cell_anchor_collection
            .iter_mut()
            .filter_map(|two_cell_anchor| two_cell_anchor.shape_mut())
            .collect()
    }

    #[deprecated(since = "3.0.0", note = "Use shape_collection_mut()")]
    pub fn get_shape_collection_mut(&mut self) -> Vec<&mut Shape> {
        self.shape_collection_mut()
    }

    #[must_use]
    pub fn connection_shape_collection(&self) -> Vec<&ConnectionShape> {
        self.two_cell_anchor_collection
            .iter()
            .filter_map(|two_cell_anchor| two_cell_anchor.connection_shape())
            .collect()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use connection_shape_collection()")]
    pub fn get_connection_shape_collection(&self) -> Vec<&ConnectionShape> {
        self.connection_shape_collection()
    }

    pub fn connection_shape_collection_mut(&mut self) -> Vec<&mut ConnectionShape> {
        self.two_cell_anchor_collection
            .iter_mut()
            .filter_map(|two_cell_anchor| two_cell_anchor.connection_shape_mut())
            .collect()
    }

    #[deprecated(since = "3.0.0", note = "Use connection_shape_collection_mut()")]
    pub fn get_connection_shape_collection_mut(&mut self) -> Vec<&mut ConnectionShape> {
        self.connection_shape_collection_mut()
    }

    #[must_use]
    pub fn picture_collection(&self) -> Vec<&Picture> {
        self.two_cell_anchor_collection
            .iter()
            .filter_map(|two_cell_anchor| two_cell_anchor.picture())
            .collect()
    }

    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use picture_collection()")]
    pub fn get_picture_collection(&self) -> Vec<&Picture> {
        self.picture_collection()
    }

    pub fn one_cell_anchor_all_list(&mut self) -> Vec<&mut OneCellAnchor> {
        self.one_cell_anchor_collection
            .iter_mut()
            .chain(
                self.image_collection
                    .iter_mut()
                    .filter_map(|image| image.one_cell_anchor_mut()),
            )
            .collect()
    }

    #[deprecated(since = "3.0.0", note = "Use one_cell_anchor_all_list()")]
    pub fn get_one_cell_anchor_all_list(&mut self) -> Vec<&mut OneCellAnchor> {
        self.one_cell_anchor_all_list()
    }

    pub fn two_cell_anchor_all_list(&mut self) -> Vec<&mut TwoCellAnchor> {
        self.two_cell_anchor_collection
            .iter_mut()
            .chain(
                self.chart_collection
                    .iter_mut()
                    .map(Chart::two_cell_anchor_mut),
            )
            .chain(
                self.image_collection
                    .iter_mut()
                    .filter_map(|image| image.two_cell_anchor_mut()),
            )
            .collect()
    }

    #[deprecated(since = "3.0.0", note = "Use two_cell_anchor_all_list()")]
    pub fn get_two_cell_anchor_all_list(&mut self) -> Vec<&mut TwoCellAnchor> {
        self.two_cell_anchor_all_list()
    }

    pub fn picture_collection_mut(&mut self) -> Vec<&mut Picture> {
        self.two_cell_anchor_collection
            .iter_mut()
            .filter_map(|two_cell_anchor| two_cell_anchor.picture_mut())
            .collect()
    }

    #[deprecated(since = "3.0.0", note = "Use picture_collection_mut()")]
    pub fn get_picture_collection_mut(&mut self) -> Vec<&mut Picture> {
        self.picture_collection_mut()
    }

    /// Reads a child of the root of the drawing read (`xml`, as it is in the
    /// file), which was there at `place`, into the model: an anchor, or an
    /// `mc:AlternateContent` around one (that of an embedded object is the
    /// object's: the `ole_index`th of `ole_objects`).
    pub(crate) fn read_child(
        &mut self,
        xml: &[u8],
        place: Place,
        drawing_relationships: Option<&RawRelationships>,
        ole_objects: &mut OleObjects,
        ole_index: &mut usize,
    ) {
        let mut reader = Reader::from_reader(xml);
        reader.config_mut().trim_text(true);
        let mut is_alternate_content = false;
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let e = match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => e.into_owned(),
                Ok(Event::End(e)) => {
                    if e.name().into_inner() == b"mc:AlternateContent" {
                        is_alternate_content = false;
                    }
                    continue;
                }
                Ok(Event::Eof) | Err(_) => return,
                Ok(_) => continue,
            };
            match e.name().into_inner() {
                b"mc:AlternateContent" => {
                    is_alternate_content = true;
                }
                b"xdr:oneCellAnchor" | b"oneCellAnchor" => {
                    if is_alternate_content {
                        continue;
                    }
                    let mut obj = OneCellAnchor::default();
                    obj.set_attributes(&mut reader, &e, drawing_relationships);
                    obj.place = place;
                    // (An object the model does not read refers to what only
                    // the anchor read keeps: not without it.)
                    if obj.content.other.is_some() {
                        continue;
                    }
                    if obj.is_image() {
                        let mut image = Image::default();
                        image.set_one_cell_anchor(obj);
                        self.add_image(image);
                    } else {
                        self.add_one_cell_anchor_collection(obj);
                    }
                }
                b"xdr:twoCellAnchor" | b"twoCellAnchor" => {
                    let os = ole_objects.ole_object_mut();
                    if is_alternate_content && !os.is_empty() {
                        if let Some(o) = os.get_mut(*ole_index) {
                            o.two_cell_anchor_mut().set_is_alternate_content(true);
                            o.two_cell_anchor_mut().set_attributes(
                                &mut reader,
                                &e,
                                drawing_relationships,
                            );
                        }
                        *ole_index += 1;
                        continue;
                    }
                    let mut obj = TwoCellAnchor::default();
                    obj.set_attributes(&mut reader, &e, drawing_relationships);
                    obj.place = place;
                    if obj.content.other.is_some() {
                        continue;
                    }
                    if obj.is_support() {
                        if obj.is_chart() {
                            let mut chart = Chart::default();
                            chart.set_two_cell_anchor(obj);
                            self.add_chart_collection(chart);
                        } else if obj.is_image() {
                            let mut image = Image::default();
                            image.set_two_cell_anchor(obj);
                            self.add_image(image);
                        } else {
                            self.add_two_cell_anchor_collection(obj);
                        }
                    }
                }
                _ => (),
            }
        }
    }

    /// Adds the anchor of a shape or a picture read, which was at `place`.
    pub(crate) fn add_shape_anchor(&mut self, anchor: super::ShapeAnchor, place: Place) {
        match anchor {
            super::ShapeAnchor::Two(mut anchor) => {
                anchor.place = place;
                if anchor.is_image() {
                    let mut image = Image::default();
                    image.set_two_cell_anchor(anchor);
                    self.add_image(image);
                } else {
                    self.add_two_cell_anchor_collection(anchor);
                }
            }
            super::ShapeAnchor::One(mut anchor) => {
                anchor.place = place;
                if anchor.is_image() {
                    let mut image = Image::default();
                    image.set_one_cell_anchor(anchor);
                    self.add_image(image);
                } else {
                    self.add_one_cell_anchor_collection(anchor);
                }
            }
            super::ShapeAnchor::Absolute(mut anchor) => {
                anchor.place = place;
                self.absolute_anchor_collection.push(anchor);
            }
        }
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
        self.to_write()
            .into_iter()
            .map(|item| match item.kept() {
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

        for (n, item) in self.to_write().into_iter().enumerate() {
            // What is written as it was read refers to the relationships of
            // the anchor read by their ids read.
            let _ids =
                crate::tree::RelationshipIds::enter(renamed.get(n).cloned().unwrap_or_default());
            match item {
                ToWrite::Chart(chart) => chart.two_cell_anchor().write_to(writer, rels, 0),
                ToWrite::Kept(anchor) => anchor.write_to(writer),
                ToWrite::Image(image, _) => image.write_to(writer, rels),
                ToWrite::Two(anchor, _) => anchor.write_to(writer, rels, 0),
                ToWrite::One(anchor, _) => anchor.write_to(writer, rels),
                ToWrite::Absolute(anchor, _) => anchor.write_to(writer, rels),
            }
        }

        // mc:AlternateContent
        //        let mut ole_id = 1000 + 25;
        for ole_object in ole_objects.ole_object() {
            ole_object.two_cell_anchor().write_to(writer, rels, 0);
            //            ole_id += 1;
        }

        write_end_tag(writer, "xdr:wsDr");
    }
}
impl AdjustmentCoordinate for WorksheetDrawing {
    fn adjustment_insert_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        let shift = Shift {
            root_col: root_col_num,
            col:      offset_col_num,
            root_row: root_row_num,
            row:      offset_row_num,
            remove:   false,
        };
        for anchor in &mut self.kept_anchor_collection {
            anchor.move_position(&shift);
        }
        for anchor in &mut self.one_cell_anchor_collection {
            anchor.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        for anchor in &mut self.two_cell_anchor_collection {
            anchor.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        for chart in &mut self.chart_collection {
            chart.adjustment_insert_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        for image in &mut self.image_collection {
            image.adjustment_insert_coordinate(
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
        let shift = Shift {
            root_col: root_col_num,
            col:      offset_col_num,
            root_row: root_row_num,
            row:      offset_row_num,
            remove:   true,
        };
        self.kept_anchor_collection
            .retain(|k| !k.is_removed(&shift));
        for anchor in &mut self.kept_anchor_collection {
            anchor.move_position(&shift);
        }
        self.one_cell_anchor_collection.retain(|k| {
            !(k.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num))
        });
        for anchor in &mut self.one_cell_anchor_collection {
            anchor.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        self.two_cell_anchor_collection.retain(|k| {
            !(k.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num))
        });
        for anchor in &mut self.two_cell_anchor_collection {
            anchor.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        self.chart_collection.retain(|k| {
            !(k.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num))
        });
        for chart in &mut self.chart_collection {
            chart.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
        self.image_collection.retain(|k| {
            !(k.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num))
        });
        for image in &mut self.image_collection {
            image.adjustment_remove_coordinate(
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }
}
impl AdjustmentCoordinateWithSheet for WorksheetDrawing {
    fn adjustment_insert_coordinate_with_sheet(
        &mut self,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        // charts kept as they were read
        let shift = Shift {
            root_col: root_col_num,
            col:      offset_col_num,
            root_row: root_row_num,
            row:      offset_row_num,
            remove:   false,
        };
        for anchor in self.all_kept_mut() {
            anchor.adjust_references(sheet_name, &shift);
        }
        // chart
        for chart in &mut self.chart_collection {
            chart.adjustment_insert_coordinate_with_sheet(
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }

    fn adjustment_remove_coordinate_with_sheet(
        &mut self,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        // charts kept as they were read
        let shift = Shift {
            root_col: root_col_num,
            col:      offset_col_num,
            root_row: root_row_num,
            row:      offset_row_num,
            remove:   true,
        };
        for anchor in self.all_kept_mut() {
            anchor.adjust_references(sheet_name, &shift);
        }
        // chart
        for chart in &mut self.chart_collection {
            chart.adjustment_remove_coordinate_with_sheet(
                sheet_name,
                root_col_num,
                offset_col_num,
                root_row_num,
                offset_row_num,
            );
        }
    }
}
