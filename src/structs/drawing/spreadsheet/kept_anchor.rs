//! An anchor of a drawing (`xdr:twoCellAnchor`, `xdr:oneCellAnchor`,
//! `xdr:absoluteAnchor`, or the `mc:AlternateContent` around one) that holds
//! a chart, kept as it was read with the parts the chart is made of. See
//! `structs::kept_parts`.

use std::io::{
    self,
    Cursor,
};

use quick_xml::{
    Reader,
    Writer,
    events::Event,
};

use crate::{
    structs::{
        Chart,
        WriterManager,
        XlsxError,
        drawing::spreadsheet::{
            DrawingAnchor,
            WorksheetDrawing,
        },
        kept_parts::{
            KeptPart,
            PartStore,
            Shift,
        },
        raw::RawRelationships,
    },
    tree::{
        Context,
        Node,
        Tree,
    },
    writer::relationships::PartRelationships,
};

/// The `uri` of the `a:graphicData` of a chart, of a chart of the newer
/// kinds (chartEx: waterfall, treemap, sunburst, histogram, box and whisker,
/// funnel, map), of the frames of slicers (of a pivot table, of a table)
/// and timelines, and of `SmartArt` diagrams, which the model has no part for
/// either.
const CHART_URIS: [&[u8]; 6] = [
    b"http://schemas.openxmlformats.org/drawingml/2006/chart",
    b"http://schemas.microsoft.com/office/drawing/2014/chartex",
    b"http://schemas.microsoft.com/office/drawing/2010/slicer",
    b"http://schemas.microsoft.com/office/drawing/2012/slicer",
    b"http://schemas.microsoft.com/office/drawing/2012/timeslicer",
    b"http://schemas.openxmlformats.org/drawingml/2006/diagram",
];

impl DrawingAnchor {
    /// Whether it holds a chart's frame the model reads (whose chart is
    /// written with the charts of the drawing: an anchor of a chart).
    fn holds_chart(&self) -> bool {
        matches!(self, Self::Two(a) if a.content.graphic_frame.is_some())
    }
}

/// Where an anchor was in the drawing read: the number of the child of the
/// root it was (from 0). The drawing writes its anchors in this order (the
/// order they are drawn in: the last on top); those without one (added
/// since) after them. Prints nothing in `Debug`, for the model's `Debug` to
/// tell whether it was changed without it.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Place(pub(crate) Option<u32>);

