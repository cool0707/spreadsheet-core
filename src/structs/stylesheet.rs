// styleSheet
use std::{
    io::Cursor,
    sync::Arc,
};

use quick_xml::{
    Reader,
    Writer,
    events::{
        BytesStart,
        Event,
    },
};

use super::{
    BordersCrate,
    CellFormat,
    CellFormats,
    CellStyleFormats,
    CellStyles,
    Colors,
    DifferentialFormats,
    Fills,
    Fonts,
    NumberingFormats,
    Style,
};
use crate::{
    helper::const_str::{
        MC_NS,
        SHEET_MAIN_NS,
        SHEET_MS_MAIN_NS,
        SHEETML_AC_NS,
    },
    reader::driver::xml_read_loop,
    writer::driver::{
        write_end_tag,
        write_start_tag,
    },
};

#[derive(Clone, Default, Debug)]
pub(crate) struct Stylesheet {
    numbering_formats:    NumberingFormats,
    fonts:                Fonts,
    fills:                Fills,
    borders:              BordersCrate,
    cell_style_formats:   CellStyleFormats,
    cell_formats:         CellFormats,
    cell_styles:          CellStyles,
    differential_formats: DifferentialFormats,
    colors:               Colors,
    maked_style_list:     Vec<Arc<Style>>,
    /// The places in `maked_style_list` of the styles of a hash.
    style_index:          std::collections::HashMap<u64, Vec<u32>>,
    /// Styles made that write as a cell format there was (one read: its
    /// style has the font, fill and borders of the format), with its place.
    style_aliases:        std::collections::HashMap<u64, Vec<(Arc<Style>, u32)>>,
    /// The cell formats by what they write, once a style looked for them.
    format_places:        Option<std::collections::HashMap<Vec<u8>, u32>>,
    /// `tableStyles` (the table and pivot styles of the workbook's own, with
    /// the defaults) as read: their elements refer to the dxfs read, which
    /// keep their places.
    kept_table_styles:    Option<crate::tree::Tree>,
    /// `colors` as read: the palette (`indexedColors`, which the indexed
    /// colors of the cells are taken from) and the recent colors.
    kept_colors:          Option<crate::tree::Tree>,
    /// The font of the Normal style set by `Workbook::set_default_font`:
    /// written as the first font, whatever the cells made of it.
    default_font:         Option<(Box<str>, f64)>,
    /// `extLst` (slicer and timeline styles and their dxfs) as read.
    kept_ext_list:        Option<crate::tree::Tree>,
}

impl Stylesheet {

    /// See `Workbook::hyperlink_style`.
    pub(crate) fn hyperlink_style(&mut self) -> u32 {
        if let Some(s) = self.cell_styles.cell_style().iter().find(|s| s.builtin_id() == 8) {
            return s.format_id();
        }
        let mut font = super::Font::default();
        if let Some(standard) = self.fonts.font().first() {
            font.set_font_size(standard.font_size().clone());
            font.set_font_name(standard.font_name().clone());
            font.set_font_family_numbering(standard.font_family_numbering().clone());
            font.set_font_char_set(standard.font_char_set().clone());
            font.set_font_scheme(standard.font_scheme().clone());
        }
        font.set_underline("single");
        font.color_mut().set_theme_index(10);
        let font_id = u32::try_from(self.fonts.font().len()).unwrap_or(u32::MAX);
        self.fonts.set_font(font);
        let mut xf = CellFormat::default();
        xf.set_number_format_id(0)
            .set_font_id(font_id)
            .set_fill_id(0)
            .set_border_id(0)
            .set_apply_number_format(false)
            .set_apply_fill(false)
            .set_apply_border(false)
            .set_apply_alignment(false)
            .set_apply_protection(false);
        if let Some(a) = self.cell_style_formats.cell_format().first().and_then(CellFormat::alignment) {
            xf.set_alignment(a.clone());
        }
        let xf_id = u32::try_from(self.cell_style_formats.cell_format().len()).unwrap_or(u32::MAX);
        self.cell_style_formats.set_cell_format(xf);
        let mut style = super::CellStyle::default();
        style.set_name("ハイパーリンク").set_builtin_id(8).set_format_id(xf_id);
        self.cell_styles.add_cell_style(style);
        xf_id
    }

