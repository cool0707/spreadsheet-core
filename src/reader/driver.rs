use std::{
    io,
    path::{
        Component,
        Path,
        PathBuf,
    },
    string::FromUtf8Error,
};

use quick_xml::events::attributes::Attribute;

#[macro_export]
macro_rules! xml_read_loop {
    ($reader:ident $(,$pat:pat => $result:expr)+ $(,)?) => {
        let mut buf = Vec::new();
        loop {
            let ev = match $reader.read_event_into(&mut buf) {
                Ok(v) => v,
                Err(e) => panic!("Error at position {}: {e:?}", $reader.buffer_position()),
            };

            match ev {
                $($pat => $result,)+
                _ => (),
            }

            buf.clear();
        }
    };
}

pub(crate) use crate::xml_read_loop;

#[macro_export]
macro_rules! set_string_from_xml {
    ($self:ident, $e:ident, $attr:ident, $xml_attr:expr) => {{
        if let Some(v) = get_attribute($e, $xml_attr.as_bytes()) {
            $self.$attr.set_value_string(v);
        }
    }};
}

pub(crate) use crate::set_string_from_xml;

pub(crate) fn normalize_path(path: &str) -> PathBuf {
    let path = Path::new(path);
    let mut components = path.components().peekable();
    let mut ret = if let Some(c @ Component::Prefix(..)) = components.peek().copied() {
        components.next();
        PathBuf::from(c.as_os_str())
    } else {
        PathBuf::new()
    };

    for component in components {
        match component {
            Component::Prefix(..) => unreachable!(),
            Component::RootDir => {
                ret.push(component.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                ret.pop();
            }
            Component::Normal(c) => {
                ret.push(c);
            }
        }
    }
    ret
}

#[inline]
pub(crate) fn join_paths(base_path: &str, target: &str) -> String {
    match target.split_once('/') {
        Some(("", target)) => normalize_path_to_str(target),
        _ => normalize_path_to_str(&format!("{base_path}/{target}")),
    }
}

#[inline]
pub(crate) fn normalize_path_to_str(path: &str) -> String {
    let ret = normalize_path(path);
    ret.to_str().unwrap_or("").replace('\\', "/")
}

/// Look up an XML attribute by key, falling back to a match on just the
/// local name (after the colon) when the exact prefixed key is not found.
///
/// This handles XLSX files that use non-standard namespace prefixes
/// (e.g. `d3p1:id` instead of `r:id`).
#[inline]
pub(crate) fn get_attribute(e: &quick_xml::events::BytesStart<'_>, key: &[u8]) -> Option<String> {
    // 1. Exact match (fast path)
    let result = e
        .attributes()
        .with_checks(false)
        .find_map(|attr| match attr {
            Ok(ref attr) if attr.key.into_inner() == key => {
                Some(get_attribute_value(attr).unwrap())
            }
            _ => None,
        });
    if result.is_some() {
        return result;
    }

    // 2. For namespaced keys like "r:id", fall back to matching the local name
    //    ("id") against any attribute whose local name matches. Returns early
    //    if ':' is not found.
    let local_name = {
        let pos = key.iter().position(|&b| b == b':')?;
        &key[pos + 1..]
    };

    e.attributes()
        .with_checks(false)
        .find_map(|attr| match attr {
            Ok(ref attr) => {
                let attr_key = attr.key.into_inner();
                let attr_local = match attr_key.iter().position(|&b| b == b':') {
                    Some(pos) => &attr_key[pos + 1..],
                    None => attr_key,
                };
                if attr_local == local_name {
                    Some(get_attribute_value(attr).unwrap())
                } else {
                    None
                }
            }
            _ => None,
        })
}

#[inline]
/// The value of an attribute as the model has it: with its character
/// references replaced (`&amp;` -> `&`, `&#xA;` -> a line feed). The writer
/// escapes it again.
pub(crate) fn get_attribute_value(attr: &Attribute) -> Result<String, FromUtf8Error> {
    let raw = String::from_utf8(attr.value.to_vec())?;
    if !raw.contains('&') {
        return Ok(raw);
    }
    Ok(match quick_xml::escape::unescape(&raw) {
        Ok(v) => v.into_owned(),
        // (A bare `&`, which some tools write: as it is.)
        Err(_) => raw,
    })
}

/// The element `e` begins (with all it holds) as XML text, for a part of a
/// file the model does not read but has to write back as it was. Reads up to
/// its end tag; `empty`: `e` was `<x/>`.
pub(crate) fn read_raw_element<R: io::BufRead>(
    reader: &mut quick_xml::Reader<R>,
    e: &quick_xml::events::BytesStart<'_>,
    empty: bool,
) -> String {
    use quick_xml::events::Event;
    let mut writer = quick_xml::Writer::new(Vec::new());
    if empty {
        writer.write_event(Event::Empty(e.borrow())).unwrap();
        return String::from_utf8(writer.into_inner()).unwrap();
    }
    writer.write_event(Event::Start(e.borrow())).unwrap();
    let mut depth = 1;
    let mut buf = Vec::new();
    loop {
        let ev = reader.read_event_into(&mut buf).unwrap();
        match &ev {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            Event::Eof => panic!("Error: Could not find the end of {:?}", e.name()),
            _ => {}
        }
        writer.write_event(ev).unwrap();
        if depth == 0 {
            break;
        }
        buf.clear();
    }
    String::from_utf8(writer.into_inner()).unwrap()
}

/// The value of an attribute with its character references replaced (`&amp;`
/// -> `&`), as the writer escapes it again.
pub(crate) fn unescaped_attribute_value(attr: &Attribute) -> String {
    get_attribute_value(attr).unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned())
}

