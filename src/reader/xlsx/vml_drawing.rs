use quick_xml::{
    Reader,
    events::Event,
};

use crate::structs::{
    Relationships,
    Worksheet,
    vml::{
        Shape,
        VmlControlShape,
    },
};

pub(crate) fn read(
    worksheet: &mut Worksheet,
    raw: &[u8],
    drawing_relationships: Option<&Relationships<'_>>,
) {
    let data = std::io::Cursor::new(raw);
    let mut reader = Reader::from_reader(data);
    reader.config_mut().trim_text(true);
    // (VML's `<br>` has no end.)
    reader.config_mut().check_end_names = false;

    let mut ole_index = 0;
    let mut comment_index = 0;
    let mut buf = Vec::new();
    // The namespaces of the root, (prefix, URI): for the trees the shapes
    // are read into.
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
                        .kept_content_mut()
                        .add_xml("v:shapetype", xml.trim_start());
                }
                continue;
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => continue,
        };
        match e.name().into_inner() {
            b"v:shape" => {
                // Read once, with its text as it is: what the shape is (the
                // frame of a note, the shape of an embedded object, a
                // control) is in its `x:ClientData`, last in it.
                reader.config_mut().trim_text(false);
                let options = crate::tree::ReadOptions {
                    lenient_br: true,
                    ..Default::default()
                };
                let tree =
                    crate::tree::Tree::read_element_with(&mut reader, &e, false, &context, options);
                reader.config_mut().trim_text(true);
                let Ok(tree) = tree else { break };
                let Some(shape) = tree.document_element() else {
                    continue;
                };
                let client = tree.child(shape, "x:ClientData");
                if client.is_some_and(|c| tree.child(c, "x:Column").is_some()) {
                    // The frame of a note: the notes are in the order of
                    // their frames.
                    if let Some(comment) = worksheet.comments_mut().get_mut(comment_index) {
                        comment.set_shape(Shape::read_node(&tree, shape, drawing_relationships));
                    }
                    comment_index += 1;
                    continue;
                }
                // An embedded object's shape (by its number, which the
                // sheet's `oleObjects` gives; by its place when they do
                // not), or a control's.
                let shape_id = Shape::shape_id_of(&tree, shape);
                let oles = worksheet.ole_objects().ole_object();
                let numbered = oles.iter().any(|o| o.shape_id_read() != 0);
                let ole = if numbered {
                    shape_id.and_then(|n| oles.iter().position(|o| o.shape_id_read() == n))
                } else {
                    (ole_index < oles.len()).then_some(ole_index)
                };
                if let Some(i) = ole {
                    let obj = Shape::read_node(&tree, shape, drawing_relationships);
                    worksheet.ole_objects_mut().ole_object_mut()[i].set_shape(obj);
                    ole_index += 1;
                } else if client.and_then(|c| tree.attribute(c, "ObjectType")) != Some("Note") {
                    if let Some(control) = VmlControlShape::from_tree(tree, drawing_relationships) {
                        worksheet.vml_controls_mut().push(control);
                    }
                }
            }
            b"xml" => {
                context = crate::tree::declarations(&e);
            }
            // The types of the shapes, for the frames of comments of other
            // shapes than Excel's text box.
            b"v:shapetype" => {
                let options = crate::tree::ReadOptions {
                    lenient_br: true,
                    ..Default::default()
                };
                if let Ok(tree) =
                    crate::tree::Tree::read_element_with(&mut reader, &e, false, &context, options)
                {
                    worksheet.kept_content_mut().add_tree("v:shapetype", tree);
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