impl std::fmt::Debug for Place {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct KeptAnchor {
    /// The element as it was read; the namespaces the root of the drawing
    /// declares are its context.
    tree:             Tree,
    /// Where it was in the drawing.
    pub(crate) place: Place,
    relationships:    Vec<KeptAnchorRelationship>,
}

/// A relationship of the drawing read the anchor refers to (in its prefixed
/// attributes: `r:id`, `r:embed`...), or the data of a diagram it refers to
/// does.
#[derive(Clone, Debug, Default)]
struct KeptAnchorRelationship {
    /// Its id in the file read.
    id:          String,
    rel_type:    String,
    target:      String,
    external:    bool,
    part:        Option<KeptPart>,
    /// A picture the model writes (the anchor is read into the model as
    /// well): the name of its file (`image1.png`).
    model_image: Option<String>,
}

/// The relationships of a drawing, as read: id -> (type, target, external,
/// name in the package).
type DrawingRelationships = Vec<(String, String, String, bool, String)>;

fn drawing_relationships(rels: Option<&RawRelationships>) -> DrawingRelationships {
    let Some(rels) = rels else {
        return Vec::new();
    };
    let dir = rels
        .file_target()
        .rsplit_once("/_rels/")
        .map_or("", |(dir, _)| dir)
        .to_string();
    rels.relationship_list()
        .iter()
        .map(|r| {
            let external = r.target_mode() == "External";
            let path = if external {
                String::new()
            } else {
                crate::reader::driver::join_paths(&dir, r.target())
            };
            (
                r.id().to_string(),
                r.get_type().to_string(),
                r.target().to_string(),
                external,
                path,
            )
        })
        .collect()
}

/// Reads a drawing (`xl/drawings/drawing1.xml`) into the model, in one
/// pass: each child of the root (an anchor, an `mc:AlternateContent` of
/// anchors) is read by the model from the file as it is, and kept as read
/// as well (with the parts it refers to) while the model would not write it
/// so: a chart always (the model leaves out much of a chart), the others
/// when the model leaves out some of them or they hold an object the model
/// does not read. One that refers to a part the file does not have is the
/// model's only, or left out when it holds an object the model does not
/// read (whose references would be broken). `None` when the drawing has no
/// root.
pub(crate) fn read_drawing(
    data: &[u8],
    rels: Option<&RawRelationships>,
    store: &PartStore,
) -> Option<WorksheetDrawing> {
    let relationships = drawing_relationships(rels);
    // (Read by namespace: the model reads the names as Office writes them.)
    let data = crate::helper::prefixes::office_prefixes(data);
    let data = &*data;
    let mut reader = Reader::from_reader(data);
    let mut buf = Vec::new();
    // The root, and the namespaces it declares.
    let root = loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => break e.into_owned(),
            Ok(Event::Empty(_) | Event::Eof) | Err(_) => return None,
            Ok(_) => {}
        }
    };
    let read = Read {
        root_namespaces: crate::tree::declarations(&root),
        relationships,
        rels,
        store,
    };
    // (For what the model keeps as read.)
    let _scope = crate::tree::NamespaceScope::enter(&root);
    let mut drawing = WorksheetDrawing::default();
    let mut children: u32 = 0;
    loop {
        let start = reader.buffer_position();
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.name().into_inner().to_vec();
                if reader
                    .read_to_end_into(quick_xml::name::QName(&name), &mut Vec::new())
                    .is_err()
                {
                    break;
                }
            }
            Ok(Event::Empty(_)) => {}
            // (The end of the root.)
            Ok(Event::End(_) | Event::Eof) | Err(_) => break,
            Ok(_) => continue,
        }
        let (Ok(start), Ok(end)) = (
            usize::try_from(start),
            usize::try_from(reader.buffer_position()),
        ) else {
            break;
        };
        let place = Place(Some(children));
        children += 1;
        read.child(&mut drawing, &data[start..end], place);
    }
    Some(drawing)
}

/// What a drawing is read with.
struct Read<'a> {
    /// The namespaces the root of the drawing declares.
    root_namespaces: Context,
    relationships:   DrawingRelationships,
    rels:            Option<&'a RawRelationships>,
    store:           &'a PartStore,
}

