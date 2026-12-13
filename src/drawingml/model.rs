//! The drawings of the model read as they are now, without writing the
//! workbook: the drawing and the VML drawing of a sheet as the trees the
//! readers of this module take (what the model would write of them, parsed;
//! no part, no relationship and no archive is made), and the theme's colors.
//! The controls of a sheet are read so by
//! [`controls_of`](super::controls::controls_of).

use std::{
    borrow::Cow,
    collections::HashMap,
};

use crate::{
    helper::const_str::IMAGE_NS,
    structs::{
        Workbook,
        Worksheet,
        drawing::{
            ColorScheme,
            spreadsheet::HeldParts,
        },
    },
    writer::{
        relationships::PartRelationships,
        xlsx::vml_drawing,
    },
    tree::{
        Element,
        Tree,
    },
};

/// What the relationship ids in a tree of the model refer to, by id.
pub type Relationships<'a> = HashMap<String, Relationship<'a>>;

/// What a relationship id refers to.
#[derive(Clone, Debug)]
pub struct Relationship<'a> {
    /// The type of the relationship (`.../relationships/image`).
    pub rel_type: String,
    pub target:   Target<'a>,
}

/// What a relationship goes to.
#[derive(Clone, Debug)]
pub enum Target<'a> {
    /// An address outside the workbook (a hyperlink, a linked picture).
    External(String),
    /// A part the model holds.
    Part(RelatedPart<'a>),
}

/// A part the model holds for what refers to it: a picture, a chart, the
/// data or the drawing of a diagram...
#[derive(Clone, Debug)]
pub struct RelatedPart<'a> {
    /// Its name: as read (`xl/diagrams/data1.xml`), or as the model will
    /// write it (`xl/media/image1.png`). Not that of a part of a file: two
    /// parts may have the same.
    pub name:          String,
    /// Its content as it will be written.
    pub data:          Cow<'a, [u8]>,
    /// What its own relationship ids refer to.
    pub relationships: Relationships<'a>,
}

impl RelatedPart<'_> {
    /// Without borrowing the model.
    fn into_owned(self) -> RelatedPart<'static> {
        RelatedPart {
            name:          self.name,
            data:          Cow::Owned(self.data.into_owned()),
            relationships: self
                .relationships
                .into_iter()
                .map(|(id, r)| {
                    let target = match r.target {
                        Target::External(t) => Target::External(t),
                        Target::Part(p) => Target::Part(p.into_owned()),
                    };
                    (
                        id,
                        Relationship {
                            rel_type: r.rel_type,
                            target,
                        },
                    )
                })
                .collect(),
        }
    }
}

/// A drawing of a sheet as the model would write it now, and what the
/// relationship ids in it refer to ([`Worksheet::drawing_parts`],
/// [`Worksheet::vml_parts`]).
#[derive(Clone, Debug)]
pub struct TreeParts<'a> {
    /// Read as [`Tree::read`] reads a part.
    pub tree:          Tree,
    /// By the ids the tree names them (`r:embed`, `r:id`, `o:relid`...): each
    /// id is one relationship.
    pub relationships: Relationships<'a>,
}

