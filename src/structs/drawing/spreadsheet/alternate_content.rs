//! An `mc:AlternateContent` of a drawing: anchors for the programs that
//! know what an `mc:Choice` requires (`Requires="a14"`: the hidden mirror of
//! a control or of an embedded object; `cx1`: a chart of the newer kinds;
//! `sle15`: a slicer...), and in its `mc:Fallback` anchors for the others
//! (the picture of a chart, a shape saying what the object is; often none).
//! The anchors are the model's ([`DrawingAnchor`]), changed alike.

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
    AbsoluteAnchor,
    KeptAnchor,
    KeptShape,
    OneCellAnchor,
    Place,
    TwoCellAnchor,
};
use crate::{
    helper::const_str::{
        DRAWING_MAIN_NS,
        MC_NS,
    },
    structs::raw::RawRelationships,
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

/// An anchor of a drawing, however it is placed.
#[derive(Clone, Debug)]
pub enum DrawingAnchor {
    /// Over two cells (`xdr:twoCellAnchor`).
    Two(TwoCellAnchor),
    /// At one cell, of a size (`xdr:oneCellAnchor`).
    One(OneCellAnchor),
    /// At a point of the sheet (`xdr:absoluteAnchor`).
    Absolute(AbsoluteAnchor),
}

impl DrawingAnchor {
    /// What it holds.
    pub(crate) fn content(&self) -> &super::AnchorContent {
        match self {
            Self::Two(a) => &a.content,
            Self::One(a) => &a.content,
            Self::Absolute(a) => &a.content,
        }
    }

    pub(crate) fn content_mut(&mut self) -> &mut super::AnchorContent {
        match self {
            Self::Two(a) => &mut a.content,
            Self::One(a) => &mut a.content,
            Self::Absolute(a) => &mut a.content,
        }
    }

    /// Its shape, if it holds one.
    #[inline]
    #[must_use]
    pub fn shape(&self) -> Option<&super::Shape> {
        self.content().shape.as_deref()
    }

    /// Its shape, if it holds one.
    #[inline]
    pub fn shape_mut(&mut self) -> Option<&mut super::Shape> {
        self.content_mut().shape.as_deref_mut()
    }

    /// Its picture, if it holds one.
    #[inline]
    #[must_use]
    pub fn picture(&self) -> Option<&super::Picture> {
        self.content().picture.as_deref()
    }

    /// Its picture, if it holds one.
    #[inline]
    pub fn picture_mut(&mut self) -> Option<&mut super::Picture> {
        self.content_mut().picture.as_deref_mut()
    }

    /// Its group, if it holds one.
    #[inline]
    #[must_use]
    pub fn group_shape(&self) -> Option<&super::GroupShape> {
        self.content().group_shape.as_deref()
    }

    /// Its group, if it holds one.
    #[inline]
    pub fn group_shape_mut(&mut self) -> Option<&mut super::GroupShape> {
        self.content_mut().group_shape.as_deref_mut()
    }

    /// Reads the anchor `e` (just read by `reader`; `None` for an element
    /// that is not one).
    pub(crate) fn read<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        e: &BytesStart,
        rels: Option<&RawRelationships>,
    ) -> Option<Self> {
        Some(match e.local_name().into_inner() {
            b"twoCellAnchor" => {
                let mut anchor = TwoCellAnchor::default();
                anchor.set_attributes(reader, e, rels);
                Self::Two(anchor)
            }
            b"oneCellAnchor" => {
                let mut anchor = OneCellAnchor::default();
                anchor.set_attributes(reader, e, rels);
                Self::One(anchor)
            }
            b"absoluteAnchor" => {
                let mut anchor = AbsoluteAnchor::default();
                anchor.set_attributes(reader, e, rels);
                Self::Absolute(anchor)
            }
            _ => return None,
        })
    }

    /// Reads the anchor `e`, its chart's frame kept as read (not read into
    /// the model).
    pub(crate) fn read_without_charts<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        e: &BytesStart,
        rels: Option<&RawRelationships>,
    ) -> Option<Self> {
        if e.local_name().into_inner() == b"twoCellAnchor" {
            let mut anchor = TwoCellAnchor::default();
            anchor.read_with(reader, e, rels, false);
            return Some(Self::Two(anchor));
        }
        Self::read(reader, e, rels)
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut PartRelationships,
    ) {
        match self {
            Self::Two(a) => a.write_to(writer, rels, 0),
            Self::One(a) => a.write_to(writer, rels),
            Self::Absolute(a) => a.write_to(writer, rels),
        }
    }

    /// Where it was in the drawing read.
    pub(crate) fn set_place(&mut self, place: Place) {
        match self {
            Self::Two(a) => a.place = place,
            Self::One(a) => a.place = place,
            Self::Absolute(a) => a.place = place,
        }
    }
}

