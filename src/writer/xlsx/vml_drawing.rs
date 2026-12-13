use std::io;

use quick_xml::Writer;

use super::{
    XlsxError,
    driver::{
        write_end_tag,
        write_start_tag,
    },
};
use crate::{
    helper::const_str::{
        EXCEL_NS,
        OFFICE_NS,
        PKG_VML_DRAWING_RELS,
        VML_NS,
    },
    structs::{
        OleObject,
        Worksheet,
        WriterManager,
        vml::Shape,
    },
    writer::relationships::PartRelationships,
};

pub(crate) fn write<W: io::Seek + io::Write>(
    worksheet: &Worksheet,
    writer_mng: &mut WriterManager<W>,
) -> Result<String, XlsxError> {
    let Some((writer, rels)) = build(worksheet) else {
        return Ok(String::new());
    };
    let file_no = writer_mng.add_file_at_vml_drawing(writer)?;
    rels.write(
        &format!("{PKG_VML_DRAWING_RELS}{file_no}.vml.rels"),
        writer_mng,
    )?;
    Ok(file_no.to_string())
}

/// The VML drawing of the sheet as it is written (None without one), with
/// no part written: its relationships have the ids given here.
pub(crate) fn xml(worksheet: &Worksheet) -> Option<Vec<u8>> {
    build(worksheet).map(|(writer, _)| writer.into_inner().into_inner())
}

/// As [`xml`], with its relationships (to the pictures of the model).
pub(crate) fn xml_with_relationships(
    worksheet: &Worksheet,
) -> Option<(Vec<u8>, PartRelationships)> {
    build(worksheet).map(|(writer, rels)| (writer.into_inner().into_inner(), rels))
}

