//! Whether a photo says it was made or edited with AI (#39), for the info
//! panel. Generators mark their images with the IPTC "digital source type"
//! (trainedAlgorithmicMedia, compositeWithTrainedAlgorithmicMedia), either
//! in the XMP packet (Midjourney, Gemini, Image Playground) or in a C2PA
//! manifest (ChatGPT, Firefly, Pixel), where it is plain text in CBOR.
//! Stable Diffusion writes neither, but leaves its settings in PNG text
//! chunks. So one byte search finds them all, in every format, without
//! parsing JUMBF or ISO boxes.
//!
//! Signatures are not checked: this is a hint from the file, not proof.
//! Only reads; the photo is never opened for writing.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AiKind {
    /// Made by an AI as a whole.
    Generated,
    /// A photo with parts made by an AI (Generative Fill, Magic Editor).
    Edited,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiInfo {
    pub kind: AiKind,
    /// The app or service, if the file names it: "ChatGPT", "Google AI".
    pub tool: Option<String>,
}

const GENERATED: &[u8] = b"digitalsourcetype/trainedAlgorithmicMedia";
const EDITED: &[u8] = b"digitalsourcetype/compositeWithTrainedAlgorithmicMedia";
/// PNG text chunks (type and keyword): Automatic1111 and Forge, ComfyUI.
const STABLE_DIFFUSION: &[&[u8]] = &[b"tEXtparameters\0", b"iTXtparameters\0"];
const COMFY_UI: &[&[u8]] = &[b"tEXtprompt\0", b"tEXtworkflow\0", b"iTXtprompt\0", b"iTXtworkflow\0"];
/// CBOR text keys of a C2PA claim (with their header byte).
const CLAIM_GENERATOR_INFO: &[u8] = b"\x74claim_generator_info";
const CLAIM_GENERATOR: &[u8] = b"\x6fclaim_generator";
const CBOR_NAME: &[u8] = b"\x64name";
/// XMP: who to credit ("Made with Google AI"), the app that wrote it.
const CREDIT: &[&[u8]] = &[b"photoshop:Credit=\"", b"<photoshop:Credit>"];
const CREATOR_TOOL: &[&[u8]] = &[b"xmp:CreatorTool=\"", b"<xmp:CreatorTool>"];

/// Longest value read after a key, in bytes.
const MAX_VALUE: usize = 100;
const CHUNK: usize = 1 << 20;
/// Bytes kept from the end of one chunk for the next: a key and its value.
const OVERLAP: usize = 512;
/// Files are searched this far at most.
const MAX_BYTES: u64 = 64 << 20;

/// What has been found so far; `feed` takes the file in pieces.
#[derive(Default)]
struct Scanner {
    generated: bool,
    edited: bool,
    stable_diffusion: Option<&'static str>,
    c2pa_tool: Option<String>,
    credit: Option<String>,
    creator_tool: Option<String>,
}

impl Scanner {
    fn feed(&mut self, bytes: &[u8]) {
        self.generated |= contains(bytes, GENERATED);
        self.edited |= contains(bytes, EDITED);
        if self.stable_diffusion.is_none() {
            if STABLE_DIFFUSION.iter().any(|p| contains(bytes, p)) {
                self.stable_diffusion = Some("Stable Diffusion");
            } else if COMFY_UI.iter().any(|p| contains(bytes, p)) {
                self.stable_diffusion = Some("ComfyUI");
            }
        }
        if self.c2pa_tool.is_none() {
            self.c2pa_tool = c2pa_tool(bytes);
        }
        if self.credit.is_none() {
            self.credit = CREDIT.iter().find_map(|k| xmp_value(bytes, k));
        }
        if self.creator_tool.is_none() {
            self.creator_tool = CREATOR_TOOL.iter().find_map(|k| xmp_value(bytes, k));
        }
    }

    /// Everything wanted is known: no need to read on.
    fn done(&self) -> bool {
        (self.generated || self.stable_diffusion.is_some()) && self.c2pa_tool.is_some()
    }

    fn finish(self) -> Option<AiInfo> {
        let kind = if self.generated || self.stable_diffusion.is_some() {
            AiKind::Generated
        } else if self.edited {
            AiKind::Edited
        } else {
            return None;
        };
        let credit = self.credit.map(|c| c.strip_prefix("Made with ").map(str::to_owned).unwrap_or(c));
        let tool = self
            .c2pa_tool
            .or(self.stable_diffusion.map(str::to_owned))
            .or(credit)
            .or(self.creator_tool);
        Some(AiInfo { kind, tool })
    }
}

