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
    MarkerType,
    OneCellAnchor,
    TwoCellAnchor,
};
use crate::{
    helper::const_str::{
        DRAWING_MAIN_NS,
        MC_NS,
    },
    structs::Relationships,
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
        rels: Option<&Relationships<'_>>,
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

    pub(crate) fn kept(&self) -> Option<&KeptAnchor> {
        match self {
            Self::Two(a) => a.kept(),
            Self::One(a) => a.kept(),
            Self::Absolute(a) => a.kept(),
        }
    }

    pub(crate) fn kept_mut(&mut self) -> Option<&mut KeptAnchor> {
        match self {
            Self::Two(a) => a.kept_mut(),
            Self::One(a) => a.kept_mut(),
            Self::Absolute(a) => a.kept_mut(),
        }
    }

    /// The anchor as it was read, while the model has not been changed.
    pub(crate) fn kept_unchanged(&self) -> Option<&KeptAnchor> {
        match self {
            Self::Two(a) => a.kept_unchanged(),
            Self::One(a) => a.kept_unchanged(),
            Self::Absolute(a) => a.kept_unchanged(),
        }
    }

    /// The anchor as it was read, when the model was changed since.
    pub(crate) fn kept_changed(&self) -> Option<&KeptAnchor> {
        match self {
            Self::Two(a) => a.kept_changed(),
            Self::One(a) => a.kept_changed(),
            Self::Absolute(a) => a.kept_changed(),
        }
    }

    pub(crate) fn forget_kept(&mut self) {
        match self {
            Self::Two(a) => a.forget_kept(),
            Self::One(a) => a.forget_kept(),
            Self::Absolute(a) => a.forget_kept(),
        }
    }

    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        match self {
            Self::Two(a) => a.shift_lines(edit),
            Self::One(a) => a.shift_lines(edit),
            Self::Absolute(_) => {}
        }
    }

    /// Whether it goes with the rows or columns removed.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        match self {
            Self::Two(a) => a.removed_by(edit),
            Self::One(a) => a.removed_by(edit),
            Self::Absolute(_) => false,
        }
    }

    /// The cell of its top left corner (`None` for one at a point of the
    /// sheet).
    #[must_use]
    pub fn from_marker(&self) -> Option<&MarkerType> {
        match self {
            Self::Two(a) => Some(a.from_marker()),
            Self::One(a) => Some(a.from_marker()),
            Self::Absolute(_) => None,
        }
    }

    /// The cell of its bottom right corner (of one over two cells).
    #[must_use]
    pub fn to_marker(&self) -> Option<&MarkerType> {
        match self {
            Self::Two(a) => Some(a.to_marker()),
            _ => None,
        }
    }
}

/// Pictures: an anchor that holds a picture, or a group (which the model
/// keeps with the pictures).
impl DrawingAnchor {
    /// Whether it holds a picture or a group.
    #[must_use]
    pub fn is_image(&self) -> bool {
        let c = self.content();
        c.picture.is_some() || c.group_shape.is_some()
    }