/// The anchors for one kind of reader: of an `mc:Choice` (with what it
/// requires), or of the `mc:Fallback`.
#[derive(Clone, Debug, Default)]
pub struct AlternateAnchors {
    /// The prefixes of the namespaces a program must know to read the
    /// anchors (`a14`; of an `mc:Choice`).
    requires:   String,
    /// The namespaces the element declares (those `requires` names).
    namespaces: Vec<(String, String)>,
    anchors:    Vec<DrawingAnchor>,
}

impl AlternateAnchors {
    /// Anchors for the programs that know the namespaces `namespaces`
    /// (prefix, namespace), which an `mc:Choice` requires.
    #[must_use]
    pub fn new(namespaces: &[(&str, &str)], anchors: Vec<DrawingAnchor>) -> Self {
        Self {
            requires: namespaces
                .iter()
                .map(|(p, _)| *p)
                .collect::<Vec<_>>()
                .join(" "),
            namespaces: namespaces
                .iter()
                .map(|(p, n)| ((*p).to_string(), (*n).to_string()))
                .collect(),
            anchors,
        }
    }

    /// The prefixes of the namespaces required (`a14`).
    #[must_use]
    pub fn requires(&self) -> &str {
        &self.requires
    }

    #[must_use]
    pub fn anchors(&self) -> &[DrawingAnchor] {
        &self.anchors
    }

    pub fn anchors_mut(&mut self) -> &mut Vec<DrawingAnchor> {
        &mut self.anchors
    }

    /// Reads the anchors of `e` (an `mc:Choice` or `mc:Fallback` just read
    /// by `reader`; `empty`: of no content).
    fn read<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty: bool,
        rels: Option<&RawRelationships>,
    ) -> Self {
        let mut out = Self::default();
        for a in e.attributes().with_checks(false).flatten() {
            let key = a.key.into_inner();
            let value = String::from_utf8_lossy(&a.value).into_owned();
            if key == b"Requires" {
                out.requires = value;
            } else if let Some(prefix) = key.strip_prefix(b"xmlns:") {
                out.namespaces
                    .push((String::from_utf8_lossy(prefix).into_owned(), value));
            }
        }
        if empty {
            return out;
        }
        let _scope = crate::tree::NamespaceScope::enter(e);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(c)) => {
                    let c = c.into_owned();
                    // (A chart's frame is kept as read, with the part of
                    // the chart: the model writes the charts it reads
                    // with those of the drawing.)
                    match DrawingAnchor::read_without_charts(reader, &c, rels) {
                        Some(anchor) => out.anchors.push(anchor),
                        // (Not an anchor: left out.)
                        None => {
                            reader.read_to_end_into(c.name(), &mut Vec::new()).ok();
                        }
                    }
                }
                Ok(Event::End(_) | Event::Eof) | Err(_) => break,
                Ok(_) => {}
            }
        }
        out
    }

    fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut PartRelationships,
        tag: &str,
    ) {
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        let declared: Vec<(String, String)> = self
            .namespaces
            .iter()
            .map(|(p, n)| (format!("xmlns:{p}"), n.clone()))
            .collect();
        for (k, v) in &declared {
            attributes.push((k.as_str(), v.as_str()).into());
        }
        if tag == "mc:Choice" {
            attributes.push(("Requires", self.requires.as_str()).into());
        }
        if self.anchors.is_empty() {
            write_start_tag(writer, tag, attributes, true);
            return;
        }
        write_start_tag(writer, tag, attributes, false);
        {
            let names: Vec<(&str, &str)> = self
                .namespaces
                .iter()
                .map(|(p, n)| (p.as_str(), n.as_str()))
                .collect();
            let _declared = crate::tree::WrittenScope::add(&names);
            for anchor in &self.anchors {
                anchor.write_to(writer, rels);
            }
        }
        write_end_tag(writer, tag);
    }
}