/// The AI note in a whole file's bytes.
#[cfg(test)]
fn scan(bytes: &[u8]) -> Option<AiInfo> {
    let mut scanner = Scanner::default();
    scanner.feed(bytes);
    scanner.finish()
}

/// The AI note of a photo, from the file or else its sidecar (an app may
/// keep it there for RAW files).
pub fn ai_of(path: &Path) -> Option<AiInfo> {
    if let Some(info) = scan_file(path) {
        return Some(info);
    }
    let dir = path.parent()?;
    let name = path.file_name()?.to_str()?;
    let own = crate::sidecar::own_path(dir, name);
    let foreign = crate::sidecar::foreign_path(dir, name);
    [Some(own), foreign].into_iter().flatten().filter(|p| p.is_file()).find_map(|p| scan_file(&p))
}

fn scan_file(path: &Path) -> Option<AiInfo> {
    let file = File::open(path).ok()?;
    let mut reader = file.take(MAX_BYTES);
    let mut scanner = Scanner::default();
    let mut buffer = vec![0u8; OVERLAP + CHUNK];
    let mut kept = 0;
    loop {
        let read = match reader.read(&mut buffer[kept..]) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let filled = kept + read;
        scanner.feed(&buffer[..filled]);
        if scanner.done() {
            break;
        }
        kept = OVERLAP.min(filled);
        buffer.copy_within(filled - kept..filled, 0);
    }
    scanner.finish()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    memchr::memmem::find(haystack, needle)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    find(haystack, needle).is_some()
}

/// The app named in a C2PA claim: the first `name` in
/// `claim_generator_info`, else `claim_generator` ("ChatGPT/1.0 c2pa-rs").
fn c2pa_tool(bytes: &[u8]) -> Option<String> {
    if let Some(at) = find(bytes, CLAIM_GENERATOR_INFO) {
        let rest = &bytes[at + CLAIM_GENERATOR_INFO.len()..];
        let window = &rest[..rest.len().min(64)];
        if let Some(name) = find(window, CBOR_NAME).and_then(|n| cbor_text(&rest[n + CBOR_NAME.len()..])) {
            return Some(tidy_tool(&name)).filter(|t| !t.is_empty());
        }
    }
    let at = find(bytes, CLAIM_GENERATOR)?;
    let text = cbor_text(&bytes[at + CLAIM_GENERATOR.len()..])?;
    Some(tidy_tool(&text)).filter(|t| !t.is_empty())
}

/// A CBOR text string at the start of `bytes` (major type 3), if short.
fn cbor_text(bytes: &[u8]) -> Option<String> {
    let first = *bytes.first()?;
    if first >> 5 != 3 {
        return None;
    }
    let (len, start) = match first & 0x1f {
        n @ 0..=23 => (n as usize, 1),
        24 => (*bytes.get(1)? as usize, 2),
        25 => (u16::from_be_bytes([*bytes.get(1)?, *bytes.get(2)?]) as usize, 3),
        _ => return None,
    };
    if len > MAX_VALUE * 2 {
        return None;
    }
    let text = std::str::from_utf8(bytes.get(start..start + len)?).ok()?;
    Some(text.to_owned())
}

/// "ChatGPT/1.0 c2pa-rs/0.31" → "ChatGPT"; "Adobe_Firefly" → "Adobe Firefly".
fn tidy_tool(text: &str) -> String {
    let name = text.split('/').next().unwrap_or(text);
    let name: String = name.chars().take(MAX_VALUE).collect();
    name.replace('_', " ").trim().to_owned()
}

