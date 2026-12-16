// a:gradFill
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
    super::{
        super::EnumValue,
        BooleanValue,
    },
    GradientStopList,
    LinearGradientFill,
    TileFlipValues,
    TileRectangle,
};
use crate::{
    reader::driver::{
        get_attribute,
        set_string_from_xml,
        xml_read_loop,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub struct GradientFill {
    flip:                 EnumValue<TileFlipValues>,
    rotate_with_shape:    BooleanValue,
    gradient_stop_list:   GradientStopList,
    linear_gradient_fill: Option<Box<LinearGradientFill>>,
    tile_rectangle:       Option<Box<TileRectangle>>,
    path:                 Option<GradientPath>,
}

/// The path of a gradient that spreads from a place (`a:path`, 放射 / 四角 /
/// パス): `circle`, `rect` or `shape`, and where it starts (`a:fillToRect`:
/// from the left, top, right and bottom, in 1/1000 %).
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct GradientPath {
    pub path:         String,
    pub fill_to_rect: Option<[i32; 4]>,
}

impl GradientFill {
    /// The path it spreads along (`a:path`), when it is not linear.
    #[inline]
    #[must_use]
    pub fn path(&self) -> Option<&GradientPath> {
        self.path.as_ref()
    }

    #[inline]
    pub fn set_path(&mut self, value: Option<GradientPath>) -> &mut GradientFill {
        self.path = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn flip(&self) -> &TileFlipValues {
        self.flip.value()
    }

    #[inline]
    pub fn set_flip(&mut self, value: TileFlipValues) -> &mut GradientFill {
        self.flip.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn rotate_with_shape(&self) -> bool {
        self.rotate_with_shape.value()
    }

    #[inline]
    pub fn set_rotate_with_shape(&mut self, value: bool) -> &mut GradientFill {
        self.rotate_with_shape.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn gradient_stop_list(&self) -> &GradientStopList {
        &self.gradient_stop_list
    }

    #[inline]
    pub fn gradient_stop_list_mut(&mut self) -> &mut GradientStopList {
        &mut self.gradient_stop_list
    }

    #[inline]
    pub fn set_gradient_stop_list(&mut self, value: GradientStopList) -> &mut GradientFill {
        self.gradient_stop_list = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn linear_gradient_fill(&self) -> Option<&LinearGradientFill> {
        self.linear_gradient_fill.as_deref()
    }

    #[inline]
    pub fn linear_gradient_fill_mut(&mut self) -> Option<&mut LinearGradientFill> {
        self.linear_gradient_fill.as_deref_mut()
    }

    #[inline]
    pub fn set_linear_gradient_fill(&mut self, value: LinearGradientFill) -> &mut GradientFill {
        self.linear_gradient_fill = Some(Box::new(value));
        self
    }

    #[inline]
    #[must_use]
    pub fn tile_rectangle(&self) -> Option<&TileRectangle> {
        self.tile_rectangle.as_deref()
    }

    #[inline]
    pub fn tile_rectangle_mut(&mut self) -> Option<&mut TileRectangle> {
        self.tile_rectangle.as_deref_mut()
    }

    #[inline]
    pub fn set_tile_rectangle(&mut self, value: TileRectangle) -> &mut GradientFill {
        self.tile_rectangle = Some(Box::new(value));
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
    ) {
        set_string_from_xml!(self, e, flip, "flip");
        set_string_from_xml!(self, e, rotate_with_shape, "rotWithShape");

        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let is_empty = matches!(n, Event::Empty(_));
                match e.name().into_inner() {
                b"a:lin" => {
                    let mut obj = LinearGradientFill::default();
                    obj.set_attributes(reader, e, is_empty);
                    self.set_linear_gradient_fill(obj);
                }
                b"a:tileRect" => {
                    let obj = TileRectangle::default();
                    TileRectangle::set_attributes(reader, e, is_empty);
                    self.set_tile_rectangle(obj);
                }
                b"a:gsLst" => {
                    self.gradient_stop_list.set_attributes(reader, e);
                }
                b"a:path" => {
                    self.path = Some(GradientPath {
                        path: get_attribute(e, b"path").unwrap_or_default(),
                        fill_to_rect: None,
                    });
                }
                b"a:fillToRect" => {
                    let v = |k: &[u8]| {
                        get_attribute(e, k).and_then(|v| v.parse().ok()).unwrap_or(0)
                    };
                    if let Some(p) = &mut self.path {
                        p.fill_to_rect = Some([v(b"l"), v(b"t"), v(b"r"), v(b"b")]);
                    }
                }
                _ => (),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"a:gradFill" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:gradFill")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // a:gradFill
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if self.flip.has_value() {
            attributes.push(("flip", self.flip.value_string()).into());
        }
        if self.rotate_with_shape.has_value() {
            attributes.push(("rotWithShape", self.rotate_with_shape.value_string()).into());
        }
        write_start_tag(writer, "a:gradFill", attributes, false);

        // a:gsLst
        self.gradient_stop_list.write_to(writer);

        // a:lin
        if let Some(v) = &self.linear_gradient_fill {
            v.write_to(writer);
        }

        // a:path
        if let Some(p) = &self.path {
            let attrs: crate::structs::AttrCollection = if p.path.is_empty() {
                vec![]
            } else {
                vec![("path", p.path.as_str()).into()]
            };
            match p.fill_to_rect {
                Some([l, t, r, b]) => {
                    write_start_tag(writer, "a:path", attrs, false);
                    let (l, t, r, b) = (l.to_string(), t.to_string(), r.to_string(), b.to_string());
                    write_start_tag(
                        writer,
                        "a:fillToRect",
                        vec![
                            ("l", l.as_str()).into(),
                            ("t", t.as_str()).into(),
                            ("r", r.as_str()).into(),
                            ("b", b.as_str()).into(),
                        ],
                        true,
                    );
                    write_end_tag(writer, "a:path");
                }
                None => write_start_tag(writer, "a:path", attrs, true),
            }
        }

        // a:tileRect
        if self.tile_rectangle.is_some() {
            TileRectangle::write_to(writer);
        }

        write_end_tag(writer, "a:gradFill");
    }
}