/// An `mc:AlternateContent` of a drawing (see the module).
#[derive(Clone, Debug, Default)]
pub struct AlternateContent {
    /// Its `mc:Choice` elements (Excel writes one).
    choices:          Vec<AlternateAnchors>,
    /// Its `mc:Fallback` (`None`: it has none).
    fallback:         Option<AlternateAnchors>,
    /// It as it was read, written while the model is not changed.
    kept:             KeptShape,
    /// Where it was in the drawing read.
    pub(crate) place: Place,
}

impl AlternateContent {
    /// The mirror of a control (or of an embedded object) as Excel 2010
    /// and later write it: `anchor` in an `mc:Choice` that requires `a14`,
    /// and an empty `mc:Fallback`.
    pub(crate) fn mirror_of(anchor: DrawingAnchor) -> Self {
        Self::new(
            AlternateAnchors::new(&[("a14", DRAWING_MAIN_NS)], vec![anchor]),
            Some(AlternateAnchors::default()),
        )
    }

    /// The anchors `choice` for the programs that know what it requires,
    /// and `fallback` for the others (`None`: no `mc:Fallback`).
    #[must_use]
    pub fn new(choice: AlternateAnchors, fallback: Option<AlternateAnchors>) -> Self {
        Self {
            choices: vec![choice],
            fallback,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn choices(&self) -> &[AlternateAnchors] {
        &self.choices
    }

    pub fn choices_mut(&mut self) -> &mut Vec<AlternateAnchors> {
        &mut self.choices
    }

    #[must_use]
    pub fn fallback(&self) -> Option<&AlternateAnchors> {
        self.fallback.as_ref()
    }

    pub fn fallback_mut(&mut self) -> Option<&mut AlternateAnchors> {
        self.fallback.as_mut()
    }

    /// Every anchor: of the choices, then of the fallback.
    pub fn anchors(&self) -> impl Iterator<Item = &DrawingAnchor> {
        self.choices
            .iter()
            .chain(&self.fallback)
            .flat_map(|c| &c.anchors)
    }

    pub fn anchors_mut(&mut self) -> impl Iterator<Item = &mut DrawingAnchor> {
        self.choices
            .iter_mut()
            .chain(&mut self.fallback)
            .flat_map(|c| &mut c.anchors)
    }

    /// The anchor that stands for it (that of its first choice; else of
    /// its fallback): its object's id and name are the object's.
    #[must_use]
    pub fn first(&self) -> Option<&DrawingAnchor> {
        self.anchors().next()
    }

    pub(crate) fn first_mut(&mut self) -> Option<&mut DrawingAnchor> {
        self.anchors_mut().next()
    }

    /// Reads an `mc:AlternateContent` of a drawing from its XML (`xml`, as
    /// it is in the file). `None` when it is not one, or holds no anchor.
    pub(crate) fn read(xml: &[u8], rels: Option<&RawRelationships>) -> Option<Self> {
        let mut reader = Reader::from_reader(xml);
        reader.config_mut().trim_text(true);
        let start = loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => break e.into_owned(),
                Ok(Event::Eof | Event::Empty(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        };
        if start.local_name().into_inner() != b"AlternateContent" {
            return None;
        }
        let _scope = crate::tree::NamespaceScope::enter(&start);
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut out = Self::default();
            let mut buf = Vec::new();
            loop {
                buf.clear();
                let (e, empty) = match reader.read_event_into(&mut buf) {
                    Ok(Event::Start(e)) => (e.into_owned(), false),
                    Ok(Event::Empty(e)) => (e.into_owned(), true),
                    Ok(Event::End(_) | Event::Eof) | Err(_) => break,
                    Ok(_) => continue,
                };
                match e.local_name().into_inner() {
                    b"Choice" => {
                        out.choices
                            .push(AlternateAnchors::read(&mut reader, &e, empty, rels));
                    }
                    b"Fallback" if out.fallback.is_none() => {
                        out.fallback = Some(AlternateAnchors::read(&mut reader, &e, empty, rels));
                    }
                    _ if !empty => {
                        reader.read_to_end_into(e.name(), &mut Vec::new()).ok();
                    }
                    _ => {}
                }
            }
            out
        }))
        .ok()?;
        out.first().is_some().then_some(out)
    }

    /// Keeps it as it was read, for writing while the model is not
    /// changed.
    pub(crate) fn set_kept(&mut self, kept: KeptAnchor) {
        let hash = KeptShape::hash_of(self);
        self.kept.set(kept, hash);
    }

    pub(crate) fn kept_unchanged(&self) -> Option<&KeptAnchor> {
        self.kept.unchanged(KeptShape::hash_of(self))
    }

