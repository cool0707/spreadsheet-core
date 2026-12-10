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
    // (The numbers of the shapes of the embedded objects, when they all have
    // one: the other shapes with them are the controls'.)
    let ole_shapes: Option<Vec<u32>> = worksheet
        .ole_objects()
        .ole_object()
        .iter()
        .map(|o| Some(o.shape_id_read()).filter(|id| *id != 0))
        .collect();
    if let Some(drawing) = read_drawing(
        drawing_file.file_data(),
        drawing_relationships,
        chart_parts,
        worksheet.ole_objects_mut(),
        ole_shapes.as_deref(),
    ) {
        worksheet.set_worksheet_drawing(drawing);
    }
}
