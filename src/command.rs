//! Edits as commands that undo one another (RAS ROADMAP #77). A [`Command`]
//! puts things of the workbook in place: parts of a sheet besides its cells
//! ([`SheetParts`]), parts of the workbook ([`BookParts`]), cells, a sheet.
//! Running it ([`Workbook::run`]) gives the command that puts back what it
//! replaced, so undo and redo are commands run in turn: the workbook is not
//! copied, nor written and read again, and what an edit makes disappear (the
//! drawing of a sheet, a name, a sheet removed, the formulas that referred
//! to it) travels in the command that undoes it.
//!
//! A host takes what an edit is about to change as a command
//! ([`Workbook::sheet_parts_now`], [`Workbook::book_parts_now`],
//! [`Workbook::cells_now`]), makes the edit, and keeps the command: running
//! it undoes the edit, and gives the command that makes it again. Removing a
//! sheet gives its command itself ([`Workbook::remove_sheet_undoable`]).
//! Sheets are told by their place in the workbook, as it is when the command
//! runs: commands are run in the order they undo one another (the last made
//! first).

use crate::structs::{
    AutoFilter,
    Cell,
    ColumnBreaks,
    Comment,
    ConditionalFormatting,
    DataValidations,
    DefinedName,
    HeaderFooter,
    Hyperlink,
    KeptContent,
    MergeCells,
    OleObjects,
    PageMargins,
    PageSetup,
    PrintOptions,
    RowBreaks,
    SheetControls,
    SheetFormatProperties,
    SheetProtection,
    SheetViews,
    Table,
    Workbook,
    WorkbookProtection,
    WorkbookView,
    Worksheet,
    XlsxError,
    drawing::spreadsheet::WorksheetDrawing,
    office2010::excel::DataValidations as DataValidations2010,
    office2019::{
        person::Person,
        threaded_comment::ThreadedComment,
    },
    vml::VmlControlShape,
};

/// What of a sheet, besides its cells, rows and columns, [`SheetParts`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SheetPart {
    /// The drawing (shapes, pictures, charts), the OLE objects and the
    /// controls (form controls and `ActiveX`).
    Drawing,
    /// The notes and the threaded comments.
    Comments,
    /// The conditional formats (Excel 2010's too).
    Conditional,
    /// The data validations (Excel 2010's too).
    Validations,
    Hyperlinks,
    Tables,
    /// The auto filter.
    Filter,
    /// The merged cells.
    Merges,
    /// The page setup, margins, header and footer, print options and page
    /// breaks.
    Page,
    /// The windows of the sheet (panes, selection, zoom, gridlines).
    Views,
    /// The protection of the sheet.
    Protection,
    /// How the sheet is shown besides: its tab color, whether it is hidden,
    /// its code name, where the summaries of its groups are, its default row
    /// height and width, the attributes of `sheetPr` (`filterMode`), the
    /// furigana, the errors not flagged.
    Look,
    /// What the sheet keeps as read (the pictures of its header and footer,
    /// sparklines, what the model has nothing for).
    Kept,
    /// The pivot tables (their cells are cells of the sheet).
    Pivots,
}

impl SheetPart {
    /// Every part.
    pub const ALL: [SheetPart; 14] = [
        SheetPart::Drawing,
        SheetPart::Comments,
        SheetPart::Conditional,
        SheetPart::Validations,
        SheetPart::Hyperlinks,
        SheetPart::Tables,
        SheetPart::Filter,
        SheetPart::Merges,
        SheetPart::Page,
        SheetPart::Views,
        SheetPart::Protection,
        SheetPart::Look,
        SheetPart::Kept,
        SheetPart::Pivots,
    ];
    /// The parts that hold formulas or references to cells (what removing a
    /// sheet or rows of it rewrites).
    pub const REFERRING: [SheetPart; 8] = [
        SheetPart::Drawing,
        SheetPart::Conditional,
        SheetPart::Validations,
        SheetPart::Hyperlinks,
        SheetPart::Tables,
        SheetPart::Filter,
        SheetPart::Kept,
        SheetPart::Pivots,
    ];
}

