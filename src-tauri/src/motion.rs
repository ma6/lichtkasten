//! Moving photos (#86). Two kinds, both shown as one photo:
//!
//! - **Live Photos** (iPhone): `IMG_1.HEIC` (or `.JPG`) and `IMG_1.MOV` side
//!   by side. `live_pairs` finds them by name; the video then goes along
//!   with its photo wherever the photo goes (trash.rs `own_sidecars`).
//! - **Motion Photos** (Pixel, newer Samsung and others): the video sits
//!   at the end of the JPEG, and the photo's XMP says how long it is
//!   (`Camera:MotionPhoto` with a `Container:Directory`, or the older
//!   `GCamera:MicroVideoOffset`). `embedded_video` reads that; the file is
//!   only ever read. Old Samsung files that say nothing in their XMP are
//!   not recognised.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;

/// Photo extensions a Live Photo has (lower case).
const LIVE_PHOTOS: [&str; 4] = ["heic", "heif", "jpg", "jpeg"];
/// The XMP of a JPEG sits near its start.
const HEAD: usize = 256 * 1024;

fn split(name: &str) -> Option<(String, String)> {
    let (stem, ext) = name.rsplit_once('.')?;
    Some((stem.to_lowercase(), ext.to_lowercase()))
}

/// The Live Photos among `names` of one folder: photo name → its video.
/// A stem with one photo and one `.mov` is a pair; with two photos (HEIC
/// and JPG of the same shot) the HEIC takes the video.
pub fn live_pairs<'a>(names: impl IntoIterator<Item = &'a str>) -> HashMap<String, String> {
    let mut photos: HashMap<String, Vec<(usize, &str)>> = HashMap::new();
    let mut videos: HashMap<String, Vec<&str>> = HashMap::new();
    for name in names {
        if name.starts_with('.') {
            continue;
        }
        let Some((stem, ext)) = split(name) else { continue };
        if let Some(rank) = LIVE_PHOTOS.iter().position(|e| *e == ext) {
            photos.entry(stem).or_default().push((rank, name));
        } else if ext == "mov" {
            videos.entry(stem).or_default().push(name);
        }
    }
    let mut pairs = HashMap::new();
    for (stem, list) in videos {
        let ([video], Some(candidates)) = (list.as_slice(), photos.get_mut(&stem)) else { continue };
        candidates.sort();
        pairs.insert(candidates[0].1.to_owned(), (*video).to_owned());
    }
    pairs
}

