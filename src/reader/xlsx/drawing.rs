use crate::structs::{
    PartStore,
    Worksheet,
    drawing::spreadsheet::read_drawing,
    Relationships,
};

pub(crate) fn read(
    worksheet: &mut Worksheet,
    drawing_file: &[u8],
    drawing_relationships: Option<&Relationships<'_>>,
    chart_parts: &PartStore,
) {
    if let Some(drawing) =
        read_drawing(drawing_file, drawing_relationships, chart_parts)
    {
        worksheet.set_worksheet_drawing(drawing);
    }
}
