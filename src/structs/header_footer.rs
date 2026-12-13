// headerFooter
use std::io::Cursor;

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use crate::{
    reader::driver::xml_read_loop,
    structs::{
        OddFooter,
        OddHeader,
    },
    writer::driver::{
        write_end_tag,
        write_start_tag,
        write_text_node,
    },
};

#[derive(Clone, Default, Debug)]
pub struct HeaderFooter {
    odd_header: OddHeader,
    odd_footer: OddFooter,
    /// The headers and footers of even pages and of the first page
    /// (`evenHeader`, `evenFooter`, `firstHeader`, `firstFooter`).
    even_header: Option<Box<str>>,
    even_footer: Option<Box<str>>,
    first_header: Option<Box<str>>,
    first_footer: Option<Box<str>>,
    /// `differentOddEven`, `differentFirst`, `scaleWithDoc`,
    /// `alignWithMargins`; None when the file does not say.
    different_odd_even: Option<bool>,
    different_first: Option<bool>,
    scale_with_doc: Option<bool>,
    align_with_margins: Option<bool>,
}

fn flag(value: &str) -> Option<bool> {
    match value {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

impl HeaderFooter {
    #[inline]
    #[must_use]
    pub fn odd_header(&self) -> &OddHeader {
        &self.odd_header
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use odd_header()")]
    pub fn get_odd_header(&self) -> &OddHeader {
        self.odd_header()
    }

    #[inline]
    pub fn odd_header_mut(&mut self) -> &mut OddHeader {
        &mut self.odd_header
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use odd_header_mut()")]
    pub fn get_odd_header_mut(&mut self) -> &mut OddHeader {
        self.odd_header_mut()
    }

    #[inline]
    pub fn set_odd_header(&mut self, value: OddHeader) -> &mut Self {
        self.odd_header = value;
        self
    }

    #[inline]
    #[must_use]
    pub fn odd_footer(&self) -> &OddFooter {
        &self.odd_footer
    }

    #[inline]
    #[must_use]
    #[deprecated(since = "3.0.0", note = "Use odd_footer()")]
    pub fn get_odd_footer(&self) -> &OddFooter {
        self.odd_footer()
    }

    #[inline]
    pub fn odd_footer_mut(&mut self) -> &mut OddFooter {
        &mut self.odd_footer
    }

    #[inline]
    #[deprecated(since = "3.0.0", note = "Use odd_footer_mut()")]
    pub fn get_odd_footer_mut(&mut self) -> &mut OddFooter {
        self.odd_footer_mut()
    }

    #[inline]
    pub fn set_odd_footer(&mut self, value: OddFooter) -> &mut Self {
        self.odd_footer = value;
        self
    }

    /// The header of even pages (with `different_odd_even`), as Excel codes
    /// it (`&L...&C...&R...`).
    #[must_use]
    pub fn even_header(&self) -> &str {
        self.even_header.as_deref().unwrap_or("")
    }

    pub fn set_even_header(&mut self, value: impl Into<String>) -> &mut Self {
        self.even_header = Some(value.into().into_boxed_str()).filter(|v| !v.is_empty());
        self
    }

    /// The footer of even pages (with `different_odd_even`).
    #[must_use]
    pub fn even_footer(&self) -> &str {
        self.even_footer.as_deref().unwrap_or("")
    }

    pub fn set_even_footer(&mut self, value: impl Into<String>) -> &mut Self {
        self.even_footer = Some(value.into().into_boxed_str()).filter(|v| !v.is_empty());
        self
    }

    /// The header of the first page (with `different_first`).
    #[must_use]
    pub fn first_header(&self) -> &str {
        self.first_header.as_deref().unwrap_or("")
    }

    pub fn set_first_header(&mut self, value: impl Into<String>) -> &mut Self {
        self.first_header = Some(value.into().into_boxed_str()).filter(|v| !v.is_empty());
        self
    }

    /// The footer of the first page (with `different_first`).
    #[must_use]
    pub fn first_footer(&self) -> &str {
        self.first_footer.as_deref().unwrap_or("")
    }

    pub fn set_first_footer(&mut self, value: impl Into<String>) -> &mut Self {
        self.first_footer = Some(value.into().into_boxed_str()).filter(|v| !v.is_empty());
        self
    }

    /// 奇数/偶数ページ別指定 (`differentOddEven`).
    #[must_use]
    pub fn different_odd_even(&self) -> bool {
        self.different_odd_even.unwrap_or(false)
    }

    pub fn set_different_odd_even(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it.)
        self.different_odd_even = (value != false).then_some(value);
        self
    }

    /// 先頭ページのみ別指定 (`differentFirst`).
    #[must_use]
    pub fn different_first(&self) -> bool {
        self.different_first.unwrap_or(false)
    }

    pub fn set_different_first(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it.)
        self.different_first = (value != false).then_some(value);
        self
    }

    /// ドキュメントに合わせて拡大/縮小 (`scaleWithDoc`; on by default).
    #[must_use]
    pub fn scale_with_doc(&self) -> bool {
        self.scale_with_doc.unwrap_or(true)
    }

    pub fn set_scale_with_doc(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it.)
        self.scale_with_doc = (value != true).then_some(value);
        self
    }

    /// ページ余白に合わせて配置 (`alignWithMargins`; on by default).
    #[must_use]
    pub fn align_with_margins(&self) -> bool {
        self.align_with_margins.unwrap_or(true)
    }

    pub fn set_align_with_margins(&mut self, value: bool) -> &mut Self {
        // (The default is not written, as Excel writes it.)
        self.align_with_margins = (value != true).then_some(value);
        self
    }

    fn options(&self) -> crate::structs::AttrCollection<'static> {
        let mut out: crate::structs::AttrCollection = Vec::new();
        let mut add = |name: &'static str, value: Option<bool>| {
            if let Some(v) = value {
                out.push((name, if v { "1" } else { "0" }).into());
            }
        };
        add("differentOddEven", self.different_odd_even);
        add("differentFirst", self.different_first);
        add("scaleWithDoc", self.scale_with_doc);
        add("alignWithMargins", self.align_with_margins);
        out
    }

    #[inline]
    pub(crate) fn has_param(&self) -> bool {
        self.odd_header.has_param()
            || self.odd_footer.has_param()
            || !self.options().is_empty()
            || self.even_header.is_some()
            || self.even_footer.is_some()
            || self.first_header.is_some()
            || self.first_footer.is_some()
    }

    /// Reads the attributes of `headerFooter` (also when it is empty).
    pub(crate) fn set_options(&mut self, e: &BytesStart) {
        for attr in e.attributes().with_checks(false).flatten() {
            let value = crate::reader::driver::unescaped_attribute_value(&attr);
            let value = flag(&value);
            match attr.key.into_inner() {
                b"differentOddEven" => self.different_odd_even = value,
                b"differentFirst" => self.different_first = value,
                b"scaleWithDoc" => self.scale_with_doc = value,
                b"alignWithMargins" => self.align_with_margins = value,
                _ => {}
            }
        }
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
    ) {
        self.set_options(e);
        xml_read_loop!(
            reader,
            Event::Start(ref e) => {
                match e.name().into_inner() {
                b"oddHeader" => {
                    self.odd_header.set_attributes(reader, e);
                }
                b"oddFooter" => {
                    self.odd_footer.set_attributes(reader, e);
                }
                name @ (b"evenHeader" | b"evenFooter" | b"firstHeader" | b"firstFooter") => {
                    let name = name.to_vec();
                    let mut buf = Vec::new();
                    let text = reader
                        .read_text_into(e.name(), &mut buf)
                        .map(|t| crate::helper::utils::unescape_xml_text(&t))
                        .unwrap_or_default();
                    match name.as_slice() {
                        b"evenHeader" => self.set_even_header(text),
                        b"evenFooter" => self.set_even_footer(text),
                        b"firstHeader" => self.set_first_header(text),
                        _ => self.set_first_footer(text),
                    };
                }
                _ => (),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"headerFooter" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "headerFooter")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        if self.has_param() {
            // headerFooter
            write_start_tag(writer, "headerFooter", self.options(), false);

            // oddHeader
            self.odd_header().write_to(writer);

            // oddFooter
            self.odd_footer().write_to(writer);

            for (name, text) in [
                ("evenHeader", &self.even_header),
                ("evenFooter", &self.even_footer),
                ("firstHeader", &self.first_header),
                ("firstFooter", &self.first_footer),
            ] {
                if let Some(text) = text {
                    write_start_tag(writer, name, vec![], false);
                    write_text_node(writer, &**text);
                    write_end_tag(writer, name);
                }
            }

            write_end_tag(writer, "headerFooter");
        }
    }
}