impl Read<'_> {
    /// The child `raw` of the root of the drawing, which was at `place`,
    /// read into `drawing` (left out when the model does not read it: not
    /// an anchor, or not well formed).
    fn child(&self, drawing: &mut WorksheetDrawing, raw: &[u8], place: Place) {
        let mut reader = Reader::from_reader(raw);
        reader.config_mut().trim_text(true);
        let start = loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => break e.into_owned(),
                Ok(Event::Eof | Event::Empty(_)) | Err(_) => return,
                Ok(_) => {}
            }
        };
        if start.local_name().into_inner() == b"AlternateContent" {
            let Some(mut alternate) = super::AlternateContent::read(raw, self.rels) else {
                return;
            };
            alternate.place = place;
            let mut images = Vec::new();
            for anchor in alternate.anchors() {
                anchor.content().images(&mut images);
            }
            match self.kept(raw, &images) {
                Some(kept) => {
                    if !kept.written_alike(|w| alternate.write_to(w, &mut PartRelationships::new()))
                    {
                        alternate.set_kept(kept);
                    }
                }
                // (What it keeps as read would refer to a part the file does
                // not have.)
                None if alternate.anchors().any(|a| a.content().other.is_some()) => return,
                None => {}
            }
            drawing.add_alternate_content(alternate);
            return;
        }
        let Some(mut anchor) = read_anchor(&mut reader, &start, self.rels, true) else {
            return;
        };
        if anchor.holds_chart() {
            let DrawingAnchor::Two(two) = &anchor else {
                return;
            };
            if two.is_support() {
                // A chart of a kind the model knows: written as it was read
                // while it is not changed.
                let DrawingAnchor::Two(mut two) = anchor else {
                    return;
                };
                two.place = place;
                let mut chart = Chart::default();
                chart.set_two_cell_anchor(two);
                if let Some(kept) = self.kept(raw, &[]) {
                    chart.set_kept(kept);
                }
                drawing.add_chart_collection(chart);
                return;
            }
            // One whose plot area the model does not write: the model reads
            // the anchor, and keeps the frame as read.
            let mut reader = Reader::from_reader(raw);
            reader.config_mut().trim_text(true);
            let Ok(Event::Start(start)) = reader.read_event().map(Event::into_owned) else {
                return;
            };
            let Some(other) = read_anchor(&mut reader, &start, self.rels, false) else {
                return;
            };
            anchor = other;
        }
        if anchor.content().mirrors_control() {
            // The mirror of a control (or of an embedded object) another
            // program wrote without its `mc:AlternateContent`: wrapped as
            // Excel writes it (for Excel 2010 and later only).
            anchor.set_place(place);
            let mut alternate = super::AlternateContent::mirror_of(anchor);
            alternate.place = place;
            drawing.add_alternate_content(alternate);
            return;
        }
        let mut images = Vec::new();
        anchor.content().images(&mut images);
        let anchor = if let Some(kept) = self.kept(raw, &images) {
            kept.attach_to(anchor, place)
        } else if anchor.content().other.is_some() {
            // An object kept as read that refers to a part the file does not
            // have: left out.
            return;
        } else {
            let mut anchor = anchor;
            anchor.set_place(place);
            anchor
        };
        drawing.add_shape_anchor(anchor, place);
    }

    /// The child `raw` of the root as read, with the parts it refers to;
    /// the pictures `images` (and only they) are the model's. `None` when
    /// it refers to a part the file does not have.
    fn kept(&self, raw: &[u8], images: &[&crate::structs::MediaObject]) -> Option<KeptAnchor> {
        let images: Vec<&str> = images.iter().map(|m| m.image_name()).collect();
        KeptAnchor::new(
            raw,
            &self.root_namespaces,
            &self.relationships,
            self.store,
            self.rels,
            &images,
        )
    }
}

/// An anchor read into the model from its XML (`xml`). `None` for one the
/// model does not read.
fn model_anchor(xml: &[u8], rels: Option<&RawRelationships>) -> Option<DrawingAnchor> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let start = loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => break e.into_owned(),
            Ok(Event::Eof | Event::Empty(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    };
    read_anchor(&mut reader, &start, rels, true)
}

/// Reads the anchor `start` (just read by `reader`) into the model; `charts`:
/// a chart's frame read into the model (else kept as read). `None` for one
/// the model does not read.
fn read_anchor<R: io::BufRead>(
    reader: &mut Reader<R>,
    start: &quick_xml::events::BytesStart<'_>,
    rels: Option<&RawRelationships>,
    charts: bool,
) -> Option<DrawingAnchor> {
    let _scope = crate::tree::NamespaceScope::enter(start);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if charts {
            DrawingAnchor::read(reader, start, rels)
        } else {
            DrawingAnchor::read_without_charts(reader, start, rels)
        }
    }))
    .ok()
    .flatten()
}

/// An anchor of a shape as it was read, and what the model of the anchor
/// was like then. While the model stays so, the anchor is written as it was
/// read (the model leaves out some of a shape: named colors, the settings of
/// the levels of the paragraphs, what Excel 2010 hides for compatibility...).
/// Prints nothing in `Debug`, for the model's `Debug` to tell whether it
/// was changed.
#[derive(Clone, Default)]
pub(crate) struct KeptShape(Option<Box<(KeptAnchor, Option<u64>)>>);

impl std::fmt::Debug for KeptShape {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

impl KeptShape {
    /// What a model is like (`Debug` of it, which leaves this out).
    pub(crate) fn hash_of<T: std::fmt::Debug>(model: &T) -> u64 {
        use std::{
            fmt::Write,
            hash::Hasher,
        };
        struct HashWriter(std::collections::hash_map::DefaultHasher);
        impl Write for HashWriter {
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                self.0.write(s.as_bytes());
                Ok(())
            }
        }
        let mut writer = HashWriter(std::collections::hash_map::DefaultHasher::new());
        let _ = write!(writer, "{model:?}");
        writer.0.finish()
    }

