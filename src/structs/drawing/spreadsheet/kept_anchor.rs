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
            OneCellAnchor,
            TwoCellAnchor,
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

/// An anchor of a shape read into the model.
pub(crate) enum ShapeAnchor {
    Two(TwoCellAnchor),
    One(OneCellAnchor),
    Absolute(super::AbsoluteAnchor),
}

impl ShapeAnchor {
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

/// What a child of the root of a drawing holds.
#[allow(clippy::struct_excessive_bools)]
#[derive(Default)]
struct ChildKind {
    chart:     bool,
    /// An anchor (two cells, one cell, absolute) with a shape or a picture
    /// in it.
    shape:     bool,
    /// A frame, an embedded object (`a14:compatExt` of one) or a part of
    /// ink: left to the model.
    other:     bool,
    /// The shape of a form control or an `ActiveX` control (`a14:compatExt`
    /// of a shape the sheet's `oleObjects` does not have): the hidden copy
    /// Excel 2010 and later keep of it, inside an `mc:AlternateContent`.
    control:   bool,
    /// The child is an `mc:AlternateContent` (around an anchor).
    alternate: bool,
    /// An embedded object's shape (`a14:compatExt` of one).
    ole:       bool,
}

impl ChildKind {
    fn kept_shape(&self) -> bool {
        self.shape && !self.other && !self.chart && (!self.alternate || self.control)
    }

    /// An anchor of an object the model does not read (a part of ink...),
    /// not in an `mc:AlternateContent`: the model reads the anchor, and
    /// keeps the object as read.
    fn kept_object(&self) -> bool {
        self.other && !self.ole && !self.chart && !self.alternate
    }
}

/// Reads a drawing (`xl/drawings/drawing1.xml`) into the model, in one
/// pass: each child of the root is read by the model from the file as it
/// is, and those that hold charts and shapes are kept as read as well
/// (with the parts the charts are made of), while the model would not
/// write them so. An anchor that refers to a part the file does not have
/// is the model's only, and so are the shapes of the embedded objects
/// (whose numbers are `ole_shapes`; `None`: not known, every shape with an
/// `a14:compatExt` is the model's), which the model reads with them; an
/// anchor the model does not read (of other prefixes) is
/// only kept. `None` when the drawing has no root.
pub(crate) fn read_drawing(
    data: &[u8],
    rels: Option<&RawRelationships>,
    store: &PartStore,
    ole_objects: &mut crate::structs::OleObjects,
    ole_shapes: Option<&[u32]>,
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
    let root_namespaces = crate::tree::declarations(&root);
    // (For what the model keeps as read.)
    let _scope = crate::tree::NamespaceScope::enter(&root);
    let mut drawing = WorksheetDrawing::default();
    let mut ole_index = 0;
    // The depth below the root; the child of the root being read: where
    // it starts, its number, what it holds.
    let mut depth = 0usize;
    let mut child_start = 0u64;
    let mut child_no: u32 = 0;
    let mut children: u32 = 0;
    let mut kind = ChildKind::default();
    let mut child_is_anchor = false;

    loop {
        let before = reader.buffer_position();
        buf.clear();
        let event = match reader.read_event_into(&mut buf) {
            Ok(Event::Eof) | Err(_) => break,
            Ok(event) => event,
        };
        let mut child_end = false;
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                let empty = matches!(event, Event::Empty(_));
                let local = e.local_name().into_inner();
                if depth == 0 {
                    child_start = before;
                    child_no = children;
                    children += 1;
                    kind = ChildKind::default();
                    child_is_anchor = matches!(
                        local,
                        b"twoCellAnchor" | b"oneCellAnchor" | b"absoluteAnchor"
                    );
                    kind.alternate = local == b"AlternateContent";
                }
                let shape_depth = if kind.alternate { 3 } else { 1 };
                if depth == shape_depth
                    && (child_is_anchor || kind.alternate)
                    && matches!(local, b"sp" | b"grpSp" | b"cxnSp" | b"pic")
                {
                    kind.shape = true;
                }
                if matches!(local, b"graphicFrame" | b"contentPart") {
                    kind.other = true;
                }
                if local == b"compatExt" {
                    let spid = e
                        .attributes()
                        .flatten()
                        .find(|a| a.key.as_ref() == b"spid")
                        .and_then(|a| {
                            String::from_utf8_lossy(&a.value)
                                .strip_prefix("_x0000_s")
                                .and_then(|n| n.parse::<u32>().ok())
                        });
                    match spid {
                        Some(id) if ole_shapes.is_some_and(|o| !o.contains(&id)) => {
                            kind.control = true;
                        }
                        _ => {
                            kind.other = true;
                            kind.ole = true;
                        }
                    }
                }
                if local == b"graphicData" {
                    if let Some(uri) = e.attributes().flatten().find(|a| a.key.as_ref() == b"uri") {
                        if CHART_URIS.contains(&uri.value.as_ref()) {
                            kind.chart = true;
                        }
                    }
                }
                if !empty {
                    depth += 1;
                } else if depth == 0 {
                    child_end = true;
                }
            }
            Event::End(_) => {
                if depth == 0 {
                    // The end of the root.
                    break;
                }
                depth -= 1;
                if depth == 0 {
                    child_end = true;
                }
            }
            _ => {}
        }
        if !child_end {
            continue;
        }
        let (Ok(start), Ok(end)) = (
            usize::try_from(child_start),
            usize::try_from(reader.buffer_position()),
        ) else {
            break;
        };
        let raw = &data[start..end];
        let place = Place(Some(child_no));
        if kind.chart || kind.kept_shape() || kind.kept_object() {
            if let Some(mut kept) =
                KeptAnchor::new(raw, &root_namespaces, &relationships, store, !kind.chart)
            {
                kept.place = place;
                if kind.chart {
                    // A chart of a kind the model knows is read into it as
                    // well (and written as it was read while it is not
                    // changed).
                    match read_model_chart(raw, rels) {
                        Some(mut anchor) => {
                            anchor.place = place;
                            let mut chart = Chart::default();
                            chart.set_two_cell_anchor(anchor);
                            chart.set_kept(kept);
                            drawing.add_chart_collection(chart);
                        }
                        // Another object (a diagram, a chart the model does
                        // not read as one: in a group, at a point of the
                        // sheet): the model reads the anchor, and keeps the
                        // object as read. (One in an `mc:AlternateContent`
                        // is only kept.)
                        None => match read_model_shape(raw, rels)
                            .filter(|a| !kind.alternate && !a.holds_chart())
                        {
                            Some(anchor) => {
                                let anchor = kept.attach_to(anchor, place);
                                drawing.add_shape_anchor(anchor, place);
                            }
                            None => drawing.kept_anchor_collection_mut().push(kept),
                        },
                    }
                } else {
                    // A shape is read into the model, and written as it was
                    // read while it is not changed, when the model would not
                    // write it so.
                    let model_images = kept.model_images().any(|i| i.is_some());
                    match read_model_shape(raw, rels) {
                        Some(anchor) => {
                            let anchor = kept.attach_to(anchor, place);
                            drawing.add_shape_anchor(anchor, place);
                        }
                        // (One the model does not read keeps its pictures
                        // as parts of its own.)
                        None if !model_images => drawing.kept_anchor_collection_mut().push(kept),
                        None => {
                            if kept.own_pictures(rels, store) {
                                drawing.kept_anchor_collection_mut().push(kept);
                            }
                        }
                    }
                }
                continue;
            }
        }
        drawing.read_child(raw, place, rels, ole_objects, &mut ole_index);
    }
    Some(drawing)
}