/// The drawing of a sheet with its objects and controls.
#[derive(Clone, Debug, Default)]
pub(crate) struct DrawingParts {
    pub(crate) drawing:  WorksheetDrawing,
    pub(crate) ole:      OleObjects,
    pub(crate) vml:      Vec<VmlControlShape>,
    pub(crate) controls: SheetControls,
}

/// The page setup of a sheet.
#[derive(Clone, Debug, Default)]
pub(crate) struct PageParts {
    pub(crate) setup:         PageSetup,
    pub(crate) margins:       PageMargins,
    pub(crate) header_footer: HeaderFooter,
    pub(crate) options:       PrintOptions,
    pub(crate) column_breaks: ColumnBreaks,
    pub(crate) row_breaks:    RowBreaks,
}

/// How a sheet is shown besides its windows.
#[derive(Clone, Debug, Default)]
pub(crate) struct LookParts {
    pub(crate) tab_color:      Option<crate::structs::Color>,
    pub(crate) state:          crate::structs::EnumValue<crate::structs::SheetStateValues>,
    pub(crate) code_name:      crate::StringValue,
    pub(crate) outline:        Option<crate::structs::OutlineProperties>,
    pub(crate) format:         SheetFormatProperties,
    pub(crate) pr_attributes:  Vec<(Box<str>, Box<str>)>,
    pub(crate) phonetic:       Option<crate::structs::PhoneticProperties>,
    pub(crate) ignored_errors: Vec<crate::structs::IgnoredError>,
    pub(crate) full_calc:      Option<bool>,
}

/// Parts of a sheet besides its cells, rows and columns, as they were taken
/// ([`Workbook::sheet_parts_now`]): those taken are put in place when the
/// command runs, the others stay as they are. (A part the sheet may lack is
/// taken as `Some(None)`.)
#[allow(clippy::option_option)]
#[derive(Clone, Debug, Default)]
pub struct SheetParts {
    pub(crate) drawing:     Option<Box<DrawingParts>>,
    pub(crate) comments:    Option<(Vec<Comment>, Vec<ThreadedComment>)>,
    pub(crate) conditional: Option<(Vec<ConditionalFormatting>, Vec<ConditionalFormatting>)>,
    pub(crate) validations: Option<(Option<DataValidations>, Option<DataValidations2010>)>,
    pub(crate) hyperlinks:  Option<Vec<Hyperlink>>,
    pub(crate) tables:      Option<Vec<Table>>,
    pub(crate) filter:      Option<Option<AutoFilter>>,
    pub(crate) merges:      Option<MergeCells>,
    pub(crate) page:        Option<Box<PageParts>>,
    pub(crate) views:       Option<SheetViews>,
    pub(crate) protection:  Option<Option<SheetProtection>>,
    pub(crate) look:        Option<Box<LookParts>>,
    pub(crate) kept:        Option<KeptContent>,
    pub(crate) pivots:      Option<Vec<crate::structs::pivot::PivotTable>>,
}

impl SheetParts {
    /// Whether it holds the part `part`.
    #[must_use]
    pub fn holds(&self, part: SheetPart) -> bool {
        match part {
            SheetPart::Drawing => self.drawing.is_some(),
            SheetPart::Comments => self.comments.is_some(),
            SheetPart::Conditional => self.conditional.is_some(),
            SheetPart::Validations => self.validations.is_some(),
            SheetPart::Hyperlinks => self.hyperlinks.is_some(),
            SheetPart::Tables => self.tables.is_some(),
            SheetPart::Filter => self.filter.is_some(),
            SheetPart::Merges => self.merges.is_some(),
            SheetPart::Page => self.page.is_some(),
            SheetPart::Views => self.views.is_some(),
            SheetPart::Protection => self.protection.is_some(),
            SheetPart::Look => self.look.is_some(),
            SheetPart::Kept => self.kept.is_some(),
            SheetPart::Pivots => self.pivots.is_some(),
        }
    }
}