    pub(crate) fn set(&mut self, kept: KeptAnchor, hash: u64) {
        self.0 = Some(Box::new((kept, Some(hash))));
    }

    /// The anchor as it was read, while the model (whose hash is `hash`) is
    /// what it was then.
    pub(crate) fn unchanged(&self, hash: u64) -> Option<&KeptAnchor> {
        let kept = self.0.as_deref()?;
        (kept.1 == Some(hash)).then_some(&kept.0)
    }

    /// [`Self::unchanged`] of the model `model`, whose hash is worked out
    /// only when an anchor was read.
    pub(crate) fn unchanged_of<T: std::fmt::Debug>(&self, model: &T) -> Option<&KeptAnchor> {
        let kept = self.0.as_deref()?;
        kept.1?;
        (kept.1 == Some(Self::hash_of(model))).then_some(&kept.0)
    }

    /// The anchor as it was read, whether the model was changed or not.
    pub(crate) fn anchor(&self) -> Option<&KeptAnchor> {
        self.0.as_deref().map(|k| &k.0)
    }

    pub(crate) fn kept_mut(&mut self) -> Option<&mut KeptAnchor> {
        self.0.as_deref_mut().map(|k| &mut k.0)
    }

    /// After the model and what was kept were changed alike: still written
    /// as kept when it was before.
    pub(crate) fn rehash(&mut self, was_unchanged: bool, hash: u64) {
        if let (true, Some(k)) = (was_unchanged, self.0.as_deref_mut()) {
            k.1 = Some(hash);
        }
    }

    /// Written from the model from now on, whatever it is like (what it
    /// holds that the model does not read still refers to the relationships
    /// of the anchor as read).
    pub(crate) fn forget(&mut self) {
        if let Some(k) = self.0.as_deref_mut() {
            k.1 = None;
        }
    }
}

impl KeptAnchor {
    /// An anchor read (`raw`), with the relationships of the drawing it
    /// refers to and their parts: those of `store`, the pictures the model
    /// writes (whose files are named `model_images`), else the pictures
    /// of the drawing read (`rels`). `None` when it refers to another part
    /// the file does not have.
    fn new(
        raw: &[u8],
        root_namespaces: &Context,
        relationships: &DrawingRelationships,
        store: &PartStore,
        rels: Option<&RawRelationships>,
        model_images: &[&str],
    ) -> Option<Self> {
        let mut tree = Tree::parse(raw).ok()?;
        // The namespaces it has from the root, for it to stand alone.
        tree.set_context(root_namespaces.clone());

        // The relationships it refers to: r:id, r:embed, r:link, ...
        // (prefixed attributes whose value is the id of a relationship of
        // the drawing).
        let mut list: Vec<KeptAnchorRelationship> = Vec::new();
        for node in tree.descendants(tree.root()) {
            for (name, id) in tree.attributes(node) {
                if tree.prefix(name).is_empty() {
                    continue;
                }
                let Some((_, rel_type, target, external, path)) =
                    relationships.iter().find(|r| r.0 == id)
                else {
                    continue;
                };
                if list.iter().any(|r| r.id == id) {
                    continue;
                }
                let mut model_image = None;
                let file = path.rsplit('/').next().unwrap_or(path);
                let part = if *external {
                    None
                } else if let Some(part) = store.part(path) {
                    Some(part)
                } else if rel_type.ends_with("/image") && model_images.contains(&file) {
                    // Written by the model, which reads the picture too.
                    model_image = Some(file.to_string());
                    None
                } else {
                    // A picture of what the model does not read, or another
                    // part (the HD photo of a picture with artistic effects,
                    // `a14:imgLayer`): a part of its own.
                    let file = rels
                        .and_then(|x| x.find_relationship_by_rid(id))
                        .map(crate::structs::raw::RawRelationship::raw_file)
                        .filter(|f| !f.file_target().is_empty())?;
                    Some(store.part_of(file.file_target(), file.file_data().to_vec()))
                };
                list.push(KeptAnchorRelationship {
                    id: id.to_string(),
                    rel_type: rel_type.clone(),
                    target: target.clone(),
                    external: *external,
                    part,
                    model_image,
                });
            }
        }
        // The drawing of a SmartArt diagram: its data names it by the id of
        // the relationship of the drawing (`dsp:dataModelExt/@relId`).
        let mut drawings = Vec::new();
        for r in &list {
            if !r.rel_type.ends_with("/diagramData") {
                continue;
            }
            let Some(part) = &r.part else { continue };
            let Some(id) = part.attribute_value("relId") else {
                continue;
            };
            if list.iter().any(|r| r.id == id) {
                continue;
            }
            let Some((_, rel_type, target, false, path)) = relationships.iter().find(|r| r.0 == id)
            else {
                continue;
            };
            let Some(drawing) = store.part(path) else {
                continue;
            };
            drawings.push(KeptAnchorRelationship {
                id,
                rel_type: rel_type.clone(),
                target: target.clone(),
                external: false,
                part: Some(drawing),
                model_image: None,
            });
        }
        list.extend(drawings);
        Some(KeptAnchor {
            tree,
            place: Place::default(),
            relationships: list,
        })
    }

