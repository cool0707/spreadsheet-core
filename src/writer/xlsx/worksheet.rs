use std::{
    collections::HashMap,
    io,
};

use quick_xml::{
    Writer,
    events::{
        BytesDecl,
        Event,
    },
};

use super::{
    XlsxError,
    driver::{
        write_end_tag,
        write_new_line,
        write_start_tag,
    },
};
use crate::{
    Row,
    helper::const_str::{
        COMMENTS_NS,
        DRAWINGS_NS,
        HYPERLINK_NS,
        MC_NS,
        PKG_SHEET,
        PKG_SHEET_RELS,
        PRINTER_SETTINGS_NS,
        REL_OFC_NS,
        SHEET_DRAWING_NS,
        SHEET_MAIN_NS,
        SHEET_MS_MAIN_NS,
        SHEETML_AC_NS,
        TABLE_NS,
        THREADED_COMMENT_NS,
        VML_DRAWING_NS,
    },
    structs::{
        Cell,
        CellMetadata,
        Cells,
        SharedStrings,
        Stylesheet,
        Worksheet,
        WriterManager,
    },
    writer::relationships::PartRelationships,
};

type InternalWriter = Writer<io::Cursor<Vec<u8>>>;

/// The parts of the objects of a sheet, as written: their names relative to
/// the sheet (`../drawings/drawing1.xml`).
#[derive(Debug, Default)]
pub(crate) struct SheetParts {
    pub(crate) drawing:           Option<String>,
    pub(crate) vml_drawing:       Option<String>,
    pub(crate) comments:          Option<String>,
    pub(crate) threaded_comments: Option<String>,
    pub(crate) printer_settings:  Option<String>,
    /// For each OLE object, the type of the relationship to what is
    /// embedded and its part.
    pub(crate) ole_objects:       Vec<Option<(&'static str, String)>>,
    pub(crate) tables:            Vec<String>,
}

/// Writes a worksheet to the XLSX file format.
///
/// # Arguments
///
/// * `sheet_no` - The sheet number
/// * `worksheet` - The worksheet to write
/// * `stylesheet` - The workbook's stylesheet
/// * `writing` - The shared strings, whether the workbook contains macros
/// * `parts` - The parts of the sheet's objects
/// * `writer_mng` - The writer manager handling file output
///
/// # Returns
///
/// Returns `Result<(), XlsxError>` indicating success or failure
pub(crate) fn write<W: io::Seek + io::Write>(
    sheet_no: i32,
    worksheet: &Worksheet,
    writing: super::SheetWriting<'_>,
    stylesheet: &mut Stylesheet,
    cell_metadata: &mut CellMetadata,
    parts: &SheetParts,
    writer_mng: &mut WriterManager<W>,
) -> Result<(), XlsxError> {
    // The relationships read that what is written as it was read refers to
    // (by the ids read): the first, for their ids to stay.
    let (shared_string_table, has_macros) = (writing.shared_string_table, writing.has_macros);
    let mut rels = PartRelationships::new();
    worksheet
        .kept_content()
        .add_relationships(&mut rels, writer_mng)?;
    worksheet
        .sheet_controls()
        .add_relationships(&mut rels, writer_mng)?;
    let _ids = crate::tree::RelationshipIds::enter(rels.renamed());

    let mut writer = Writer::new(io::Cursor::new(Vec::new()));
    // (The elements kept as read do not declare what the root does.)
    let _scope = crate::tree::WrittenScope::enter(&[
        ("", SHEET_MAIN_NS),
        ("r", REL_OFC_NS),
        ("xdr", SHEET_DRAWING_NS),
        ("x14", SHEET_MS_MAIN_NS),
        ("mc", MC_NS),
        ("x14ac", SHEETML_AC_NS),
    ]);

    write_worksheet_header(&mut writer);
    write_worksheet_properties(&mut writer, worksheet, has_macros);
    let row_height = stylesheet
        .default_font()
        .map_or(crate::metrics::FontMetrics::CALIBRI_11, |(name, size)| {
            crate::metrics::FontMetrics::of(&name, size)
        })
        .row_height;
    write_dimension_and_views(&mut writer, worksheet, row_height);
    write_columns_and_rows(
        &mut writer,
        worksheet,
        shared_string_table,
        stylesheet,
        cell_metadata,
    );
    write_worksheet_features(&mut writer, worksheet, stylesheet);
    write_worksheet_extensions(&mut writer, worksheet, parts, &mut rels);

    write_end_tag(&mut writer, "worksheet");

    // Those the sheet does not refer to.
    for (rel_type, target) in [
        (COMMENTS_NS, &parts.comments),
        (THREADED_COMMENT_NS, &parts.threaded_comments),
    ] {
        if let Some(target) = target {
            rels.add(rel_type, target);
        }
    }

    let target = format!("{PKG_SHEET}{sheet_no}.xml");
    writer_mng.add_part(&target, crate::helper::const_str::SHEET_TYPE, writer)?;
    rels.write(&format!("{PKG_SHEET_RELS}{sheet_no}.xml.rels"), writer_mng)
}

/// Writes the XML header and worksheet opening tag with required namespace
/// declarations.
///
/// # Arguments
///
/// * `writer` - The XML writer to write to
fn write_worksheet_header(writer: &mut InternalWriter) {
    writer
        .write_event(Event::Decl(BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )))
        .unwrap();
    write_new_line(writer);