/// What of the workbook [`BookParts`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BookPart {
    /// The defined names.
    Names,
    /// The protection of the workbook.
    Protection,
    /// The window of the workbook (the active sheet, the first tab shown).
    Views,
    /// What the workbook keeps as read: the links to other workbooks, the
    /// parts the model has nothing for.
    Kept,
    /// The VBA project (and its signatures) and the code name.
    Macros,
    /// The persons of the threaded comments.
    Persons,
    /// The pivot caches.
    PivotCaches,
}

/// Parts of the workbook, as they were taken ([`Workbook::book_parts_now`]).
#[allow(clippy::option_option)]
#[derive(Clone, Debug, Default)]
pub struct BookParts {
    pub(crate) names:        Option<Vec<DefinedName>>,
    pub(crate) protection:   Option<Option<Box<WorkbookProtection>>>,
    pub(crate) views:        Option<WorkbookView>,
    pub(crate) kept:         Option<KeptContent>,
    pub(crate) macros:       Option<Box<MacroParts>>,
    pub(crate) persons:      Option<Vec<Person>>,
    pub(crate) pivot_caches: Option<Vec<crate::structs::pivot::PivotCache>>,
}

/// The VBA project of a workbook.
#[derive(Clone, Debug, Default)]
pub(crate) struct MacroParts {
    pub(crate) code:       Option<Vec<u8>>,
    pub(crate) signatures: Vec<(String, crate::structs::KeptPart)>,
    pub(crate) code_name:  crate::StringValue,
}

/// A cell at its place (column, row, from 1), or none there.
pub type PlacedCell = ((u32, u32), Option<Box<Cell>>);

/// A command: what it puts in place, the sheets told by their places.
#[derive(Clone, Debug)]
pub enum Command {
    /// Puts parts of the sheet at `sheet` in place.
    SheetParts {
        sheet: usize,
        parts: Box<SheetParts>,
    },
    /// Puts parts of the workbook in place.
    BookParts(Box<BookParts>),
    /// Puts cells of the sheet at `sheet` in place: at each place (column,
    /// row, from 1) the cell given, or none.
    Cells {
        sheet: usize,
        cells: Vec<PlacedCell>,
    },
    /// Puts the sheet `sheet` at `at`, as it is: what refers to it is not
    /// rewritten (the command that undoes [`Command::TakeSheet`]). The names
    /// are then `names`; none given, those local to the sheets from `at` on
    /// keep their sheets.
    InsertSheet {
        at:    usize,
        sheet: Box<Worksheet>,
        names: Option<Vec<DefinedName>>,
    },
    /// Takes the sheet at `at` out, as it is: what refers to it is not
    /// rewritten (the command that undoes [`Command::InsertSheet`]). The names
    /// are then `names`; none given, the sheet's go with it and those local to
    /// the sheets after it keep their sheets.
    TakeSheet {
        at:    usize,
        names: Option<Vec<DefinedName>>,
    },
    /// Commands run in their order (undone from the last).
    Group(Vec<Command>),
}