/// An XMP value after `key` (attribute `key="` or element `<key>`), with
/// the common entities resolved.
fn xmp_value(bytes: &[u8], key: &[u8]) -> Option<String> {
    let at = find(bytes, key)? + key.len();
    let rest = &bytes[at..bytes.len().min(at + MAX_VALUE * 2)];
    let end = rest.iter().position(|&b| b == b'"' || b == b'<')?;
    let text = std::str::from_utf8(&rest[..end]).ok()?;
    let text = text
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(MAX_VALUE).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const IPTC: &str = "http://cv.iptc.org/newscodes/digitalsourcetype/";

    fn xmp(body: &str) -> Vec<u8> {
        format!(
            "\u{ff}\u{d8}<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF><rdf:Description {body}/></rdf:RDF></x:xmpmeta>"
        )
        .into_bytes()
    }

    /// A CBOR text string, as C2PA writes it.
    fn text(s: &str) -> Vec<u8> {
        let mut out = if s.len() < 24 { vec![0x60 | s.len() as u8] } else { vec![0x78, s.len() as u8] };
        out.extend_from_slice(s.as_bytes());
        out
    }

    #[test]
    fn finds_the_iptc_mark_in_xmp() {
        let bytes = xmp(&format!("Iptc4xmpExt:DigitalSourceType=\"{IPTC}trainedAlgorithmicMedia\""));
        assert_eq!(scan(&bytes), Some(AiInfo { kind: AiKind::Generated, tool: None }));
    }

    #[test]
    fn names_google_from_the_credit() {
        let bytes = xmp(&format!(
            "photoshop:Credit=\"Made with Google AI\" Iptc4xmpExt:DigitalSourceType=\"{IPTC}trainedAlgorithmicMedia\""
        ));
        assert_eq!(scan(&bytes).unwrap().tool.as_deref(), Some("Google AI"));
    }

    #[test]
    fn reads_a_c2pa_claim() {
        let mut bytes = b"\xff\xd8\xff\xebjumbc2pa".to_vec();
        bytes.extend(text("claim_generator_info"));
        bytes.extend([0x81, 0xa2]);
        bytes.extend(text("name"));
        bytes.extend(text("ChatGPT"));
        bytes.extend(text("version"));
        bytes.extend(text("1.0"));
        bytes.extend(text("digitalSourceType"));
        bytes.extend(text(&format!("{IPTC}trainedAlgorithmicMedia")));
        assert_eq!(scan(&bytes), Some(AiInfo { kind: AiKind::Generated, tool: Some("ChatGPT".into()) }));
    }

    #[test]
    fn tells_edited_from_generated() {
        let mut bytes = b"c2pa".to_vec();
        bytes.extend(text("claim_generator"));
        bytes.extend(text("Adobe_Photoshop/25.0 adobe_c2pa/0.7"));
        bytes.extend(text(&format!("{IPTC}compositeWithTrainedAlgorithmicMedia")));
        assert_eq!(scan(&bytes), Some(AiInfo { kind: AiKind::Edited, tool: Some("Adobe Photoshop".into()) }));
    }

    #[test]
    fn knows_stable_diffusion_and_comfy_ui() {
        let a1111 = b"\x89PNG\r\n\x1a\n\0\0\0\x20tEXtparameters\0a cat, Steps: 20".to_vec();
        assert_eq!(scan(&a1111), Some(AiInfo { kind: AiKind::Generated, tool: Some("Stable Diffusion".into()) }));
        let comfy = b"\x89PNG\r\n\x1a\n\0\0\0\x20tEXtprompt\0{\"3\":{}}".to_vec();
        assert_eq!(scan(&comfy).unwrap().tool.as_deref(), Some("ComfyUI"));
    }

    #[test]
    fn says_nothing_about_a_plain_photo() {
        let bytes = xmp("xmp:CreatorTool=\"iPhone 14\" xmp:Rating=\"3\"");
        assert_eq!(scan(&bytes), None);
        assert_eq!(scan(b"a word: parameters in a text"), None);
    }

    #[test]
    fn finds_a_mark_across_chunk_borders_and_in_sidecars() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("big.jpg");
        let mark = format!("Iptc4xmpExt:DigitalSourceType=\"{IPTC}trainedAlgorithmicMedia\"");
        let mut bytes = vec![b'x'; CHUNK - 20];
        bytes.extend(mark.as_bytes());
        bytes.extend(vec![b'y'; 1000]);
        std::fs::write(&photo, &bytes).unwrap();
        assert_eq!(ai_of(&photo).map(|a| a.kind), Some(AiKind::Generated));

        let plain = dir.path().join("plain.jpg");
        std::fs::write(&plain, b"\xff\xd8 nothing").unwrap();
        assert_eq!(ai_of(&plain), None);
        std::fs::write(dir.path().join("plain.jpg.xmp"), xmp(&mark)).unwrap();
        assert_eq!(ai_of(&plain).map(|a| a.kind), Some(AiKind::Generated));
    }

    /// How long a photo without any mark takes: the whole 64 MB are read.
    #[test]
    #[ignore = "timing, run with --release --ignored"]
    fn scans_a_large_file_quickly() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("large.jpg");
        let bytes: Vec<u8> = (0..(64u32 << 20)).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
        std::fs::write(&photo, &bytes).unwrap();
        let start = std::time::Instant::now();
        assert_eq!(ai_of(&photo), None);
        println!("64 MB in {:?}", start.elapsed());
    }
}