/// The VML drawing of the sheet and its relationships (None without one).
fn build(worksheet: &Worksheet) -> Option<(Writer<io::Cursor<Vec<u8>>>, PartRelationships)> {
    let mut rels = PartRelationships::new();
    if !worksheet.has_legacy_drawing() {
        return None;
    }

    let mut writer = Writer::new(io::Cursor::new(Vec::new()));
    let _declared =
        crate::tree::WrittenScope::enter(&[("v", VML_NS), ("o", OFFICE_NS), ("x", EXCEL_NS)]);
    // xml
    write_start_tag(
        &mut writer,
        "xml",
        vec![
            ("xmlns:v", VML_NS).into(),
            ("xmlns:o", OFFICE_NS).into(),
            ("xmlns:x", EXCEL_NS).into(),
        ],
        false,
    );

    // o:shapelayout
    write_start_tag(
        &mut writer,
        "o:shapelayout",
        vec![("v:ext", "edit").into()],
        false,
    );

    let ShapeIds {
        comments: comment_ids,
        blocks,
        ..
    } = shape_ids(worksheet);
    let controls = worksheet.vml_controls();
    let comments = if worksheet.has_comments() {
        worksheet.comments()
    } else {
        &[]
    };
    let data = blocks
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    write_start_tag(
        &mut writer,
        "o:idmap",
        vec![("v:ext", "edit").into(), ("data", data).into()],
        true,
    );

    write_end_tag(&mut writer, "o:shapelayout");

    // ole_object
    if worksheet.has_ole_objects() {
        // v:shapetype
        write_start_tag(
            &mut writer,
            "v:shapetype",
            vec![
                ("id", "_x0000_t75").into(),
                ("coordsize", "21600,21600").into(),
                ("o:spt", "75").into(),
                ("o:preferrelative", "t").into(),
                ("path", "m@4@5l@4@11@9@11@9@5xe").into(),
                ("filled", "f").into(),
                ("stroked", "f").into(),
            ],
            false,
        );

        // v:stroke
        write_start_tag(
            &mut writer,
            "v:stroke",
            vec![("joinstyle", "miter").into()],
            true,
        );

        // v:formulas
        write_start_tag(&mut writer, "v:formulas", vec![], false);
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "if lineDrawn pixelLineWidth 0").into()],
            true,
        );
        write_start_tag(&mut writer, "v:f", vec![("eqn", "sum @0 1 0").into()], true);
        write_start_tag(&mut writer, "v:f", vec![("eqn", "sum 0 0 @1").into()], true);
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "prod @2 1 2").into()],
            true,
        );
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "prod @3 21600 pixelWidth").into()],
            true,
        );
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "prod @3 21600 pixelHeight").into()],
            true,
        );
        write_start_tag(&mut writer, "v:f", vec![("eqn", "sum @0 0 1").into()], true);
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "prod @6 1 2").into()],
            true,
        );
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "prod @7 21600 pixelWidth").into()],
            true,
        );
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "sum @8 21600 0").into()],
            true,
        );
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "prod @7 21600 pixelHeight").into()],
            true,
        );
        write_start_tag(
            &mut writer,
            "v:f",
            vec![("eqn", "sum @10 21600 0").into()],
            true,
        );
        write_end_tag(&mut writer, "v:formulas");

        // v:path
        write_start_tag(
            &mut writer,
            "v:path",
            vec![
                ("o:extrusionok", "f").into(),
                ("gradientshapeok", "t").into(),
                ("o:connecttype", "rect").into(),
            ],
            true,
        );

        // o:lock
        write_start_tag(
            &mut writer,
            "o:lock",
            vec![("v:ext", "edit").into(), ("aspectratio", "t").into()],
            true,
        );

        write_end_tag(&mut writer, "v:shapetype");

        for (id, shape) in ole_shapes(worksheet) {
            // v:shape
            shape.write_to(&mut writer, id, &mut rels);
        }
    }

    // comment
    if worksheet.has_comments() {
        // v:shapetype
        write_start_tag(
            &mut writer,
            "v:shapetype",
            vec![
                ("id", "_x0000_t202").into(),
                ("coordsize", "21600,21600").into(),
                ("o:spt", "202").into(),
                ("path", "m,l,21600r21600,l21600,xe").into(),
            ],
            false,
        );

        // v:stroke
        write_start_tag(
            &mut writer,
            "v:stroke",
            vec![("joinstyle", "miter").into()],
            true,
        );

        // v:path
        write_start_tag(
            &mut writer,
            "v:path",
            vec![
                ("gradientshapeok", "t").into(),
                ("o:connecttype", "rect").into(),
            ],
            true,
        );

        write_end_tag(&mut writer, "v:shapetype");

        // The other types of shapes the frames are of.
        let mut written = vec!["_x0000_t202".to_string()];
        for comment in worksheet.comments() {
            let Some(id) = comment.shape().get_type().strip_prefix('#') else {
                continue;
            };
            if written.iter().any(|w| w == id) {
                continue;
            }
            if let Some(tree) = worksheet.kept_content().shapetype(id) {
                crate::tree::write_tree(tree, &mut writer);
                written.push(id.to_string());
            }
        }

        for (comment, &id) in comments.iter().zip(&comment_ids) {
            // v:shape
            comment.shape().write_to(&mut writer, id, &mut rels);
        }
    }

    // The controls, as they were read, with the types of shapes they are of.
    let mut written: Vec<&str> = Vec::new();
    if worksheet.has_ole_objects() {
        written.push("_x0000_t75");
    }
    if worksheet.has_comments() {
        written.push("_x0000_t202");
    }
    for control in controls {
        let Some(id) = control.shape_type().and_then(|t| t.strip_prefix('#')) else {
            continue;
        };
        if written.contains(&id) {
            continue;
        }
        if let Some(tree) = worksheet.kept_content().shapetype(id) {
            crate::tree::write_tree(tree, &mut writer);
        }
        written.push(id);
    }
    for control in controls {
        control.write_to(&mut writer, &mut rels);
    }

    write_end_tag(&mut writer, "xml");

    Some((writer, rels))
}