    /// An anchor made here: `tree`, whose context declares the namespaces
    /// it uses (those of the root of the drawing), with no relationships.
    pub(crate) fn made(tree: Tree) -> Self {
        KeptAnchor {
            tree,
            place: Place::default(),
            relationships: Vec::new(),
        }
    }

    /// An anchor made here with a relationship of the type `rel_type` to
    /// `part`, whose id is the attribute `attr` of `node`.
    pub(crate) fn made_with_part(
        tree: Tree,
        node: Node,
        attr: &str,
        rel_type: &str,
        part: KeptPart,
    ) -> Self {
        let id = tree.attribute(node, attr).unwrap_or("rId1").to_string();
        KeptAnchor {
            tree,
            place: Place::default(),
            relationships: vec![KeptAnchorRelationship {
                id,
                rel_type: rel_type.to_string(),
                target: String::new(),
                external: false,
                part: Some(part),
                model_image: None,
            }],
        }
    }

    /// The names of the parts it refers to, as read.
    pub(crate) fn each_part_path(&self, f: &mut dyn FnMut(&str)) {
        for r in &self.relationships {
            if let Some(part) = &r.part {
                part.each_path(f);
            }
        }
    }

    /// The part of the chart it holds (of the relationship of a chart's
    /// type; not of the newer kinds).
    pub(crate) fn chart_part(&self) -> Option<&KeptPart> {
        self.relationships
            .iter()
            .find(|r| r.rel_type.ends_with("/chart"))
            .and_then(|r| r.part.as_ref())
    }

    /// The id (as read) of the relationship of the chart it holds.
    pub(crate) fn chart_id(&self) -> Option<&str> {
        self.relationships
            .iter()
            .find(|r| r.rel_type.ends_with("/chart") && r.part.is_some())
            .map(|r| r.id.as_str())
    }

    pub(crate) fn chart_part_mut(&mut self) -> Option<&mut KeptPart> {
        self.relationships
            .iter_mut()
            .find(|r| r.rel_type.ends_with("/chart"))
            .and_then(|r| r.part.as_mut())
    }

    /// The anchor of a shape as the model of this crate has it (keeping
    /// this anchor for writing while the model is not changed). `Err` for
    /// one the model does not read (of other prefixes),
    /// which is only kept.
    #[allow(clippy::result_large_err, reason = "the anchor is given back")]
    pub(crate) fn into_model_shape(
        self,
        rels: Option<&RawRelationships>,
    ) -> Result<DrawingAnchor, Self> {
        let xml = self.tree.to_xml();
        match model_anchor(xml.as_bytes(), rels) {
            Some(anchor) => {
                let place = self.place;
                Ok(self.attach_to(anchor, place))
            }
            None => Err(self),
        }
    }