    write_start_tag(
        writer,
        "worksheet",
        vec![
            ("xmlns", SHEET_MAIN_NS).into(),
            ("xmlns:r", REL_OFC_NS).into(),
            ("xmlns:xdr", SHEET_DRAWING_NS).into(),
            ("xmlns:x14", SHEET_MS_MAIN_NS).into(),
            ("xmlns:mc", MC_NS).into(),
            ("mc:Ignorable", "x14ac").into(),
            ("xmlns:x14ac", SHEETML_AC_NS).into(),
        ],
        false,
    );
}

/// Writes worksheet properties including sheet protection and tab color
/// settings.
///
/// # Arguments
///
/// * `writer` - The XML writer to write to
/// * `worksheet` - The worksheet containing the properties
/// * `has_macros` - Whether the workbook contains VBA macros
fn write_worksheet_properties(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    has_macros: bool,
) {
    let mut attributes: crate::structs::AttrCollection = Vec::new();
    if has_macros {
        let code_name = if worksheet.has_code_name() {
            worksheet.code_name().as_ref().unwrap()
        } else {
            worksheet.name()
        };
        attributes.push(("codeName", code_name).into());
    } else if let Some(code_name) = worksheet.code_name() {
        attributes.push(("codeName", code_name).into());
    }
    for (k, v) in worksheet.sheet_pr_attributes() {
        attributes.push((&**k, &**v).into());
    }

    let page_setup = worksheet.page_setup();
    let outline = worksheet
        .outline_properties()
        .map(crate::structs::OutlineProperties::attributes)
        .filter(|a| !a.is_empty());
    if worksheet.tab_color().is_none() && !page_setup.has_fit_to_page() && outline.is_none() {
        if !attributes.is_empty() {
            write_start_tag(writer, "sheetPr", attributes, true);
        }
        return;
    }

    write_start_tag(writer, "sheetPr", attributes, false);
    if let Some(v) = worksheet.tab_color() {
        v.write_to_tab_color(writer);
    }
    if let Some(attributes) = outline {
        write_start_tag(writer, "outlinePr", attributes, true);
    }
    if page_setup.has_fit_to_page() {
        write_start_tag(
            writer,
            "pageSetUpPr",
            vec![("fitToPage", page_setup.fit_to_page_str()).into()],
            true,
        );
    }
    write_end_tag(writer, "sheetPr");
}

/// Writes the worksheet dimension (used range) and sheet view settings.
///
/// # Arguments
///
/// * `writer` - The XML writer to write to
/// * `worksheet` - The worksheet containing dimension and view settings
///
/// (`row_height`: of a row of the workbook's default font.)
fn write_dimension_and_views(writer: &mut InternalWriter, worksheet: &Worksheet, row_height: f64) {
    write_start_tag(
        writer,
        "dimension",
        vec![("ref", &worksheet.calculate_worksheet_dimension()).into()],
        true,
    );

    worksheet.sheets_views().write_to(writer);
    worksheet
        .sheet_format_properties()
        .write_to(writer, row_height);
}