/// The numbers of the shapes of the embedded objects of a sheet, in the
/// order of the objects, as they are written: as read when that is free
/// (not a control's, not that of an object before), else the next free
/// from 1025.
pub(crate) fn ole_shape_ids(worksheet: &Worksheet) -> Vec<usize> {
    let objects = if worksheet.has_ole_objects() {
        worksheet.ole_objects().ole_object()
    } else {
        &[]
    };
    let mut taken: Vec<usize> = worksheet
        .vml_controls()
        .iter()
        .map(|c| c.shape_id().0 as usize)
        .collect();
    let read: Vec<Option<usize>> = objects
        .iter()
        .map(|o| {
            let n = o.shape_id_read() as usize;
            (n > 1024 && !taken.contains(&n)).then(|| {
                taken.push(n);
                n
            })
        })
        .collect();
    let mut next = 1025;
    read.into_iter()
        .map(|id| {
            id.unwrap_or_else(|| {
                while taken.contains(&next) {
                    next += 1;
                }
                taken.push(next);
                next
            })
        })
        .collect()
}

/// The shapes of the embedded objects of a sheet with their numbers, as
/// they are written ([`ole_shape_ids`]).
fn ole_shapes(worksheet: &Worksheet) -> impl Iterator<Item = (usize, &Shape)> {
    let objects = if worksheet.has_ole_objects() {
        worksheet.ole_objects().ole_object()
    } else {
        &[]
    };
    ole_shape_ids(worksheet)
        .into_iter()
        .zip(objects.iter().map(OleObject::shape))
}

/// The shape of each embedded object of the sheet as it is written in the
/// VML drawing (a `v:shape`; the ids of its pictures are not those of a
/// file).
pub(crate) fn ole_shapes_xml(worksheet: &Worksheet) -> Vec<Vec<u8>> {
    let _declared =
        crate::tree::WrittenScope::enter(&[("v", VML_NS), ("o", OFFICE_NS), ("x", EXCEL_NS)]);
    ole_shapes(worksheet)
        .map(|(id, shape)| {
            let mut writer = Writer::new(io::Cursor::new(Vec::new()));
            shape.write_to(&mut writer, id, &mut PartRelationships::new());
            writer.into_inner().into_inner()
        })
        .collect()
}

/// The numbers of the shapes of the VML drawing of a sheet (1025 of
/// `_x0000_s1025`), as they are written: the one place they are given.
pub(crate) struct ShapeIds {
    /// All of them: the embedded objects', the controls', the frames' of
    /// the notes.
    pub(crate) taken:    Vec<usize>,
    /// Those of the frames of the notes, in the order of the notes.
    pub(crate) comments: Vec<usize>,
    /// The blocks of 1024 numbers they are in (`o:idmap`), in order.
    pub(crate) blocks:   Vec<u32>,
}

/// The controls as read, the embedded objects ([`ole_shape_ids`]) and the
/// frames of the notes as read when free (Excel names a note's by it:
/// `Comment 4097`), else the next free from 1025.
pub(crate) fn shape_ids(worksheet: &Worksheet) -> ShapeIds {
    let controls = worksheet.vml_controls();
    let mut taken: Vec<usize> = ole_shape_ids(worksheet)
        .into_iter()
        .chain(controls.iter().map(|c| c.shape_id().0 as usize))
        .collect();
    let comments = if worksheet.has_comments() {
        worksheet.comments()
    } else {
        &[]
    };
    let read: Vec<Option<usize>> = comments
        .iter()
        .map(|c| {
            let n = c.shape().shape_id_read()? as usize;
            (n > 1024 && !taken.contains(&n)).then(|| {
                taken.push(n);
                n
            })
        })
        .collect();
    // (New frames after the others, in the drawing's first block.)
    let mut next = taken
        .iter()
        .filter(|&&n| n > 1024)
        .min()
        .map_or(1025, |&n| n / 1024 * 1024 + 1);
    let comments = read
        .into_iter()
        .map(|id| {
            id.unwrap_or_else(|| {
                while taken.contains(&next) {
                    next += 1;
                }
                taken.push(next);
                next
            })
        })
        .collect();
    let mut blocks: Vec<u32> = taken
        .iter()
        .map(|&n| u32::try_from(n / 1024).unwrap_or(1))
        .filter(|&b| b > 0)
        .collect();
    if blocks.is_empty() {
        blocks.push(1);
    }
    blocks.sort_unstable();
    blocks.dedup();
    ShapeIds {
        taken,
        comments,
        blocks,
    }
}
