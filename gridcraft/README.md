# gridcraft

The formula engine that xljs (`book.calculate()`, `cell.calc()`) and RAS (the stand-in for
Excel, the sheet preview, RAS on web) share. It began as a part of
[GridCraft](https://github.com/storytold/gridcraft), a spreadsheet application in Rust, changed
where Japanese Excel differs. It was in xljs (`vendor/gridcraft`) until 2026-12-11; it is in this
repository so that RAS does not depend on xljs.

The crates do not depend on umya-spreadsheet (the engine reads a host's workbook through the
`BookInfo`, `BookRead` and `BookWrite` traits below), and umya-spreadsheet does not depend on those traits: they only share this
repository and its branches (`README.md`, 6). The implementation of the traits for a workbook of
umya-spreadsheet is a crate of its own beside this directory, `calc/` (`spreadsheet-calc`;
`README.md`, 2.11), the only one that depends on both.

- **The last commit taken from GridCraft** is
  `a13d6261ae6585032c7150415f3609950eda4cc7` (2026-12-11, version 0.20.0) of
  https://github.com/storytold/gridcraft.
- **From there on this is this repository's own code.** GridCraft is no longer followed: nothing
  is merged from it, and nothing here has to stay close to it. What the engine does not use was
  cut ("What was cut" below), and names and structure change as this repository needs.
- Comments that start with `xljs:` mark the changes made while GridCraft was followed. They
  may stay; new changes need no marker.
- License: MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`).

## What is here

| Directory | What it is |
|---|---|
| `core/` | Cell addresses, values, errors, date serials, kanji numerals |
| `formula/` | The formula language: lexer, parser, printer, reference adjustment, formulas of one shape |
| `functions/` | The worksheet functions (about 490) |
| `numfmt/` | Number formats: `TEXT()`, and what a cell shows (xljs's `cell.text` and printing) |
| `model/` | The engine's own workbook, and the types the traits speak in (`Formula`, `CalcSettings`) |
| `calc/` | Evaluator, dependency graph, recalculation, spills; the `BookInfo`, `BookRead` and `BookWrite` traits; the story the traits' implementations are checked with (`story.rs`, feature `story`) |
| `xlsx-formulas/` | How legacy formulas are read (implicit intersection) and saved. How formulas are spelled in files (`_xlfn.`) is `formula/src/file.rs` (`gridcraft_formula::file`), which umya-spreadsheet rewrites the formulas of a workbook with; `fmla` and `tables` here re-export it |

Each crate has `src/` only (unit tests inside; no integration tests, benches or fixtures).

## What was cut

The engine is a formula engine and nothing else, so what served GridCraft the application went:

- **`model/`** is what the engine reads: cells and formulas (`cell.rs`), the copy-on-write cell
  store (`store.rs`: get, set, remove, walk; no shifting of rows and columns, no diff), sheets
  (`sheet.rs`: cells, spills, hidden rows, column widths, merged cells, tables, the AutoFilter,
  PivotTable reports, protection, the phonetic readings of its cells), workbooks
  (`workbook.rs`: sheets, names, styles, the date system, calculation settings, the file's
  path), styles (`style.rs`: the
  number format and the protection of a cell) and `features.rs` (`Table`, `TableColumn`,
  `FilterCriterion`, `AutoFilter`, `LineInfo`, `SheetProtection`, and of a PivotTable the fields,
  the area and the index of value cells that GETPIVOTDATA reads). Gone: macros, preserved parts
  of files, passwords, base64, equations, Python cells, charts, shapes, pictures, form controls,
  slicers, comments, hyperlinks, conditional formats, validation, print settings, views, themes,
  fonts, fills, borders, the rewriting of references, and serde (nothing here is serialized; the
  hosts save their own workbooks).
- **Python cells**: `CellView::python`, `BookRead::python_result` and the branches of the
  recalculation for them.
- **Regional input**: `core/src/region.rs` (the CLDR data), `formula/src/input.rs` (formulas typed
  with another list separator and translated function names) and the `locale` of the lexer and
  the parser. Formulas are read and printed in the one form files hold.
- **Entry points for the model's workbook alone**: each entry point is one generic function
  that takes any book (`Calc::rebuild`, `recalc_all`, `cells_changed`, `Calc::evaluate`,
  `evaluate_expr`, `evaluate_bounded` and `xlsx_formulas::apply_legacy`); a `Workbook` is one
  such book.
- **Unused parts of the traits**: `BookRead::stored` and `BookRead::has_formula` (ISFORMULA asks the
  cell's view), `Pass::outline()` (`Pass::book()` answers both), `Pass::note_volatile` and
  `FnSpec::volatile` (the graph finds volatile calls by name), the profiling under
  `GRIDCRAFT_PROFILE`, `Calc::last_recalc_cells` (tests only now), the formats
  `DisplayedPrecision` kept (it asks the shared cache of parsed formats).
- **`xlsx-formulas/src/fmla.rs`**: the unwrapping of Google Sheets' `__xludf.DUMMYFUNCTION`.
- GETPIVOTDATA stays. The engine asks `BookInfo::pivot_report` (which report a range touches, for
  the dependency graph) and `BookInfo::pivot_data` (the cell of a report that shows a value); both
  have defaults that answer "no report" (`#REF!`), and the `Workbook` answers from
  `PivotTable::data_index`, which whoever builds the workbook sets.

## Design

What differs from the GridCraft commit above, besides the cuts.

- **Manifests** (`*/Cargo.toml`): written for this tree. No `[lints]`.
- **`xlsx-formulas/`**: `src/lib.rs` has the `FunctionInfo` type and what the hosts call of
  `array_formula.rs`: `apply_legacy` for the formulas of a file, `save_as` for the form a
  formula a script writes is saved in, `legacy_reading` for a formula as Excel shows it;
  `tables.rs` is the list of functions that take the `_xlfn.` prefix.
- **`calc/src/recalc.rs`**: `Calc::seed`, so that `RAND()` does not draw the same numbers in
  every run. `Calc::changes`: while it is `Some`, the cells whose values a calculation
  changed (the results of formulas, the areas spills filled or left) are listed in it, for a host
  that draws only what changed (RAS on web).
- **`numfmt/src/parse.rs`, `render.rs`**: the Japanese date parts: `aaa` / `aaaa` (weekday),
  `g` / `gg` / `ggg` (era), `e` / `ee` (year in the era; GridCraft read `e` as the four-digit
  year) and `[$-ja-JP-x-gannen]` (元年). One assertion of `tests.rs` follows, with new ones.
  Numbers in kanji: a section with `[DBNum1]`, `[DBNum2]` or `[DBNum3]` writes its numbers, also
  those of dates, as Japanese Excel does (GridCraft ignored the tag), and `G/標準` is read as the
  General keyword, which is how Japanese Excel shows it.
- **`numfmt/src/lib.rs`, `decimal.rs`, `render.rs`**: what xljs checked with Excel 2021
  (xljs's `tools/excel-verify`), now that its cells are shown here: General shows 11 characters
  besides the minus sign (`-0.333333333`); below 1E-4 it keeps the decimals when they have as
  many significant digits as the exponent form (`0.000015`, `3.33333E-05`); a fraction takes the
  semiconvergent only past half of the next partial quotient (π: `3 14/99`, 0.5625 with `?/?`:
  `4/7`, not `5/9`).
- **`core/src/kanji.rs`** (new, with `pub mod kanji` in `lib.rs`): the kanji numerals themselves
  (一万二千三百四十五, 壱萬弐阡参百四拾伍, １万２千３百４十５, 一二三四五), for the number formats above,
  NUMBERSTRING and what a cell shows.
- **`functions/src/text/japanese.rs`** (new): the byte functions (`LENB`, `LEFTB`, `RIGHTB`,
  `MIDB`, `REPLACEB`, `FINDB`, `SEARCHB`) count a full-width character as two bytes when the host
  asks (`Calc::dbcs`, which the functions read as `Ctx::dbcs`); `ASC`, `JIS` and `DBCS` convert
  the width; `YEN`, `DATESTRING` and `NUMBERSTRING` are new. `functions/src/text.rs` registers
  them.

- **`core/Cargo.toml`**: the dependency on `js-sys` for wasm32, which `src/date.rs` uses there
  (`js_sys::Date::now()`): RAS builds the engine for the browser.
- **`core/src/parse.rs`** (`parse_time`): AM/PM is read only after a space, as Excel does (`7 a`
  is a time; `7a`, `7am` and `7:00a` stay text).
- **`calc/src/user.rs`** (new, with `pub mod user` in `lib.rs`): functions the host defines
  (user-defined functions, as RAS's stand-in for Excel has the `@udf` functions of a program).
  `Calc::user_functions` holds them; a call to a name that is neither a worksheet function nor a
  name holding a LAMBDA goes to `Pass::user_function` (`eval/call.rs`, `user_call`), which the
  engine's pass (`recalc/pass.rs`) passes to them. References are passed as
  references with their values; `_xludf.` is taken off the name. Without them, such a call is
  `#NAME?` as before. A call to such a name no longer makes its formula dynamic (calculated on
  every change, `eval/special.rs`, `precedents`) unless a defined name has that name or the
  formula has a LET or a LAMBDA: a user-defined function depends on its arguments only, as
  Excel's that are not volatile.

- **`calc/src/book.rs`** (new, with `pub mod book` in `lib.rs`): the `BookRead` and `BookWrite`
  traits, through which the engine reads and writes cells. The engine reached into the model's cell store
  itself (`Sheet::cells`, `Sheet::spill`, `Sheet::spill_ranges`), so a host whose own workbook
  holds the cells (xljs and RAS keep them in umya-spreadsheet) copied every cell into the model
  and every result back. The direction (item 76 of RAS's roadmap) is that the host's workbook owns
  the cells and the engine keeps only what it can work out again (parsed formulas, the dependency
  graph); this is the boundary for it, with no change of behaviour. The traits cover cells only:
  the value and formula (`FormulaData`: tree, text, legacy array range) of a stored cell, walks of a range and of a sheet in row order (visitors that are lent a `CellView` for the
  call, so a host need not store `Value`s), the used range, the spilled values and spill areas
  (`BookRead`), and the writes of a calculation (a result, a spill laid out or removed, a formula
  replaced by its legacy reading; `BookWrite: BookRead`). A formula evaluated on the side needs
  `BookRead` alone, so a host that only reads has no writes to implement. What is not a cell (sheets, names, tables, merged cells, hidden rows,
  formats, settings) is asked through `BookInfo`, the supertrait of `BookRead` (below). `Workbook` implements the
  traits at the end of the file, which is the only code of `calc` and `xlsx-formulas` (tests aside)
  that touches the three fields. The entry points take any such book: `Calc::rebuild` (`BookRead`), `recalc_all`,
  `cells_changed` and `calculate_changed` (`BookWrite`; `cells_changed` evaluates only the changed
  formulas themselves when the book's `calc_settings().mode` is manual, `calculate_changed` is
  the same calculation whatever the mode, for a host asked to calculate what waits: the engine
  keeps no list of the cells that wait), `Calc::evaluate`, `evaluate_expr`, `evaluate_inner_expr`,
  `evaluate_bounded` and `evaluate_expr_bounded` (`BookRead`; they take the time, the
  user-defined functions, the double-byte setting and the state of the random generator from
  the `Calc`, which they do not change), and `apply_legacy` of `xlsx-formulas` (`BookWrite`;
  it depends on `gridcraft-calc` for the trait). Changed for it: `calc/src/recalc.rs` (the graph is
  built, the dirty set found and the results written through the trait; `spill_is_blocked` walks
  the range instead of looking up each cell), `recalc/pass.rs` (`BookPass` is generic over
  the cells; `spills_as_before` and the range reads walk them; `stored_spill_in` moved into the
  `Workbook` implementation), `eval.rs` (`Pass::book`, the cells the evaluator reads apart from
  values; the default `spill_range` and `used_range` and the formula of a computed criterion go
  through it), `eval/call.rs` (FORMULATEXT),
  `eval/reference_fns.rs` (SUBTOTAL's nested SUBTOTALs) and `xlsx-formulas/src/array_formula.rs`
  (`apply_legacy`; `legacy_expr` split off `legacy`). `calc/src/book_tests.rs` (new) runs the
  same calculations on a `Workbook` and on a second implementation with the cells in hash maps.
- **`calc/src/book_info.rs`** (new, with `pub mod book_info` in `lib.rs`): the `BookInfo` trait, through
  which the engine reads what is not a cell, so that a host needs no `gridcraft_model::Workbook`
  at all (RAS answers from its umya-spreadsheet workbook). It is object safe and has one method
  for each question the engine asks, none of which gives out a `Workbook`, a `Sheet` or the
  styles: the sheets (`sheet_count`, `sheet_index`, `sheet_name`), `date_system`, `calc_settings`,
  a defined name as a sheet sees it (`name`), a table by name or by a cell in it (`table`,
  `table_at`, `in_table`), `merged_in`, `row_hidden` and `row_filtered` (SUBTOTAL and AGGREGATE,
  once for each row), `column_width`, `sheet_protected`, the format of a cell (`number_format`,
  `cell_locked`, `formula_hidden`: precision as displayed, `CELL("format")` and
  `CELL("protect")`, FORMULATEXT of a hidden formula), `source_path`, the furigana of a cell
  (`phonetic(sheet, cell)`), and the
  PivotTable reports (`pivot_report`, `pivot_data`; GETPIVOTDATA). A name written `[0]!Name` (the
  workbook's, whatever the sheet has) is asked with `name(bare, usize::MAX)`
  (`book_info::name_reference`). A name and a table are answered as `NameInfo` (the definition
  as the engine parses it, a `Cow<str>`, and the sheet of a sheet's own name) and `TableInfo`
  (the sheet, which of the sheet's tables it is as the host counts them, the range, whether it
  has a header row and a totals row, how many columns): the few things the engine reads of
  them, which a host builds for the call from whatever its workbook holds, with nothing
  converted ahead or kept (`spreadsheet-calc` answers from umya-spreadsheet's defined names
  and tables). The columns of a table are asked by name (`table_column(&TableInfo, name)`).
  The furigana of a cell are answered as `PhoneticInfo`: the readings (`spans`: `start`, `end`
  in UTF-16 code units of the text, `reading`) and the characters they are shown in (`kind`, a
  `PhoneticKind`); `PhoneticInfo::apply(text)` is what PHONETIC gives for the cell. PHONETIC
  asks for each text cell of its reference, so two cells with the same text have each their own
  reading; a host answers from the cell (`spreadsheet-calc`: the `rPh` runs and `phoneticPr` of
  the cell's string, else the sheet's `phoneticPr`). The model keeps the readings with the sheet,
  by cell (`Sheet::phonetics`, read through `Sheet::phonetic`: an entry counts while its cell
  holds the entry's text as a constant); `Workbook::phonetics` (a list by text) is gone.
  The model's `CalcSettings` is still what one answer comes in, as plain data. `Workbook` implements it at the end of the file with the answers the engine read from it
  before. `BookRead: BookInfo`, and `BookRead::outline() -> &Workbook` is gone; a sheet that does not
  exist is one whose number is not below `sheet_count()`. `eval::Pass::workbook() -> &Workbook`
  is gone too: a pass gives `Pass::book() -> &dyn BookRead`, which answers both. What took a `&Workbook`
  only to read these takes a `&dyn BookInfo` (a `&Workbook` still passes): `eval::precedents`,
  `DisplayedPrecision::round` and `round_value`, and `save_as` and `legacy_reading` of `xlsx-formulas`
  (`array_formula.rs`: `export`, `legacy`, `legacy_expr`, `Legacy::book`). Changed for it besides:
  `eval.rs` (names, tables, structured references, sheet names), `eval/call.rs` (FORMULATEXT,
  SHEET, SHEETS), `eval/reference_fns.rs` (CELL, PHONETIC, SUBTOTAL's hidden rows), `recalc.rs`
  and `recalc/pass.rs` (`BookPass` has no `Workbook` field; what blocks a spill is asked with
  `merged_in` and `in_table`). The second implementation of `book_tests.rs` holds no `Workbook`:
  its story has names, a filtered table, merged cells, hidden rows, formats, a protected sheet
  and precision as displayed, and must show what the `Workbook` shows. The story itself
  (`calc/src/story.rs`: the trait `Edit` (`new_book`, `put`, `furigana`), the workbook, the
  edits and what is recorded after each) is public under the feature `story`, so that a crate that implements the traits for
  another workbook runs it on that one: `spreadsheet-calc` does, on a workbook of
  umya-spreadsheet.

- **Formulas of one shape share a tree** (item 79 of RAS's roadmap). A column filled down holds
  one formula per row, each with a tree of its own that differs from the next only in the rows of
  its relative references. `formula/src/shape.rs` (new, with `pub mod shape` and
  `pub use shape::Shift` in `lib.rs`): `Shift` (rows and columns), `shape::same` and `shape::hash`
  (two trees at two cells read the same in R1C1), `shape::range` and `shape::moved` (a reference,
  a tree, moved by a shift). `model/src/shapes.rs` (new, with `pub mod shapes` and
  `pub use shapes::Shapes` in `lib.rs`): `Shapes::share(&mut formula, at)` gives a formula the
  tree of an earlier formula of its shape, with the shift from that formula's cell to this one
  (`Formula::shift` in `model/src/cell.rs`, not saved). `Formula::expr`, `expr_arc` and
  `with_expr` still answer the formula's own tree (a moved copy when it is shared), so what reads
  them is untouched; `Formula::shared` answers the tree as held and the shift, and the engine
  reads that (`FormulaData::shared` in `calc/src/book.rs`): `Evaluator::shift` moves each
  reference of the tree as it is resolved (`reference_areas` in `eval.rs`), `precedents_shifted`
  in `eval/special.rs` does the same for the graph, and the pass hands each formula its shift
  (`BookPass::with_shifts`). Trees that are not the formula's are read as written: a defined
  name, the text INDIRECT parses, a computed criterion (`Evaluator::eval_unshifted`); a LAMBDA
  keeps the shift of the formula that wrote it (`Lambda::shift`). A host that never calls
  `Shapes::share` sees no difference. `calc/src/shape_tests.rs` (new) calculates each workbook
  with and without sharing, edits it, and compares every cell.
- **Blocks kept for one calculation** (item 79 of RAS's roadmap). A function is given a range
  as an array of its values, which the engine built for every formula: 300 VLOOKUPs into a table
  of 60,000 rows copied the table 300 times, copied its key column and compared the keys one by
  one; SUMIFS and MATCH copied their columns for every formula.
  `calc/src/recalc/blocks.rs` (new, with `mod blocks` in `recalc.rs`): a pass keeps the array of a
  range from its second read on (`Pass::block` in `eval.rs`, which `Evaluator::area_read` asks
  before `range_values`; `BookPass::block` in `recalc/pass.rs`). The values of the cells
  can't change during a pass, so nothing is invalidated but for the cases the file lists (nothing
  is kept during iterative calculation, of a range with spilled values, or of a read that met a
  circular reference or was abandoned; an array that spills later drops the blocks it reaches).
  Ranges under 32 cells and ranges read once are read as before, so a formula per row that reads
  its own cells keeps nothing; the kept blocks hold 4 million cells at most.
  `functions/src/block.rs` (new, with `mod block` and `pub use block::Block` in `lib.rs`): the
  kept array with what the functions make of it at first use. `Arg::block` (new field; `Arg::kept`)
  carries it beside the value, which `eval/call.rs` (`builtin`) and `eval/reference_fns.rs`
  (`xlookup`) fill in. `functions/src/lookup.rs`: the searches read their entries in place (`Hay`,
  a column or a row of the array; the key column of a table and the vector of MATCH were copied at
  every call), and an exact search (VLOOKUP, HLOOKUP, MATCH, XLOOKUP, XMATCH; not with wildcards)
  asks the block's index of the line (`Exact`: first and last position of each number, text
  without regard to case, and logical), then compares the entry it names as the scan does.
  `functions/src/math/criteria.rs` (`keep_matching`): COUNTIF, COUNTIFS, SUMIF, SUMIFS, AVERAGEIF,
  AVERAGEIFS, MAXIFS and MINIFS test a kept range in its typed form (`Typed`: a copyable slot for
  each value, text as its number among the block's distinct texts, so `Criterion::matches` runs
  once for each distinct text, not for each cell). No result changes: `calc/src/block_tests.rs`
  (new) calculates each case with the blocks and with nothing kept and compares every cell; its
  ignored test `timings` measures (60,000 rows, release build, before → after: 300 VLOOKUPs 3,667
  → 62 ms, 300 INDEX/MATCH 2,094 → 41 ms, 300 XLOOKUPs 2,114 → 37 ms, 100 SUMIFS of two criteria
  2,401 → 79 ms, 300 VLOOKUPs into a table with three columns of formulas 9,227 → 220 ms).
  A range that moves or grows with the row of its formula (`VLOOKUP(A2,D2:F5000,3,0)` filled down
  without `$`, `COUNTIF($B$2:B2,B2)`) is another range in every formula, so none is read twice:
  2,000 such VLOOKUPs into 60,000 rows took 20 s and 60,000 growing COUNTIFs 333 s. For the
  arguments `gridcraft_functions::reads_window` names (the table of VLOOKUP, HLOOKUP, MATCH and
  XMATCH; the ranges of COUNTIF(S), SUMIF(S), AVERAGEIF(S), MAXIFS and MINIFS) the pass keeps the
  columns of such ranges from the top of the sheet to its last used row as one block, a cover,
  from the second range read in them (`Pass::window`, `Evaluator::area_window`,
  `BookPass::window`, the covers in `recalc/blocks.rs`), and the argument is a `Window` of it
  (`Arg::window`: rows of the block; `value` is empty and no array is built). Those functions
  read their ranges through `ArgRows` (`functions/src/block.rs`), which is an array or a window;
  the index of a column lists every position of a key, so the first one inside a window is
  found by bisection. A cover is made only of columns that hold constants alone and no spilled
  value (it reads rows the formula did not name, and must calculate nothing for them); other
  columns are read as before.
- **"Equal to" criteria by an index.** A kept range was still tested cell by cell by every
  COUNTIF or SUMIF that reads it, so a count or a sum by the key of each row
  (`COUNTIF($A$2:$A$20001,A2)` filled down) took time as the square of the rows.
  `functions/src/block.rs` (`Equal`, `EqKey`, `Block::equal`): the positions in the block, in
  rising order, of each value an "equal to" criterion picks, made at the first use and extended
  with the block (`Block::extend`). A number is keyed by its 15 digits, as `compare_numbers`
  rounds it, and text that reads as a number by that number too; text by its chars, each
  lowercased as `wildcard_match` lowers it (worked out once for each distinct text); logicals;
  errors by their code. A block that holds an array has none. `functions/src/criteria.rs` (`Criterion::eq_key`): the key of a criterion
  with `=` (or none) and a number, a logical, an error or text without wildcards; a cell has the
  key exactly when the criterion matches it. `functions/src/math/criteria.rs` (`indexed`):
  COUNTIF counts the positions inside its range (by bisection), SUMIF and AVERAGEIF go through
  them in the order the scan meets them, and the *IFS functions set their mask from them; other
  criteria are tested as before. `calc/src/block_tests.rs`
  (`equal_criteria_answer_as_a_test_of_each_cell_does`) compares every cell with the blocks and
  without; `timings` (release build, the median of three runs, before → after): 20,000 rows each
  with a COUNTIF and a SUMIF by its own key 6,763 → 252 ms, 100 SUMIFS of two criteria over
  60,000 rows 71 → 51 ms, 100 COUNTIF+SUMIF 120 → 67 ms.
- **The walk of the formulas to calculate again, their order, and SUMIF's numbers.** After an
  edit, `Calc::dirty_closure` lists what reads the changed cells through the range indexes of the
  graph (`Intervals::query_untaken`, which skips the subtrees an earlier query of the walk took
  whole). The leaves past the last entry (the tree's size is a power of two) were never counted
  as taken, so the last subtree, and the root, never were either, and each of the 20,000 queries
  of a column went down to it again; they are now (`recalc/graph.rs`, `walk_untaken`).
  `Calc::run` puts the formulas in row-major order with an unstable sort: a key compares as
  (sheet, row, column), and equal keys are one cell, so the order is the same without the stable
  sort's buffer. SUMIF and AVERAGEIF through the index make their list of numbers as long as the
  cells the criterion picks at once (`functions/src/math/criteria.rs`, `if_numbers`).
  `timings` (`calc/src/block_tests.rs`, `edits`: 20,000 rows each with a VLOOKUP, an amount, and
  a COUNTIF and a SUMIF by its own key; release build, the median of three runs of the median of
  five edits, before → after): an edit of a price 161 → 134 ms, of a key 100 → 81 ms.
- **The lookup of a function's name and the hashing of the indexes.** Each call looked its name
  up with a new upper-case copy and SipHash; a name already in canonical form (upper-case letters,
  digits, `.` and `_`, no `_xlfn.` prefix) is now looked up as it is, and the function table and
  the indexes of a kept range (`functions/src/block.rs`: exact, typed, equal) hash with
  `functions/src/hash.rs` (a multiply-rotate hash of eight bytes at a time, ending with the
  length, and mixed at the end so that numbers ending in zero bits spread over the low bits).
  Instructions counted by callgrind in the same `timings` (before → after): the edits 4.81 → 4.52
  billion (the lookups 235 → 86 million), the recalculations of the whole book 9.78 → 9.40
  billion.

`NOW()` and `TODAY()`: a host gives the engine the local time (`Calc::fixed_now`). Iterative
calculation: a host answers `BookInfo::calc_settings` from the workbook's `calcPr`.

**What is calculated at every calculation.** Excel makes INDIRECT, OFFSET, TODAY and CELL
volatile; here they are not, and a formula with a defined name, a table or a LAMBDA isn't either:

- INDIRECT, OFFSET, names, tables, LAMBDAs, and SUMIF's sum range of a size only known when it
  runs (`Found::dynamic`): while a recalculation evaluates such a formula, the pass notes every
  reference it comes to (`Pass::reference`, from `Evaluator::eval`) and every range it reads
  (`BookPass::note`), and the graph keeps them beside the references written in the formula
  (`Graph::learn`, which changes only the index entries of what it learnt). It is then calculated
  again when one of them, or one of the cells its arguments read, changes, as a formula that had
  the references written in it. OFFSET's base reference gives a place and is not one of them. A
  formula is calculated at every calculation until it has been evaluated once (after it is written
  or the graph rebuilt), and from then on when it reads more than 4,096 areas. A host rebuilds the
  graph when a sheet, a name or a table changes (as for the references written in formulas).
- TODAY (`Volatility::Today`): again when an edit comes on another date than the last one (the
  first calculation after a workbook is read counts as one).
- A workbook read with the values its file saved (rebuilt, not calculated) knows none of what its
  formulas of the first kind read, nor the date its TODAY formulas were calculated on: its first
  calculation evaluates all of them. `Calc::learn_pending(book, most)`, which a host calls while it
  is idle after reading one, evaluates `most` of them at a time without writing their values: it
  learns what the first ones read, then, once they are all learnt, looks at the TODAY formulas, and
  when every one holds what it gives today they count as calculated today (one that differs, or
  another date by then, leaves them to the first calculation). It answers how many are left.
- NOW, RAND, RANDBETWEEN, RANDARRAY, INFO, CELL of anything but the address, row, column,
  contents or type of a cell, and a formula too large to list its references
  (`Volatility::Always`): at every calculation, as in Excel.

`timings` (`calc/src/block_tests.rs`, `dynamic_edits`: 20,000 rows each with
`=INDIRECT("A"&ROW())*2`, `=SUM(OFFSET(A2,0,0,1,2))` and `=TODAY()-B2`; release build, before →
after): an edit of a cell none of them reads 160 → 0.00 ms, of a cell one row reads 155 → 0.01 ms;
the first calculation, which learns what they read, 830 → 913 million instructions. Read again with
its values, its first edit took 189 ms; after `learn_pending` (256 at a time, 235 times, 176 ms in
all), 0.01 ms.

## Names

The names the engine has now, for a host written against the earlier ones.

| Earlier | Now |
|---|---|
| `gridcraft_calc::Outline` (module `outline`) | `BookInfo` (module `book_info`): what is not a cell |
| `gridcraft_calc::Cells` (module `cells`) | `BookRead` (the reads) and `BookWrite: BookRead` (`set_value`, `set_formula`, `set_spill`, `remove_spill`, `clear_spills`), in module `book` |
| `Calc::rebuild_in`, `recalc_all_in`, `cells_changed_in` | `Calc::rebuild` (`BookRead`), `recalc_all`, `cells_changed` (`BookWrite`) |
| `recalc::evaluate_in`, `evaluate_expr_in`, `evaluate_inner_expr`, `evaluate_bounded_in` (free functions) | `Calc::evaluate`, `evaluate_expr`, `evaluate_inner_expr`, `evaluate_bounded` (methods on `&Calc`, any `BookRead`); `Calc::evaluate_expr_bounded` is new |
| `gridcraft_xlsx_formulas::apply_legacy_in` | `apply_legacy` (`BookWrite`) |
| `gridcraft_functions::set_dbcs` (for the process) | `Calc::dbcs` (a field; `Ctx::dbcs` and `Pass::dbcs` carry it to the functions) |
| `eval::Host`, `Evaluator::host` | `eval::Pass`, `Evaluator::pass` ("host" means the application only) |
| `recalc::pass_host::PassHost` | `recalc::pass::BookPass` |
| `Block`, `BLOCK`, `blocks` of `spill_index.rs` (squares of 16 x 16 cells) | tiles (`TILE`, `tiles`); a block is the kept values of a range (`gridcraft_functions::Block`) |
| `Cover` of `spill_index.rs` | `Covering`; a cover is the kept block of a strip of columns (`recalc/blocks.rs`) |
| `Table` of `functions/src/block.rs` | `ArgRows`; a table is a table of a sheet (`gridcraft_model::Table`) |
| `BookInfo::name` → `Option<Cow<DefinedName>>` | `Option<NameInfo>` (`formula: Cow<str>`, `scope`) |
| `BookInfo::table` → `Option<(usize, Cow<Table>)>`, `table_at` → `Option<Cow<Table>>` | `Option<TableInfo>` (`sheet`, `index`, `range`, `header_row`, `totals_row`, `columns`: how many; `data_range()`) |
| `Table::column_index(name)` on the answer | `BookInfo::table_column(&TableInfo, name)` (required) |
| `BookInfo::phonetic(text)` → `Option<Cow<PhoneticString>>` | `BookInfo::phonetic(sheet, cell)` → `Option<PhoneticInfo>` (`spans`: `PhoneticSpan` { `start`, `end`, `reading` }, `kind`: `PhoneticKind`; `apply(text)`) |
| `Workbook::phonetics` (`Vec<PhoneticString>`, by text) | `Sheet::phonetics` (`BTreeMap<CellRef, PhoneticString>`, by cell), `Sheet::phonetic(cell)` |
| `eval::reference_fns::phonetic_text(text, runs)` | `PhoneticInfo::apply(text)` (the kind applied too) |
| variables `wb`, `outline` | `book` |

A formula evaluated through `Calc::evaluate*` gets `NOW()` from `Calc::fixed_now`, calls the
`Calc`'s user-defined functions and starts RAND from the state of the `Calc`'s generator (the
free functions used the system clock, no user-defined functions and one fixed seed).

## Building and testing

The crates are members of this repository's workspace. `cargo test` tests umya-spreadsheet
only; the crates' own tests (and those of `spreadsheet-calc`) run with

    cargo test --workspace --exclude umya-spreadsheet

The engine recurses deeply and measures its stack use, so the `Cargo.toml` of this repository,
of xljs and of RAS optimize these crates in debug builds too;
without that some of their tests overflow the stack.

xljs and RAS take the crates from this repository (`cool0707/spreadsheet-core`) by git (the
`main` branch, as umya-spreadsheet), and build against a branch of the same name as theirs when there is one
(`README.md`, 6.3).