/// Writes column definitions and row data including cell contents.
///
/// # Arguments
///
/// * `writer` - The XML writer to write to
/// * `worksheet` - The worksheet containing the data
/// * `shared_string_table` - Table containing shared string values
/// * `stylesheet` - The workbook's stylesheet for formatting
fn write_columns_and_rows(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    shared_string_table: &mut SharedStrings,
    stylesheet: &mut Stylesheet,
    cell_metadata: &mut CellMetadata,
) {
    let mut column_dimensions = worksheet.columns().clone();
    column_dimensions
        .calculation_auto_width(worksheet.cell_collection(), worksheet.merged_ranges());
    let font = stylesheet
        .default_font()
        .map_or(crate::metrics::FontMetrics::CALIBRI_11, |(name, size)| {
            crate::metrics::FontMetrics::of(&name, size)
        });
    let default_width =
        (worksheet.default_column_px(font) / font.digit_width * 256.0).trunc() / 256.0;
    column_dimensions.write_to(writer, stylesheet, default_width);

    write_sheet_data(
        writer,
        worksheet,
        shared_string_table,
        stylesheet,
        cell_metadata,
    );
}

/// Writes the sheet data section containing rows and cells.
///
/// # Arguments
///
/// * `writer` - The XML writer to write to
/// * `worksheet` - The worksheet containing the data
/// * `shared_string_table` - Table containing shared string values
/// * `stylesheet` - The workbook's stylesheet for formatting
fn write_sheet_data(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    shared_string_table: &mut SharedStrings,
    stylesheet: &mut Stylesheet,
    cell_metadata: &mut CellMetadata,
) {
    let has_sheet_data = worksheet.has_sheet_data();
    write_start_tag(writer, "sheetData", vec![], !has_sheet_data);

    let cells = worksheet.cell_collection();
    let rows = worksheet.row_dimensions_to_hashmap();
    let formula_shared_list = build_formula_shared_list(cells);
    // The rows that have only a dimension, to write among those with cells.
    let mut bare: Vec<u32> = rows
        .keys()
        .copied()
        .filter(|row| cells.is_row_empty(*row))
        .collect();
    bare.sort_unstable();
    let mut bare = bare.into_iter().peekable();
    // (A row without a dimension is written as a row with nothing set.)
    let mut plain = Row::default();
    let mut write_row = |row_num: u32,
                         cells_in_row: &mut dyn Iterator<Item = &Cell>,
                         first_last: Option<(u32, u32)>| {
        let row = if let Some(row) = rows.get(&row_num) {
            row.as_ref()
        } else {
            plain.set_row_num(row_num);
            &plain
        };
        write_row_with_cells(
            writer,
            row,
            cells_in_row,
            first_last,
            shared_string_table,
            stylesheet,
            &formula_shared_list,
            cell_metadata,
        );
    };
    // The cells written for what the arrays spill, among the cells of their
    // rows.
    let spilled = worksheet.spilled_cells();
    if spilled.is_empty() {
        for (row_num, cells_in_row) in cells.iter_rows() {
            while let Some(before) = bare.next_if(|bare| *bare < row_num) {
                write_row(before, &mut std::iter::empty(), None);
            }
            let first = cells_in_row
                .clone()
                .next()
                .map(|cell| cell.coordinate().col_num());
            let last = cells_in_row
                .clone()
                .last()
                .map(|cell| cell.coordinate().col_num());
            let mut cells_in_row = cells_in_row;
            write_row(row_num, &mut cells_in_row, first.zip(last));
        }
    } else {
        let mut merged: std::collections::BTreeMap<u32, Vec<&Cell>> =
            std::collections::BTreeMap::new();
        for (row_num, cells_in_row) in cells.iter_rows() {
            merged.insert(row_num, cells_in_row.collect());
        }
        for cell in &spilled {
            let (col, row_num) = (cell.coordinate().col_num(), cell.coordinate().row_num());
            let row = merged.entry(row_num).or_default();
            match row.binary_search_by_key(&col, |c| c.coordinate().col_num()) {
                Ok(i) => row[i] = cell,
                Err(i) => row.insert(i, cell),
            }
        }
        for (row_num, row) in merged {
            while let Some(before) = bare.next_if(|bare| *bare <= row_num) {
                if before < row_num {
                    write_row(before, &mut std::iter::empty(), None);
                }
            }
            let first = row.first().map(|cell| cell.coordinate().col_num());
            let last = row.last().map(|cell| cell.coordinate().col_num());
            write_row(row_num, &mut row.into_iter(), first.zip(last));
        }
    }
    for after in bare {
        write_row(after, &mut std::iter::empty(), None);
    }

    if has_sheet_data {
        write_end_tag(writer, "sheetData");
    }
}

