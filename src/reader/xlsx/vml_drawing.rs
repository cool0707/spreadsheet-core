use quick_xml::{
    Reader,
    events::Event,
};

use crate::structs::{
    Worksheet,
    raw::{
        RawFile,
        RawRelationships,
    },
    vml::{
        KeptVmlShape,
        Shape,
    },
};

pub(crate) fn read(
    worksheet: &mut Worksheet,
    drawing_file: &RawFile,
    drawing_relationships: Option<&RawRelationships>,
) {
    let raw = drawing_file.file_data();
    let data = std::io::Cursor::new(raw);
    let mut reader = Reader::from_reader(data);
    reader.config_mut().trim_text(true);

    let mut ole_index = 0;
    let mut comment_index = 0;
    let mut buf = Vec::new();
    // The namespaces of the root, (prefix, URI): for the shapes kept as
    // trees.
    let mut context = crate::tree::Context::default();

    loop {
        let before = usize::try_from(reader.buffer_position()).unwrap_or(0);
        buf.clear();
        let e = match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => e.into_owned(),
            // A type of shape without children (`<v:shapetype .../>`).
            Ok(Event::Empty(e)) if e.name().into_inner() == b"v:shapetype" => {
                let after = usize::try_from(reader.buffer_position()).unwrap_or(0);
                if let Some(xml) = raw
                    .get(before..after)
                    .and_then(|x| std::str::from_utf8(x).ok())
                {
                    worksheet
                        .kept_relationships_mut()
                        .add_xml("v:shapetype", xml.trim_start());
                }
                continue;
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => continue,
        };
        match e.name().into_inner() {
            b"v:shape" => {
                let mut obj = Shape::default();
                obj.set_attributes(&mut reader, &e, drawing_relationships);
                let after = usize::try_from(reader.buffer_position()).unwrap_or(0);
                if obj.client_data().comment_column_target().is_some() {
                    // The frame of the comment as it was read.
                    if let Some(xml) = raw
                        .get(before..after)
                        .and_then(|x| std::str::from_utf8(x).ok())
                    {
                        obj.set_kept(xml.trim_start(), &context);
                    }
                    if let Some(comment) = worksheet.comments_mut().get_mut(comment_index) {
                        comment.set_shape(obj);
                    }
                    comment_index += 1;
                } else {
                    let xml = raw
                        .get(before..after)
                        .and_then(|x| std::str::from_utf8(x).ok())
                        .map(str::trim_start);
                    let control =
                        xml.and_then(|xml| KeptVmlShape::new(xml, &context, drawing_relationships));
                    // An embedded object's shape (by its number, which the
                    // sheet's `oleObjects` gives; by its place when they do
                    // not), or a control's, kept as read.
                    let oles = worksheet.ole_objects().ole_object();
                    let numbered = oles.iter().any(|o| o.shape_id_read() != 0);
                    let ole = match &control {
                        Some(c) if numbered => {
                            oles.iter().position(|o| o.shape_id_read() == c.shape_id())
                        }
                        _ if numbered => None,
                        _ => (ole_index < oles.len()).then_some(ole_index),
                    };
                    match (ole, control) {
                        (Some(i), _) => {
                            worksheet.ole_objects_mut().ole_object_mut()[i].set_shape(obj);
                            ole_index += 1;
                        }
                        (None, Some(control)) if control.object_type() != "Note" => {
                            worksheet.vml_controls_mut().push(control);
                        }
                        _ => {}
                    }
                }
            }
            b"xml" => {
                context = crate::tree::declarations(&e);
            }
            // The types of the shapes, for the frames of comments of other
            // shapes than Excel's text box.
            b"v:shapetype" => {
                let options = crate::tree::ReadOptions { lenient_br: true };
                if let Ok(tree) =
                    crate::tree::Tree::read_element_with(&mut reader, &e, false, &context, options)
                {
                    worksheet
                        .kept_relationships_mut()
                        .add_tree("v:shapetype", tree);
                }
            }
            _ => {}
        }
    }
}

// fn set_style(comment:&mut Comment, style_string:&str) {
//    let styles: Vec<&str> = style_string.split(';').collect();
//    for style in &styles {
//        let params: Vec<&str> = style.split(':').collect();
//        if params.len() == 2 {
//            let key_string = params[0].replace(" ", "").replace("\r\n", "");
//            let key = key_string.as_str();
//            let value = params[1].replace(" ", "").replace("\r\n", "");
//            match key {
//                "margin-left" => comment.set_margin_left(value),
//                "margin-top" => comment.set_margin_top(value),
//                "width" => comment.set_width(value),
//                "height" => comment.set_height(value),
//                "visibility" => comment.set_visible(if value == "visible" {
// true } else { false }),                _ => {}
//            }
//        }
//    }
//}
