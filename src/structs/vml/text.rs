//! The text of VML's text boxes (`v:textbox`) as Excel reads and writes it.
//!
//! Excel 2021 reads the text of a text box as HTML: a line a paragraph
//! (`div`; an empty one is an empty line), a line break for each `br`, and
//! any run of white space (the indenting Excel writes too) as one space, none
//! at the start of the text or after a `br`. The spaces that would be lost so
//! it writes in a span of `mso-spacerun` (`<span
//! style='mso-spacerun:yes'>&nbsp; </span>`), in which a no-break space is a
//! space (elsewhere it stays a no-break space).

/// The style of the spans whose no-break spaces are spaces.
const SPACERUN: &str = "mso-spacerun:yes";

/// Whether `style` (of a `span`) is that of the spans of spaces.
#[must_use]
pub fn is_spacerun(style: &str) -> bool {
    style
        .split(';')
        .any(|p| p.trim().eq_ignore_ascii_case(SPACERUN))
}

/// `line` as it is written in a text box's paragraph (escaped XML) for Excel
/// to read it back the same: a run of spaces at the start of the line or of
/// more than one space in a span of `mso-spacerun`, a no-break space and a
/// space by turns, as Excel writes them. A tab is a space (Excel reads a tab
/// in a text box as one).
#[must_use]
pub fn line_xml(line: &str) -> String {
    let line = line.replace('\t', " ");
    let mut out = String::with_capacity(line.len());
    let mut rest = line.as_str();
    let mut start = true;
    while !rest.is_empty() {
        let n = rest.len() - rest.trim_start_matches(' ').len();
        if n == 0 {
            let end = rest.find(' ').unwrap_or(rest.len());
            out.push_str(&quick_xml::escape::escape(&rest[..end]));
            rest = &rest[end..];
        } else {
            if n == 1 && !start {
                out.push(' ');
            } else {
                out.push_str("<span style='");
                out.push_str(SPACERUN);
                out.push_str("'>");
                for i in 0..n {
                    out.push(if i % 2 == 0 { '\u{a0}' } else { ' ' });
                }
                out.push_str("</span>");
            }
            rest = &rest[n..];
        }
        start = false;
    }
    out
}

/// Reads the text of a text box as Excel does (see the module), given in
/// order: the texts of its paragraphs (`Text`, `Spacerun` in a span of
/// `mso-spacerun`), their line breaks (`Break`) and the starts of paragraphs
/// after the first (`Paragraph`).
pub(crate) struct Reader {
    out:   String,
    space: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Piece<'a> {
    Text(&'a str),
    Spacerun(&'a str),
    Break,
    Paragraph,
}

impl Reader {
    pub(crate) fn new() -> Self {
        Self {
            out:   String::new(),
            space: true,
        }
    }

    pub(crate) fn push(&mut self, piece: Piece<'_>) {
        let (text, run) = match piece {
            Piece::Text(t) => (t, false),
            Piece::Spacerun(t) => (t, true),
            Piece::Break => {
                self.out.push('\n');
                self.space = true;
                return;
            }
            Piece::Paragraph => {
                self.out.push('\n');
                return;
            }
        };
        for c in text.chars() {
            match c {
                ' ' | '\t' | '\r' | '\n' => {
                    if !self.space {
                        self.out.push(' ');
                        self.space = true;
                    }
                }
                '\u{a0}' if run => {
                    self.out.push(' ');
                    self.space = false;
                }
                c => {
                    self.out.push(c);
                    self.space = false;
                }
            }
        }
    }

    pub(crate) fn text(self) -> String {
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pieces: &[Piece<'_>]) -> String {
        let mut r = Reader::new();
        for &p in pieces {
            r.push(p);
        }
        r.text()
    }

    #[test]
    fn reads_as_excel_2021() {
        use Piece::{
            Break,
            Paragraph,
            Spacerun,
            Text,
        };
        // What Excel 2021 wrote, and read back from a sheet with the VML only.
        assert_eq!(
            read(&[Text("Check\r\n   A"), Break, Text("\r\n      line 2")]),
            "Check A\nline 2"
        );
        assert_eq!(
            read(&[
                Text("p\r\n   "),
                Break,
                Text("\r\n      "),
                Spacerun("\u{a0}"),
                Text("q")
            ]),
            "p \n q"
        );
        assert_eq!(
            read(&[
                Text("x"),
                Break,
                Text("\r\n      "),
                Spacerun("\u{a0} "),
                Text("y")
            ]),
            "x\n  y"
        );
        assert_eq!(
            read(&[
                Text("m"),
                Break,
                Text("\r\n      "),
                Break,
                Text("\r\n      n")
            ]),
            "m\n\nn"
        );
        assert_eq!(read(&[Text("t\tu")]), "t u");
        // Paragraphs: their spaces at the start and the end are one space but
        // for the start of the text, an empty one is an empty line.
        assert_eq!(
            read(&[Text("  a  b"), Paragraph, Text("  c  ")]),
            "a b\n c "
        );
        assert_eq!(
            read(&[Text("m"), Paragraph, Paragraph, Text("n")]),
            "m\n\nn"
        );
        // A no-break space out of a span of spaces stays one.
        assert_eq!(read(&[Text("\u{a0}a")]), "\u{a0}a");
    }

    #[test]
    fn written_as_excel_2021() {
        assert_eq!(
            line_xml("a  b"),
            "a<span style='mso-spacerun:yes'>\u{a0} </span>b"
        );
        assert_eq!(
            line_xml(" q"),
            "<span style='mso-spacerun:yes'>\u{a0}</span>q"
        );
        assert_eq!(line_xml("a b&c"), "a b&amp;c");
    }

    #[test]
    fn written_lines_read_back() {
        for line in ["  a  b", " c ", "a b", "x\ty", "", "a   b    c", "  "] {
            let mut r = Reader::new();
            let xml = format!("<div>{}</div>", line_xml(line));
            let tree = crate::tree::Tree::read(xml.as_bytes()).unwrap();
            let div = tree.top().unwrap();
            r.push(Piece::Text(&div.text_before()));
            for c in div.elements() {
                r.push(Piece::Spacerun(&c.text()));
                r.push(Piece::Text(&c.tail()));
            }
            assert_eq!(r.text(), line.replace('\t', " "), "{line:?}");
        }
    }
}