/// How the cells that say they share a formula are written
/// ([`crate::helper::formula::shared_groups`]).
fn build_formula_shared_list(cells: &Cells) -> HashMap<(u32, u32), Option<String>> {
    crate::helper::formula::shared_groups(cells.iter_collection().filter_map(|cell| {
        let formula = cell.cell_value().formula_obj()?;
        Some((
            cell.coordinate().col_num(),
            cell.coordinate().row_num(),
            formula,
        ))
    }))
}

/// Writes worksheet features including protection, filters, merged cells, and
/// conditional formatting.
///
/// # Arguments
///
/// * `writer` - The XML writer to write to
/// * `worksheet` - The worksheet containing the features
/// * `stylesheet` - The workbook's stylesheet for formatting
fn write_worksheet_features(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    stylesheet: &mut Stylesheet,
) {
    if let Some(full) = worksheet.full_calc_on_load() {
        let value = if full { "1" } else { "0" };
        write_start_tag(
            writer,
            "sheetCalcPr",
            vec![("fullCalcOnLoad", value).into()],
            true,
        );
    }
    if let Some(v) = worksheet.sheet_protection() {
        v.write_to(writer);
    }
    write_kept(writer, worksheet, "protectedRanges");
    write_kept(writer, worksheet, "scenarios");

    if let Some(v) = worksheet.auto_filter() {
        v.write_to(writer);
    }
    write_kept(writer, worksheet, "sortState");
    write_kept(writer, worksheet, "dataConsolidate");
    write_kept(writer, worksheet, "customSheetViews");

    worksheet.merged_ranges().write_to(writer);
    let phonetic = worksheet.phonetic_properties().copied().unwrap_or_default();
    crate::writer::driver::write_text_node_no_escape(writer, phonetic.to_xml());

    for conditional_formatting in worksheet.conditional_formatting_collection() {
        conditional_formatting.write_to(writer, stylesheet.differential_formats_mut());
    }

    if let Some(v) = worksheet.data_validations() {
        v.write_to(writer);
    }
}

/// Writes worksheet extensions including hyperlinks, print settings, drawings,
/// and tables.
///
/// # Arguments
///
/// * `writer` - The XML writer to write to
/// * `worksheet` - The worksheet containing the extensions
fn write_worksheet_extensions(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    parts: &SheetParts,
    rels: &mut PartRelationships,
) {
    write_hyperlinks(writer, worksheet, rels);
    write_print_settings(writer, worksheet, parts, rels);
    write_drawings(writer, parts, rels);
    write_tables_and_objects(writer, worksheet, parts, rels);

    let cf2010 = worksheet.conditional_formatting_2010_collection();
    let kept = worksheet.kept_content().has("ext");
    if worksheet.data_validations_2010().is_some() || !cf2010.is_empty() || kept {
        write_start_tag(writer, "extLst", vec![], false);
        if !cf2010.is_empty() {
            write_start_tag(
                writer,
                "ext",
                vec![
                    ("uri", "{78C0D931-6437-407d-A8EE-F0AAD7539E65}").into(),
                    ("xmlns:x14", SHEET_MS_MAIN_NS).into(),
                ],
                false,
            );
            write_start_tag(writer, "x14:conditionalFormattings", vec![], false);
            for v in cf2010 {
                v.write_to_x14(writer);
            }
            write_end_tag(writer, "x14:conditionalFormattings");
            write_end_tag(writer, "ext");
        }
        if let Some(v) = worksheet.data_validations_2010() {
            v.write_to(writer);
        }
        // the extensions kept as read (sparklines, slicers, timelines...)
        worksheet.kept_content().write_trees("ext", writer);
        write_end_tag(writer, "extLst");
    }
}