    /// The anchor as the model has it, at `place`, its object (a chart's
    /// frame...) kept as read: this anchor kept for writing it, with the
    /// parts it refers to. `None` for one the model does not read.
    pub(crate) fn into_model_frame(self, place: Place) -> Option<DrawingAnchor> {
        let xml = self.tree.to_xml();
        let mut reader = Reader::from_reader(xml.as_bytes());
        reader.config_mut().trim_text(true);
        let start = loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => break e.into_owned(),
                Ok(Event::Eof | Event::Empty(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        };
        let anchor = read_anchor(&mut reader, &start, None, false)?;
        Some(self.attach_to(anchor, place))
    }

    /// The model's anchor `anchor` of this one, at `place`, with this one
    /// kept for writing while the model is not changed, when the model
    /// would not write it as it was read.
    fn attach_to(self, anchor: DrawingAnchor, place: Place) -> DrawingAnchor {
        match anchor {
            DrawingAnchor::Two(mut anchor) => {
                anchor.place = place;
                if !self.written_alike(|w| anchor.write_to(w, &mut PartRelationships::new(), 0)) {
                    anchor.set_kept(self);
                }
                DrawingAnchor::Two(anchor)
            }
            DrawingAnchor::One(mut anchor) => {
                anchor.place = place;
                if !self.written_alike(|w| anchor.write_to(w, &mut PartRelationships::new())) {
                    anchor.set_kept(self);
                }
                DrawingAnchor::One(anchor)
            }
            DrawingAnchor::Absolute(mut anchor) => {
                anchor.place = place;
                if !self.written_alike(|w| anchor.write_to(w, &mut PartRelationships::new())) {
                    anchor.set_kept(self);
                }
                DrawingAnchor::Absolute(anchor)
            }
        }
    }

    /// Whether the model (written by `model`) writes the anchor as it was
    /// read: the same elements, attributes (but the ids of relationships)
    /// and text, and the anchor refers to no part but the pictures the
    /// model writes.
    fn written_alike(&self, model: impl FnOnce(&mut Writer<Cursor<Vec<u8>>>)) -> bool {
        if self.relationships.iter().any(|r| r.model_image.is_none()) {
            return false;
        }
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        model(&mut writer);
        let Ok(mut written) = Tree::parse(writer.get_ref().get_ref()) else {
            return false;
        };
        written.set_context(self.tree.context().clone());
        outline(&self.tree) == outline(&written)
    }

    /// Adds its relationships to those of the drawing being written (`rels`;
    /// with the ids read when they are free), writing the parts it refers
    /// to; returns the ids read written with others: (as read, as written),
    /// for writing the anchor ([`crate::tree::RelationshipIds`]).
    pub(crate) fn add_relationships<W: io::Seek + io::Write>(
        &self,
        rels: &mut PartRelationships,
        writer_mng: &mut WriterManager<W>,
    ) -> Result<Vec<(Box<str>, String)>, XlsxError> {
        // (The ids it read are its own.)
        rels.begin_reads();
        // The ids first, as the data of a diagram names one.
        let ids: Vec<String> = self
            .relationships
            .iter()
            .map(|r| match &r.model_image {
                // A picture the model writes: the relationship it has.
                Some(name) => {
                    let mut media = crate::structs::MediaObject::default();
                    media.set_image_name(name);
                    media.rid(rels)
                }
                None => rels.reserve(&r.id),
            })
            .collect();
        let written = |read: &str| {
            self.relationships
                .iter()
                .zip(&ids)
                .find(|(r, _)| r.id == read)
                .map(|(_, id)| id.as_str())
        };
        let mut renamed = Vec::new();
        for (r, id) in self.relationships.iter().zip(&ids) {
            if *id != r.id {
                renamed.push((r.id.as_str().into(), id.clone()));
            }
            if r.model_image.is_some() {
                continue;
            }
            let target = match &r.part {
                Some(part) => {
                    // The data of a diagram names the relationship to its
                    // drawing as it is written.
                    let relid = part
                        .attribute_value("relId")
                        .filter(|_| r.rel_type.ends_with("/diagramData"));
                    let path = match relid.and_then(|read| Some((written(&read)?, read))) {
                        Some((new, read)) if new != read => {
                            let mut part = part.clone();
                            part.replace_attribute_value("relId", &read, new);
                            part.write(writer_mng)?
                        }
                        _ => part.write(writer_mng)?,
                    };
                    format!("/{path}")
                }
                None => r.target.clone(),
            };
            rels.set(id, &r.rel_type, &target, r.external);
        }
        Ok(renamed)
    }

    /// For each relationship, the name of the file of the picture the model
    /// writes for it, when it is one.
    pub(crate) fn model_images(&self) -> impl Iterator<Item = Option<&str>> {
        self.relationships.iter().map(|r| r.model_image.as_deref())
    }

    /// Writes the anchor as it was read (with the ids of its relationships
    /// as [`Self::add_relationships`] renamed them).
    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        crate::tree::write_tree(&self.tree, writer);
    }

