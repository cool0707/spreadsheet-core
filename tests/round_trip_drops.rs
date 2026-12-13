//! What reading the test workbooks and writing them again drops: for each
//! part, the elements (by their path of local names) and attributes
//! (`path@name`) the workbook written has fewer of than the workbook read.
//! Counting them is blind to the order of elements, the numbers of styles
//! and shared strings and the ids of relationships, and to
//! `mc:AlternateContent` written around an element or not; what does not
//! matter is left out (`README.md` 4.1). What is still dropped is listed in
//! `tests/round_trip_drops.txt`: a drop not in it fails the test, and so
//! does one of it no longer dropped (the list only gets shorter). With
//! `UPDATE_ROUND_TRIP_DROPS=1` the test writes the list as it finds it.
//!
//! This is what RAS waits on before it writes the workbooks it edits with
//! this crate instead of writing the cells changed back into the XML read
//! (its ROADMAP's 75).

use std::{
    collections::BTreeMap,
    io::{
        Cursor,
        Read,
    },
};

use umya_spreadsheet::{
    reader,
    tree::{
        ReadOptions,
        Tree,
    },
    writer,
};

/// The parts not compared: made again by Excel (`calcChain.xml`), of the
/// package (`[Content_Types].xml`, relationships: their ids and order
/// change, what they point to is compared through the parts), the shared
/// strings (inline strings become shared ones; the texts are the cells'),
/// thumbnails, and the application's properties (titles of parts counted
/// again).
fn skipped(part: &str) -> bool {
    part.ends_with(".rels")
        || part == "[content_types].xml"
        || part.ends_with("calcchain.xml")
        || part.ends_with("sharedstrings.xml")
        || part.contains("thumbnail")
        || part == "docprops/app.xml"
}

/// What a drop of does not matter (`README.md` 4.1): ids of co-authoring
/// (`uid`, `creationId`, `revisionPtr`), the absolute path of the workbook
/// (`x15ac:absPath`), what is made again from the cells (`spans`, the
/// style number of a cell with the default style, `t` of numbers, inline
/// strings, counts), `mc:Ignorable`, the shape number of a note, empty
/// `dxfs`, and the time spent editing.
fn harmless(key: &str) -> bool {
    const ATTRS: [&str; 12] = [
        "@uid",
        "@creationId",
        "@spans",
        "@count",
        "@Ignorable",
        "@uidLastSave",
        "@revIDLastSave",
        "@documentId",
        "@coauthVersionMax",
        "@coauthVersionLast",
        "@activeCellId",
        "@knownFonts",
    ];
    ATTRS.iter().any(|a| key.ends_with(a))
        || key.contains("/revisionPtr")
        || key.contains("/absPath")
        || key.contains("/sheetData/row/c/is")
        || key.ends_with("/sheetData/row/c@s")
        || key.ends_with("/sheetData/row/c@t")
        || key.ends_with("/cols/col@style")
        || key.ends_with("/cellStyleXfs/xf@xfId")
        // (Not of the schema, which has `builtinId`: LibreOffice's bug
        // files.)
        || key.ends_with("/cellStyle@builtInId")
        || key == "part docprops/custom.xml"
        || key.ends_with("/comment@shapeId")
        || key.ends_with("/styleSheet/dxfs")
        || key.ends_with("/TotalTime")
}

/// The elements that, empty, are as if they were not there.
const EMPTY_AS_NONE: [&str; 19] = [
    "evenHeader",
    "evenFooter",
    "firstHeader",
    "firstFooter",
    "oddHeader",
    "oddFooter",
    "headerFooter",
    "definedNames",
    "numFmts",
    "sheetPr",
    "pageSetUpPr",
    "dxfs",
    "tableStyles",
    "colors",
    "extLst",
    "cols",
    "cellStyles",
    "sheetFormatPr",
    "Properties",
];

/// Whether an element is as if it were not there: one of
/// `EMPTY_AS_NONE` with no attributes but `count`, no text, and only
/// children such as it (`<sheetPr><pageSetUpPr/></sheetPr>`).
fn empty_as_none(tree: &Tree, node: umya_spreadsheet::tree::Node) -> bool {
    let local = tree.local_name(node).unwrap_or_default();
    EMPTY_AS_NONE.contains(&local)
        && tree.attributes(node).all(|(a, _)| tree.local(a) == "count")
        && tree
            .child_elements(node)
            .all(|child| empty_as_none(tree, child))
        && tree.text(node).trim().is_empty()
}

/// Whether an attribute has the value it has when it is not written (the
/// switches off, `val` of a font's bold or italic on).
fn default_value(element: &str, attr: &str, value: &str) -> bool {
    const OFF: [&str; 14] = [
        "firstSheet",
        "quotePrefix",
        "pivotButton",
        "date1904",
        "zeroHeight",
        "hidden",
        "collapsed",
        "customHeight",
        "customFormat",
        "customWidth",
        "outlineLevel",
        "tabSelected",
        "aca",
        "filterPrivacy",
    ];
    (OFF.contains(&attr) && matches!(value, "0" | "false"))
        // (`<border left="">`: not of the schema, and empty.)
        || (element == "border" && value.is_empty())
        || (matches!(
            element,
            "b" | "i" | "strike" | "outline" | "shadow" | "condense" | "extend"
        ) && attr == "val"
            && matches!(value, "1" | "true"))
        || (element == "u" && attr == "val" && value == "single")
}

