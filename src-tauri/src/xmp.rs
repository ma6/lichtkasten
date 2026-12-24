//! The little XMP Lichtkasten needs: read and change a few properties of a
//! sidecar without touching anything else in it. Pure functions on bytes;
//! sidecar.rs does the files.
//!
//! - `xmp:Rating`: stars (#12), read by Lightroom, darktable and digiKam
//! - `dc:subject`: tags as an `rdf:Bag` (#16), the field every program uses
//! - `dc:description`: the caption (#80) as an `rdf:Alt`; Lichtkasten reads
//!   and writes the `x-default` item (or the first) and keeps the others
//! - `lichtkasten:albums`: album membership as a bag of "id name" (#19)
//! - `lichtkasten:edit`: the edit recipe as JSON in an attribute (#20)
//! - `mwg-rs:Regions`: named faces (#28), as the Metadata Working Group
//!   describes them and Lightroom, digiKam and others write them
//!
//! Other programs put a lot into sidecars (Lightroom's develop settings,
//! darktable's history). Instead of parsing and writing the whole file
//! again, this module finds where a property is with quick-xml and splices
//! only those bytes. Everything else stays byte for byte as it was:
//! whitespace, comments, the `xpacket` wrapper, attribute order, entities.
//!
//! Only properties of a top-level `rdf:Description` (a child of `rdf:RDF`)
//! count. Simple ones are attributes (`xmp:Rating="3"`) or elements
//! (`<xmp:Rating>3</xmp:Rating>`); new ones go in as attributes of the
//! first top-level `rdf:Description`, bags as elements at its end.

use std::collections::HashMap;
use std::ops::Range;

use quick_xml::escape::{escape, unescape};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use serde::{Deserialize, Serialize};

const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XMP_NS: &str = "http://ns.adobe.com/xap/1.0/";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
const MWG_RS_NS: &str = "http://www.metadataworkinggroup.com/schemas/regions/";
const ST_DIM_NS: &str = "http://ns.adobe.com/xap/1.0/sType/Dimensions#";
const ST_AREA_NS: &str = "http://ns.adobe.com/xmp/sType/Area#";
/// Lichtkasten's own properties; other programs leave them alone.
pub const LK_NS: &str = "https://github.com/ma6/lichtkasten/ns/1.0/";

#[derive(Debug, PartialEq, Eq)]
pub enum XmpError {
    /// Not XML, or XML without an `rdf:Description` to put a property in.
    Malformed,
}

/// The properties Lichtkasten reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Prop {
    Rating,
    Tags,
    Albums,
    Edit,
    /// Written whole: Lichtkasten owns the element when it changes it.
    Regions,
    /// A language alternative (`rdf:Alt`), one item read and written.
    Caption,
}

impl Prop {
    const ALL: [Prop; 6] = [Prop::Rating, Prop::Tags, Prop::Albums, Prop::Edit, Prop::Regions, Prop::Caption];

    fn ns(self) -> &'static str {
        match self {
            Prop::Rating => XMP_NS,
            Prop::Tags | Prop::Caption => DC_NS,
            Prop::Albums | Prop::Edit => LK_NS,
            Prop::Regions => MWG_RS_NS,
        }
    }

    fn local(self) -> &'static str {
        match self {
            Prop::Rating => "Rating",
            Prop::Tags => "subject",
            Prop::Albums => "albums",
            Prop::Edit => "edit",
            Prop::Regions => "Regions",
            Prop::Caption => "description",
        }
    }

    /// The prefix used when the namespace is not bound yet.
    fn usual_prefix(self) -> &'static str {
        match self {
            Prop::Rating => "xmp",
            Prop::Tags | Prop::Caption => "dc",
            Prop::Albums | Prop::Edit => "lichtkasten",
            Prop::Regions => "mwg-rs",
        }
    }

    fn is_bag(self) -> bool {
        matches!(self, Prop::Tags | Prop::Albums)
    }

    /// A structure Lichtkasten writes as a whole element.
    fn is_whole(self) -> bool {
        self == Prop::Regions
    }

    /// A language alternative: its text sits in an `rdf:li` of an `rdf:Alt`.
    fn is_alt(self) -> bool {
        self == Prop::Caption
    }

    fn of(ns: &str, local: &str) -> Option<Prop> {
        Prop::ALL.into_iter().find(|p| p.ns() == ns && p.local() == local)
    }
}

/// An album a photo belongs to (#19).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub name: String,
}

/// A named area of a photo (#28): MWG's centre, width and height, 0 to 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub name: String,
    /// `Face`, `Pet`, `Focus` …
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Named by Lichtkasten's face recognition, not by you (#54):
    /// `lichtkasten:recognised="True"` on the region, which other programs
    /// pass over. Such names are not compared with new faces, so a person
    /// cannot drift from face to look-alike face.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recognised: bool,
}

/// What a sidecar says, as far as Lichtkasten cares.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    /// 1 to 5, 0, or -1 (Lightroom's "rejected").
    pub rating: Option<i8>,
    pub tags: Vec<String>,
    pub albums: Vec<Album>,
    /// The edit recipe as JSON (edit/recipe.rs reads it).
    pub edit: Option<String>,
    /// Named areas, faces among them (#28).
    pub regions: Vec<Region>,
    /// The size the regions were set for, pixels.
    pub region_size: Option<(u32, u32)>,
    /// A short text about the photo (#80).
    pub caption: Option<String>,
}

impl Fields {
    /// The names of the people in the photo, each once, as they come.
    pub fn people(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for r in self.regions.iter().filter(|r| r.kind == "Face" && !r.name.trim().is_empty()) {
            if !names.contains(&r.name) {
                names.push(r.name.clone());
            }
        }
        names
    }
}