impl Command {
    /// Whether it changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Command::Group(list) => list.iter().all(Command::is_empty),
            Command::Cells { cells, .. } => cells.is_empty(),
            _ => false,
        }
    }

    /// The places of the sheets whose parts (`part`) it puts in place.
    #[must_use]
    pub fn sheets_with(&self, part: SheetPart) -> Vec<usize> {
        let mut out = Vec::new();
        self.walk(&mut |c| {
            if let Command::SheetParts { sheet, parts } = c {
                if parts.holds(part) && !out.contains(sheet) {
                    out.push(*sheet);
                }
            }
        });
        out
    }

    /// Whether it puts the part `part` of the workbook in place.
    #[must_use]
    pub fn puts_book(&self, part: BookPart) -> bool {
        let mut found = false;
        self.walk(&mut |c| {
            if let Command::BookParts(p) = c {
                found |= match part {
                    BookPart::Names => p.names.is_some(),
                    BookPart::Protection => p.protection.is_some(),
                    BookPart::Views => p.views.is_some(),
                    BookPart::Kept => p.kept.is_some(),
                    BookPart::Macros => p.macros.is_some(),
                    BookPart::Persons => p.persons.is_some(),
                    BookPart::PivotCaches => p.pivot_caches.is_some(),
                };
            }
        });
        found
    }

    /// Whether it puts sheets in or takes them out.
    #[must_use]
    pub fn moves_sheets(&self) -> bool {
        let mut found = false;
        self.walk(&mut |c| {
            found |= matches!(c, Command::InsertSheet { .. } | Command::TakeSheet { .. });
        });
        found
    }

    /// The places of the sheets whose cells it puts in place.
    #[must_use]
    pub fn sheets_with_cells(&self) -> Vec<usize> {
        let mut out = Vec::new();
        self.walk(&mut |c| {
            if let Command::Cells { sheet, .. } = c {
                if !out.contains(sheet) {
                    out.push(*sheet);
                }
            }
        });
        out
    }

    fn walk(&self, f: &mut impl FnMut(&Command)) {
        f(self);
        if let Command::Group(list) = self {
            for c in list {
                c.walk(f);
            }
        }
    }
}

impl Workbook {
    /// The command that puts the parts `parts` of the sheet at `sheet` back
    /// as they are now.
    /// # Errors
    /// `NotFound` when there is no sheet there.
    pub fn sheet_parts_now(&self, sheet: usize, parts: &[SheetPart]) -> Result<Command, XlsxError> {
        let ws = self.sheet(sheet)?;
        Ok(Command::SheetParts {
            sheet,
            parts: Box::new(ws.parts_now(parts)),
        })
    }

    /// The command that puts the parts `parts` of the workbook back as they
    /// are now.
    #[must_use]
    pub fn book_parts_now(&self, parts: &[BookPart]) -> Command {
        Command::BookParts(Box::new(self.book_parts(parts)))
    }

    /// The command that puts the cells at `places` (column, row, from 1) of
    /// the sheet at `sheet` back as they are now (none where there is none).
    /// # Errors
    /// `NotFound` when there is no sheet there.
    pub fn cells_now(&self, sheet: usize, places: &[(u32, u32)]) -> Result<Command, XlsxError> {
        let ws = self.sheet(sheet)?;
        let cells = places
            .iter()
            .map(|&(col, row)| ((col, row), ws.cell((col, row)).cloned().map(Box::new)))
            .collect();
        Ok(Command::Cells { sheet, cells })
    }

    /// Runs the command: what it puts in place, and the command that puts
    /// back what it replaced. A group stops at the first command that fails,
    /// those before it undone.
    /// # Errors
    /// `NotFound` when a sheet it tells is not there.
    pub fn run(&mut self, command: Command) -> Result<Command, XlsxError> {
        match command {
            Command::SheetParts { sheet, mut parts } => {
                let ws = self.sheet_mut(sheet)?;
                ws.swap_parts(&mut parts);
                Ok(Command::SheetParts { sheet, parts })
            }
            Command::BookParts(mut parts) => {
                self.swap_book_parts(&mut parts);
                Ok(Command::BookParts(parts))
            }
            Command::Cells { sheet, cells } => {
                let ws = self.sheet_mut(sheet)?;
                let mut before = Vec::with_capacity(cells.len());
                for ((col, row), cell) in cells {
                    let was = ws.cell((col, row)).cloned().map(Box::new);
                    ws.remove_cell((col, row));
                    if let Some(c) = cell {
                        ws.set_cell((col, row), *c);
                    }
                    before.push(((col, row), was));
                }
                before.reverse();
                Ok(Command::Cells {
                    sheet,
                    cells: before,
                })
            }
            Command::InsertSheet { at, sheet, names } => {
                if at > self.sheet_count() {
                    return Err(XlsxError::NotFound());
                }
                let was = self.defined_names().to_vec();
                self.insert_sheet_as_is(at, *sheet);
                if let Some(names) = names {
                    *self.defined_names_mut() = names;
                }
                Ok(Command::TakeSheet {
                    at,
                    names: Some(was),
                })
            }
            Command::TakeSheet { at, names } => {
                let was = self.defined_names().to_vec();
                let sheet = self.take_sheet_as_is(at)?;
                if let Some(names) = names {
                    *self.defined_names_mut() = names;
                }
                Ok(Command::InsertSheet {
                    at,
                    sheet: Box::new(sheet),
                    names: Some(was),
                })
            }
            Command::Group(list) => {
                let mut done: Vec<Command> = Vec::with_capacity(list.len());
                for c in list {
                    match self.run(c) {
                        Ok(back) => done.push(back),
                        Err(e) => {
                            // (What was done put back: it ran just before, it
                            // runs again.)
                            for back in done.into_iter().rev() {
                                drop(self.run(back));
                            }
                            return Err(e);
                        }
                    }
                }
                done.reverse();
                Ok(Command::Group(done))
            }
        }
    }