/// A part's name with its numbers as `N` (`sheet3.xml` → `sheetN.xml`):
/// parts are numbered again when written (`xl/theme/theme.xml` as
/// `theme1.xml`).
fn general(name: &str) -> String {
    let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
    // (A sheet out of `xl/worksheets/` is written there.)
    if folder == "xl" && file.starts_with("sheet") {
        return general(&format!("xl/worksheets/{file}"));
    }
    if folder.starts_with("xl/") && !file.chars().any(|c| c.is_ascii_digit()) {
        if let Some((stem, ext)) = file.split_once('.') {
            return format!("{folder}/{stem}N.{ext}");
        }
    }
    let mut out = String::new();
    let mut digits = false;
    for c in name.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('N');
            }
            digits = true;
        } else {
            out.push(c);
            digits = false;
        }
    }
    out
}

/// How many of each element path and attribute the parts of `file` have.
fn counts(file: &[u8]) -> BTreeMap<String, usize> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = BTreeMap::new();
    // The theme the workbook uses (some have another no relationship points
    // to).
    let mut rels = String::new();
    if let Ok(mut f) = archive.by_name("xl/_rels/workbook.xml.rels") {
        f.read_to_string(&mut rels).unwrap();
    }
    let theme = rels
        .split("Target=\"")
        .skip(1)
        .filter_map(|t| t.split('"').next())
        .find(|t| t.contains("theme/"))
        .map(|t| format!("xl/{}", t.trim_start_matches("/xl/")));
    let mut empty_drawings = 0;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        // (Some write the names of parts with `\\` and in other cases.)
        let name = f.name().replace('\\', "/").to_lowercase();
        if skipped(&name) || f.is_dir() {
            continue;
        }
        if name.starts_with("xl/theme/") && theme.as_ref().is_some_and(|t| t.to_lowercase() != name)
        {
            continue;
        }
        let part = general(&name);
        if !(name.ends_with(".xml") || name.ends_with(".vml")) {
            *out.entry(format!("part {part}")).or_insert(0) += 1;
            continue;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        let options = ReadOptions {
            lenient_br: name.ends_with(".vml"),
            ..Default::default()
        };
        let Ok(tree) = Tree::parse_with(&data, options) else {
            *out.entry(format!("part {part}")).or_insert(0) += 1;
            continue;
        };
        let Some(root) = tree.document_element() else {
            *out.entry(format!("part {part}")).or_insert(0) += 1;
            continue;
        };
        // (An empty drawing or list of persons is as none; the sheet's
        // `drawing` that points to an empty drawing too.)
        let root_name = tree.local_name(root).unwrap_or_default();
        if matches!(root_name, "wsDr" | "personList") && tree.child_elements(root).next().is_none()
        {
            if root_name == "wsDr" {
                empty_drawings += 1;
            }
            continue;
        }
        *out.entry(format!("part {part}")).or_insert(0) += 1;
        let mut stack = vec![(root, part.clone())];
        let mut shapetypes = std::collections::HashSet::new();
        while let Some((node, above)) = stack.pop() {
            let local = tree.local_name(node).unwrap_or_default();
            // (A VML shape type written again with the same id is the same:
            // LibreOffice writes one for each note.)
            if local == "shapetype" {
                let id = tree
                    .attributes(node)
                    .find(|(a, _)| tree.local(*a) == "id")
                    .map(|(_, v)| v.to_string());
                if id.is_some_and(|id| !shapetypes.insert(id)) {
                    continue;
                }
            }
            // (`mc:AlternateContent` and its `Choice` are not in the path:
            // written around an element or not, it is the same element.)
            let path = if matches!(local, "AlternateContent" | "Choice") {
                above
            } else {
                let path = format!("{above}/{local}");
                // (An empty list or group of settings is as none; `<b/>` is
                // not.)
                let empty = empty_as_none(&tree, node);
                // (A `col` counts once for each column it covers: equal
                // columns next to each other are written as one.)
                let weight = if local == "col" {
                    let number = |name: &str| {
                        tree.attributes(node)
                            .find(|(a, _)| tree.local(*a) == name)
                            .and_then(|(_, v)| v.parse::<usize>().ok())
                    };
                    match (number("min"), number("max")) {
                        (Some(min), Some(max)) if max >= min => (max - min + 1).min(16384),
                        _ => 1,
                    }
                } else {
                    1
                };
                if !empty {
                    *out.entry(path.clone()).or_insert(0) += weight;
                }
                for (attr, value) in tree.attributes(node) {
                    let attr = tree.local(attr);
                    if default_value(local, attr, value) {
                        continue;
                    }
                    // (`xml:space="preserve"` only matters for a text that
                    // starts or ends with white space.)
                    if attr == "space" {
                        let text = tree.text(node);
                        if text.trim() == text {
                            continue;
                        }
                    }
                    *out.entry(format!("{path}@{attr}")).or_insert(0) += weight;
                }
                path
            };
            for child in tree.child_elements(node) {
                stack.push((child, path.clone()));
            }
        }
    }
    for key in [
        "xl/worksheets/sheetN.xml/worksheet/drawing",
        "xl/worksheets/sheetN.xml/worksheet/drawing@id",
    ] {
        if let Some(n) = out.get_mut(key) {
            *n = n.saturating_sub(empty_drawings);
        }
    }
    out
}

