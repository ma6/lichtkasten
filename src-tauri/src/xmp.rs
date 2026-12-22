//! The little XMP Lichtkasten needs (#12): read and change `xmp:Rating` in
//! a sidecar, without touching anything else in it. Pure functions on
//! bytes; sidecar.rs does the files.
//!
//! Other programs put a lot into sidecars (Lightroom's develop settings,
//! darktable's history, digiKam's tags). Instead of parsing and writing
//! the whole file again, this module finds where the rating is with
//! quick-xml and splices only those bytes. Everything else stays byte for
//! byte as it was: whitespace, comments, the `xpacket` wrapper, attribute
//! order, entities.
//!
//! The rating is either an attribute of a top-level `rdf:Description`
//! (`xmp:Rating="3"`, what Lightroom, darktable and digiKam write) or an
//! element in it (`<xmp:Rating>3</xmp:Rating>`). A new rating goes in as an
//! attribute of the first top-level `rdf:Description`.

use std::collections::HashMap;
use std::ops::Range;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XMP_NS: &str = "http://ns.adobe.com/xap/1.0/";

#[derive(Debug, PartialEq, Eq)]
pub enum XmpError {
    /// Not XML, or XML without an `rdf:Description` to put a rating in.
    Malformed,
}

/// Stars in this sidecar: 1 to 5, 0 or -1 (Lightroom's "rejected"), or
/// None if it has no rating.
pub fn read_rating(xml: &[u8]) -> Option<i8> {
    let found = scan(xml).ok()?;
    let range = found.rating.map(|r| r.value)?;
    let text = std::str::from_utf8(&xml[range]).ok()?.trim();
    let value: f64 = text.parse().ok()?;
    (-1.0..=5.0).contains(&value).then(|| value.round() as i8)
}

/// The sidecar with `rating` set (1 to 5), or without one (None).
/// Returns the input unchanged if the rating already is that.
pub fn with_rating(xml: &[u8], rating: Option<u8>) -> Result<Vec<u8>, XmpError> {
    let found = scan(xml)?;
    match (found.rating, rating) {
        (Some(place), Some(stars)) => Ok(splice(xml, place.value, stars.to_string().as_bytes())),
        (Some(place), None) => Ok(splice(xml, place.whole, b"")),
        (None, None) => Ok(xml.to_vec()),
        (None, Some(stars)) => {
            let description = found.first_description.ok_or(XmpError::Malformed)?;
            let prefix = found.xmp_prefix_there;
            let mut insert = String::new();
            let name = match prefix {
                Some(prefix) if prefix.is_empty() => "Rating".to_owned(),
                Some(prefix) => format!("{prefix}:Rating"),
                None => {
                    insert.push_str(" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"");
                    "xmp:Rating".to_owned()
                }
            };
            insert.push_str(&format!(" {name}=\"{stars}\""));
            Ok(splice(xml, description..description, insert.as_bytes()))
        }
    }
}

/// A new sidecar holding only the rating.
pub fn new_sidecar(rating: u8) -> Vec<u8> {
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Lichtkasten\">\n \
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  \
         <rdf:Description rdf:about=\"\"\n    \
         xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n    \
         xmp:Rating=\"{rating}\"/>\n \
         </rdf:RDF>\n\
         </x:xmpmeta>\n\
         <?xpacket end=\"w\"?>\n"
    )
    .into_bytes()
}

fn splice(xml: &[u8], range: Range<usize>, with: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(xml.len() + with.len());
    out.extend_from_slice(&xml[..range.start]);
    out.extend_from_slice(with);
    out.extend_from_slice(&xml[range.end..]);
    out
}

/// Where the rating is: its value, and everything to remove with it.
#[derive(Clone, Debug)]
struct Place {
    value: Range<usize>,
    whole: Range<usize>,
}

#[derive(Default)]
struct Found {
    rating: Option<Place>,
    /// Where a new attribute goes in the first top-level rdf:Description:
    /// right before its `>` or `/>`.
    first_description: Option<usize>,
    /// The prefix bound to the XMP namespace in that tag, if any.
    xmp_prefix_there: Option<String>,
}