/// A part declared in another encoding than UTF-8
/// (`<?xml version="1.0" encoding="ISO-8859-1"?>`, as some tools write
/// it), as UTF-8 with its declaration saying so; other parts as they are.
pub(crate) fn xml_as_utf8(data: Vec<u8>) -> Vec<u8> {
    let head = &data[..data.len().min(200)];
    if !head.starts_with(b"<?xml") {
        return data;
    }
    let Some(end) = head.windows(2).position(|w| w == b"?>") else {
        return data;
    };
    let declaration = String::from_utf8_lossy(&head[..end]).into_owned();
    let Some(at) = declaration.find("encoding") else {
        return data;
    };
    let rest = &declaration[at + "encoding".len()..];
    let rest = rest
        .trim_start()
        .strip_prefix('=')
        .unwrap_or(rest)
        .trim_start();
    let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
        return data;
    };
    let Some(label) = rest[1..].split(quote).next() else {
        return data;
    };
    let Some(encoding) = encoding_rs::Encoding::for_label(label.trim().as_bytes()) else {
        return data;
    };
    if encoding == encoding_rs::UTF_8
        || encoding == encoding_rs::UTF_16LE
        || encoding == encoding_rs::UTF_16BE
    {
        return data;
    }
    let (text, ..) = encoding.decode(&data[end + 2..]);
    let mut out = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>".to_vec();
    out.extend_from_slice(text.as_bytes());
    out
}

/// The XML with the elements written with an end tag and nothing in them
/// (`<sz val="11"></sz>`, as some tools write them) as empty elements
/// (`<sz val="11"/>`): the readers of the parts mostly read those as
/// empty elements only.
pub(crate) fn collapse_empty_elements(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let c = data[i];
        if c != b'<' || matches!(data.get(i + 1), Some(b'/' | b'?' | b'!') | None) {
            out.push(c);
            i += 1;
            continue;
        }
        // The end of the start tag (`>` out of quotes).
        let mut end = i + 1;
        let mut quote = 0u8;
        while end < data.len() {
            let b = data[end];
            if quote != 0 {
                if b == quote {
                    quote = 0;
                }
            } else if b == b'"' || b == b'\'' {
                quote = b;
            } else if b == b'>' {
                break;
            }
            end += 1;
        }
        if end >= data.len() {
            out.extend_from_slice(&data[i..]);
            break;
        }
        let name_end = data[i + 1..end]
            .iter()
            .position(|b| b.is_ascii_whitespace() || *b == b'/')
            .map_or(end, |p| i + 1 + p);
        let name = &data[i + 1..name_end];
        let rest = &data[end + 1..];
        if data[end - 1] != b'/'
            && rest.starts_with(b"</")
            && rest[2..].starts_with(name)
            && rest.get(2 + name.len()) == Some(&b'>')
        {
            out.extend_from_slice(&data[i..end]);
            out.extend_from_slice(b"/>");
            i = end + 1 + 2 + name.len() + 1;
        } else {
            out.extend_from_slice(&data[i..=end]);
            i = end + 1;
        }
    }
    out
}

#[cfg(test)]
mod collapse_tests {
    #[test]
    fn collapses_only_elements_with_nothing_in_them() {
        let s = br#"<a><sz val="1"></sz><t>x</t><b x='>'></b><c/><d></dd></d></a>"#;
        assert_eq!(
            String::from_utf8(super::collapse_empty_elements(s)).unwrap(),
            r#"<a><sz val="1"/><t>x</t><b x='>'/><c/><d></dd></d></a>"#
        );
        let latin = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><t>S\xe9rie</t>".to_vec();
        assert_eq!(
            String::from_utf8(super::xml_as_utf8(latin)).unwrap(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><t>S\u{e9}rie</t>"
        );
    }
}
