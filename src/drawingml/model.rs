//! The drawings of the model read as they are now, without writing the
//! workbook: the drawing and the VML drawing of a sheet as the trees the
//! readers of this module take (what the model would write of them, parsed;
//! no part, no relationship and no archive is made), and the theme's colors.
//! The controls of a sheet are read so by
//! [`sheet_controls`](super::controls::sheet_controls).

use std::collections::HashMap;


use crate::{
    structs::{
        Workbook,
        Worksheet,
    },
    writer::xlsx::{
        drawing,
        vml_drawing,
    },
    xml_tree::{
        Node,
        parse,
        parse_lenient,
    },
};

impl Worksheet {
    /// The drawing of the sheet (`xdr:wsDr`: its anchors in the order they
    /// are drawn) as the model would write it now; None without objects.
    /// The relationships are not those of a file: those of what the model
    /// writes have ids given here, those of what is kept as read the ids
    /// read. A chart's part is [`WorksheetDrawing::chart_xml`] of the id of
    /// its frame.
    ///
    /// [`WorksheetDrawing::chart_xml`]: crate::structs::drawing::spreadsheet::WorksheetDrawing::chart_xml
    #[must_use]
    pub fn drawing_tree(&self) -> Option<Node> {
        parse(&drawing::xml(self)?)
    }

    /// The VML drawing of the sheet (the frames of its notes, its embedded
    /// objects and its controls, with the numbers they are written with) as
    /// the model would write it now; None without one.
    #[must_use]
    pub fn vml_tree(&self) -> Option<Node> {
        parse_lenient(&vml_drawing::xml(self)?)
    }
}

impl Workbook {
    /// The theme's colors by name (accent1, dk1, ...) as RRGGBB.
    #[must_use]
    pub fn theme_colors(&self) -> HashMap<String, String> {
        const NAMES: [&str; 12] = [
            "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5",
            "accent6", "hlink", "folHlink",
        ];
        let colors = self.theme().theme_elements().color_scheme().color_map();
        NAMES
            .iter()
            .zip(colors)
            .filter(|(_, v)| !v.is_empty())
            .map(|(name, v)| ((*name).to_string(), v.to_uppercase()))
            .collect()
    }
}
