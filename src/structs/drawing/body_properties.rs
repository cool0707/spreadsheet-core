// a:bodyPr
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
        BooleanValue,
        EnumValue,
        Int32Value,
    },
    AdjustValueList,
    ShapeAutoFit,
    TextWrappingValues,
};
use crate::{
    StringValue,
    reader::driver::{
        get_attribute_value,
        xml_read_loop,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

/// Attributes as read: (name, value).
type Attributes = Vec<(Box<str>, Box<str>)>;

#[derive(Clone, Default, Debug)]
pub struct BodyProperties {
    vert_overflow:         StringValue,
    horz_overflow:         StringValue,
    rtl_col:               StringValue,
    anchor:                StringValue,
    wrap:                  EnumValue<TextWrappingValues>,
    rotation:              Int32Value,
    left_inset:            Int32Value,
    top_inset:             Int32Value,
    right_inset:           Int32Value,
    bottom_inset:          Int32Value,
    use_paragraph_spacing: BooleanValue,
    shape_auto_fit:        Option<ShapeAutoFit>,
    /// `a:prstTxWarp` (the warp of WordArt): the preset and its adjust values.
    preset_text_warp:      Option<(Box<str>, AdjustValueList)>,
    /// `a:noAutofit` / `a:normAutofit` (with its attributes), as read.
    other_auto_fit:        Option<(Box<str>, Attributes)>,
    /// The attributes not modelled above (`vert`, `upright`, `numCol`...), as
    /// read.
    other_attributes:      Vec<(Box<str>, Box<str>)>,
    /// The children not modelled above (`a:scene3d`, `a:sp3d`, `a:flatTx`,
    /// `a:extLst`), as read.
    unknown:               crate::tree::Unknown,
}

impl BodyProperties {
    #[inline]
    #[must_use]
    pub fn vert_overflow(&self) -> Option<&str> {
        self.vert_overflow.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use vert_overflow()")]
    pub fn get_vert_overflow(&self) -> Option<&str> {
        self.vert_overflow()
    }

    #[inline]
    pub fn set_vert_overflow<S: Into<String>>(&mut self, value: S) -> &mut BodyProperties {
        self.vert_overflow.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn horz_overflow(&self) -> Option<&str> {
        self.horz_overflow.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use horz_overflow()")]
    pub fn get_horz_overflow(&self) -> Option<&str> {
        self.horz_overflow()
    }

    #[inline]
    pub fn set_horz_overflow<S: Into<String>>(&mut self, value: S) -> &mut BodyProperties {
        self.horz_overflow.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn rtl_col(&self) -> Option<&str> {
        self.rtl_col.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use rtl_col()")]
    pub fn get_rtl_col(&self) -> Option<&str> {
        self.rtl_col()
    }

    #[inline]
    pub fn set_rtl_col<S: Into<String>>(&mut self, value: S) -> &mut BodyProperties {
        self.rtl_col.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn anchor(&self) -> Option<&str> {
        self.anchor.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use anchor()")]
    pub fn get_anchor(&self) -> Option<&str> {
        self.anchor()
    }

    #[inline]
    pub fn set_anchor<S: Into<String>>(&mut self, value: S) -> &mut BodyProperties {
        self.anchor.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn wrap(&self) -> &TextWrappingValues {
        self.wrap.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use wrap()")]
    pub fn get_wrap(&self) -> &TextWrappingValues {
        self.wrap()
    }

    #[inline]
    pub fn set_wrap(&mut self, value: TextWrappingValues) -> &mut BodyProperties {
        self.wrap.set_value(value);
        self
    }

    #[inline]
    #[must_use]
    pub fn rotation(&self) -> i32 {
        self.rotation.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use rotation()")]
    pub fn get_rotation(&self) -> i32 {
        self.rotation()
    }

    #[inline]
    pub fn set_rotation(&mut self, value: i32) {
        self.rotation.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn left_inset(&self) -> i32 {
        self.left_inset.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use left_inset()")]
    pub fn get_left_inset(&self) -> i32 {
        self.left_inset()
    }

    #[inline]
    pub fn set_left_inset(&mut self, value: i32) {
        self.left_inset.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn top_inset(&self) -> i32 {
        self.top_inset.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use top_inset()")]
    pub fn get_top_inset(&self) -> i32 {
        self.top_inset()
    }

    #[inline]
    pub fn set_top_inset(&mut self, value: i32) {
        self.top_inset.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn right_inset(&self) -> i32 {
        self.right_inset.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use right_inset()")]
    pub fn get_right_inset(&self) -> i32 {
        self.right_inset()
    }

    #[inline]
    pub fn set_right_inset(&mut self, value: i32) {
        self.right_inset.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn bottom_inset(&self) -> i32 {
        self.bottom_inset.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use bottom_inset()")]
    pub fn get_bottom_inset(&self) -> i32 {
        self.bottom_inset()
    }

    #[inline]
    pub fn set_bottom_inset(&mut self, value: i32) {
        self.bottom_inset.set_value(value);
    }

    #[inline]
    #[must_use]
    pub fn shape_auto_fit(&self) -> Option<&ShapeAutoFit> {
        self.shape_auto_fit.as_ref()
    }

    #[inline]
    #[must_use]
    pub fn use_paragraph_spacing(&self) -> bool {
        self.use_paragraph_spacing.value()
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use use_paragraph_spacing()")]
    pub fn get_use_paragraph_spacing(&self) -> bool {
        self.use_paragraph_spacing()
    }

    #[inline]
    pub fn set_use_paragraph_spacing(&mut self, value: bool) {
        self.use_paragraph_spacing.set_value(value);
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use shape_auto_fit()")]
    pub fn get_shape_auto_fit(&self) -> Option<&ShapeAutoFit> {
        self.shape_auto_fit()
    }

    #[inline]
    pub fn set_shape_auto_fit(&mut self, value: ShapeAutoFit) -> &mut BodyProperties {
        self.shape_auto_fit = Some(value);
        self
    }

    /// The shape sized to its text (`a:spAutoFit`) or not (no autofit
    /// element): the autofit it had (`a:spAutoFit`, `a:normAutofit`,
    /// `a:noAutofit`) taken away first.
    pub fn set_sized_to_text(&mut self, on: bool) -> &mut BodyProperties {
        self.other_auto_fit = None;
        self.shape_auto_fit = on.then(ShapeAutoFit::default);
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
        empty_flag: bool,
    ) {
        for attr in e.attributes().with_checks(false).flatten() {
            let key = attr.key.into_inner();
            let value = get_attribute_value(&attr).unwrap();
            match key {
                b"rot" => {
                    self.rotation.set_value_string(value);
                }
                b"vertOverflow" => {
                    self.set_vert_overflow(value);
                }
                b"horzOverflow" => {
                    self.set_horz_overflow(value);
                }
                b"rtlCol" => {
                    self.set_rtl_col(value);
                }
                b"anchor" => {
                    self.set_anchor(value);
                }
                b"wrap" => {
                    self.wrap.set_value_string(value);
                }
                b"lIns" => {
                    self.left_inset.set_value_string(value);
                }
                b"tIns" => {
                    self.top_inset.set_value_string(value);
                }
                b"rIns" => {
                    self.right_inset.set_value_string(value);
                }
                b"bIns" => {
                    self.bottom_inset.set_value_string(value);
                }
                b"spcFirstLastPara" => {
                    self.use_paragraph_spacing.set_value_string(value);
                }
                _ => {
                    let key = String::from_utf8_lossy(key).into();
                    self.other_attributes.push((key, value.into()));
                }
            }
        }

        if empty_flag {
            return;
        }

        let mut unknown = crate::tree::UnknownReader::default();
        let mut in_warp = false;
        xml_read_loop!(
            reader,
            ref n @ (Event::Empty(ref e) | Event::Start(ref e)) => {
                let is_empty = matches!(n, Event::Empty(_));
                if !in_warp {
                    unknown.seen(e);
                }
                match e.name().into_inner() {
                    b"a:spAutoFit" => {
                        let obj = ShapeAutoFit::default();
                        ShapeAutoFit::set_attributes(reader, e);
                        self.set_shape_auto_fit(obj);
                        if !is_empty {
                            reader.read_to_end_into(e.name(), &mut Vec::new()).ok();
                        }
                    }
                    b"a:noAutofit" | b"a:normAutofit" => {
                        let name = String::from_utf8_lossy(e.name().into_inner()).into();
                        let attrs = e
                            .attributes()
                            .with_checks(false)
                            .flatten()
                            .map(|a| {
                                let key = String::from_utf8_lossy(a.key.into_inner()).into();
                                (key, get_attribute_value(&a).unwrap().into())
                            })
                            .collect();
                        self.other_auto_fit = Some((name, attrs));
                        if !is_empty {
                            reader.read_to_end_into(e.name(), &mut Vec::new()).ok();
                        }
                    }
                    b"a:prstTxWarp" => {
                        let prst = e
                            .attributes()
                            .with_checks(false)
                            .flatten()
                            .find(|a| a.key.into_inner() == b"prst")
                            .map(|a| get_attribute_value(&a).unwrap())
                            .unwrap_or_default();
                        self.preset_text_warp = Some((prst.into(), AdjustValueList::default()));
                        in_warp = !is_empty;
                    }
                    b"a:avLst" if in_warp => {
                        if let Some((_, list)) = &mut self.preset_text_warp {
                            if !is_empty {
                                list.set_attributes(reader, e);
                            }
                        }
                    }
                    _ if in_warp => {
                        if !is_empty {
                            reader.read_to_end_into(e.name(), &mut Vec::new()).ok();
                        }
                    }
                    _ => unknown.keep(reader, e, is_empty),
                }
            },
            Event::End(ref e) => {
                match e.name().into_inner() {
                    b"a:prstTxWarp" => in_warp = false,
                    b"a:bodyPr" => {
                        self.unknown = unknown.finish();
                        return;
                    }
                    _ => {}
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "a:bodyPr")
        );
    }

    /// The children the struct does not model, as read.
    #[must_use]
    pub fn unknown(&self) -> &crate::tree::Unknown {
        &self.unknown
    }

    pub fn unknown_mut(&mut self) -> &mut crate::tree::Unknown {
        &mut self.unknown
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        /// The children, in the order of the schema.
        const ORDER: [&str; 8] = [
            "a:prstTxWarp",
            "a:noAutofit",
            "a:normAutofit",
            "a:spAutoFit",
            "a:scene3d",
            "a:sp3d",
            "a:flatTx",
            "a:extLst",
        ];
        let empty_flag = &(self.shape_auto_fit.is_none()
            && self.other_auto_fit.is_none()
            && self.preset_text_warp.is_none()
            && self.unknown.is_empty());

        // a:bodyPr
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        if let Some(v) = self.vert_overflow.value() {
            attributes.push(("vertOverflow", v).into());
        }
        if let Some(v) = self.horz_overflow.value() {
            attributes.push(("horzOverflow", v).into());
        }
        if let Some(v) = self.rtl_col.value() {
            attributes.push(("rtlCol", v).into());
        }
        if let Some(v) = self.anchor.value() {
            attributes.push(("anchor", v).into());
        }
        if self.wrap.has_value() {
            attributes.push(("wrap", self.wrap.value_string()).into());
        }
        let rotation = self.rotation.value_string();
        if self.rotation.has_value() {
            attributes.push(("rot", &rotation).into());
        }
        let l_ins = self.left_inset.value_string();
        if self.left_inset.has_value() {
            attributes.push(("lIns", &l_ins).into());
        }
        let t_ins = self.top_inset.value_string();
        if self.top_inset.has_value() {
            attributes.push(("tIns", &t_ins).into());
        }
        let r_ins = self.right_inset.value_string();
        if self.right_inset.has_value() {
            attributes.push(("rIns", &r_ins).into());
        }
        let b_ins = self.bottom_inset.value_string();
        if self.bottom_inset.has_value() {
            attributes.push(("bIns", &b_ins).into());
        }
        if self.use_paragraph_spacing.has_value() {
            attributes.push(
                (
                    "spcFirstLastPara",
                    self.use_paragraph_spacing.value_string(),
                )
                    .into(),
            );
        }

        for (k, v) in &self.other_attributes {
            attributes.push((&**k, &**v).into());
        }

        write_start_tag(writer, "a:bodyPr", attributes, *empty_flag);

        if !*empty_flag {
            let mut unknown = self.unknown.ordered(&ORDER);
            // a:prstTxWarp
            if let Some((prst, list)) = &self.preset_text_warp {
                unknown.before(writer, "a:prstTxWarp");
                write_start_tag(
                    writer,
                    "a:prstTxWarp",
                    vec![("prst", &**prst).into()],
                    false,
                );
                list.write_to(writer);
                write_end_tag(writer, "a:prstTxWarp");
            }
            if self.shape_auto_fit.is_some() {
                unknown.before(writer, "a:spAutoFit");
                ShapeAutoFit::write_to(writer);
            } else if let Some((name, attrs)) = &self.other_auto_fit {
                unknown.before(writer, name);
                let attrs = attrs.iter().map(|(k, v)| (&**k, &**v).into()).collect();
                write_start_tag(writer, &**name, attrs, true);
            }
            unknown.finish(writer);

            write_end_tag(writer, "a:bodyPr");
        }
    }
}