/// One open element: its namespace and local name, and the prefixes it binds.
struct Open {
    ns: String,
    local: String,
    bindings: Bindings,
}

/// Prefix → namespace, as declared by one tag ("" for the default one).
type Bindings = HashMap<String, String>;

fn scan(xml: &[u8]) -> Result<Found, XmpError> {
    let text = std::str::from_utf8(xml).map_err(|_| XmpError::Malformed)?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Open> = Vec::new();
    let mut found = Found::default();
    // An element-form rating being read: where its start tag began, the text.
    let mut element: Option<(usize, Option<Range<usize>>)> = None;
    // Names, values and text borrow from the input: their place in it.
    let base = xml.as_ptr() as usize;
    let offset = |slice: &str| -> Result<usize, XmpError> {
        let at = (slice.as_ptr() as usize).checked_sub(base).ok_or(XmpError::Malformed)?;
        if at + slice.len() > xml.len() {
            return Err(XmpError::Malformed);
        }
        Ok(at)
    };
    loop {
        let start = reader.buffer_position() as usize;
        let event = reader.read_event().map_err(|_| XmpError::Malformed)?;
        let end = reader.buffer_position() as usize;
        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                let empty = matches!(event, Event::Empty(_));
                let bindings = bindings_of(tag)?;
                let (ns, local) = resolve(tag.name().as_ref(), &stack, &bindings, true);
                let parent_is_rdf = stack.last().is_some_and(|p| p.ns == RDF_NS && p.local == "RDF");
                let parent_is_description = stack.len() >= 2
                    && stack.last().is_some_and(|p| p.ns == RDF_NS && p.local == "Description")
                    && stack[stack.len() - 2].ns == RDF_NS
                    && stack[stack.len() - 2].local == "RDF";
                if ns == RDF_NS && local == "Description" && parent_is_rdf {
                    if found.first_description.is_none() {
                        found.first_description = Some(end - if empty { 2 } else { 1 });
                        found.xmp_prefix_there = prefix_for(XMP_NS, &stack, &bindings);
                    }
                    if found.rating.is_none() {
                        found.rating = rating_attribute(tag, &stack, &bindings, xml, &offset)?;
                    }
                } else if ns == XMP_NS && local == "Rating" && parent_is_description && found.rating.is_none() {
                    if empty {
                        found.rating = Some(Place { value: end..end, whole: trim_back(xml, start)..end });
                    } else {
                        element = Some((start, None));
                    }
                }
                if !empty {
                    stack.push(Open { ns, local, bindings });
                }
            }
            Event::Text(ref text) => {
                if let Some((_, ref mut value)) = element {
                    let raw: &str = text.as_ref();
                    let at = offset(raw)?;
                    *value = Some(at..at + raw.len());
                }
            }
            Event::End(_) => {
                let closed = stack.pop();
                if let Some((began, value)) = element.take()
                    && closed.is_some_and(|c| c.ns == XMP_NS && c.local == "Rating")
                {
                    // An empty element: the value goes right before its end tag.
                    let close = xml[..end].iter().rposition(|b| *b == b'<').unwrap_or(end);
                    let value = value.unwrap_or(close..close);
                    found.rating = Some(Place { value, whole: trim_back(xml, began)..end });
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(XmpError::Malformed);
    }
    Ok(found)
}

/// The `xmlns` and `xmlns:p` attributes of a tag: prefix → namespace.
fn bindings_of(tag: &BytesStart) -> Result<Bindings, XmpError> {
    let mut bindings = Bindings::new();
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|_| XmpError::Malformed)?;
        let key: &str = attribute.key.as_ref();
        if key == "xmlns" {
            bindings.insert(String::new(), attribute.value.to_string());
        } else if let Some(prefix) = key.strip_prefix("xmlns:") {
            bindings.insert(prefix.to_owned(), attribute.value.to_string());
        }
    }
    Ok(bindings)
}

