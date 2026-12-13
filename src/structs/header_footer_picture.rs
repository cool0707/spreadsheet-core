//! The pictures of a sheet's headers and footers (`&G` in a section's text
//! shows one). Excel keeps them as the shapes of a VML drawing of the
//! sheet's own (`legacyDrawingHF`), each named after its section (`LH`,
//! `CFFIRST`) with its image as a part of its own; the model keeps that
//! drawing as it was read, and reads and puts the pictures here.

use std::fmt::Write as _;

use super::Worksheet;
use crate::structs::kept_parts::KeptPart;

/// The relationships' types.
const VML_DRAWING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
const IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const VML_TYPE: &str = "application/vnd.openxmlformats-officedocument.vmlDrawing";
/// The element of the sheet that refers to the drawing.
const ELEMENT: &str = "legacyDrawingHF";
/// The id the drawing is kept under (written under it when free).
const KEPT_ID: &str = "rIdHF";

/// The picture shape type, as Excel writes it.
const PICTURE_SHAPETYPE: &str = "<v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\"\n  o:preferrelative=\"t\" path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\">\n  <v:stroke joinstyle=\"miter\"/>\n  <v:formulas>\n   <v:f eqn=\"if lineDrawn pixelLineWidth 0\"/>\n   <v:f eqn=\"sum @0 1 0\"/>\n   <v:f eqn=\"sum 0 0 @1\"/>\n   <v:f eqn=\"prod @2 1 2\"/>\n   <v:f eqn=\"prod @3 21600 pixelWidth\"/>\n   <v:f eqn=\"prod @3 21600 pixelHeight\"/>\n   <v:f eqn=\"sum @0 0 1\"/>\n   <v:f eqn=\"prod @6 1 2\"/>\n   <v:f eqn=\"prod @7 21600 pixelWidth\"/>\n   <v:f eqn=\"sum @8 21600 0\"/>\n   <v:f eqn=\"prod @7 21600 pixelHeight\"/>\n   <v:f eqn=\"sum @10 21600 0\"/>\n  </v:formulas>\n  <v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/>\n  <o:lock v:ext=\"edit\" aspectratio=\"t\"/>\n </v:shapetype>";

/// A picture of a header or a footer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderFooterPicture {
    /// The section, as the drawing names its shape: `L`, `C` or `R`, `H` or
    /// `F`, and `FIRST` or `EVEN` for the first and the even pages (`LH`,
    /// `CFFIRST`).
    pub at:     String,
    /// What Excel shows as its file's name (`Graphic.Filename` of a workbook
    /// read: the name without the folder and the extension).
    pub title:  String,
    /// Points.
    pub width:  f64,
    pub height: f64,
    /// The image (PNG, JPEG, GIF, BMP...).
    pub data:   Vec<u8>,
}