    #[inline]
    /// The font of the Normal style: its name and size.
    pub(crate) fn default_font(&self) -> Option<(String, f64)> {
        if let Some((name, size)) = &self.default_font {
            return Some((name.to_string(), *size));
        }
        let first = self.fonts.font().first()?;
        Some((first.name().to_string(), if first.size() > 0.0 { first.size() } else { 11.0 }))
    }

    /// The theme's font the Normal style's font is (`minor`, `major`), or
    /// none: one set by `Workbook::set_default_font` is not the theme's.
    pub(crate) fn default_font_scheme(&self) -> &str {
        if self.default_font.is_some() {
            return "";
        }
        self.fonts.font().first().map_or("", |f| f.scheme())
    }

    /// The font of the number `id` of the stylesheet (a `fontId`, as
    /// `phoneticPr` gives the font of furigana), the first one as the Normal
    /// style's font is set.
    pub(crate) fn font_by_id(&self, id: u32) -> Option<super::Font> {
        let mut font = self.fonts.font().get(id as usize)?.clone();
        if let (0, Some((name, size))) = (id, &self.default_font) {
            font.set_name(name.to_string()).set_size(*size);
        }
        Some(font)
    }

    /// The number of `font` in the stylesheet (a `fontId`), added when it has
    /// none like it.
    pub(crate) fn font_id_of(&mut self, font: &super::Font) -> u32 {
        if let Some(id) = (1..self.fonts.font().len()).find(|i| self.fonts.font()[*i] == *font) {
            return u32::try_from(id).unwrap_or(u32::MAX);
        }
        let id = u32::try_from(self.fonts.font().len()).unwrap_or(u32::MAX);
        self.fonts.set_font(font.clone());
        id
    }

    pub(crate) fn set_default_font(&mut self, name: &str, size: f64) {
        self.default_font = Some((name.into(), size));
    }

    /// The table styles the workbook defines, with the default styles of
    /// tables and pivot tables.
    pub(crate) fn table_styles(&self) -> (Option<String>, Option<String>, Vec<super::CustomTableStyle>) {
        self.kept_table_styles
            .as_ref()
            .map(|tree| super::custom_table_style::read(&tree.to_xml()))
            .unwrap_or_default()
    }

    pub(crate) fn differential_formats(&self) -> &DifferentialFormats {
        &self.differential_formats
    }

    #[inline]
    pub(crate) fn differential_formats_mut(&mut self) -> &mut DifferentialFormats {
        &mut self.differential_formats
    }

    #[inline]
    /// The format of numbers numbered `id` (built in, or of the file).
    pub(crate) fn numbering_format_of(&self, id: u32) -> Option<super::NumberingFormat> {
        if let Some(f) = self.numbering_formats.numbering_format().get(&id) {
            return Some(f.clone());
        }
        let mut f = super::NumberingFormat::default();
        if super::numbering_format::FILL_BUILT_IN_FORMAT_CODES.get(&id).is_some() {
            f.set_number_format_id(id);
            return Some(f);
        }
        (id < 164).then(|| {
            f.set_number_format_id_as_read(id).set_format_code_as_read("");
            f
        })
    }

    /// The number of the format of numbers `code`: a built-in one's, the
    /// file's, or a new one's added.
    pub(crate) fn numbering_format_id(&mut self, code: &str) -> u32 {
        let mut style = Style::default();
        style.number_format_mut().set_format_code(code);
        self.numbering_formats.set_style(&style)
    }

    pub(crate) fn style(&self, id: usize) -> Style {
        self.maked_style_list.get(id).map(|s| Style::clone(s)).unwrap_or_default()
    }

    /// [`Self::style`], shared: as the cells read have it.
    pub(crate) fn shared_style(&self, id: usize) -> Arc<Style> {
        self.maked_style_list.get(id).cloned().unwrap_or_default()
    }

    pub(crate) fn make_style(&mut self) -> &mut Self {
        let mut styles = Vec::with_capacity(self.cell_formats.cell_format().len());
        for cell_format in self.cell_formats.cell_format() {
            let def_cell_format = self
                .cell_style_formats
                .cell_format()
                .get(cell_format.format_id() as usize)
                .cloned()
                .unwrap_or_default();

            let mut style = Style::default();
            self.style_by_cell_format(&mut style, &def_cell_format, cell_format);
            styles.push(style);
        }
        for style in styles {
            self.push_style(style);
        }

        self
    }

