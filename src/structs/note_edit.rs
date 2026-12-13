//! Notes (the comments of cells) written as Excel's 新しいメモ writes them: the text in the
//! note font of the workbook's Excel (ＭＳ Ｐゴシック 9pt in a Japanese workbook, Tahoma 9pt in
//! another), the box 128 × 79 pixels beside the cell, placed by the sheet's column widths and
//! row heights.

use crate::{
    drawingml::sizes::Sizes,
    metrics::FontMetrics,
    structs::{
        Color,
        Comment,
        Font,
        RichText,
        TextElement,
        Workbook,
        Worksheet,
        XlsxError,
    },
};

/// The text of a note as Excel writes it: one run in the note font, of the note's color.
/// `japanese`: in the note font of Japanese Excel (ＭＳ Ｐゴシック), else of English Excel
/// (Tahoma).
#[must_use]
pub fn note_rich_text(text: &str, japanese: bool) -> RichText {
    let mut font = Font::default();
    font.set_size(9.0);
    let mut color = Color::default();
    color.set_indexed(81);
    font.set_color(color);
    // (The name alone: `Font::set_name` would give it `scheme="none"`.)
    if japanese {
        font.font_name_mut().set_val("MS P ゴシック");
        font.set_family(3);
        font.set_charset(128);
    } else {
        font.font_name_mut().set_val("Tahoma");
        font.set_family(2);
    }
    let mut run = TextElement::default();
    run.set_text(text.replace("\r\n", "\n"));
    run.set_run_properties(font);
    let mut rich = RichText::default();
    rich.add_rich_text_elements(run);
    rich
}

impl Comment {
    /// Gives the note the text `text` in the note font ([`note_rich_text`]): its author and
    /// box stay.
    pub fn set_note_text(&mut self, text: &str, japanese: bool) -> &mut Self {
        self.text_mut().set_rich_text(note_rich_text(text, japanese));
        self
    }

    /// A new note of the cell `(col, row)` (from 1) as Excel's 新しいメモ makes it: by
    /// `author`, its text in the note font, its box hidden, 128 × 79 pixels, 15 pixels into
    /// the next column and into the row above (2 into the first row), anchored to the cells
    /// under it as `sizes` has them.
    #[must_use]
    pub fn new_note(
        (col, row): (u32, u32),
        text: &str,
        author: &str,
        japanese: bool,
        sizes: &Sizes,
    ) -> Comment {
        let (c, r) = (col.saturating_sub(1), row.saturating_sub(1));
        let mut note = Comment::default();
        note.new_comment((col, row));
        note.set_author(author);
        note.set_note_text(text, japanese);
        let left = sizes.x(c + 1) + 15.0;
        let top = if r == 0 { 2.0 } else { sizes.y(r - 1) + 15.0 };
        let (c1, dx1, r1, dy1) = sizes.marker(left, top);
        let (c2, dx2, r2, dy2) = sizes.marker(left + 128.0, top + 79.0);
        let shape = note.shape_mut();
        shape.set_style(format!(
            "position:absolute;margin-left:{}pt;margin-top:{}pt;width:96pt;height:59.25pt;z-index:1;visibility:hidden",
            left * 0.75,
            top * 0.75
        ));
        shape.set_stroke_color("none [81]");
        let anchor = shape.client_data_mut().anchor_mut();
        anchor.set_left_column(c1);
        anchor.set_left_offset(dx1.round() as u32);
        anchor.set_top_row(r1);
        anchor.set_top_offset(dy1.round() as u32);
        anchor.set_right_column(c2);
        anchor.set_right_offset(dx2.round() as u32);
        anchor.set_bottom_row(r2);
        anchor.set_bottom_offset(dy2.round() as u32);
        note
    }
}