/// A new value for one property.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A simple property; None removes it.
    Simple(Option<String>),
    /// A bag; an empty list removes it.
    Bag(Vec<String>),
    /// The regions, with the size they were set for; none removes them.
    Regions(Vec<Region>, Option<(u32, u32)>),
}

/// Everything Lichtkasten reads from a sidecar; nothing for what is not XMP.
pub fn read(xml: &[u8]) -> Fields {
    let Ok(found) = scan(xml) else { return Fields::default() };
    let text = |prop: Prop| -> Option<String> {
        let place = found.simple.get(&prop)?;
        let raw = std::str::from_utf8(&xml[place.value.clone()]).ok()?;
        Some(unescape(raw).ok()?.trim().to_owned())
    };
    let rating = text(Prop::Rating)
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|v| (-1.0..=5.0).contains(v))
        .map(|v| v.round() as i8);
    let items = |prop: Prop| found.bags.get(&prop).map(|b| b.items.clone()).unwrap_or_default();
    let albums = items(Prop::Albums)
        .into_iter()
        .filter_map(|item| {
            let (id, name) = item.split_once(' ')?;
            Some(Album { id: id.to_owned(), name: name.to_owned() })
        })
        .collect();
    let (regions, region_size) = if found.whole.contains_key(&Prop::Regions) { read_regions(xml) } else { (Vec::new(), None) };
    Fields {
        rating,
        tags: items(Prop::Tags),
        albums,
        edit: text(Prop::Edit).filter(|e| !e.is_empty()),
        regions,
        region_size,
        caption: text(Prop::Caption).filter(|c| !c.is_empty()),
    }
}