/// Where the video of a Motion Photo is: (offset, length) in the file.
pub fn embedded_video(path: &Path) -> Option<(u64, u64)> {
    let lower = path.file_name()?.to_str()?.to_lowercase();
    if !(lower.ends_with(".jpg") || lower.ends_with(".jpeg")) {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut head = vec![0; HEAD.min(len as usize)];
    file.read_exact(&mut head).ok()?;
    let video_len = video_length(&head)?;
    if video_len == 0 || video_len >= len {
        return None;
    }
    let offset = len - video_len;
    // An MP4 starts with a box whose type is `ftyp`.
    let mut kind = [0u8; 8];
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(&mut kind).ok()?;
    (&kind[4..8] == b"ftyp").then_some((offset, video_len))
}

/// The length of the embedded video, as the XMP in `head` says.
fn video_length(head: &[u8]) -> Option<u64> {
    let start = find(head, b"<x:xmpmeta")?;
    let end = find(&head[start..], b"</x:xmpmeta>")? + start + b"</x:xmpmeta>".len();
    let text = std::str::from_utf8(&head[start..end]).ok()?;
    let mut reader = Reader::from_str(text);
    let local = |name: &str| -> String { name.rsplit(':').next().unwrap_or_default().to_owned() };
    let (mut motion, mut micro_offset, mut item_len) = (false, None, None);
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag) => {
                let element = local(tag.name().as_ref());
                let mut attrs: HashMap<String, String> = HashMap::new();
                for a in tag.attributes().flatten() {
                    attrs.insert(local(a.key.as_ref()), a.value.to_string());
                }
                if attrs.get("MotionPhoto").is_some_and(|v| v.trim() == "1") || attrs.get("MicroVideo").is_some_and(|v| v.trim() == "1") {
                    motion = true;
                }
                if let Some(v) = attrs.get("MicroVideoOffset").and_then(|v| v.trim().parse::<u64>().ok()) {
                    micro_offset = Some(v);
                }
                if element == "Item"
                    && attrs.get("Semantic").is_some_and(|s| s == "MotionPhoto")
                    && let Some(v) = attrs.get("Length").and_then(|v| v.trim().parse::<u64>().ok())
                {
                    item_len = Some(v);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !motion {
        return None;
    }
    item_len.or(micro_offset)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}


#[cfg(test)]
pub mod tests {
    use super::*;

    /// A tiny Motion Photo: JPEG bytes with XMP, then an "MP4".
    pub fn motion_photo(google_container: bool) -> Vec<u8> {
        let video = b"\0\0\0\x18ftypmp42\0\0\0\0mp42isommoov-and-more".to_vec();
        let xmp = if google_container {
            format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:Camera="http://ns.google.com/photos/1.0/camera/" xmlns:Container="http://ns.google.com/photos/1.0/container/" xmlns:Item="http://ns.google.com/photos/1.0/container/item/" Camera:MotionPhoto="1" Camera:MotionPhotoVersion="1">
<Container:Directory><rdf:Seq>
<rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0" Item:Padding="0"/></rdf:li>
<rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{}"/></rdf:li>
</rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>"#,
                video.len()
            )
        } else {
            format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" GCamera:MicroVideo="1" GCamera:MicroVideoVersion="1" GCamera:MicroVideoOffset="{}"/></rdf:RDF></x:xmpmeta>"#,
                video.len()
            )
        };
        let mut out = b"\xFF\xD8\xFF\xE1".to_vec();
        out.extend_from_slice(b"http://ns.adobe.com/xap/1.0/\0");
        out.extend_from_slice(xmp.as_bytes());
        out.extend_from_slice(b"...image data...\xFF\xD9");
        out.extend_from_slice(&video);
        out
    }

    #[test]
    fn pairs_live_photos_by_name() {
        let pairs = live_pairs(["IMG_1.HEIC", "IMG_1.MOV", "IMG_2.jpg", "img_2.mov", "IMG_3.jpg", "CLIP.mov", "IMG_4.HEIC", "IMG_4.JPG", "IMG_4.MOV", "IMG_5.dng", "IMG_5.mov"]);
        assert_eq!(pairs.get("IMG_1.HEIC").map(String::as_str), Some("IMG_1.MOV"));
        assert_eq!(pairs.get("IMG_2.jpg").map(String::as_str), Some("img_2.mov"), "case does not matter");
        assert_eq!(pairs.get("IMG_4.HEIC").map(String::as_str), Some("IMG_4.MOV"), "the HEIC takes the video");
        assert!(!pairs.contains_key("IMG_4.JPG"));
        assert_eq!(pairs.len(), 3, "a lone video or a RAW stays apart: {pairs:?}");
    }

    #[test]
    fn finds_the_video_in_motion_photos() {
        let dir = tempfile::tempdir().unwrap();
        for (name, google) in [("PXL_1.MP.jpg", true), ("MVIMG_2.jpg", false)] {
            let bytes = motion_photo(google);
            std::fs::write(dir.path().join(name), &bytes).unwrap();
            let (offset, len) = embedded_video(&dir.path().join(name)).unwrap();
            assert_eq!(&bytes[offset as usize + 4..offset as usize + 8], b"ftyp", "{name}");
            assert_eq!(offset + len, bytes.len() as u64);
        }
    }

    #[test]
    fn plain_photos_and_wrong_lengths_are_no_motion_photos() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"\xFF\xD8 nothing here \xFF\xD9").unwrap();
        assert_eq!(embedded_video(&dir.path().join("a.jpg")), None);
        let wrong = String::from_utf8_lossy(&motion_photo(false)).replace("MicroVideoOffset=\"", "MicroVideoOffset=\"9");
        std::fs::write(dir.path().join("b.jpg"), wrong.as_bytes()).unwrap();
        assert_eq!(embedded_video(&dir.path().join("b.jpg")), None, "the length must point at an MP4");
        std::fs::write(dir.path().join("c.heic"), motion_photo(true)).unwrap();
        assert_eq!(embedded_video(&dir.path().join("c.heic")), None);
    }
}