    /// The cells of the anchor (of each, when an `mc:AlternateContent` holds
    /// one in its `mc:Choice` and one in its `mc:Fallback`): the elements
    /// `col` and `row` of `xdr:from` and `xdr:to`.
    fn marker_nodes(&self) -> Vec<Marker> {
        let mut list = Vec::new();
        for node in self.tree.descendants(self.tree.root()) {
            if !matches!(self.tree.local_name(node), Some("from" | "to")) {
                continue;
            }
            let part = |name: &str| {
                self.tree
                    .child_elements(node)
                    .find(|&c| self.tree.local_name(c) == Some(name))
            };
            let number =
                |n: Option<Node>| n.and_then(|n| self.tree.text(n).trim().parse::<u32>().ok());
            let (col, row) = (part("col"), part("row"));
            list.push(Marker {
                col: col.zip(number(col)),
                row: row.zip(number(row)),
            });
        }
        list
    }

    /// Moves the anchor for rows and columns inserted or removed in its
    /// sheet (the cells of `xdr:from` and `xdr:to`), as the model of it
    /// moves (see [`KeptShape`]).
    pub(crate) fn move_position(&mut self, shift: &Shift) {
        for marker in self.marker_nodes() {
            let lines = [
                (marker.col, shift.root_col, shift.col),
                (marker.row, shift.root_row, shift.row),
            ];
            for (line, root, offset) in lines {
                let Some((node, num)) = line else { continue };
                if offset == 0 {
                    continue;
                }
                let new = shift.marker(num, root, offset);
                if new != num {
                    self.tree.set_text(node, new.to_string());
                }
            }
        }
    }

    /// Moves the references of the chart to the cells of `sheet_name`.
    pub(crate) fn adjust_references(&mut self, sheet_name: &str, shift: &Shift) {
        for r in &mut self.relationships {
            if let Some(part) = &mut r.part {
                part.adjust_references(sheet_name, shift);
            }
        }
    }

    /// Renames a sheet in the references of the chart.
    pub(crate) fn rename_sheet(&mut self, rename: &crate::helper::sheet_rename::SheetRename) {
        for r in &mut self.relationships {
            if let Some(part) = &mut r.part {
                part.rename_sheet(rename);
            }
        }
    }

    /// Rewrites the parts the anchor refers to.
    pub(crate) fn rewrite_xml(&mut self, rw: &mut dyn crate::helper::rewrite::XmlRewrite) {
        for r in &mut self.relationships {
            if let Some(part) = &mut r.part {
                part.rewrite_xml(rw);
            }
        }
    }

    /// The anchor as it was read (declaring the namespaces it uses; the
    /// ids of its relationships as they were in the file).
    #[must_use]
    pub fn xml(&self) -> String {
        self.tree.to_xml()
    }