    pub(crate) fn style_by_cell_format(
        &self,
        style: &mut Style,
        def_cell_format: &CellFormat,
        cell_format: &CellFormat,
    ) {
        // number_format
        let mut apply = true;
        if def_cell_format.has_apply_number_format() {
            apply = def_cell_format.apply_number_format();
        }
        if cell_format.has_apply_number_format() {
            apply = cell_format.apply_number_format();
        }
        if apply {
            let id = cell_format.number_format_id();
            if let Some(obj) = self.numbering_formats.numbering_format().get(&id) {
                style.set_numbering_format(obj.clone());
            } else if id < 164 {
                // A built-in format whose code depends on the language of Excel
                // (5-8, 23-26, 41-43, 63-66...): keep the id, or every such style
                // reads the same and they are merged into one when saving.
                let mut obj = super::NumberingFormat::default();
                obj.set_number_format_id_as_read(id).set_format_code_as_read("");
                style.set_numbering_format(obj);
            }
        }

        // font
        let mut apply = true;
        if def_cell_format.has_apply_font() {
            apply = def_cell_format.apply_font();
        }
        if cell_format.has_apply_font() {
            apply = cell_format.apply_font();
        }
        if apply {
            let id = cell_format.font_id() as usize;
            if let Some(obj) = self.fonts.font().get(id) {
                style.set_font(obj.clone());
            }
        }

        // fill
        let mut apply = true;
        if def_cell_format.has_apply_fill() {
            apply = def_cell_format.apply_fill();
        }
        if cell_format.has_apply_fill() {
            apply = cell_format.apply_fill();
        }
        if apply {
            let id = cell_format.fill_id() as usize;
            if let Some(obj) = self.fills.fill().get(id) {
                style.set_fill(obj.clone());
            }
        }

        // borders
        let mut apply = true;
        if def_cell_format.has_apply_border() {
            apply = def_cell_format.apply_border();
        }
        if cell_format.has_apply_border() {
            apply = cell_format.apply_border();
        }
        if apply {
            let id = cell_format.border_id() as usize;
            if let Some(obj) = self.borders.borders().get(id) {
                style.set_borders(obj.clone());
            }
        }

        // format_id
        style.set_format_id(cell_format.format_id());
        style.set_quote_prefix(cell_format.quote_prefix());
        style.set_pivot_button(cell_format.pivot_button());

        // alignment
        let mut apply = true;
        if def_cell_format.has_apply_alignment() {
            apply = def_cell_format.apply_alignment();
        }
        if cell_format.has_apply_alignment() {
            apply = cell_format.apply_alignment();
        }
        if apply {
            if let Some(v) = def_cell_format.alignment() {
                style.set_alignment(v.clone());
            }
            if let Some(v) = cell_format.alignment() {
                style.set_alignment(v.clone());
            }
        }

        // protection
        let mut apply = true;
        if def_cell_format.has_apply_protection() {
            apply = def_cell_format.apply_protection();
        }
        if cell_format.has_apply_protection() {
            apply = cell_format.apply_protection();
        }
        if !apply {
            return;
        }

        if let Some(v) = def_cell_format.protection() {
            style.set_protection(v.clone());
        }
        if let Some(v) = cell_format.protection() {
            style.set_protection(v.clone());
        }
    }

    /// Adds a style to the list of those the cell formats stand for.
    fn push_style(&mut self, style: Style) {
        let index = u32::try_from(self.maked_style_list.len()).unwrap_or(u32::MAX);
        self.style_index
            .entry(Self::style_hash(&style))
            .or_default()
            .push(index);
        self.maked_style_list.push(Arc::new(style));
    }

    fn style_hash(style: &Style) -> u64 {
        use std::hash::{
            Hash,
            Hasher,
        };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        style.hash(&mut hasher);
        hasher.finish()
    }