/// The anchor of a chart of a kind the model knows, read into the model
/// from its XML (`xml`) in the drawing.
fn read_model_chart(xml: &[u8], rels: Option<&RawRelationships>) -> Option<TwoCellAnchor> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    let start = match reader.read_event() {
        Ok(Event::Start(e)) => e.into_owned(),
        _ => return None,
    };
    if start.local_name().into_inner() != b"twoCellAnchor" {
        return None;
    }
    // The model reads the elements by their names with the prefix that
    // Excel uses (or none).
    let prefix = start.name().prefix().map(|p| p.into_inner().to_vec());
    if !matches!(prefix.as_deref(), None | Some(b"xdr")) {
        return None;
    }
    let _scope = crate::tree::NamespaceScope::enter(&start);
    let anchor = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut anchor = TwoCellAnchor::default();
        anchor.set_attributes(&mut reader, &start, rels);
        anchor
    }))
    .ok()?;
    (anchor.is_support() && anchor.is_chart()).then_some(anchor)
}

/// The anchor of a shape read into the model from its XML (`xml`) in the
/// drawing: through an `mc:AlternateContent` (that of a control) to the
/// anchor in its `mc:Choice`. `None` for one the model does not read (an
/// anchor of other prefixes).
fn read_model_shape(xml: &[u8], rels: Option<&RawRelationships>) -> Option<ShapeAnchor> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);
    // The namespaces the elements around the shape declare, for what the
    // model keeps as read.
    let mut scopes = Vec::new();
    let start = loop {
        match reader.read_event() {
            Ok(Event::Start(e))
                if matches!(e.name().into_inner(), b"mc:AlternateContent" | b"mc:Choice") =>
            {
                scopes.push(crate::tree::NamespaceScope::enter(&e));
            }
            Ok(Event::Start(e)) => break e.into_owned(),
            _ => return None,
        }
    };
    scopes.push(crate::tree::NamespaceScope::enter(&start));
    let prefix = start.name().prefix().map(|p| p.into_inner().to_vec());
    if !matches!(prefix.as_deref(), None | Some(b"xdr")) {
        return None;
    }
    let local = start.local_name().into_inner().to_vec();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match local.as_slice() {
        b"twoCellAnchor" => {
            let mut anchor = TwoCellAnchor::default();
            anchor.set_attributes(&mut reader, &start, rels);
            Some(ShapeAnchor::Two(anchor))
        }
        b"oneCellAnchor" => {
            let mut anchor = OneCellAnchor::default();
            anchor.set_attributes(&mut reader, &start, rels);
            Some(ShapeAnchor::One(anchor))
        }
        b"absoluteAnchor" => {
            let mut anchor = super::AbsoluteAnchor::default();
            anchor.set_attributes(&mut reader, &start, rels);
            Some(ShapeAnchor::Absolute(anchor))
        }
        _ => None,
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
    fn new(
        raw: &[u8],
        root_namespaces: &Context,
        relationships: &DrawingRelationships,
        store: &PartStore,
        model_images: bool,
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
                let part = if *external {
                    None
                } else if let Some(part) = store.part(path) {
                    Some(part)
                } else if model_images && rel_type.ends_with("/image") {
                    // Written by the model, which reads the picture too.
                    model_image = Some(path.rsplit('/').next().unwrap_or(path).to_string());
                    None
                } else {
                    return None;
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

    /// Its pictures the model would write made parts of its own, from the
    /// relationships of the drawing (`rels`, which hold them as read): for
    /// an anchor the model does not read. False when one is not there.
    fn own_pictures(&mut self, rels: Option<&RawRelationships>, store: &PartStore) -> bool {
        for r in &mut self.relationships {
            if r.model_image.is_none() {
                continue;
            }
            let Some(file) = rels
                .and_then(|x| x.find_relationship_by_rid(&r.id))
                .map(crate::structs::raw::RawRelationship::raw_file)
                .filter(|f| !f.file_target().is_empty())
            else {
                return false;
            };
            r.part = Some(store.part_of(file.file_target(), file.file_data().to_vec()));
            r.model_image = None;
        }
        true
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
    ) -> Result<ShapeAnchor, Self> {
        let xml = self.tree.to_xml();
        match read_model_shape(xml.as_bytes(), rels) {
            Some(anchor) => {
                let place = self.place;
                Ok(self.attach_to(anchor, place))
            }
            None => Err(self),
        }
    }

    /// The model's anchor `anchor` of this one, at `place`, with this one
    /// kept for writing while the model is not changed, when the model
    /// would not write it as it was read.
    fn attach_to(self, anchor: ShapeAnchor, place: Place) -> ShapeAnchor {
        match anchor {
            ShapeAnchor::Two(mut anchor) => {
                anchor.place = place;
                if !self.written_alike(|w| anchor.write_to(w, &mut PartRelationships::new(), 0)) {
                    anchor.set_kept(self);
                }
                ShapeAnchor::Two(anchor)
            }
            ShapeAnchor::One(mut anchor) => {
                anchor.place = place;
                if !self.written_alike(|w| anchor.write_to(w, &mut PartRelationships::new())) {
                    anchor.set_kept(self);
                }
                ShapeAnchor::One(anchor)
            }
            ShapeAnchor::Absolute(mut anchor) => {
                anchor.place = place;
                if !self.written_alike(|w| anchor.write_to(w, &mut PartRelationships::new())) {
                    anchor.set_kept(self);
                }
                ShapeAnchor::Absolute(anchor)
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
            let to = match self.tree.local_name(node) {
                Some("from") => false,
                Some("to") => true,
                _ => continue,
            };
            let part = |name: &str| {
                self.tree
                    .child_elements(node)
                    .find(|&c| self.tree.local_name(c) == Some(name))
            };
            let number =
                |n: Option<Node>| n.and_then(|n| self.tree.text(n).trim().parse::<u32>().ok());
            let (col, row) = (part("col"), part("row"));
            list.push(Marker {
                to,
                col: col.zip(number(col)),
                row: row.zip(number(row)),
            });
        }
        list
    }

    /// Moves the anchor for rows and columns inserted or removed in its
    /// sheet (the cells of `xdr:from` and `xdr:to`).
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

    /// Whether the anchor goes with rows or columns removed: when all of it
    /// is in them.
    pub(crate) fn is_removed(&self, shift: &Shift) -> bool {
        let markers = self.marker_nodes();
        let cell = |m: &Marker| (m.col.map_or(0, |c| c.1), m.row.map_or(0, |r| r.1));
        let Some(from) = markers.iter().find(|m| !m.to).map(cell) else {
            return false;
        };
        let gone = |num: u32, root: u32, offset: u32| {
            offset != 0 && root != 0 && num + 1 >= root && num + 1 < root + offset
        };
        match markers.iter().find(|m| m.to).map(cell) {
            Some(to) => {
                // Both corners in the same removed columns or rows.
                (gone(from.0, shift.root_col, shift.col) && gone(to.0, shift.root_col, shift.col))
                    || (gone(from.1, shift.root_row, shift.row)
                        && gone(to.1, shift.root_row, shift.row))
            }
            None => {
                gone(from.0, shift.root_col, shift.col) || gone(from.1, shift.root_row, shift.row)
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
    to:  bool,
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