/// Writes the elements named `name` kept as they were read.
fn write_kept(writer: &mut InternalWriter, worksheet: &Worksheet, name: &str) {
    worksheet.kept_content().write_trees(name, writer);
}

/// Writes rows and their contained cells to the worksheet.
///
/// Writes a single row and its cells (`first_last`: the columns of its first
/// and last cells, when it has cells).
// Each argument is a separate piece of the writer's state, borrowed apart
// by the one closure that calls this.
#[allow(clippy::too_many_arguments)]
fn write_row_with_cells(
    writer: &mut InternalWriter,
    row: &Row,
    cells_in_row: &mut dyn Iterator<Item = &Cell>,
    first_last: Option<(u32, u32)>,
    shared_string_table: &mut SharedStrings,
    stylesheet: &mut Stylesheet,
    formula_shared_list: &HashMap<(u32, u32), Option<String>>,
    cell_metadata: &mut CellMetadata,
) {
    let Some((first_num, last_num)) = first_last else {
        row.write_to(writer, stylesheet, "0:0", true);
        return;
    };
    let spans = format!("{first_num}:{last_num}");

    row.write_to(writer, stylesheet, &spans, false);

    // (In a row with a style, a cell without one has the default style,
    // not the row's: it is written even when it has nothing else.)
    let keep_empty = !row.style().is_empty();
    for cell in cells_in_row {
        cell.write_to(
            writer,
            shared_string_table,
            stylesheet,
            formula_shared_list,
            cell_metadata,
            keep_empty,
        );
    }

    write_end_tag(writer, "row");
}

/// Writes the hyperlinks.
fn write_hyperlinks(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    rels: &mut PartRelationships,
) {
    if !worksheet.has_hyperlink() {
        return;
    }
    write_start_tag(writer, "hyperlinks", vec![], false);
    for hyperlink in worksheet.hyperlinks() {
        let coordinate = hyperlink.range().a1();
        let mut attributes: crate::structs::AttrCollection = Vec::new();
        attributes.push(("ref", &coordinate).into());
        let r_id;
        if hyperlink.location() {
            attributes.push(("location", hyperlink.url()).into());
        } else {
            r_id = rels.add_external(HYPERLINK_NS, hyperlink.url());
            attributes.push(("r:id", &r_id).into());
            if !hyperlink.target_location().is_empty() {
                attributes.push(("location", hyperlink.target_location()).into());
            }
        }
        if !hyperlink.tooltip().is_empty() {
            attributes.push(("tooltip", hyperlink.tooltip()).into());
        }
        if !hyperlink.display().is_empty() {
            attributes.push(("display", hyperlink.display()).into());
        }
        write_start_tag(writer, "hyperlink", attributes, true);
    }
    write_end_tag(writer, "hyperlinks");
}

/// Writes the settings of printing.
fn write_print_settings(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    parts: &SheetParts,
    rels: &mut PartRelationships,
) {
    worksheet.print_options().write_to(writer);
    worksheet.page_margins().write_to(writer);

    if worksheet.page_setup().has_param() {
        let printer_settings = parts
            .printer_settings
            .as_ref()
            .filter(|_| worksheet.page_setup().object_data().is_some())
            .map(|target| rels.add(PRINTER_SETTINGS_NS, target));
        worksheet
            .page_setup()
            .write_to(writer, printer_settings.as_deref());
    }

    worksheet.header_footer().write_to(writer);
    worksheet.row_breaks().write_to(writer);
    worksheet.column_breaks().write_to(writer);
    write_kept(writer, worksheet, "customProperties");
    write_kept(writer, worksheet, "cellWatches");
    crate::structs::IgnoredError::write_list(worksheet.ignored_errors(), writer);
    write_kept(writer, worksheet, "smartTags");
}