    /// Removes the sheet at `index` as [`Workbook::remove_sheet`] does, and
    /// gives the command that puts it back with what referred to it as it
    /// was: the formulas of the cells of the other sheets that name it, their
    /// parts that hold references ([`SheetPart::REFERRING`]), the names, the
    /// window of the workbook and what it keeps as read.
    /// # Errors
    /// `NotFound` when there is no sheet at `index`.
    pub fn remove_sheet_undoable(&mut self, index: usize) -> Result<Command, XlsxError> {
        let back = self.sheet_removal_undo(index)?;
        self.remove_sheet(index)?;
        Ok(back)
    }

    /// The command that puts the sheet at `index` back once it is removed
    /// (by [`Workbook::remove_sheet`], or by a host that removes it itself),
    /// taken before: as [`Workbook::remove_sheet_undoable`] gives it.
    /// # Errors
    /// `NotFound` when there is no sheet at `index`.
    pub fn sheet_removal_undo(&self, index: usize) -> Result<Command, XlsxError> {
        if self.sheet_count() <= index {
            return Err(XlsxError::NotFound());
        }
        let name = self.sheet(index)?.name().to_lowercase();
        let mut back = vec![Command::InsertSheet {
            at:    index,
            sheet: Box::new(self.sheet(index)?.clone()),
            names: None,
        }];
        back.push(self.book_parts_now(&[
            BookPart::Names,
            BookPart::Views,
            BookPart::Kept,
            BookPart::PivotCaches,
        ]));
        for (i, ws) in self.sheet_collection().iter().enumerate() {
            if i == index {
                continue;
            }
            back.push(Command::SheetParts {
                sheet: i,
                parts: Box::new(ws.parts_now(&SheetPart::REFERRING)),
            });
            let places: Vec<(u32, u32)> = ws
                .cells()
                .filter(|(_, _, c)| c.is_formula() && c.formula().to_lowercase().contains(&name))
                .map(|(col, row, _)| (col, row))
                .collect();
            if !places.is_empty() {
                back.push(self.cells_now(i, &places)?);
            }
        }
        Ok(Command::Group(back))
    }

    fn book_parts(&self, parts: &[BookPart]) -> BookParts {
        let mut out = BookParts::default();
        for part in parts {
            match part {
                BookPart::Names => out.names = Some(self.defined_names().to_vec()),
                BookPart::Protection => {
                    out.protection = Some(
                        self.workbook_protection_boxed()
                            .map(|p| Box::new(p.clone())),
                    );
                }
                BookPart::Views => out.views = Some(self.workbook_view().clone()),
                BookPart::Kept => out.kept = Some(self.kept_content().clone()),
                BookPart::Macros => out.macros = Some(Box::new(self.macro_parts())),
                BookPart::Persons => out.persons = Some(self.persons().to_vec()),
                BookPart::PivotCaches => out.pivot_caches = Some(self.pivot_caches.clone()),
            }
        }
        out
    }
}