/// The regions of a sidecar. Tolerant of how a program writes them:
/// attributes or elements, any prefixes.
fn read_regions(xml: &[u8]) -> (Vec<Region>, Option<(u32, u32)>) {
    let Ok(text) = std::str::from_utf8(xml) else { return (Vec::new(), None) };
    let mut reader = Reader::from_str(text);
    let local = |name: &str| -> String { name.rsplit(':').next().unwrap_or_default().to_owned() };
    let mut regions = Vec::new();
    let mut size: (Option<u32>, Option<u32>) = (None, None);
    // Depth inside mwg-rs:Regions (0: outside), inside AppliedToDimensions, and the region being read.
    let mut depth = 0usize;
    let mut in_dims = false;
    let mut li_depth: Option<usize> = None;
    let mut current: Option<std::collections::HashMap<String, String>> = None;
    let mut element: Vec<String> = Vec::new();
    loop {
        let Ok(event) = reader.read_event() else { return (Vec::new(), None) };
        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                let empty = matches!(event, Event::Empty(_));
                let name = local(tag.name().as_ref());
                if depth == 0 && name == "Regions" {
                    depth = 1;
                    if empty {
                        depth = 0;
                    }
                    continue;
                }
                if depth == 0 {
                    continue;
                }
                let mut values = std::collections::HashMap::new();
                for attribute in tag.attributes().flatten() {
                    let key = local(attribute.key.as_ref());
                    let raw: &str = &attribute.value;
                    let value = unescape(raw).map(|v| v.into_owned()).unwrap_or_default();
                    values.insert(key, value);
                }
                if name == "AppliedToDimensions" {
                    in_dims = !empty;
                    size.0 = size.0.or(values.get("w").and_then(|v| v.parse::<f64>().ok()).map(|v| v as u32));
                    size.1 = size.1.or(values.get("h").and_then(|v| v.parse::<f64>().ok()).map(|v| v as u32));
                } else if name == "li" && li_depth.is_none() {
                    li_depth = Some(depth);
                    current = Some(std::collections::HashMap::new());
                }
                if let Some(c) = current.as_mut() {
                    for key in ["Name", "Type", "x", "y", "w", "h", "recognised"] {
                        if let Some(v) = values.get(key) {
                            c.entry(key.to_owned()).or_insert_with(|| v.clone());
                        }
                    }
                }
                if !empty {
                    depth += 1;
                    element.push(name);
                }
            }
            Event::Text(ref t) if depth > 0 => {
                let raw: &str = t.as_ref();
                let value = unescape(raw).map(|v| v.trim().to_owned()).unwrap_or_default();
                if value.is_empty() {
                    continue;
                }
                let Some(name) = element.last() else { continue };
                if let Some(c) = current.as_mut() {
                    if ["Name", "Type", "x", "y", "w", "h"].contains(&name.as_str()) {
                        c.entry(name.clone()).or_insert(value);
                    }
                } else if in_dims {
                    match name.as_str() {
                        "w" => size.0 = size.0.or(value.parse::<f64>().ok().map(|v| v as u32)),
                        "h" => size.1 = size.1.or(value.parse::<f64>().ok().map(|v| v as u32)),
                        _ => {}
                    }
                }
            }
            Event::End(_) if depth > 0 => {
                depth -= 1;
                let closed = element.pop();
                if depth == 0 {
                    break;
                }
                if closed.as_deref() == Some("AppliedToDimensions") {
                    in_dims = false;
                }
                if li_depth == Some(depth) {
                    li_depth = None;
                    if let Some(c) = current.take() {
                        let number = |k: &str| c.get(k).and_then(|v| v.trim().parse::<f64>().ok());
                        if let (Some(x), Some(y), Some(w), Some(h)) = (number("x"), number("y"), number("w"), number("h")) {
                            regions.push(Region {
                                name: c.get("Name").cloned().unwrap_or_default(),
                                kind: c.get("Type").cloned().unwrap_or_default(),
                                x,
                                y,
                                w,
                                h,
                                recognised: c.get("recognised").is_some_and(|v| v.trim().eq_ignore_ascii_case("true")),
                            });
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let size = match size {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some((w, h)),
        _ => None,
    };
    (regions, size)
}

/// The `mwg-rs:Regions` element for `regions`.
fn regions_element(qname: &str, p: &RegionPrefixes, regions: &[Region], size: Option<(u32, u32)>, indent: &str) -> String {
    let RegionPrefixes { rdf, mwg, dim, area } = p;
    let i = indent;
    let mut out = format!("\n{i}<{qname} {rdf}:parseType=\"Resource\">");
    if let Some((w, h)) = size {
        out.push_str(&format!("\n{i} <{mwg}:AppliedToDimensions {dim}:w=\"{w}\" {dim}:h=\"{h}\" {dim}:unit=\"pixel\"/>"));
    }
    out.push_str(&format!("\n{i} <{mwg}:RegionList>\n{i}  <{rdf}:Bag>"));
    let n = |v: f64| format!("{:.5}", v.clamp(0.0, 1.0)).trim_end_matches('0').trim_end_matches('.').to_owned();
    for r in regions {
        let mark = if r.recognised { format!(" xmlns:lichtkasten=\"{LK_NS}\" lichtkasten:recognised=\"True\"") } else { String::new() };
        out.push_str(&format!(
            "\n{i}   <{rdf}:li>\n{i}    <{rdf}:Description {mwg}:Name=\"{}\" {mwg}:Type=\"{}\"{mark}>\n{i}     <{mwg}:Area {area}:x=\"{}\" {area}:y=\"{}\" {area}:w=\"{}\" {area}:h=\"{}\" {area}:unit=\"normalized\"/>\n{i}    </{rdf}:Description>\n{i}   </{rdf}:li>",
            escape(r.name.as_str()),
            escape(r.kind.as_str()),
            n(r.x),
            n(r.y),
            n(r.w),
            n(r.h),
        ));
    }
    out.push_str(&format!("\n{i}  </{rdf}:Bag>\n{i} </{mwg}:RegionList>\n{i}</{qname}>"));
    out
}

struct RegionPrefixes {
    rdf: String,
    mwg: String,
    dim: String,
    area: String,
}

/// Stars in this sidecar: 1 to 5, 0 or -1, or None if it has no rating.
#[cfg(test)]
pub fn read_rating(xml: &[u8]) -> Option<i8> {
    read(xml).rating
}

/// The sidecar with `prop` set to `value`, everything else unchanged.
/// Returns the input as it was if the property already has that value.
pub fn with(xml: &[u8], prop: Prop, value: &Value) -> Result<Vec<u8>, XmpError> {
    let found = scan(xml)?;
    let description = found.first_description.as_ref().ok_or(XmpError::Malformed)?;
    match (prop.is_bag(), value) {
        (false, Value::Simple(new)) => {
            let place = found.simple.get(&prop);
            match (place, new) {
                (Some(place), Some(text)) if place.rebuild => {
                    let element = alt_element(&place.qname, &description.rdf_prefix, text, &place.indent);
                    Ok(splice(xml, vec![(place.whole.clone(), element)]))
                }
                (Some(place), Some(text)) => Ok(splice(xml, vec![(place.value.clone(), escape(text).into_owned())])),
                (Some(place), None) => Ok(splice(xml, vec![(place.whole.clone(), String::new())])),
                (None, None) => Ok(xml.to_vec()),
                (None, Some(text)) if prop.is_alt() => {
                    let (prefix, declare) = description.prefix(prop.ns(), prop.usual_prefix());
                    let qname = format!("{prefix}:{}", prop.local());
                    let element = alt_element(&qname, &description.rdf_prefix, text, &format!("{} ", description.indent));
                    Ok(append_element(xml, description, declare, element))
                }
                (None, Some(text)) => {
                    let (prefix, declare) = description.prefix(prop.ns(), prop.usual_prefix());
                    let attribute = format!("{declare} {prefix}:{}=\"{}\"", prop.local(), escape(text));
                    Ok(splice(xml, vec![(description.attributes_end..description.attributes_end, attribute)]))
                }
            }
        }
        (true, Value::Bag(items)) => {
            let existing = found.bags.get(&prop);
            if existing.is_some_and(|b| &b.items == items) || (existing.is_none() && items.is_empty()) {
                return Ok(xml.to_vec());
            }
            if items.is_empty() {
                return Ok(splice(xml, vec![(existing.unwrap().whole.clone(), String::new())]));
            }
            let rdf = description.rdf_prefix.as_str();
            if let Some(bag) = existing {
                // The element keeps its prefix and indentation.
                let element = bag_element(&bag.qname, rdf, items, &bag.indent);
                return Ok(splice(xml, vec![(bag.whole.clone(), element)]));
            }
            let (prefix, declare) = description.prefix(prop.ns(), prop.usual_prefix());
            let qname = format!("{prefix}:{}", prop.local());
            let child_indent = format!("{} ", description.indent);
            let element = bag_element(&qname, rdf, items, &child_indent);
            Ok(append_element(xml, description, declare, element))
        }
        (false, Value::Regions(regions, size)) if prop.is_whole() => {
            let existing = found.whole.get(&prop);
            if regions.is_empty() {
                return Ok(match existing {
                    Some(place) => splice(xml, vec![(place.whole.clone(), String::new())]),
                    None => xml.to_vec(),
                });
            }
            if existing.is_some() && read_regions(xml) == (regions.clone(), *size) {
                return Ok(xml.to_vec());
            }
            let mut declare = String::new();
            // The usual prefixes differ, so new ones never clash with each other.
            let prefix = |ns: &str, usual: &str, declare: &mut String| {
                let (p, d) = description.prefix(ns, usual);
                declare.push_str(&d);
                p
            };
            let prefixes = RegionPrefixes {
                rdf: description.rdf_prefix.clone(),
                mwg: prefix(MWG_RS_NS, "mwg-rs", &mut declare),
                dim: prefix(ST_DIM_NS, "stDim", &mut declare),
                area: prefix(ST_AREA_NS, "stArea", &mut declare),
            };
            let qname = format!("{}:Regions", prefixes.mwg);
            let at = description.attributes_end;
            if let Some(place) = existing {
                let element = regions_element(&qname, &prefixes, regions, *size, &place.indent);
                // New prefixes go on the description; the element keeps its place.
                let mut edits = vec![(place.whole.clone(), element)];
                if !declare.is_empty() {
                    edits.push((at..at, declare));
                }
                return Ok(splice(xml, edits));
            }
            let child_indent = format!("{} ", description.indent);
            let element = regions_element(&qname, &prefixes, regions, *size, &child_indent);
            match description.end_tag {
                Some(end) => {
                    let before_end = trim_back(xml, end);
                    Ok(splice(xml, vec![(at..at, declare), (before_end..before_end, element)]))
                }
                None => Ok(splice(
                    xml,
                    vec![(at..at + 2, format!("{declare}>{element}\n{}</{}:Description>", description.indent, description.rdf_prefix))],
                )),
            }
        }
        _ => Err(XmpError::Malformed),
    }
}

/// The sidecar with the rating set (1 to 5) or removed (None).
#[cfg(test)]
pub fn with_rating(xml: &[u8], rating: Option<u8>) -> Result<Vec<u8>, XmpError> {
    with(xml, Prop::Rating, &Value::Simple(rating.map(|r| r.to_string())))
}

/// A sidecar without properties, to start a new one from.
pub fn empty_sidecar() -> Vec<u8> {
    "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
     <x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Lichtkasten\">\n \
     <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  \
     <rdf:Description rdf:about=\"\"/>\n \
     </rdf:RDF>\n\
     </x:xmpmeta>\n\
     <?xpacket end=\"w\"?>\n"
        .as_bytes()
        .to_vec()
}

/// A new sidecar holding only the rating.
#[cfg(test)]
pub fn new_sidecar(rating: u8) -> Vec<u8> {
    with_rating(&empty_sidecar(), Some(rating)).expect("the empty sidecar is valid XMP")
}

/// The items of the albums bag: "id name".
pub fn album_items(albums: &[Album]) -> Vec<String> {
    albums.iter().map(|a| format!("{} {}", a.id, a.name)).collect()
}

/// `element` at the end of the first description, `declare` on its tag.
fn append_element(xml: &[u8], description: &Description, declare: String, element: String) -> Vec<u8> {
    let at = description.attributes_end;
    match description.end_tag {
        Some(end) => {
            let before_end = trim_back(xml, end);
            splice(xml, vec![(at..at, declare), (before_end..before_end, element)])
        }
        // `<rdf:Description …/>` becomes an element with content.
        None => splice(
            xml,
            vec![(at..at + 2, format!("{declare}>{element}\n{}</{}:Description>", description.indent, description.rdf_prefix))],
        ),
    }
}

/// A language alternative with only the default item.
fn alt_element(qname: &str, rdf: &str, text: &str, indent: &str) -> String {
    format!(
        "\n{indent}<{qname}>\n{indent} <{rdf}:Alt>\n{indent}  <{rdf}:li xml:lang=\"x-default\">{}</{rdf}:li>\n{indent} </{rdf}:Alt>\n{indent}</{qname}>",
        escape(text)
    )
}

fn bag_element(qname: &str, rdf: &str, items: &[String], indent: &str) -> String {
    let mut out = format!("\n{indent}<{qname}>\n{indent} <{rdf}:Bag>");
    for item in items {
        out.push_str(&format!("\n{indent}  <{rdf}:li>{}</{rdf}:li>", escape(item.as_str())));
    }
    out.push_str(&format!("\n{indent} </{rdf}:Bag>\n{indent}</{qname}>"));
    out
}

/// Replaces ranges (which must not overlap), last first.
fn splice(xml: &[u8], mut edits: Vec<(Range<usize>, String)>) -> Vec<u8> {
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut out = xml.to_vec();
    for (range, with) in edits {
        out.splice(range, with.into_bytes());
    }
    out
}

/// Where a simple property is: its value, and everything to remove with it.
#[derive(Clone, Debug)]
struct Place {
    value: Range<usize>,
    whole: Range<usize>,
    /// A language alternative without an item to write into: written anew.
    rebuild: bool,
    /// Its name as written and its indentation, for `rebuild`.
    qname: String,
    indent: String,
}

#[derive(Clone, Debug)]
struct BagPlace {
    /// The element with the whitespace before it.
    whole: Range<usize>,
    items: Vec<String>,
    /// Its name as written (`dc:subject`).
    qname: String,
    indent: String,
}

/// The first top-level rdf:Description: where things go in.
struct Description {
    /// Right before its `>` or `/>`.
    attributes_end: usize,
    /// Where `</rdf:Description>` starts; None for `<rdf:Description/>`.
    end_tag: Option<usize>,
    indent: String,
    rdf_prefix: String,
    /// Namespace → prefix usable inside it.
    prefixes: HashMap<String, String>,
    /// Prefixes bound anywhere in scope, to avoid clashes.
    taken: Vec<String>,
}

impl Description {
    /// The prefix for `ns`, and the declaration to add if it is not bound.
    fn prefix(&self, ns: &str, usual: &str) -> (String, String) {
        if let Some(prefix) = self.prefixes.get(ns) {
            return (prefix.clone(), String::new());
        }
        let mut prefix = usual.to_owned();
        let mut n = 2;
        while self.taken.contains(&prefix) {
            prefix = format!("{usual}{n}");
            n += 1;
        }
        let declare = format!(" xmlns:{prefix}=\"{ns}\"");
        (prefix, declare)
    }
}

/// Where a structure written as a whole is.
#[derive(Clone, Debug)]
struct WholePlace {
    whole: Range<usize>,
    indent: String,
}

#[derive(Default)]
struct Found {
    simple: HashMap<Prop, Place>,
    bags: HashMap<Prop, BagPlace>,
    whole: HashMap<Prop, WholePlace>,
    first_description: Option<Description>,
}

/// One open element: its namespace and local name, and the prefixes it binds.
struct Open {
    ns: String,
    local: String,
    bindings: Bindings,
}

/// Prefix → namespace, as declared by one tag ("" for the default one).
type Bindings = HashMap<String, String>;

/// A property element being read.
struct Capture {
    prop: Prop,
    /// Where its start tag began.
    began: usize,
    /// Stack depth inside it.
    depth: usize,
    qname: String,
    /// Simple: its text.
    value: Option<Range<usize>>,
    /// Bag: the items so far, and the one being read.
    items: Vec<String>,
    item: Option<String>,
    /// Language alternative: the item being read (depth, default, text so
    /// far) and the one chosen (text, default).
    li: Option<(usize, bool, Option<Range<usize>>)>,
    chosen: Option<(Range<usize>, bool)>,
}

fn scan(xml: &[u8]) -> Result<Found, XmpError> {
    let text = std::str::from_utf8(xml).map_err(|_| XmpError::Malformed)?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Open> = Vec::new();
    let mut found = Found::default();
    let mut capture: Option<Capture> = None;
    // Depth of the first top-level description while it is open.
    let mut first_open: Option<usize> = None;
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
                if let Some(c) = capture.as_mut() {
                    if c.prop.is_bag() && ns == RDF_NS && local == "li" {
                        c.item = Some(String::new());
                        if empty {
                            c.items.push(String::new());
                            c.item = None;
                        }
                    } else if c.prop.is_alt() && ns == RDF_NS && local == "li" && !empty && c.li.is_none() {
                        let default = tag.attributes().flatten().any(|a| {
                            let key: &str = a.key.as_ref();
                            key == "xml:lang" && a.value.eq_ignore_ascii_case("x-default")
                        });
                        c.li = Some((stack.len() + 1, default, None));
                    }
                } else if ns == RDF_NS && local == "Description" && parent_is_rdf {
                    if found.first_description.is_none() {
                        found.first_description = Some(describe(xml, start, end, empty, &stack, &bindings));
                        if !empty {
                            first_open = Some(stack.len() + 1);
                        }
                    }
                    attributes(tag, &stack, &bindings, xml, &offset, &mut found)?;
                } else if parent_is_description
                    && let Some(prop) = Prop::of(&ns, &local)
                    && !found.simple.contains_key(&prop)
                    && !found.bags.contains_key(&prop)
                    && !found.whole.contains_key(&prop)
                {
                    let qname_raw = tag.name();
                    let qname_str: &str = qname_raw.as_ref();
                    let qname = qname_str.to_owned();
                    if empty {
                        record(&mut found, xml, Capture {
                            prop,
                            began: start,
                            depth: stack.len(),
                            qname,
                            value: Some(end..end),
                            items: Vec::new(),
                            item: None,
                            li: None,
                            chosen: None,
                        }, end);
                    } else {
                        capture = Some(Capture {
                            prop,
                            began: start,
                            depth: stack.len() + 1,
                            qname,
                            value: None,
                            items: Vec::new(),
                            item: None,
                            li: None,
                            chosen: None,
                        });
                    }
                }
                if !empty {
                    stack.push(Open { ns, local, bindings });
                }
            }
            Event::Text(ref t) => {
                if let Some(c) = capture.as_mut() {
                    let raw: &str = t.as_ref();
                    if let Some(item) = c.item.as_mut() {
                        item.push_str(&unescape(raw).map_err(|_| XmpError::Malformed)?);
                    } else if let Some((depth, _, text)) = c.li.as_mut() {
                        if stack.len() == *depth {
                            let at = offset(raw)?;
                            *text = Some(text.as_ref().map_or(at, |v| v.start)..at + raw.len());
                        }
                    } else if !c.prop.is_bag() && !c.prop.is_alt() && stack.len() == c.depth {
                        let at = offset(raw)?;
                        c.value = Some(c.value.as_ref().map_or(at, |v| v.start)..at + raw.len());
                    }
                }
            }
            // `&amp;` and friends come as events of their own.
            Event::GeneralRef(ref r) => {
                if let Some(c) = capture.as_mut() {
                    let name: &str = r.as_ref();
                    if let Some(item) = c.item.as_mut() {
                        item.push_str(&unescape(&format!("&{name};")).map_err(|_| XmpError::Malformed)?);
                    } else if let Some((depth, _, text)) = c.li.as_mut() {
                        if stack.len() == *depth {
                            *text = Some(text.as_ref().map_or(start, |v| v.start)..end);
                        }
                    } else if !c.prop.is_bag() && !c.prop.is_alt() && stack.len() == c.depth {
                        c.value = Some(c.value.as_ref().map_or(start, |v| v.start)..end);
                    }
                }
            }
            Event::CData(ref t) => {
                if let Some(item) = capture.as_mut().and_then(|c| c.item.as_mut()) {
                    let raw: &str = t.as_ref();
                    item.push_str(raw);
                }
            }
            Event::End(_) => {
                let closed = stack.pop();
                if first_open == Some(stack.len() + 1)
                    && let Some(d) = found.first_description.as_mut()
                {
                    d.end_tag = Some(start);
                    first_open = None;
                }
                if let Some(c) = capture.as_mut() {
                    if c.item.is_some() && closed.as_ref().is_some_and(|o| o.ns == RDF_NS && o.local == "li") {
                        let item = c.item.take().unwrap_or_default();
                        c.items.push(item.trim().to_owned());
                    }
                    if let Some((depth, default, text)) = c.li.clone()
                        && stack.len() + 1 == depth
                    {
                        c.li = None;
                        // An empty item: the text goes right before its end tag.
                        let text = text.unwrap_or(start..start);
                        if c.chosen.is_none() || (default && !c.chosen.as_ref().is_some_and(|(_, d)| *d)) {
                            c.chosen = Some((text, default));
                        }
                    }
                    if stack.len() + 1 == c.depth {
                        let mut c = capture.take().unwrap();
                        if c.prop.is_alt() {
                            c.value = c.chosen.as_ref().map(|(text, _)| text.clone());
                        } else if c.value.is_none() && !c.prop.is_bag() {
                            // An empty element: the value goes right before its end tag.
                            let close = xml[..end].iter().rposition(|b| *b == b'<').unwrap_or(end);
                            c.value = Some(close..close);
                        }
                        record(&mut found, xml, c, end);
                    }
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

fn record(found: &mut Found, xml: &[u8], c: Capture, end: usize) {
    let whole = trim_back(xml, c.began)..end;
    if c.prop.is_whole() {
        found.whole.insert(c.prop, WholePlace { whole, indent: indent_at(xml, c.began) });
    } else if c.prop.is_bag() {
        found.bags.insert(c.prop, BagPlace { whole, items: c.items, qname: c.qname, indent: indent_at(xml, c.began) });
    } else {
        // A language alternative without an item gets one when written.
        let rebuild = c.prop.is_alt() && c.value.is_none();
        let indent = indent_at(xml, c.began);
        found.simple.insert(c.prop, Place { value: c.value.unwrap_or(end..end), whole, rebuild, qname: c.qname, indent });
    }
}

fn describe(xml: &[u8], start: usize, end: usize, empty: bool, stack: &[Open], own: &Bindings) -> Description {
    let mut prefixes = HashMap::new();
    for ns in [XMP_NS, DC_NS, LK_NS, MWG_RS_NS, ST_DIM_NS, ST_AREA_NS] {
        if let Some(prefix) = prefix_for(ns, stack, own) {
            prefixes.insert(ns.to_owned(), prefix);
        }
    }
    let taken = std::iter::once(own).chain(stack.iter().map(|o| &o.bindings)).flat_map(|b| b.keys().cloned()).collect();
    Description {
        attributes_end: end - if empty { 2 } else { 1 },
        end_tag: None,
        indent: indent_at(xml, start),
        rdf_prefix: prefix_for(RDF_NS, stack, own).unwrap_or_else(|| "rdf".to_owned()),
        prefixes,
        taken,
    }
}

/// Simple properties written as attributes of a top-level description.
fn attributes(
    tag: &BytesStart,
    stack: &[Open],
    own: &Bindings,
    xml: &[u8],
    offset: &impl Fn(&str) -> Result<usize, XmpError>,
    found: &mut Found,
) -> Result<(), XmpError> {
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|_| XmpError::Malformed)?;
        let (ns, local) = resolve(attribute.key.as_ref(), stack, own, false);
        let Some(prop) = Prop::of(&ns, &local).filter(|p| !p.is_bag() && !p.is_whole()) else { continue };
        if found.simple.contains_key(&prop) {
            continue;
        }
        let key_start = offset(attribute.key.as_ref())?;
        // Only a value borrowed from the input has a place in it.
        let std::borrow::Cow::Borrowed(raw) = attribute.value else { return Err(XmpError::Malformed) };
        let value_start = offset(raw)?;
        let value = value_start..value_start + raw.len();
        // The closing quote ends the attribute.
        let whole = trim_back(xml, key_start)..value.end + 1;
        found.simple.insert(prop, Place { value, whole, rebuild: false, qname: String::new(), indent: String::new() });
    }
    Ok(())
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

/// `at`, moved back over the whitespace before it.
fn trim_back(xml: &[u8], mut at: usize) -> usize {
    while at > 0 && xml[at - 1].is_ascii_whitespace() {
        at -= 1;
    }
    at
}

/// The whitespace a tag starting at `at` is indented with.
fn indent_at(xml: &[u8], at: usize) -> String {
    let line = xml[..at].iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
    let indent = &xml[line..at];
    if indent.iter().all(|b| *b == b' ' || *b == b'\t') {
        String::from_utf8_lossy(indent).into_owned()
    } else {
        String::new()
    }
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

    fn set_bag(xml: &str, prop: Prop, items: &[&str]) -> String {
        let items = items.iter().map(|s| s.to_string()).collect();
        String::from_utf8(with(xml.as_bytes(), prop, &Value::Bag(items)).unwrap()).unwrap()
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

    #[test]
    fn reads_tags() {
        assert_eq!(read(LIGHTROOM.as_bytes()).tags, ["Urlaub", "Søren & Łucja"]);
        assert!(read(DARKTABLE.as_bytes()).tags.is_empty(), "a history Seq is no tag list");
        assert!(read(NO_RATING.as_bytes()).tags.is_empty());
    }

    #[test]
    fn replaces_only_the_tag_list() {
        let out = set_bag(LIGHTROOM, Prop::Tags, &["Urlaub", "Meer <3"]);
        assert_eq!(read(out.as_bytes()).tags, ["Urlaub", "Meer <3"]);
        assert!(out.contains("<rdf:li>Meer &lt;3</rdf:li>"));
        assert!(out.contains("crs:Contrast2012=\"&amp;12\""), "the rest stays");
        assert!(out.contains("<!-- a comment Lightroom never wrote -->"));
        assert_eq!(read_rating(out.as_bytes()), Some(3));
        assert_eq!(set_bag(LIGHTROOM, Prop::Tags, &["Urlaub", "Søren & Łucja"]), LIGHTROOM, "same list: unchanged");
    }

    #[test]
    fn adds_and_removes_a_tag_list() {
        // Into a description with content, and into an empty element.
        for xml in [DARKTABLE, NO_RATING] {
            let out = set_bag(xml, Prop::Tags, &["Berlin"]);
            assert_eq!(read(out.as_bytes()).tags, ["Berlin"], "{out}");
            assert_eq!(read_rating(out.as_bytes()), read_rating(xml.as_bytes()));
            assert!(out.contains("xmlns:dc=\"http://purl.org/dc/elements/1.1/\""));
            let back = set_bag(&out, Prop::Tags, &[]);
            assert!(read(back.as_bytes()).tags.is_empty());
        }
        let cleared = set_bag(LIGHTROOM, Prop::Tags, &[]);
        assert!(!cleared.contains("dc:subject"));
        assert!(cleared.contains("<!-- a comment"));
    }

    #[test]
    fn keeps_albums_and_the_recipe_in_its_own_namespace() {
        let albums = vec![Album { id: "a1b2".into(), name: "Sommer 2024".into() }];
        let out = with(NO_RATING.as_bytes(), Prop::Albums, &Value::Bag(album_items(&albums))).unwrap();
        let recipe = r#"{"v":1,"rotate":90}"#;
        let out = with(&out, Prop::Edit, &Value::Simple(Some(recipe.into()))).unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        assert_eq!(text.matches("xmlns:lichtkasten=").count(), 1, "declared once: {text}");
        let fields = read(&out);
        assert_eq!(fields.albums, albums);
        assert_eq!(fields.edit.as_deref(), Some(recipe));
        let cleared = with(&out, Prop::Edit, &Value::Simple(None)).unwrap();
        assert_eq!(read(&cleared).edit, None);
        assert_eq!(read(&cleared).albums, albums);
    }

    #[test]
    fn starts_new_sidecars_from_an_empty_one() {
        let out = with(&empty_sidecar(), Prop::Tags, &Value::Bag(vec!["Hund".into()])).unwrap();
        let out = with_rating(&out, Some(4)).unwrap();
        let fields = read(&out);
        assert_eq!(fields.tags, ["Hund"]);
        assert_eq!(fields.rating, Some(4));
        assert_eq!(read(&empty_sidecar()), Fields::default());
    }

    /// As digiKam writes faces (shortened, made up for the test).
    const DIGIKAM_FACES: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/"
    xmlns:stDim="http://ns.adobe.com/xap/1.0/sType/Dimensions#"
    xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#"
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
   xmp:Rating="3">
   <mwg-rs:Regions rdf:parseType="Resource">
    <mwg-rs:AppliedToDimensions stDim:w="4000" stDim:h="3000" stDim:unit="pixel"/>
    <mwg-rs:RegionList>
     <rdf:Bag>
      <rdf:li>
       <rdf:Description mwg-rs:Name="Anna &amp; Co" mwg-rs:Type="Face">
        <mwg-rs:Area stArea:x="0.25" stArea:y="0.4" stArea:w="0.1" stArea:h="0.15" stArea:unit="normalized"/>
       </rdf:Description>
      </rdf:li>
      <rdf:li>
       <rdf:Description>
        <mwg-rs:Name>Ben</mwg-rs:Name>
        <mwg-rs:Type>Face</mwg-rs:Type>
        <mwg-rs:Area rdf:parseType="Resource">
         <stArea:x>0.7</stArea:x><stArea:y>0.5</stArea:y><stArea:w>0.08</stArea:w><stArea:h>0.1</stArea:h>
        </mwg-rs:Area>
       </rdf:Description>
      </rdf:li>
     </rdf:Bag>
    </mwg-rs:RegionList>
   </mwg-rs:Regions>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

    #[test]
    fn reads_faces_other_programs_named() {
        let fields = read(DIGIKAM_FACES.as_bytes());
        assert_eq!(fields.rating, Some(3));
        assert_eq!(fields.region_size, Some((4000, 3000)));
        assert_eq!(fields.people(), ["Anna & Co", "Ben"]);
        assert_eq!(
            fields.regions[1],
            Region { name: "Ben".into(), kind: "Face".into(), x: 0.7, y: 0.5, w: 0.08, h: 0.1, recognised: false }
        );
    }

    #[test]
    fn writes_faces_that_read_back_and_keep_the_rest() {
        let anna = Region { name: "Anna".into(), kind: "Face".into(), x: 0.25, y: 0.4, w: 0.1, h: 0.15, recognised: false };
        // Into a sidecar without regions.
        let start = with(&empty_sidecar(), Prop::Rating, &Value::Simple(Some("4".into()))).unwrap();
        let next = with(&start, Prop::Regions, &Value::Regions(vec![anna.clone()], Some((4032, 3024)))).unwrap();
        let fields = read(&next);
        assert_eq!(fields.regions, std::slice::from_ref(&anna));
        assert_eq!(fields.region_size, Some((4032, 3024)));
        assert_eq!(fields.rating, Some(4), "the stars stay");
        // The same again changes no byte.
        assert_eq!(with(&next, Prop::Regions, &Value::Regions(vec![anna.clone()], Some((4032, 3024)))).unwrap(), next);
        // Replacing digiKam's regions keeps everything else as it was.
        let mut renamed = read(DIGIKAM_FACES.as_bytes()).regions;
        renamed[1].name = "Benjamin".into();
        let out = with(DIGIKAM_FACES.as_bytes(), Prop::Regions, &Value::Regions(renamed.clone(), Some((4000, 3000)))).unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(text.starts_with(&DIGIKAM_FACES[..DIGIKAM_FACES.find("<mwg-rs:Regions").unwrap()]));
        assert_eq!(read(&out).people(), ["Anna & Co", "Benjamin"]);
        assert_eq!(read(&out).rating, Some(3));
        // No regions left: the element goes.
        let gone = with(&out, Prop::Regions, &Value::Regions(Vec::new(), None)).unwrap();
        assert!(!String::from_utf8(gone.clone()).unwrap().contains("Regions"));
        assert_eq!(read(&gone).rating, Some(3));
    }

    #[test]
    fn marks_recognised_names_and_reads_the_mark_back() {
        let set = Region { name: "Anna".into(), kind: "Face".into(), x: 0.25, y: 0.4, w: 0.1, h: 0.15, recognised: false };
        let found = Region { name: "Ben".into(), kind: "Face".into(), x: 0.7, y: 0.5, w: 0.1, h: 0.1, recognised: true };
        let out = with(&empty_sidecar(), Prop::Regions, &Value::Regions(vec![set.clone(), found.clone()], None)).unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        assert_eq!(text.matches("recognised=").count(), 1, "only on the recognised one: {text}");
        assert_eq!(read(&out).regions, [set, found]);
    }

    fn set_caption(xml: &str, caption: Option<&str>) -> String {
        String::from_utf8(with(xml.as_bytes(), Prop::Caption, &Value::Simple(caption.map(str::to_owned))).unwrap()).unwrap()
    }

    /// Lightroom's caption with a second language beside the default.
    const CAPTION: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/">
   <dc:description>
    <rdf:Alt>
     <rdf:li xml:lang="de-DE">Am Strand</rdf:li>
     <rdf:li xml:lang="x-default">Oma &amp; Opa am Strand</rdf:li>
    </rdf:Alt>
   </dc:description>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>"#;

    #[test]
    fn reads_the_default_caption_else_the_first() {
        assert_eq!(read(CAPTION.as_bytes()).caption.as_deref(), Some("Oma & Opa am Strand"));
        let no_default = CAPTION.replace(" xml:lang=\"x-default\"", " xml:lang=\"en\"");
        assert_eq!(read(no_default.as_bytes()).caption.as_deref(), Some("Am Strand"));
        let attribute = NO_RATING.replace("digiKam:ColorLabel=\"0\"", "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" dc:description=\"Hund\"");
        assert_eq!(read(attribute.as_bytes()).caption.as_deref(), Some("Hund"));
        assert_eq!(read(LIGHTROOM.as_bytes()).caption, None);
        let empty = CAPTION.replace("Oma &amp; Opa am Strand", "").replace("Am Strand", "");
        assert_eq!(read(empty.as_bytes()).caption, None);
    }

    #[test]
    fn changes_only_the_default_caption() {
        let out = set_caption(CAPTION, Some("Oma <3"));
        assert_eq!(out, CAPTION.replace("Oma &amp; Opa am Strand", "Oma &lt;3"));
        assert_eq!(read(out.as_bytes()).caption.as_deref(), Some("Oma <3"));
        assert_eq!(set_caption(CAPTION, Some("Oma & Opa am Strand")), CAPTION, "same text: same bytes");
        let empty_item = CAPTION.replace("Oma &amp; Opa am Strand", "");
        assert_eq!(read(set_caption(&empty_item, Some("Neu")).as_bytes()).caption.as_deref(), Some("Neu"));
    }

    #[test]
    fn adds_and_removes_a_caption() {
        for xml in [LIGHTROOM, DARKTABLE, NO_RATING, ELEMENT] {
            let out = set_caption(xml, Some("Am See"));
            let fields = read(out.as_bytes());
            assert_eq!(fields.caption.as_deref(), Some("Am See"), "{out}");
            assert_eq!(fields.rating, read(xml.as_bytes()).rating);
            assert_eq!(fields.tags, read(xml.as_bytes()).tags);
            assert!(out.contains("xml:lang=\"x-default\""));
            let back = set_caption(&out, None);
            assert_eq!(read(back.as_bytes()).caption, None);
            assert!(!back.contains("description"), "{back}");
        }
        assert_eq!(set_caption(LIGHTROOM, None), LIGHTROOM, "nothing to remove");
        let rebuilt = set_caption(&CAPTION.replace("<rdf:Alt>", "<rdf:Alt/>").replace(r#"     <rdf:li xml:lang="de-DE">Am Strand</rdf:li>
     <rdf:li xml:lang="x-default">Oma &amp; Opa am Strand</rdf:li>
    </rdf:Alt>
"#, ""), Some("Neu"));
        assert_eq!(read(rebuilt.as_bytes()).caption.as_deref(), Some("Neu"), "{rebuilt}");
    }

    #[test]
    fn caption_and_tags_live_side_by_side() {
        let out = with(&empty_sidecar(), Prop::Caption, &Value::Simple(Some("Hafen".into()))).unwrap();
        let out = with(&out, Prop::Tags, &Value::Bag(vec!["Meer".into()])).unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        assert_eq!(text.matches("xmlns:dc=").count(), 1, "{text}");
        let fields = read(&out);
        assert_eq!(fields.caption.as_deref(), Some("Hafen"));
        assert_eq!(fields.tags, ["Meer"]);
    }
}