    /// A picture of the file `path` with its top left corner at `marker`,
    /// of its own size.
    ///
    /// # Panics
    ///
    /// When the file cannot be read as a picture.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn new_image(path: &str, marker: MarkerType) -> Self {
        let path = std::path::Path::new(path);
        let size = imagesize::size(path).unwrap();
        let image_name = path.file_name().unwrap().to_str().unwrap();
        let buf = std::fs::read(path).unwrap();
        Self::new_image_with_dimensions(size.height as u32, size.width as u32, image_name, buf, marker)
    }

    /// A picture of the data `bytes` (named `image_name`), `width` ×
    /// `height` pixels, with its top left corner at `marker`.
    #[must_use]
    pub fn new_image_with_dimensions<B: Into<Vec<u8>>>(
        height: u32,
        width: u32,
        image_name: &str,
        bytes: B,
        marker: MarkerType,
    ) -> Self {
        let mut picture = super::Picture::default();
        picture
            .blip_fill_mut()
            .blip_mut()
            .set_cstate("print")
            .image_mut()
            .set_image_name(image_name)
            .set_image_data(bytes.into());
        picture
            .non_visual_picture_properties_mut()
            .non_visual_drawing_properties_mut()
            .set_name(image_name);
        picture
            .non_visual_picture_properties_mut()
            .non_visual_picture_drawing_properties_mut()
            .set_prefer_relative_resize(false);
        let mut stretch = crate::structs::drawing::Stretch::default();
        stretch.set_fill_rectangle(crate::structs::drawing::FillRectangle::default());
        picture.blip_fill_mut().set_stretch(stretch);
        picture
            .shape_properties_mut()
            .geometry_mut()
            .set_geometry(crate::structs::drawing::PresetGeometry::GEOMETRY_RECT);

        let mut anchor = OneCellAnchor::default();
        anchor.set_from_marker(marker);
        anchor.extent_mut().set_cy(i64::from(height) * 9525);
        anchor.extent_mut().set_cx(i64::from(width) * 9525);
        anchor.set_picture(picture);
        Self::One(anchor)
    }

    /// Makes it the picture of the file `path`, at the same cell.
    ///
    /// # Panics
    ///
    /// When the file cannot be read as a picture.
    pub fn change_image(&mut self, path: &str) {
        let marker = self.from_marker().cloned().unwrap_or_default();
        *self = Self::new_image(path, marker);
    }

    /// Writes the data of its picture to the file `path`.
    ///
    /// # Panics
    ///
    /// When the file cannot be written.
    pub fn download_image(&self, path: &str) {
        std::fs::write(path, self.image_data()).unwrap();
    }

    /// The pictures it holds: its picture's, its shape's fill's, those of
    /// its group.
    pub(crate) fn media_object(&self) -> Vec<&crate::structs::MediaObject> {
        let mut out = Vec::new();
        self.content().images(&mut out);
        out
    }

    #[must_use]
    pub fn has_image(&self) -> bool {
        !self.media_object().is_empty()
    }

    /// The name of the part of its (first) picture; "" without one.
    #[must_use]
    pub fn image_name(&self) -> &str {
        self.media_object().first().map_or("", |v| v.image_name())
    }

    /// The data of its (first) picture.
    #[must_use]
    pub fn image_data(&self) -> &[u8] {
        self.media_object().first().map_or(&[], |v| v.image_data())
    }

    #[must_use]
    pub fn image_data_base64(&self) -> String {
        use base64::{
            Engine as _,
            engine::general_purpose::STANDARD,
        };
        STANDARD.encode(self.image_data())
    }

    /// The cell of its top left corner (`B3`; "" for one at a point of the
    /// sheet).
    #[must_use]
    pub fn coordinate(&self) -> String {
        self.from_marker().map(MarkerType::coordinate).unwrap_or_default()
    }

    /// The column of its top left corner (from 0).
    #[must_use]
    pub fn col(&self) -> u32 {
        self.from_marker().map_or(0, MarkerType::col)
    }

    /// The row of its top left corner (from 0).
    #[must_use]
    pub fn row(&self) -> u32 {
        self.from_marker().map_or(0, MarkerType::row)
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
        rels: Option<&Relationships<'_>>,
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
                    match DrawingAnchor::read(reader, &c, rels) {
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

    /// Reads an `mc:AlternateContent` of a drawing from its XML (`xml`, as
    /// it is in the file). `None` when it is not one, or holds no anchor.
    pub(crate) fn read(xml: &[u8], rels: Option<&Relationships<'_>>) -> Option<Self> {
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
        self.kept.unchanged_of(self)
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

impl AlternateContent {
    /// Moves it with the rows or columns inserted or removed.
    pub(crate) fn shift_lines(&mut self, edit: &crate::helper::rewrite::LineEdit) {
        for anchor in self.anchors_mut() {
            match anchor {
                DrawingAnchor::Two(a) => a.shift_lines(edit),
                DrawingAnchor::One(a) => a.shift_lines(edit),
                DrawingAnchor::Absolute(_) => {}
            }
        }
    }

    /// Whether it goes with the rows or columns removed: when the anchor
    /// that stands for it does.
    pub(crate) fn removed_by(&self, edit: &crate::helper::rewrite::LineEdit) -> bool {
        match self.first() {
            Some(DrawingAnchor::Two(a)) => a.removed_by(edit),
            Some(DrawingAnchor::One(a)) => a.removed_by(edit),
            _ => false,
        }
    }
}
