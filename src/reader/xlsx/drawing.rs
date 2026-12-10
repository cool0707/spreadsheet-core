use crate::structs::{
    PartStore,
    Worksheet,
    drawing::spreadsheet::read_drawing,
    raw::{
        RawFile,
        RawRelationships,
    },
};

pub(crate) fn read(
    worksheet: &mut Worksheet,
    drawing_file: &RawFile,
    drawing_relationships: Option<&RawRelationships>,
    chart_parts: &PartStore,
) {
    if let Some(drawing) =
        read_drawing(drawing_file.file_data(), drawing_relationships, chart_parts)
    {
        worksheet.set_worksheet_drawing(drawing);
    }
}