/// A length of a VML style (`60pt`, `80px`, `1in`) in points.
fn points(text: &str) -> Option<f64> {
    let t = text.trim();
    let (n, k) = [("pt", 1.0), ("px", 0.75), ("in", 72.0), ("cm", 72.0 / 2.54), ("mm", 72.0 / 25.4)]
        .into_iter()
        .find_map(|(unit, k)| t.strip_suffix(unit).map(|n| (n, k)))
        .unwrap_or((t, 0.75));
    n.trim().parse::<f64>().ok().map(|v| v * k)
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

impl Worksheet {
    /// The drawing of the pictures (the id it is kept under, the part).
    fn header_footer_drawing(&self) -> Option<(&str, &KeptPart)> {
        let tree = self.kept_content().trees(ELEMENT).next()?;
        let e = tree.document_element()?;
        let id = tree
            .attributes(e)
            .find(|(n, _)| tree.local(*n) == "id")
            .map(|(_, v)| v)?;
        self.kept_content()
            .parts()
            .find(|(read, rel_type, _)| *read == id && rel_type.ends_with("/vmlDrawing"))
            .map(|(read, _, part)| (read, part))
    }

    /// The pictures of the headers and footers, in the order of the drawing
    /// (those whose image the file does not have are left out).
    #[must_use]
    pub fn header_footer_pictures(&self) -> Vec<HeaderFooterPicture> {
        let Some((_, part)) = self.header_footer_drawing() else {
            return Vec::new();
        };
        let options = crate::tree::ReadOptions { lenient_br: true, ..Default::default() };
        let Ok(tree) = crate::tree::Tree::parse_with(&part.data(), options) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for shape in tree.descendants(tree.root()).filter(|&n| tree.local_name(n) == Some("shape")) {
            let style = tree.attribute(shape, "style").unwrap_or_default();
            let size = |key: &str| {
                style.split(';').find_map(|kv| {
                    let (k, v) = kv.split_once(':')?;
                    (k.trim() == key).then(|| points(v)).flatten()
                })
            };
            let image = tree.child_elements(shape).find(|&c| tree.local_name(c) == Some("imagedata"));
            let attr = |local: &str| {
                image.and_then(|i| tree.attributes(i).find(|(n, _)| tree.local(*n) == local).map(|(_, v)| v.to_string()))
            };
            let data = attr("relid")
                .or_else(|| attr("id"))
                .and_then(|id| part.related_by_id(&id))
                .map(|p| p.data().into_owned())
                .unwrap_or_default();
            if data.is_empty() {
                continue;
            }
            out.push(HeaderFooterPicture {
                at: tree.attribute(shape, "id").unwrap_or_default().to_string(),
                title: attr("title").unwrap_or_default(),
                width: size("width").unwrap_or(0.0),
                height: size("height").unwrap_or(0.0),
                data,
            });
        }
        out
    }

    /// Puts the pictures of the headers and footers in place of those the
    /// sheet has (none: the drawing goes). The texts of the sections show
    /// them with `&G` ([`HeaderFooter`](super::HeaderFooter)); they are not
    /// changed here.
    pub fn set_header_footer_pictures(&mut self, pictures: &[HeaderFooterPicture]) {
        // The block of 1024 the shapes are numbered in: the drawing's own,
        // or one the sheet's other drawing does not use.
        let old_block = self.header_footer_drawing().and_then(|(_, part)| {
            let text = part.text();
            let at = text.find("data=\"")? + 6;
            text[at..].split(['"', ',']).next()?.trim().parse::<u32>().ok()
        });
        if let Some(id) = self.header_footer_drawing().map(|(id, _)| id.to_string()) {
            self.kept_content_mut().remove(&id);
        }
        self.kept_content_mut().remove_trees(ELEMENT);
        if pictures.is_empty() {
            return;
        }
        let block = old_block.unwrap_or_else(|| {
            crate::writer::xlsx::vml_drawing::shape_ids(self)
                .blocks
                .into_iter()
                .max()
                .unwrap_or(0)
                + 1
        });
        let mut vml = format!(
            "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\"\n xmlns:o=\"urn:schemas-microsoft-com:office:office\"\n xmlns:x=\"urn:schemas-microsoft-com:office:excel\">\n <o:shapelayout v:ext=\"edit\">\n  <o:idmap v:ext=\"edit\" data=\"{block}\"/>\n </o:shapelayout>{PICTURE_SHAPETYPE}"
        );
        let mut images = Vec::new();
        for (i, p) in pictures.iter().enumerate() {
            let (ext, mime) = crate::structs::drawing::spreadsheet::picture_info(&p.data)
                .map_or(("png", "image/png"), |(ext, mime, _)| (ext, mime));
            let n = i + 1;
            let _ = write!(
                vml,
                "<v:shape id=\"{}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t75\"\n  style='position:absolute;margin-left:0;margin-top:0;width:{}pt;height:{}pt;\n  z-index:{n}'>\n  <v:imagedata o:relid=\"rId{n}\" o:title=\"{}\"/>\n  <o:lock v:ext=\"edit\" rotation=\"t\"/>\n </v:shape>",
                quick_xml::escape::escape(p.at.as_str()),
                block as usize * 1024 + n,
                round(p.width),
                round(p.height),
                quick_xml::escape::escape(p.title.as_str()),
            );
            images.push((format!("image{n}.{ext}"), mime, p.data.clone()));
        }
        vml.push_str("</xml>");
        let mut part = KeptPart::new("xl/drawings/vmlDrawing1.vml", VML_TYPE, vml.into_bytes());
        for (name, mime, data) in images {
            part = part.with_related(
                IMAGE,
                &format!("../media/{name}"),
                KeptPart::binary(&format!("xl/media/{name}"), mime, data),
            );
        }
        self.kept_content_mut().push(KEPT_ID, VML_DRAWING, part);
        self.kept_content_mut().add_xml(
            ELEMENT,
            &format!("<{ELEMENT} xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{KEPT_ID}\"/>"),
        );
    }
}