/// Writes the references to the drawing and the VML drawing.
fn write_drawings(writer: &mut InternalWriter, parts: &SheetParts, rels: &mut PartRelationships) {
    for (name, rel_type, target) in [
        ("drawing", DRAWINGS_NS, &parts.drawing),
        ("legacyDrawing", VML_DRAWING_NS, &parts.vml_drawing),
    ] {
        if let Some(target) = target {
            let r_id = rels.add(rel_type, target);
            write_start_tag(writer, name, vec![("r:id", &r_id).into()], true);
        }
    }
}

/// Writes the OLE objects, the controls and the tables.
fn write_tables_and_objects(
    writer: &mut InternalWriter,
    worksheet: &Worksheet,
    parts: &SheetParts,
    rels: &mut PartRelationships,
) {
    write_kept(writer, worksheet, "legacyDrawingHF");
    write_kept(writer, worksheet, "picture");
    worksheet.ole_objects().write_to(
        writer,
        rels,
        &parts.ole_objects,
        &super::vml_drawing::ole_shape_ids(worksheet),
    );

    // controls (form controls and ActiveX controls)
    if let Some(tree) = worksheet.sheet_controls().to_tree() {
        crate::tree::write_tree(&tree, writer);
    }
    write_kept(writer, worksheet, "webPublishItems");

    if !parts.tables.is_empty() {
        write_start_tag(
            writer,
            "tableParts",
            vec![("count", &parts.tables.len().to_string()).into()],
            false,
        );
        for target in &parts.tables {
            let r_id = rels.add(TABLE_NS, target);
            write_start_tag(writer, "tablePart", vec![("r:id", &r_id).into()], true);
        }
        write_end_tag(writer, "tableParts");
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn setup_test_writer() -> InternalWriter {
        Writer::new(Cursor::new(Vec::new()))
    }

    fn setup_test_worksheet() -> Worksheet {
        let mut ws = Worksheet::default();
        ws.set_name("Test Sheet");
        ws
    }

    fn setup_shared_string_table() -> SharedStrings {
        SharedStrings::default()
    }

    fn setup_stylesheet() -> Stylesheet {
        Stylesheet::default()
    }

    #[test]
    fn test_write_worksheet_header() {
        let mut writer = setup_test_writer();
        write_worksheet_header(&mut writer);

        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains("<?xml"));
        assert!(result.contains("worksheet"));
        assert!(result.contains(SHEET_MAIN_NS));
    }

    #[test]
    fn test_write_worksheet_properties() {
        let mut writer = setup_test_writer();
        let worksheet = setup_test_worksheet();

        // Test without macros
        write_worksheet_properties(&mut writer, &worksheet, false);
        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(!result.contains("codeName"));

        // Test with macros
        let mut writer = setup_test_writer();
        write_worksheet_properties(&mut writer, &worksheet, true);
        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains("codeName"));
    }

    #[test]
    fn test_write_dimension_and_views() {
        let mut writer = setup_test_writer();
        let worksheet = setup_test_worksheet();

        write_dimension_and_views(&mut writer, &worksheet, 14.25);
        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains("dimension"));
    }

    #[test]
    fn test_write_rows_and_cells() {
        let mut writer = setup_test_writer();
        let mut worksheet = setup_test_worksheet();
        // A row with a cell and no dimension, and one with only a dimension.
        worksheet.cell_mut("C1");
        worksheet.row_dimension_mut(3).set_height(20.0);
        assert!(worksheet.row_dimension(1).is_none());
        assert!(worksheet.column_dimensions().is_empty());
        let mut shared_string_table = setup_shared_string_table();
        let mut stylesheet = setup_stylesheet();

        write_sheet_data(
            &mut writer,
            &worksheet,
            &mut shared_string_table,
            &mut stylesheet,
            &mut CellMetadata::default(),
        );

        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains("<row r=\"1\" spans=\"3:3\">"), "{result}");
        assert!(result.contains("<row r=\"3\" ht=\"20\""), "{result}");
    }

    #[test]
    fn test_write_row_with_cells() {
        let mut writer = setup_test_writer();
        let mut row = Row::default();
        row.set_row_num(1);
        let mut cell = Cell::default();
        cell.set_coordinate("A1");
        let mut shared_string_table = setup_shared_string_table();
        let mut stylesheet = setup_stylesheet();
        let formula_shared_list = HashMap::new();

        write_row_with_cells(
            &mut writer,
            &row,
            &mut std::iter::once(&cell),
            Some((1, 1)),
            &mut shared_string_table,
            &mut stylesheet,
            &formula_shared_list,
            &mut CellMetadata::default(),
        );

        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains("<row r=\"1\" spans=\"1:1\">"));
    }

    #[test]
    fn test_write_hyperlinks() {
        let mut writer = setup_test_writer();
        let mut worksheet = setup_test_worksheet();
        let mut link = crate::Hyperlink::default();
        link.set_range(gridcraft_core::RangeRef::parse("A1:B3").unwrap())
            .set_url("http://example.com");
        worksheet.set_hyperlink(link);
        let mut rels = PartRelationships::new();

        write_hyperlinks(&mut writer, &worksheet, &mut rels);

        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(
            result.contains(r#"<hyperlink ref="A1:B3" r:id="rId1"/>"#),
            "{result}"
        );
        assert!(!rels.is_empty());
    }

    #[test]
    fn test_write_print_settings() {
        let mut writer = setup_test_writer();
        let worksheet = setup_test_worksheet();
        let mut rels = PartRelationships::new();

        write_print_settings(&mut writer, &worksheet, &SheetParts::default(), &mut rels);

        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains("pageMargins"));
        assert!(rels.is_empty());
    }

    #[test]
    fn test_write_print_settings_with_params_no_object_data_has_no_relationship() {
        // A pageSetup that carries only attributes (paper size, orientation,
        // ...) has no relationship to printer settings.
        let mut writer = setup_test_writer();
        let mut worksheet = setup_test_worksheet();
        worksheet.page_setup_mut().set_paper_size(9);
        let mut rels = PartRelationships::new();

        assert!(worksheet.page_setup().has_param());
        assert!(worksheet.page_setup().object_data().is_none());

        write_print_settings(&mut writer, &worksheet, &SheetParts::default(), &mut rels);

        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains("pageSetup"));
        assert!(!result.contains("r:id"));
        assert!(rels.is_empty());
    }

    #[test]
    fn test_write_drawings() {
        let mut writer = setup_test_writer();
        let mut rels = PartRelationships::new();

        write_drawings(&mut writer, &SheetParts::default(), &mut rels);
        assert!(rels.is_empty());

        let parts = SheetParts {
            drawing: Some("../drawings/drawing1.xml".into()),
            ..SheetParts::default()
        };
        write_drawings(&mut writer, &parts, &mut rels);
        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        assert!(result.contains(r#"<drawing r:id="rId1"/>"#), "{result}");
    }

    #[test]
    fn test_write_tables_and_objects() {
        let mut writer = setup_test_writer();
        let worksheet = setup_test_worksheet();
        let mut rels = PartRelationships::new();

        write_tables_and_objects(&mut writer, &worksheet, &SheetParts::default(), &mut rels);

        let result = String::from_utf8(writer.into_inner().into_inner()).unwrap();
        // Should be empty if no tables/objects
        assert!(!result.contains("tableParts"));
    }

    #[test]
    fn test_write_complete_worksheet() {
        let cursor = Cursor::new(Vec::new());
        let arv = zip::ZipWriter::new(cursor);
        let mut writer_manager = WriterManager::new(arv);
        let worksheet = setup_test_worksheet();
        let mut shared_string_table = setup_shared_string_table();
        let mut stylesheet = setup_stylesheet();

        let result = write(
            1,
            &worksheet,
            crate::writer::xlsx::SheetWriting {
                shared_string_table: &mut shared_string_table,
                has_macros:          false,
            },
            &mut stylesheet,
            &mut CellMetadata::default(),
            &SheetParts::default(),
            &mut writer_manager,
        );

        assert!(result.is_ok());
    }
}