/// Namespace and local part of a qualified name. Attributes without a
/// prefix have no namespace; elements take the default one.
fn resolve(name: &str, stack: &[Open], own: &Bindings, is_element: bool) -> (String, String) {
    let (prefix, local) = match name.split_once(':') {
        Some((prefix, local)) => (prefix, local),
        None if is_element => ("", name),
        None => return (String::new(), name.to_owned()),
    };
    let ns = std::iter::once(own)
        .chain(stack.iter().rev().map(|o| &o.bindings))
        .find_map(|b| b.get(prefix))
        .cloned()
        .unwrap_or_default();
    (ns, local.to_owned())
}

/// The prefix bound to `ns` where a tag with `own` bindings sits.
fn prefix_for(ns: &str, stack: &[Open], own: &Bindings) -> Option<String> {
    let scopes: Vec<&Bindings> =
        std::iter::once(own).chain(stack.iter().rev().map(|o| &o.bindings)).collect();
    for scope in &scopes {
        for (prefix, bound) in scope.iter() {
            // Usable only if no nearer scope binds the same prefix elsewhere.
            if bound == ns
                && !prefix.is_empty()
                && scopes.iter().find_map(|s| s.get(prefix)).is_some_and(|nearest| nearest == ns)
            {
                return Some(prefix.clone());
            }
        }
    }
    None
}

fn rating_attribute(
    tag: &BytesStart,
    stack: &[Open],
    own: &Bindings,
    xml: &[u8],
    offset: &impl Fn(&str) -> Result<usize, XmpError>,
) -> Result<Option<Place>, XmpError> {
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|_| XmpError::Malformed)?;
        let (ns, local) = resolve(attribute.key.as_ref(), stack, own, false);
        if ns == XMP_NS && local == "Rating" {
            let key_start = offset(attribute.key.as_ref())?;
            // Only a value borrowed from the input has a place in it.
            let std::borrow::Cow::Borrowed(raw) = attribute.value else { return Err(XmpError::Malformed) };
            let value_start = offset(raw)?;
            let value = value_start..value_start + attribute.value.len();
            // The closing quote ends the attribute.
            let whole = trim_back(xml, key_start)..value.end + 1;
            return Ok(Some(Place { value, whole }));
        }
    }
    Ok(None)
}