/// What writing `file` again drops: `path before->after`, sorted.
fn drops(file: &[u8]) -> Result<Vec<String>, String> {
    let book = reader::xlsx::read_reader(Cursor::new(file)).map_err(|e| e.to_string())?;
    let mut written = Vec::new();
    writer::xlsx::write_writer(&book, Cursor::new(&mut written)).map_err(|e| e.to_string())?;
    let before = counts(file);
    let after = counts(&written);
    Ok(before
        .iter()
        .filter(|(key, n)| after.get(*key).copied().unwrap_or(0) < **n && !harmless(key))
        .map(|(key, n)| format!("{key} {n}->{}", after.get(key).copied().unwrap_or(0)))
        .collect())
}

#[test]
fn the_test_workbooks_written_again_drop_only_what_is_listed() {
    let mut files: Vec<_> = std::fs::read_dir("tests/test_files")
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "xlsx" || x == "xlsm"))
        .collect();
    files.sort();
    // (`ROUND_TRIP_ONLY=name` prints what one workbook drops.)
    if let Some(only) = std::env::var_os("ROUND_TRIP_ONLY") {
        let path = files.iter().find(|p| p.file_name() == Some(&only)).unwrap();
        for drop in drops(&std::fs::read(path).unwrap()).unwrap() {
            println!("{drop}");
        }
        return;
    }
    let mut found = Vec::new();
    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let file = std::fs::read(path).unwrap();
        match drops(&file) {
            Ok(list) => found.extend(list.into_iter().map(|d| format!("{name}: {d}"))),
            Err(e) => found.push(format!("{name}: not read or written ({e})")),
        }
    }
    let listed_file = "tests/round_trip_drops.txt";
    if std::env::var_os("UPDATE_ROUND_TRIP_DROPS").is_some() {
        std::fs::write(listed_file, found.join("\n") + "\n").unwrap();
        return;
    }
    let listed = std::fs::read_to_string(listed_file).unwrap_or_default();
    let listed: Vec<&str> = listed.lines().filter(|l| !l.is_empty()).collect();
    let new: Vec<&String> = found
        .iter()
        .filter(|d| !listed.contains(&d.as_str()))
        .collect();
    let gone: Vec<&&str> = listed
        .iter()
        .filter(|l| !found.iter().any(|d| d == **l))
        .collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "dropped now (not in {listed_file}):\n{}\n\nno longer dropped as listed (take them out of \
         it, or write it again with UPDATE_ROUND_TRIP_DROPS=1):\n{}",
        new.iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        gone.iter().map(|s| **s).collect::<Vec<_>>().join("\n"),
    );
}

/// A workbook whose `workbook.xml` names its elements with a prefix
/// (`<x:workbook>`, as the Open XML SDK writes it) keeps its sheets.
#[test]
fn a_workbook_named_with_a_prefix_keeps_its_sheets() {
    for (file, name) in [
        ("tests/test_files/59021.xlsx", "ERIS Rates & Codes"),
        ("tests/test_files/tdf121887.xlsx", "АВР"),
    ] {
        let book = reader::xlsx::read(file).unwrap();
        assert_eq!(book.sheet_count(), 1, "{file}");
        assert_eq!(book.sheet(0).unwrap().name(), name, "{file}");
        let mut written = Vec::new();
        writer::xlsx::write_writer(&book, Cursor::new(&mut written)).unwrap();
        let again = reader::xlsx::read_reader(Cursor::new(&written)).unwrap();
        assert_eq!(again.sheet(0).unwrap().name(), name, "{file}");
    }
    // (The cells of the first: those of the other are listed,
    // round_trip_drops.txt.)
    let book = reader::xlsx::read("tests/test_files/59021.xlsx").unwrap();
    assert_eq!(book.sheet(0).unwrap().value("A1"), "Destination");
}

/// A sheet declared in ISO-8859-1 and styles written with end tags
/// (`<sz val="8"></sz>`), as a tool wrote LibreOffice's tdf76115.
#[test]
fn a_sheet_in_latin_1_and_styles_with_end_tags_are_read() {
    let book = reader::xlsx::read("tests/test_files/tdf76115.xlsx").unwrap();
    let sheet = book.sheet(0).unwrap();
    assert_eq!(sheet.value("A1"), "Filial");
    assert_eq!(sheet.value("B1"), "S\u{e9}rie");
    let font = sheet.style("A2").font().unwrap();
    assert_eq!(font.name(), "Segoe UI");
    assert_eq!(font.size(), 8.0);
}