    /// The number of the cell format of `style` (`s` of a cell), made when
    /// the stylesheet has none for it.
    pub(crate) fn set_style(&mut self, style: &Style) -> u32 {
        if *style == Style::default() {
            return 0;
        }
        let hash = Self::style_hash(style);
        if let Some(found) = self.style_index.get(&hash).and_then(|places| {
            places
                .iter()
                .find(|&&i| *self.maked_style_list[i as usize] == *style)
        }) {
            return *found;
        }
        if let Some((_, found)) = self
            .style_aliases
            .get(&hash)
            .and_then(|list| list.iter().find(|(s, _)| **s == *style))
        {
            return *found;
        }
        let index = u32::try_from(self.maked_style_list.len()).unwrap_or(u32::MAX);
        let mut cell_format = CellFormat::default();

        let number_format_id = self.numbering_formats.set_style(style);
        let font_id = self.fonts.set_style(style);
        let fill_id = self.fills.set_style(style);
        let border_id = self.borders.set_style(style);
        // The cell style (`xfId`), when the stylesheet has it.
        let format_id = if (style.format_id() as usize) < self.cell_style_formats.cell_format().len() {
            style.format_id()
        } else {
            0
        };
        cell_format.set_quote_prefix(style.quote_prefix());
        cell_format.set_pivot_button(style.pivot_button());

        cell_format.set_number_format_id(number_format_id);
        cell_format.set_font_id(font_id);
        cell_format.set_fill_id(fill_id);
        cell_format.set_border_id(border_id);
        cell_format.set_format_id(format_id);

        if style.numbering_format().is_some() {
            cell_format.set_apply_number_format(true);
        }

        if style.font().is_some() {
            cell_format.set_apply_font(true);
        }

        if style.fill().is_some() {
            cell_format.set_apply_fill(true);
        }

        if style.borders().is_some() {
            cell_format.set_apply_border(true);
        }

        if let Some(v) = style.alignment() {
            cell_format.set_alignment(v.clone());
            cell_format.set_apply_alignment(true);
        }

        if let Some(v) = style.protection() {
            cell_format.set_protection(v.clone());
            cell_format.set_apply_protection(true);
        }

        // The same format as one there was (read, or made of another style
        // that writes the same): that one.
        let written = Self::written(&cell_format);
        if self.format_places.is_none() {
            let places = self
                .cell_formats
                .cell_format()
                .iter()
                .enumerate()
                .map(|(i, f)| (Self::written(f), u32::try_from(i).unwrap_or(u32::MAX)))
                .rev()
                .collect();
            self.format_places = Some(places);
        }
        if let Some(&found) = self.format_places.as_ref().and_then(|p| p.get(&written)) {
            if (found as usize) < self.maked_style_list.len() {
                self.style_aliases.entry(hash).or_default().push((Arc::new(style.clone()), found));
                return found;
            }
        }
        if let Some(places) = self.format_places.as_mut() {
            places.entry(written).or_insert(index);
        }
        self.push_style(style.clone());
        self.cell_formats.set_cell_format(cell_format);
        index
    }

    /// What a cell format writes.
    fn written(format: &CellFormat) -> Vec<u8> {
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        format.write_to(&mut writer, true);
        writer.into_inner().into_inner()
    }

    pub(crate) fn set_defalut_value(&mut self) -> &mut Self {
        let style = Style::default_value();
        self.set_style(&style);
        let style = Style::default_value_2();
        self.set_style(&style);
        self
    }

    pub(crate) fn set_attributes<R: std::io::BufRead>(
        &mut self,
        reader: &mut Reader<R>,
        e: &BytesStart,
    ) {
        self.numbering_formats.build_in_formats();
        // (The elements kept are read as trees, in the namespaces of the
        // root.)
        let _scope = crate::tree::NamespaceScope::enter(e);

        xml_read_loop!(
            reader,
            Event::Empty(ref e) => {
                if e.name().into_inner() == b"tableStyles" {
                    self.kept_table_styles = crate::tree::read_kept(reader, e, true);
                }
            },
            Event::Start(ref e) => {
                match e.name().into_inner() {
                    b"tableStyles" => {
                        self.kept_table_styles = crate::tree::read_kept(reader, e, false);
                    }
                    b"extLst" => {
                        self.kept_ext_list = crate::tree::read_kept(reader, e, false);
                    }
                    b"numFmts" => {
                        self.numbering_formats.set_attributes(reader, e);
                    }
                    b"fonts" => {
                        self.fonts.set_attributes(reader, e);
                    }
                    b"fills" => {
                        self.fills.set_attributes(reader, e);
                    }
                    b"borders" => {
                        self.borders.set_attributes(reader, e);
                    }
                    b"cellStyleXfs" => {
                        self.cell_style_formats.set_attributes(reader, e);
                    }
                    b"cellXfs" => {
                        self.cell_formats.set_attributes(reader, e);
                        self.format_places = None;
                    }
                    b"cellStyles" => {
                        self.cell_styles.set_attributes(reader, e);
                    }
                    b"dxfs" => {
                        self.differential_formats.set_attributes(reader, e);
                    }
                    b"colors" => {
                        self.kept_colors = crate::tree::read_kept(reader, e, false);
                    }
                    _ => (),
                }
            },
            Event::End(ref e) => {
                if e.name().into_inner() == b"styleSheet" {
                    return
                }
            },
            Event::Eof => panic!("Error: Could not find {} end element", "styleSheet")
        );
    }