/// `at`, moved back over the whitespace before it.
fn trim_back(xml: &[u8], mut at: usize) -> usize {
    while at > 0 && xml[at - 1].is_ascii_whitespace() {
        at -= 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Lightroom Classic writes it (shortened, made up for the test).
    const LIGHTROOM: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Adobe XMP Core 7.0-c000 1.000000, 0000/00/00-00:00:00        ">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   xmp:Rating="3"
   xmp:ModifyDate="2024-05-01T10:00:00+02:00"
   crs:Exposure2012="+0.35"
   crs:Contrast2012="&amp;12">
   <dc:subject>
    <rdf:Bag>
     <rdf:li>Urlaub</rdf:li>
     <rdf:li>Søren &amp; Łucja</rdf:li>
    </rdf:Bag>
   </dc:subject>
   <!-- a comment Lightroom never wrote -->
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

    /// darktable: xpacket, history in its own namespace, nested rdf:li.
    const DARKTABLE: &str = r#"<?xpacket begin="﻿" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="XMP Core 4.4.0-Exiv2">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:darktable="http://darktable.sf.net/"
   xmp:Rating="1"
   darktable:history_end="2">
   <darktable:history>
    <rdf:Seq>
     <rdf:li darktable:operation="exposure" darktable:enabled="1"/>
    </rdf:Seq>
   </darktable:history>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>
"#;

    /// Capture One style: the rating as an element, another prefix.
    const ELEMENT: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:xap="http://ns.adobe.com/xap/1.0/">
<xap:Rating>4</xap:Rating>
<xap:Label>Rot</xap:Label>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>"#;

    /// digiKam without a rating yet, xmp bound on the outer element.
    const NO_RATING: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:digiKam="http://www.digikam.org/ns/1.0/" digiKam:ColorLabel="0"/>
 </rdf:RDF>
</x:xmpmeta>"#;

    fn set(xml: &str, rating: Option<u8>) -> String {
        String::from_utf8(with_rating(xml.as_bytes(), rating).unwrap()).unwrap()
    }

    #[test]
    fn reads_ratings_of_both_forms() {
        assert_eq!(read_rating(LIGHTROOM.as_bytes()), Some(3));
        assert_eq!(read_rating(DARKTABLE.as_bytes()), Some(1));
        assert_eq!(read_rating(ELEMENT.as_bytes()), Some(4));
        assert_eq!(read_rating(NO_RATING.as_bytes()), None);
        assert_eq!(read_rating(&new_sidecar(5)), Some(5));
        assert_eq!(read_rating(LIGHTROOM.replace("\"3\"", "\"-1\"").as_bytes()), Some(-1));
        assert_eq!(read_rating(LIGHTROOM.replace("\"3\"", "\"9\"").as_bytes()), None, "out of range");
        assert_eq!(read_rating(b"not xml <"), None);
    }

    #[test]
    fn changes_only_the_value() {
        assert_eq!(set(LIGHTROOM, Some(5)), LIGHTROOM.replace("xmp:Rating=\"3\"", "xmp:Rating=\"5\""));
        assert_eq!(set(DARKTABLE, Some(4)), DARKTABLE.replace("xmp:Rating=\"1\"", "xmp:Rating=\"4\""));
        assert_eq!(set(ELEMENT, Some(2)), ELEMENT.replace(">4<", ">2<"));
    }

    #[test]
    fn removes_the_rating_and_nothing_else() {
        assert_eq!(set(LIGHTROOM, None), LIGHTROOM.replace("\n   xmp:Rating=\"3\"", ""));
        assert_eq!(set(ELEMENT, None), ELEMENT.replace("\n<xap:Rating>4</xap:Rating>", ""));
        assert_eq!(set(NO_RATING, None), NO_RATING, "nothing to remove");
    }

    #[test]
    fn adds_a_rating_with_the_prefix_in_scope() {
        assert_eq!(
            set(NO_RATING, Some(2)),
            NO_RATING.replace("digiKam:ColorLabel=\"0\"/>", "digiKam:ColorLabel=\"0\" xmp:Rating=\"2\"/>")
        );
    }

    #[test]
    fn declares_the_namespace_when_it_is_missing() {
        let xml = NO_RATING.replace(" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"", "");
        let out = set(&xml, Some(3));
        assert_eq!(read_rating(out.as_bytes()), Some(3));
        assert!(out.contains("digiKam:ColorLabel=\"0\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmp:Rating=\"3\"/>"));
    }

    #[test]
    fn round_trips_every_value() {
        for xml in [LIGHTROOM, DARKTABLE, ELEMENT, NO_RATING] {
            for stars in 1..=5 {
                let out = set(xml, Some(stars));
                assert_eq!(read_rating(out.as_bytes()), Some(stars as i8));
            }
            let cleared = set(&set(xml, Some(3)), None);
            assert_eq!(read_rating(cleared.as_bytes()), None);
        }
    }

    #[test]
    fn ignores_ratings_deeper_down() {
        // A rating inside a history entry is not the photo's rating.
        let xml = DARKTABLE
            .replace("   xmp:Rating=\"1\"\n", "")
            .replace("darktable:enabled=\"1\"", "darktable:enabled=\"1\" xmp:Rating=\"5\"");
        assert_eq!(read_rating(xml.as_bytes()), None);
        assert!(set(&xml, Some(2)).contains("darktable:history_end=\"2\" xmp:Rating=\"2\">"));
    }

    #[test]
    fn refuses_what_it_cannot_understand() {
        assert_eq!(with_rating(b"<a><b></a>", Some(1)), Err(XmpError::Malformed));
        assert_eq!(with_rating(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>", Some(1)), Err(XmpError::Malformed));
    }
}