impl Worksheet {
    /// The picture named `name` (`image1.png`: its name in `xl/media`) of
    /// the pictures the model writes for the sheet.
    fn media_named(&self, name: &str) -> Option<RelatedPart<'_>> {
        let media = self
            .media_object_collection()
            .into_iter()
            .find(|m| m.image_name() == name)?;
        Some(RelatedPart {
            name:          format!("xl/media/{name}"),
            data:          Cow::Borrowed(media.image_data()),
            relationships: HashMap::new(),
        })
    }

    /// What the relationships `rels` of a part written for the sheet refer
    /// to: the parts `held` of them, else the pictures of the model.
    fn related<'a>(&'a self, rels: &PartRelationships, held: &HeldParts<'a>) -> Relationships<'a> {
        let mut out = HashMap::new();
        for (id, rel_type, target, external) in rels.iter() {
            let target = if external {
                Target::External(target.to_string())
            } else if let Some(part) = held.of_target(target) {
                Target::Part(match part {
                    Cow::Borrowed(part) => part.as_related(),
                    Cow::Owned(part) => part.as_related().into_owned(),
                })
            } else if let Some(part) = target
                .strip_prefix("../media/")
                .filter(|_| rel_type == IMAGE_NS)
                .and_then(|name| self.media_named(name))
            {
                Target::Part(part)
            } else {
                continue;
            };
            out.insert(
                id.to_string(),
                Relationship {
                    rel_type: rel_type.to_string(),
                    target,
                },
            );
        }
        out
    }

    /// The drawing of the sheet (`xdr:wsDr`: its anchors in the order they
    /// are drawn) as the model would write it now, with what its
    /// relationship ids refer to: the pictures of the model, and the parts
    /// the anchors hold as read (a chart, the data and the drawing of a
    /// diagram, a linked picture's address) with what those refer to. None
    /// without objects. The ids are those the drawing would be written
    /// with. The data of a diagram names its drawing by an id of this
    /// drawing (`dsp:dataModelExt/@relId`), as written. Nothing is written:
    /// no part, no archive.
    #[must_use]
    pub fn drawing_parts(&self) -> Option<TreeParts<'_>> {
        if !self.has_drawing_object() {
            return None;
        }
        let mut writer = quick_xml::Writer::new(std::io::Cursor::new(Vec::new()));
        let mut rels = PartRelationships::new();
        let mut held = HeldParts::default();
        let drawing = self.worksheet_drawing();
        let renamed = drawing.add_part_relationships(&mut rels, &mut held).ok()?;
        drawing.write_to(&mut writer, &mut rels, &renamed);
        Some(TreeParts {
            tree:          Tree::read(&writer.into_inner().into_inner())?,
            relationships: self.related(&rels, &held),
        })
    }

    /// The drawing of the sheet as [`Self::drawing_parts`] gives it, alone.
    /// A chart's part is also [`WorksheetDrawing::chart_xml`] of the id of
    /// its frame.
    ///
    /// [`WorksheetDrawing::chart_xml`]: crate::structs::drawing::spreadsheet::WorksheetDrawing::chart_xml
    #[must_use]
    pub fn drawing_tree(&self) -> Option<Tree> {
        self.drawing_parts().map(|d| d.tree)
    }

    /// The VML drawing of the sheet (the frames of its notes, its embedded
    /// objects and its controls, with the numbers they are written with) as
    /// the model would write it now, with the pictures its relationship ids
    /// (`o:relid`) refer to; None without one.
    #[must_use]
    pub fn vml_parts(&self) -> Option<TreeParts<'_>> {
        let (xml, rels) = vml_drawing::xml_with_relationships(self)?;
        Some(TreeParts {
            tree:          Tree::read_lenient(&xml)?,
            relationships: self.related(&rels, &HeldParts::default()),
        })
    }

    /// The VML drawing of the sheet as [`Self::vml_parts`] gives it, alone.
    #[must_use]
    pub fn vml_tree(&self) -> Option<Tree> {
        Tree::read_lenient(&vml_drawing::xml(self)?)
    }

    /// The picture named `name` (as [`Control::image`] names the picture
    /// shown in place of a control or an embedded object: `image1.emf`).
    ///
    /// [`Control::image`]: super::controls::Control::image
    #[must_use]
    pub fn picture(&self, name: &str) -> Option<Cow<'_, [u8]>> {
        if let Some(part) = self.media_named(name) {
            return Some(part.data);
        }
        self.kept_content()
            .parts()
            .find(|(_, rel_type, part)| {
                *rel_type == IMAGE_NS && part.path().rsplit('/').next() == Some(name)
            })
            .map(|(_, _, part)| part.data())
    }
}

/// The drawing of a sheet as the model has it now, with every part it
/// refers to (pictures, charts and their styles and colors, the data and the
/// drawings of diagrams) under a name, as a [`Package`]: what draws a sheet
/// (RAS's grid, xljs's print layout) reads a part by its name, as from a
/// file, and nothing of the model is borrowed. Made from
/// [`Worksheet::drawing_parts`]; no part is written.
///
/// [`Package`]: super::package::Package
#[derive(Clone, Debug, Default)]
pub struct SheetDrawing {
    /// `xdr:wsDr`.
    drawing: Option<Tree>,
    /// The parts referred to, by the names they have in the model (a
    /// picture's: `xl/media/image1.png`; a second part of the same name
    /// gets a number in front: `1/xl/media/image1.png`).
    files:   HashMap<String, Vec<u8>>,
    /// The relationships of the drawing (under [`SheetDrawing::DRAWING`])
    /// and of the parts: id -> (type, part).
    rels:    HashMap<String, HashMap<String, (String, String)>>,
    theme:   HashMap<String, String>,
}