    /// It as it was read, when the model was changed since: what its
    /// anchors hold that the model does not read refers to its
    /// relationships.
    pub(crate) fn kept_changed(&self) -> Option<&KeptAnchor> {
        self.kept_unchanged()
            .is_none()
            .then(|| self.kept.anchor())
            .flatten()
    }

    /// It as it was read (whether the model was changed or not).
    pub(crate) fn kept(&self) -> Option<&KeptAnchor> {
        self.kept.anchor()
    }

    pub(crate) fn kept_mut(&mut self) -> Option<&mut KeptAnchor> {
        self.kept.kept_mut()
    }

    /// Writes it from the model only.
    pub(crate) fn forget_kept(&mut self) {
        self.kept.forget();
    }

    /// Changes the model, still written as read when it was before and
    /// `f` changed nothing the model writes otherwise than read (the
    /// relationships of what was kept).
    pub(crate) fn change_kept(&mut self, f: impl FnOnce(&mut KeptAnchor)) {
        let unchanged = self.kept_unchanged().is_some();
        if let Some(k) = self.kept.kept_mut() {
            f(k);
        }
        let hash = KeptShape::hash_of(self);
        self.kept.rehash(unchanged, hash);
    }

    pub(crate) fn write_to(
        &self,
        writer: &mut Writer<Cursor<Vec<u8>>>,
        rels: &mut PartRelationships,
    ) {
        write_start_tag(
            writer,
            "mc:AlternateContent",
            vec![("xmlns:mc", MC_NS).into()],
            false,
        );
        {
            let _declared = crate::tree::WrittenScope::add(&[("mc", MC_NS)]);
            for choice in &self.choices {
                choice.write_to(writer, rels, "mc:Choice");
            }
            if let Some(fallback) = &self.fallback {
                fallback.write_to(writer, rels, "mc:Fallback");
            }
        }
        write_end_tag(writer, "mc:AlternateContent");
    }
}

impl AdjustmentCoordinate for AlternateContent {
    fn adjustment_insert_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        for anchor in self.anchors_mut() {
            match anchor {
                DrawingAnchor::Two(a) => a.adjustment_insert_coordinate(
                    root_col_num,
                    offset_col_num,
                    root_row_num,
                    offset_row_num,
                ),
                DrawingAnchor::One(a) => a.adjustment_insert_coordinate(
                    root_col_num,
                    offset_col_num,
                    root_row_num,
                    offset_row_num,
                ),
                DrawingAnchor::Absolute(_) => {}
            }
        }
    }

    fn adjustment_remove_coordinate(
        &mut self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        for anchor in self.anchors_mut() {
            match anchor {
                DrawingAnchor::Two(a) => a.adjustment_remove_coordinate(
                    root_col_num,
                    offset_col_num,
                    root_row_num,
                    offset_row_num,
                ),
                DrawingAnchor::One(a) => a.adjustment_remove_coordinate(
                    root_col_num,
                    offset_col_num,
                    root_row_num,
                    offset_row_num,
                ),
                DrawingAnchor::Absolute(_) => {}
            }
        }
    }

    /// Whether it goes with the rows or columns removed: when the anchor
    /// that stands for it does.
    fn is_remove_coordinate(
        &self,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) -> bool {
        match self.first() {
            Some(DrawingAnchor::Two(a)) => {
                a.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num)
            }
            Some(DrawingAnchor::One(a)) => {
                a.is_remove_coordinate(root_col_num, offset_col_num, root_row_num, offset_row_num)
            }
            _ => false,
        }
    }
}

impl AdjustmentCoordinateWithSheet for AlternateContent {
    fn adjustment_insert_coordinate_with_sheet(
        &mut self,
        sheet_name: &str,
        root_col_num: u32,
        offset_col_num: u32,
        root_row_num: u32,
        offset_row_num: u32,
    ) {
        for anchor in self.anchors_mut() {
            if let DrawingAnchor::Two(a) = anchor {
                a.adjustment_insert_coordinate_with_sheet(
                    sheet_name,
                    root_col_num,
                    offset_col_num,
                    root_row_num,
                    offset_row_num,
                );
            }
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
        for anchor in self.anchors_mut() {
            if let DrawingAnchor::Two(a) = anchor {
                a.adjustment_remove_coordinate_with_sheet(
                    sheet_name,
                    root_col_num,
                    offset_col_num,
                    root_row_num,
                    offset_row_num,
                );
            }
        }
    }
}
