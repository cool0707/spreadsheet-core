// xdr:cNvPr
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::super::super::{
    BooleanValue,
    StringValue,
    UInt32Value,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
        xml_read_loop,
    },
    structs::ShapeId,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct NonVisualDrawingProperties {
    id:            UInt32Value,
    name:          StringValue,
    hidden:        BooleanValue,
    /// The alternative text (`descr`) and its title.
    descr:         StringValue,
    title:         StringValue,
    /// The number of the VML shape it is the mirror of (`a14:compatExt`): the
    /// shape in the drawing of a form control or an `ActiveX` control.
    control_shape: UInt32Value,
    /// What it has that is not read: links (`a:hlinkClick`,
    /// `a:hlinkHover`), extensions (`a16:creationId`, `adec:decorative`;
    /// the `a14:compatExt` of a control is read too), other attributes.
    unknown:       crate::tree::Unknown,
}

impl NonVisualDrawingProperties {
    #[inline]
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use id()")]
    pub fn get_id(&self) -> u32 {
        self.id()
    }

    #[inline]
    pub fn set_id(&mut self, value: u32) -> &mut Self {
        self.id.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn name(&self) -> &str {
        self.name.value_str()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use name()")]
    pub fn get_name(&self) -> &str {
        self.name()
    }

    #[inline]
    pub fn set_name<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.name.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.hidden.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use hidden()")]
    pub fn get_hidden(&self) -> bool {
        self.hidden()
    }

    #[inline]
    pub fn set_hidden(&mut self, value: bool) -> &mut Self {
        if !value {
            // (Shown: written without `hidden`, as Excel writes it.)
            self.hidden.remove_value();
            return self;
        }
        self.hidden.set_value(value);
        self
    }

    /// The alternative text of the object (what a screen reader says).
    #[inline]
    #[must_use]
    pub fn description(&self) -> &str {
        self.descr.value_str()
    }

    #[inline]
    pub fn set_description<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.descr.set_value(value);
        self
    }

    /// The title of the alternative text.
    #[inline]
    #[must_use]
    pub fn title(&self) -> &str {
        self.title.value_str()
    }

    #[inline]
    pub fn set_title<S: Into<String>>(&mut self, value: S) -> &mut Self {
        self.title.set_value(value);
        self
    }

    /// The number of the shape of the VML drawing whose mirror this shape is
    /// (`a14:compatExt`, `_x0000_s2049` → 2049): a form control's or an
    /// `ActiveX` control's, which Excel 2010 and later keep hidden in the
    /// drawing. None for other shapes.
    #[inline]
    #[must_use]
    pub fn control_shape_id(&self) -> Option<ShapeId> {
        Some(self.control_shape.value())
            .filter(|&n| n != 0)
            .map(ShapeId)
    }

    /// Makes the shape the mirror of the shape `shape_id` of the VML
    /// drawing (a control's, an embedded object's).
    #[inline]
    pub fn set_control_shape_id(&mut self, shape_id: ShapeId) -> &mut Self {
        self.control_shape.set_value(shape_id.0);
        self
    }

    /// What it has that is not read.
    #[inline]
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    #[inline]
    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flg: bool,
    ) {
        self.id.set_value_string(get_attribute(e, b"id").unwrap());
        self.name
            .set_value_string(get_attribute(e, b"name").unwrap());
        set_string_from_xml!(self, e, hidden, "hidden");
        if let Some(v) = get_attribute(e, b"descr") {
            self.descr.set_value(v);
        }
        if let Some(v) = get_attribute(e, b"title") {
            self.title.set_value(v);
        }
        self.unknown
            .read_attributes(e, &[b"id", b"name", b"hidden", b"descr", b"title"]);

        if empty_flg {
            return;
        }

        let mut unknown = crate::tree::UnknownReader::default();
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                unknown.seen(e);
                unknown.keep(reader, e, false);
            },
            Event::Empty(ref e) => {
                unknown.seen(e);
                unknown.keep(reader, e, true);
            },
            Event::End(ref e) => {
                if matches!(e.name().into_inner(), b"xdr:cNvPr" | b"cNvPr") {
                    unknown.finish_into(&mut self.unknown);
                    break;
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "cNvPr")
        );
        // The number of the control it is the mirror of.
        let shape_id = self.compat_ext().and_then(|(tree, node)| {
            tree.attribute(node, "spid")?
                .strip_prefix("_x0000_s")?
                .parse::<u32>()
                .ok()
        });
        if let Some(id) = shape_id {
            self.control_shape.set_value(id);
        }
    }

    /// The `a14:compatExt` kept (in `a:extLst`), whatever its prefix.
    fn compat_ext(&self) -> Option<(&crate::tree::Tree, crate::tree::Node)> {
        let tree = self.unknown.child("a:extLst")?;
        let node = tree.find_local(tree.root(), "compatExt")?;
        Some((tree, node))
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // (A mirror names the VML shape it stands for.)
        let shape_id = self.control_shape.value();
        let with_inner = shape_id > 0;
        // xdr:cNvPr
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        let id = self.id.value_string();
        attributes.push(("id", &id).into());
        attributes.push(("name", self.name.value_str()).into());
        if self.hidden.has_value() {
            attributes.push(("hidden", self.hidden.value_string()).into());
        }
        if self.descr.has_value() {
            attributes.push(("descr", self.descr.value_str()).into());
        }
        if self.title.has_value() {
            attributes.push(("title", self.title.value_str()).into());
        }
        self.unknown.write_attributes(&mut attributes);

        // The children kept; that of the control's number, its number now.
        let mut unknown = std::borrow::Cow::Borrowed(&self.unknown);
        let spid = format!("_x0000_s{shape_id}");
        let mut own_ext = with_inner;
        if with_inner && self.compat_ext().is_some() {
            let tree = unknown
                .to_mut()
                .children_mut()
                .find(|t| t.document_element().is_some_and(|e| t.is(e, "a:extLst")));
            if let Some(tree) = tree {
                if let Some(node) = tree.find_local(tree.root(), "compatExt") {
                    tree.set_attribute(node, "spid", &spid);
                }
            }
            own_ext = false;
        }
        let empty = !own_ext && unknown.children().next().is_none();
        write_start_tag(writer, "xdr:cNvPr", attributes, empty);
        if empty {
            return;
        }
        for tree in unknown.children() {
            let is_ext = tree
                .document_element()
                .is_some_and(|e| tree.is(e, "a:extLst"));
            if is_ext && own_ext {
                // (Its extensions and the control's.)
                let mut tree = tree.clone();
                let list = tree.document_element().expect("an element");
                let ext = tree.new_element("a:ext");
                tree.set_attribute(ext, "uri", "{63B3BB69-23CF-44E3-9099-C40C66FF867C}");
                let compat = tree.new_element("a14:compatExt");
                tree.set_attribute(compat, "spid", &spid);
                tree.append(ext, compat);
                tree.append(list, ext);
                crate::tree::write_tree(&tree, writer);
                own_ext = false;
            } else {
                crate::tree::write_tree(tree, writer);
            }
        }
        if own_ext {
            write_start_tag(writer, "a:extLst", vec![], false);
            write_start_tag(
                writer,
                "a:ext",
                vec![("uri", "{63B3BB69-23CF-44E3-9099-C40C66FF867C}").into()],
                false,
            );
            write_start_tag(writer, "a14:compatExt", vec![("spid", &spid).into()], true);
            write_end_tag(writer, "a:ext");
            write_end_tag(writer, "a:extLst");
        }
        write_end_tag(writer, "xdr:cNvPr");
    }
}