    /// The anchor as it was read, to read more of it.
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The anchor as it was read, to change it as Excel does (its
    /// attributes and texts: the nodes its relationships are in stay).
    pub(crate) fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    #[cfg(test)]
    pub(crate) fn part(&self, n: usize) -> Option<&KeptPart> {
        self.relationships.get(n)?.part.as_ref()
    }
}

/// A corner of an anchor (`xdr:from`, or `xdr:to`): the elements of its
/// column and row, with their numbers (0-based).
struct Marker {
    col: Option<(Node, u32)>,
    row: Option<(Node, u32)>,
}

/// The elements of a tree (by depth, namespace and local name), their
/// attributes (but namespace declarations and the ids of relationships) and the
/// text that is not white space, in order.
fn outline(tree: &Tree) -> Vec<String> {
    let mut out = Vec::new();
    for node in tree.descendants(tree.root()) {
        if let Some(local) = tree.local_name(node) {
            let mut attrs: Vec<String> = tree
                .attributes(node)
                .filter(|(k, _)| {
                    let q = tree.qname(*k);
                    !q.starts_with("xmlns")
                        && !matches!(q, "r:id" | "r:embed" | "r:link" | "r:pict")
                })
                .map(|(k, v)| format!("{}={v}", tree.qname(k)))
                .collect();
            attrs.sort();
            let depth = std::iter::successors(tree.parent(node), |&p| tree.parent(p)).count();
            out.push(format!(
                "{depth} {{{}}}{local} {}",
                tree.node_namespace(node).unwrap_or_default(),
                attrs.join(" ")
            ));
        } else if let Some(text) = tree.content(node) {
            if !text.trim().is_empty() {
                out.push(format!("'{text}'"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::{
        Cursor,
        Read,
        Write,
    };

    /// The parts of a workbook written (by name).
    fn parts(data: &[u8]) -> std::collections::HashMap<String, String> {
        let mut archive = zip::ZipArchive::new(Cursor::new(data)).unwrap();
        (0..archive.len())
            .map(|i| {
                let mut f = archive.by_index(i).unwrap();
                let mut text = String::new();
                let _unused = f.read_to_string(&mut text);
                (f.name().to_string(), text)
            })
            .collect()
    }

    /// The values of the attribute `name` in `xml`.
    fn values<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
        let key = format!(" {name}=\"");
        xml.match_indices(&key)
            .map(|(i, _)| {
                let rest = &xml[i + key.len()..];
                &rest[..rest.find('"').unwrap()]
            })
            .collect()
    }

    /// Two anchors of a `SmartArt` diagram read with the same ids (one copied
    /// from a drawing read): the second's relationships are written with
    /// new ids, and its data names the relationship to its drawing as it is
    /// written.
    #[test]
    fn a_diagram_whose_ids_are_taken_names_its_drawing_by_the_id_written() {
        // RAS's workbook, with the parts of its diagram it lacks.
        let source = std::fs::read("tests/test_files/activex_controls.xlsm").unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(&source)).unwrap();
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            let name = f.name().to_string();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            out.start_file(name, options).unwrap();
            out.write_all(&data).unwrap();
        }
        let dgm = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
        for (part, root) in [
            ("layout1.xml", "layoutDef"),
            ("quickStyle1.xml", "styleDef"),
            ("colors1.xml", "colorsDef"),
        ] {
            out.start_file(format!("xl/diagrams/{part}"), options)
                .unwrap();
            write!(out, r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><dgm:{root} xmlns:dgm="{dgm}"/>"#).unwrap();
        }
        let data = out.finish().unwrap().into_inner();

        let mut book = crate::reader::xlsx::read_reader(Cursor::new(data), true).unwrap();
        let sheet = book.sheet_mut(0).unwrap();
        let drawing = sheet.worksheet_drawing_mut();
        // (The model reads its anchor, and keeps the diagram as read.)
        let diagram = drawing
            .two_cell_anchor_collection()
            .iter()
            .find(|a| {
                a.kept_unchanged().is_some_and(|k| {
                    k.relationships
                        .iter()
                        .any(|r| r.rel_type.ends_with("/diagramData"))
                })
            })
            .unwrap()
            .clone();
        drawing.add_two_cell_anchor_collection(diagram);

        let mut written = Cursor::new(Vec::new());
        crate::writer::xlsx::write_writer(&book, &mut written).unwrap();
        let after = parts(written.get_ref());
        let drawing = &after["xl/drawings/drawing1.xml"];
        let rels = &after["xl/drawings/_rels/drawing1.xml.rels"];
        // Each refers to relationships of its own.
        let dm = values(drawing, "r:dm");
        assert_eq!(dm.len(), 2, "{drawing}");
        assert_ne!(dm[0], dm[1]);
        // And each data names a drawing of the diagram.
        let data: Vec<&str> = after
            .iter()
            .filter(|(k, _)| k.starts_with("xl/diagrams/data"))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(data.len(), 2, "{:?}", after.keys().collect::<Vec<_>>());
        let mut named: Vec<&str> = data.iter().map(|d| values(d, "relId")[0]).collect();
        named.sort_unstable();
        named.dedup();
        assert_eq!(named.len(), 2, "{named:?}");
        for id in named {
            assert!(
                rels.contains(&format!(r#"Id="{id}" Type="http://schemas.microsoft.com/office/2007/relationships/diagramDrawing""#)),
                "{id}: {rels}"
            );
        }
    }
}
