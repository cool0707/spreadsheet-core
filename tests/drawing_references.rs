//! The references of the drawings written (the ids of relationships in
//! their attributes) are to relationships of their kinds: an object whose
//! parts the file does not have is left out rather than written with ids
//! that name other relationships.

use std::io::{
    Cursor,
    Read,
};

use umya_spreadsheet::{
    reader,
    writer,
};

/// The parts of a file, by name.
fn parts(file: &[u8]) -> Vec<(String, String)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).unwrap();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        out.push((
            f.name().to_string(),
            String::from_utf8_lossy(&bytes).into_owned(),
        ));
    }
    out
}

/// The value of each attribute `name="…"` of `xml`.
fn values<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let key = format!(" {name}=\"");
    xml.split(key.as_str())
        .skip(1)
        .filter_map(|p| p.split('"').next())
        .collect()
}

#[test]
fn the_references_of_the_drawings_written_are_to_their_kinds() {
    // (The attribute, and the end of the type of its relationship.)
    let kinds = [
        ("r:dm", "/diagramData"),
        ("r:lo", "/diagramLayout"),
        ("r:qs", "/diagramQuickStyle"),
        ("r:cs", "/diagramColors"),
        ("r:embed", "/image"),
    ];
    for name in [
        "activex_controls.xlsm",
        "excel_features.xlsx",
        "aaa.xlsx",
        "charts_one_cell_anchor.xlsx",
    ] {
        let file = std::fs::read(format!("./tests/test_files/{name}")).unwrap();
        let book = reader::xlsx::read_reader(Cursor::new(file), true).unwrap();
        let mut out = Vec::new();
        writer::xlsx::write_writer(&book, &mut out).unwrap();
        let all = parts(&out);
        for (part, xml) in &all {
            let Some(file) = part
                .strip_prefix("xl/drawings/")
                .filter(|f| f.ends_with(".xml") && !f.contains('/'))
            else {
                continue;
            };
            let rels_name = format!("xl/drawings/_rels/{file}.rels");
            let rels = all
                .iter()
                .find(|(n, _)| *n == rels_name)
                .map_or("", |(_, x)| x.as_str());
            let type_of = |id: &str| {
                rels.split("<Relationship ")
                    .skip(1)
                    .find(|r| values(&format!(" {r}"), "Id").first() == Some(&id))
                    .and_then(|r| {
                        values(&format!(" {r}"), "Type")
                            .first()
                            .map(|t| t.to_string())
                    })
            };
            for (attr, kind) in kinds {
                for id in values(xml, attr) {
                    let t = type_of(id);
                    assert!(
                        t.as_deref().is_some_and(|t| t.ends_with(kind)),
                        "{name} {part}: {attr}={id} is {t:?}"
                    );
                }
            }
            for piece in xml.split("<c:chart ").skip(1) {
                let tag = piece.split('>').next().unwrap_or("");
                for id in values(&format!(" {tag}"), "r:id") {
                    let t = type_of(id);
                    assert!(
                        t.as_deref().is_some_and(|t| t.ends_with("/chart")),
                        "{name} {part}: chart {id} is {t:?}"
                    );
                }
            }
        }
    }
}
