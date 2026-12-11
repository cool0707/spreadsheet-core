//! What Office writes in drawings beyond the model, found in workbooks Excel
//! saved: attributes of its extensions (on a color: `mc:Ignorable="a14"
//! a14:legacySpreadsheetColorIndex="10"`, with the namespaces declared on
//! that element), and the HD photo a picture with artistic effects refers
//! to (`a14:imgLayer r:embed`). Written again, the drawing declares the
//! namespaces it uses and has the parts it refers to.

use std::io::{
    Cursor,
    Read,
    Write,
};

use quick_xml::{
    NsReader,
    events::Event,
    name::ResolveResult,
};
use umya_spreadsheet::{
    reader,
    writer,
};

/// The parts of a file.
fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            (file.name().to_string(), data)
        })
        .collect()
}

fn zip(parts: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        output
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        output.write_all(&data).unwrap();
    }
    output.finish().unwrap().into_inner()
}

/// The file with its text parts passed through `edit`, and `added`.
fn changed(
    bytes: &[u8],
    edit: impl Fn(&str, String) -> String,
    added: Vec<(String, Vec<u8>)>,
) -> Vec<u8> {
    let mut list: Vec<(String, Vec<u8>)> = parts(bytes)
        .into_iter()
        .map(|(name, data)| match String::from_utf8(data) {
            Ok(xml) => {
                let xml = edit(&name, xml);
                (name, xml.into_bytes())
            }
            Err(e) => (name, e.into_bytes()),
        })
        .collect();
    list.extend(added);
    zip(list)
}

fn written_again(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let book = reader::xlsx::read_reader(Cursor::new(bytes), true).unwrap();
    let mut out = Cursor::new(Vec::new());
    writer::xlsx::write_writer(&book, &mut out).unwrap();
    parts(&out.into_inner())
}

/// The prefixes `xml` uses that it does not declare.
fn unbound(xml: &[u8]) -> Vec<String> {
    let mut reader = NsReader::from_reader(xml);
    let mut out = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_resolved_event_into(&mut buf) {
            Ok((ns, Event::Start(e) | Event::Empty(e))) => {
                if let ResolveResult::Unknown(p) = ns {
                    out.push(String::from_utf8_lossy(&p).into_owned());
                }
                for a in e.attributes().flatten() {
                    if let (ResolveResult::Unknown(p), _) =
                        reader.resolver().resolve_attribute(a.key)
                    {
                        out.push(String::from_utf8_lossy(&p).into_owned());
                    }
                }
            }
            Ok((_, Event::Eof)) => break,
            Err(e) => panic!("{e}"),
            _ => {}
        }
        buf.clear();
    }
    out
}

#[test]
fn attributes_of_office_extensions_declare_their_namespaces() {
    let bytes = std::fs::read("tests/test_files/drawing_shapes.xlsx").unwrap();
    let color = "<a:srgbClr val=\"FF0000\" \
                 xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" \
                 mc:Ignorable=\"a14\" \
                 xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" \
                 a14:legacySpreadsheetColorIndex=\"10\"/>";
    let bytes = changed(
        &bytes,
        |name, xml| {
            if name == "xl/drawings/drawing1.xml" {
                assert!(xml.contains("<a:srgbClr val=\"FF0000\"/>"));
                xml.replacen("<a:srgbClr val=\"FF0000\"/>", color, 1)
            } else {
                xml
            }
        },
        Vec::new(),
    );
    let written = written_again(&bytes);
    let (_, drawing) = written
        .iter()
        .find(|(n, d)| {
            n.starts_with("xl/drawings/drawing")
                && String::from_utf8_lossy(d).contains("legacySpreadsheetColorIndex")
        })
        .expect("the color's attributes kept");
    assert_eq!(unbound(drawing), Vec::<String>::new());
}

#[test]
fn the_hd_photo_of_a_picture_is_kept() {
    let bytes = std::fs::read("tests/test_files/drawing_picture.xlsx").unwrap();
    let layer = "<a:extLst><a:ext uri=\"{BEBA8EAE-BF5A-486C-A8C5-ECC9F3942E4B}\"><a14:imgProps \
                 xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\"><a14:imgLayer \
                 r:embed=\"rId3\"><a14:imgEffect><a14:brightnessContrast \
                 bright=\"20000\"/></a14:imgEffect></a14:imgLayer></a14:imgProps></a:ext></a:extLst>";
    let photo: &[u8] = b"II\xbc\x01 an HD photo";
    let bytes = changed(
        &bytes,
        |name, xml| {
            match name {
            "xl/drawings/drawing1.xml" => xml.replace(
                "cstate=\"print\" r:embed=\"rId2\"/>",
                &format!("cstate=\"print\" r:embed=\"rId2\">{layer}</a:blip>"),
            ),
            "xl/drawings/_rels/drawing1.xml.rels" => xml.replace(
                "</Relationships>",
                "<Relationship Id=\"rId3\" \
                 Type=\"http://schemas.microsoft.com/office/2007/relationships/hdphoto\" \
                 Target=\"/xl/media/hdphoto1.wdp\"/></Relationships>",
            ),
            "[Content_Types].xml" => xml.replace(
                "<Default ",
                "<Default Extension=\"wdp\" ContentType=\"image/vnd.ms-photo\"/><Default ",
            ),
            _ => xml,
        }
        },
        vec![("xl/media/hdphoto1.wdp".to_string(), photo.to_vec())],
    );
    let written = written_again(&bytes);
    let text = |name: &str| {
        written
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, d)| String::from_utf8_lossy(d).into_owned())
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let drawing = text("xl/drawings/drawing1.xml");
    let at = drawing
        .find("<a14:imgLayer r:embed=\"")
        .expect("the layer kept")
        + 23;
    let id = &drawing[at..][..drawing[at..].find('"').unwrap()];
    let rels = text("xl/drawings/_rels/drawing1.xml.rels");
    let rel = rels
        .split("<Relationship ")
        .find(|r| r.contains(&format!("Id=\"{id}\"")))
        .unwrap_or_else(|| panic!("no relationship {id}: {rels}"));
    assert!(rel.contains("/hdphoto\""), "{rel}");
    let target = rel.split("Target=\"").nth(1).unwrap();
    let target = &target[..target.find('"').unwrap()];
    let path = target.strip_prefix('/').map_or_else(
        || format!("xl/drawings/{target}").replace("drawings/../", ""),
        str::to_string,
    );
    let part = written.iter().find(|(n, _)| *n == path);
    assert_eq!(part.map(|(_, d)| d.as_slice()), Some(photo), "{path}");
    assert!(text("[Content_Types].xml").contains("image/vnd.ms-photo"));
}