impl Worksheet {
    /// Gives the cell `(col, row)` (from 1) the note `text` as Excel writes it: in place of the
    /// text of the note it has (its author and box stay), or a new note by `author`
    /// ([`Comment::new_note`]; the box placed by the sheet's sizes, of the default font
    /// `font`); None takes its note away. `japanese`: in the note font of Japanese Excel.
    /// Returns whether the cell had a note.
    pub fn put_note(
        &mut self,
        (col, row): (u32, u32),
        text: Option<&str>,
        author: &str,
        font: FontMetrics,
        japanese: bool,
    ) -> bool {
        let at = |c: &Comment| {
            c.coordinate().col_num() == col && c.coordinate().row_num() == row
        };
        let found = self.comments().iter().position(at);
        match (text, found) {
            (None, None) => false,
            (None, Some(i)) => {
                self.comments_mut().remove(i);
                true
            }
            (Some(t), Some(i)) => {
                self.comments_mut()[i].set_note_text(t, japanese);
                true
            }
            (Some(t), None) => {
                let sizes = Sizes::of(self, font);
                let note = Comment::new_note((col, row), t, author, japanese, &sizes);
                self.comments_mut().push(note);
                false
            }
        }
    }
}

impl Workbook {
    /// Whether the notes of the workbook are in the note font of Japanese Excel: its default
    /// font's name is not ASCII (游ゴシック, ＭＳ Ｐゴシック...).
    #[must_use]
    pub fn japanese_notes(&self) -> bool {
        self.default_font()
            .is_some_and(|(name, _)| !name.is_empty() && !name.is_ascii())
    }

    /// [`Worksheet::put_note`] on the sheet `sheet` (from 0), with the workbook's default font
    /// and the note font of its Excel ([`Workbook::japanese_notes`]).
    ///
    /// # Errors
    /// No such sheet.
    pub fn put_note(
        &mut self,
        sheet: usize,
        cell: (u32, u32),
        text: Option<&str>,
        author: &str,
    ) -> Result<bool, XlsxError> {
        let font = self.font_metrics();
        let japanese = self.japanese_notes();
        Ok(self
            .sheet_mut(sheet)?
            .put_note(cell, text, author, font, japanese))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_note_is_as_excel_makes_it() {
        let mut book = crate::new_file();
        book.set_default_font("游ゴシック", 11.0);
        assert!(book.japanese_notes());
        assert!(!book.put_note(0, (2, 2), Some("a\r\nb"), "me").unwrap());
        let ws = book.sheet(0).unwrap();
        let note = &ws.comments()[0];
        assert_eq!(note.author(), "me");
        let rich = note.text().rich_text().unwrap();
        let run = &rich.rich_text_elements()[0];
        assert_eq!(run.text(), "a\nb");
        let font = run.run_properties().unwrap();
        assert_eq!(font.name(), "MS P ゴシック");
        assert_eq!(font.size(), 9.0);
        // (Beside the cell: 15 pixels into column C and into row 1, 128 × 79 pixels.)
        let sizes = Sizes::of(ws, book.font_metrics());
        let a = note.shape().client_data().anchor();
        // (The VML anchor's offsets are pixels.)
        let x = sizes.x(a.left_column()) + f64::from(a.left_offset());
        let y = sizes.y(a.top_row()) + f64::from(a.top_offset());
        assert_eq!((x, y), (sizes.x(2) + 15.0, 15.0));
        let x2 = sizes.x(a.right_column()) + f64::from(a.right_offset());
        let y2 = sizes.y(a.bottom_row()) + f64::from(a.bottom_offset());
        assert_eq!((x2 - x, y2 - y), (128.0, 79.0));
        // The text changed: the box stays, the font is the note's.
        book.set_default_font("Calibri", 11.0);
        assert!(book.put_note(0, (2, 2), Some("c"), "other").unwrap());
        let note = &book.sheet(0).unwrap().comments()[0];
        assert_eq!(note.author(), "me");
        let run = &note.text().rich_text().unwrap().rich_text_elements()[0];
        assert_eq!(run.run_properties().unwrap().name(), "Tahoma");
        assert!(book.put_note(0, (2, 2), None, "").unwrap());
        assert!(book.sheet(0).unwrap().comments().is_empty());
    }
}