    pub(crate) fn write_to(&self, writer: &mut Writer<Cursor<Vec<u8>>>) {
        // styleSheet
        write_start_tag(
            writer,
            "styleSheet",
            vec![
                ("xmlns", SHEET_MAIN_NS).into(),
                ("xmlns:mc", MC_NS).into(),
                ("mc:Ignorable", "x14ac").into(),
                ("xmlns:x14ac", SHEETML_AC_NS).into(),
            ],
            false,
        );

        // numFmts
        self.numbering_formats.write_to(writer);

        // fonts
        if let Some((name, size)) = &self.default_font {
            let mut fonts = self.fonts.clone();
            if let Some(first) = fonts.font_mut().first_mut() {
                // Not the theme's font, which would win over the name.
                first.set_name(&**name).set_size(*size).remove_scheme();
            }
            fonts.write_to(writer);
        } else {
            self.fonts.write_to(writer);
        }

        // fills
        self.fills.write_to(writer);

        // borders
        self.borders.write_to(writer);

        // cellStyleXfs
        self.cell_style_formats.write_to(writer);

        // cellXfs
        self.cell_formats.write_to(writer);

        // cellStyles
        self.cell_styles.write_to(writer);

        // dxfs
        let taken = self
            .numbering_formats
            .numbering_format()
            .keys()
            .copied()
            .max()
            .unwrap_or(0);
        self.differential_formats.write_to(writer, taken);

        // (The trees kept declare what the root does not.)
        let _scope = crate::tree::WrittenScope::enter(&[
            ("", SHEET_MAIN_NS),
            ("mc", MC_NS),
            ("x14ac", SHEETML_AC_NS),
        ]);

        // tableStyles (as read), before colors: Excel does not open a
        // workbook whose styles have them the other way round.
        if let Some(table_styles) = &self.kept_table_styles {
            crate::tree::write_tree(table_styles, writer);
        } else {
            write_start_tag(
                writer,
                "tableStyles",
                vec![
                    ("count", "0").into(),
                    ("defaultTableStyle", "TableStyleMedium2").into(),
                    ("defaultPivotStyle", "PivotStyleMedium9").into(),
                ],
                true,
            );
        }

        // colors
        if let Some(colors) = &self.kept_colors {
            crate::tree::write_tree(colors, writer);
        } else {
            self.colors.write_to(writer);
        }

        // extLst (as read, with the tableStyles)
        if self.kept_table_styles.is_some() {
            if let Some(ext) = &self.kept_ext_list {
                crate::tree::write_tree(ext, writer);
            }
            write_end_tag(writer, "styleSheet");
            return;
        }

        // extLst
        write_start_tag(writer, "extLst", vec![], false);

        // ext
        write_start_tag(
            writer,
            "ext",
            vec![
                ("uri", "{EB79DEF2-80B8-43e5-95BD-54CBDDF9020C}").into(),
                ("xmlns:x14", SHEET_MS_MAIN_NS).into(),
            ],
            false,
        );

        // x14:slicerStyles
        write_start_tag(
            writer,
            "x14:slicerStyles",
            vec![("defaultSlicerStyle", "SlicerStyleLight1").into()],
            true,
        );

        write_end_tag(writer, "ext");

        write_end_tag(writer, "extLst");

        write_end_tag(writer, "styleSheet");
    }
}