impl SheetDrawing {
    /// The name of the drawing among the parts (its relationships are
    /// under it).
    pub const DRAWING: &'static str = "drawing";

    /// The drawing of `ws`; `theme`: the colors of the workbook's theme
    /// ([`Workbook::theme_colors`]).
    #[must_use]
    pub fn of(ws: &Worksheet, theme: &HashMap<String, String>) -> SheetDrawing {
        let mut out = SheetDrawing {
            theme: theme.clone(),
            ..Default::default()
        };
        if let Some(d) = ws.drawing_parts() {
            let rels = out.take(d.relationships);
            out.rels.insert(Self::DRAWING.into(), rels);
            out.drawing = Some(d.tree);
        }
        out
    }

    /// The drawing (`xdr:wsDr`: its anchors in the order they are drawn);
    /// None when the sheet has none.
    #[must_use]
    pub fn drawing(&self) -> Option<Element<'_>> {
        self.drawing.as_ref()?.top()
    }

    /// The relationships of the drawing: id -> (type, part).
    #[must_use]
    pub fn drawing_rels(&self) -> HashMap<String, (String, String)> {
        self.rels.get(Self::DRAWING).cloned().unwrap_or_default()
    }

    /// The content of a part.
    #[must_use]
    pub fn bytes(&self, part: &str) -> Option<&[u8]> {
        self.files.get(part).map(Vec::as_slice)
    }

    /// Adds a part that is not one of the drawing's (the picture shown in
    /// place of a control), unless there is one of that name.
    pub fn add_part(&mut self, name: &str, data: Vec<u8>) {
        self.files.entry(name.to_string()).or_insert(data);
    }

    /// Takes the parts the relationships `rels` go to: id -> (type, the
    /// name of the part). An address outside the workbook is left out.
    fn take(&mut self, rels: Relationships) -> HashMap<String, (String, String)> {
        let mut out = HashMap::new();
        for (id, r) in rels {
            let Target::Part(part) = r.target else {
                continue;
            };
            out.insert(id, (r.rel_type, self.put(part)));
        }
        out
    }

    /// Takes `part` with the parts it refers to: the name it is under (its
    /// own, or its own after a number when another part has that name).
    fn put(&mut self, part: RelatedPart) -> String {
        let (mut name, mut n) = (part.name.clone(), 0);
        while self.files.get(&name).is_some_and(|d| *d != *part.data) {
            n += 1;
            name = format!("{n}/{}", part.name);
        }
        if !self.files.contains_key(&name) {
            self.files.insert(name.clone(), part.data.into_owned());
            let rels = self.take(part.relationships);
            if !rels.is_empty() {
                self.rels.insert(name.clone(), rels);
            }
        }
        name
    }
}

/// The parts as XML and their relationships, for what reads a part by its
/// name (the colors of a chart: `AutoColors::of_chart`).
impl super::package::Package for SheetDrawing {
    fn xml(&self, part: &str) -> Option<Tree> {
        Tree::read(self.files.get(part)?)
    }

    fn rels(&self, part: &str) -> HashMap<String, (String, String)> {
        self.rels.get(part).cloned().unwrap_or_default()
    }

    fn theme_colors(&self) -> HashMap<String, String> {
        self.theme.clone()
    }
}

impl Workbook {
    /// The theme's colors by name (accent1, dk1, ...) as RRGGBB.
    #[must_use]
    pub fn theme_colors(&self) -> HashMap<String, String> {
        let colors = self.theme().theme_elements().color_scheme().color_map();
        ColorScheme::NAMES
            .iter()
            .zip(colors)
            .filter(|(_, v)| !v.is_empty())
            .map(|(name, v)| ((*name).to_string(), v.to_uppercase()))
            .collect()
    }
}
