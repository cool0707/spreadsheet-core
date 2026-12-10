//! The drawings of the model read as they are now, without writing the
//! workbook: the drawing and the VML drawing of a sheet as the trees the
//! readers of this module take (what the model would write of them, parsed;
//! no part, no relationship and no archive is made), and the theme's colors.
//! The controls of a sheet are read so by
//! [`sheet_controls`](super::controls::sheet_controls).

use std::collections::HashMap;

use quick_xml::Writer;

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
    /// The theme's colors by name (accent1, dk1, ...) as RRGGBB, as
    /// [`Package::theme_colors`](super::package::Package::theme_colors)
    /// gives those of the workbook written.
    #[must_use]
    pub fn theme_colors(&self) -> HashMap<String, String> {
        let mut writer = Writer::new(std::io::Cursor::new(Vec::new()));
        let theme = self.theme();
        let written = if let Some(tree) = theme.kept_unchanged() {
            tree.write(&mut writer).is_ok()
        } else {
            theme.write_to(&mut writer);
            true
        };
        if !written {
            return HashMap::new();
        }
        parse(&writer.into_inner().into_inner())
            .map(|t| super::color::theme_colors(&t))
            .unwrap_or_default()
    }
}
