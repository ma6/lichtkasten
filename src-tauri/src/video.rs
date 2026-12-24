//! Videos in the single view (#15): `lk-video://localhost/<encoded path>`
//! streams the file to WebKit's player in the pieces it asks for (HTTP
//! Range, answered with 206), so a long film never sits in memory whole.
//! Only files Lichtkasten lists as videos are served, and only read.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use tauri::http::{Request, Response, StatusCode};
use tauri::UriSchemeResponder;

pub const SCHEME: &str = "lk-video";

/// The most one answer carries when the player asks for "everything from
/// here on": it asks again for the rest.
const CHUNK: u64 = 4 * 1024 * 1024;

/// The bytes `bytes=a-b`, `bytes=a-` or `bytes=-n` of a file of `len`
/// bytes, as an inclusive range; None if the header asks for nothing there.
pub fn parse_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    // Several ranges at once are not used by players: take the first.
    let first = spec.split(',').next()?.trim();
    let (from, to) = first.split_once('-')?;
    if len == 0 {
        return None;
    }
    let (start, end) = match (from.trim(), to.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (len.saturating_sub(n), len - 1)
        }
        (a, "") => {
            let a: u64 = a.parse().ok()?;
            (a, (a + CHUNK - 1).min(len - 1))
        }
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(len - 1)),
    };
    (start <= end && start < len).then_some((start, end))
}

fn mime_of(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("mov") => "video/quicktime",
        _ => "video/mp4",
    }
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).expect("valid response")
}

pub fn serve(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let Some(path) = crate::thumbs::absolute_path(request.uri().path()) else { return status(StatusCode::BAD_REQUEST) };
    // `?motion=1`: the video inside a Motion Photo (#86), as if it were a file of its own.
    let embedded = request.uri().query().is_some_and(|q| q.split('&').any(|p| p == "motion=1"));
    let (base, len, mime) = if embedded {
        if !path.is_file() {
            return status(StatusCode::NOT_FOUND);
        }
        match crate::motion::embedded_video(&path) {
            Some((offset, len)) => (offset, len, "video/mp4"),
            None => return status(StatusCode::UNSUPPORTED_MEDIA_TYPE),
        }
    } else {
        let is_video = path.file_name().and_then(|n| n.to_str()).and_then(crate::folder::kind_of).is_some_and(|k| k.is_video());
        if !is_video {
            return status(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let Ok(len) = std::fs::metadata(&path).map(|m| m.len()) else { return status(StatusCode::NOT_FOUND) };
        (0, len, mime_of(&path))
    };
    let Ok(mut file) = File::open(&path) else { return status(StatusCode::NOT_FOUND) };
    let range = request.headers().get("range").and_then(|h| h.to_str().ok());
    let (start, end, partial) = match range {
        Some(header) => match parse_range(header, len) {
            Some((start, end)) => (start, end, true),
            None => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("Content-Range", format!("bytes */{len}"))
                    .body(Vec::new())
                    .expect("valid response");
            }
        },
        // Without Range the player only wants to know what it is: the first piece.
        None => (0, len.saturating_sub(1).min(CHUNK - 1), len > CHUNK),
    };
    let mut body = vec![0; if len == 0 { 0 } else { (end - start + 1) as usize }];
    if file.seek(SeekFrom::Start(base + start)).and_then(|_| file.read_exact(&mut body)).is_err() {
        return status(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let mut response = Response::builder()
        .status(if partial { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK })
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", body.len().to_string());
    if partial {
        response = response.header("Content-Range", format!("bytes {start}-{end}/{len}"));
    }
    response.body(body).expect("valid response")
}

/// The handler for the scheme, off the main thread.
pub fn handle(request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    tauri::async_runtime::spawn_blocking(move || responder.respond(serve(&request)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ranges_players_ask_for() {
        assert_eq!(parse_range("bytes=0-1", 100), Some((0, 1)));
        assert_eq!(parse_range("bytes=10-", 100), Some((10, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=50-500", 100), Some((50, 99)), "the end is cut to the file");
        assert_eq!(parse_range("bytes=0-", 10 * CHUNK), Some((0, CHUNK - 1)), "open ranges come in pieces");
        assert_eq!(parse_range("bytes=100-", 100), None, "past the end");
        assert_eq!(parse_range("bytes=5-2", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
        assert_eq!(parse_range("bytes=0-1", 0), None);
    }

    #[test]
    fn serves_pieces_of_videos_only() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("a.mp4");
        std::fs::write(&video, b"0123456789").unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"x").unwrap();
        let get = |name: &str, range: Option<&str>| {
            let path = dir.path().join(name);
            let encoded: String = path.to_str().unwrap().bytes().map(|b| format!("%{b:02X}")).collect();
            let mut request = Request::builder().uri(format!("lk-video://localhost/{encoded}"));
            if let Some(range) = range {
                request = request.header("Range", range);
            }
            serve(&request.body(Vec::new()).unwrap())
        };
        let piece = get("a.mp4", Some("bytes=2-4"));
        assert_eq!(piece.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(piece.body(), b"234");
        assert_eq!(piece.headers()["Content-Range"], "bytes 2-4/10");
        let whole = get("a.mp4", None);
        assert_eq!(whole.status(), StatusCode::OK);
        assert_eq!(whole.body(), b"0123456789");
        assert_eq!(get("a.mp4", Some("bytes=20-")).status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(get("a.jpg", None).status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(get("gone.mp4", None).status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn serves_the_video_inside_a_motion_photo() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = crate::motion::tests::motion_photo(true);
        let photo = dir.path().join("PXL_1.MP.jpg");
        std::fs::write(&photo, &bytes).unwrap();
        let (offset, len) = crate::motion::embedded_video(&photo).unwrap();
        let encoded: String = photo.to_str().unwrap().bytes().map(|b| format!("%{b:02X}")).collect();
        let get = |range: Option<&str>, query: &str| {
            let mut request = Request::builder().uri(format!("lk-video://localhost/{encoded}{query}"));
            if let Some(range) = range {
                request = request.header("Range", range);
            }
            serve(&request.body(Vec::new()).unwrap())
        };
        let whole = get(None, "?motion=1");
        assert_eq!(whole.status(), StatusCode::OK);
        assert_eq!(whole.body(), &bytes[offset as usize..]);
        assert_eq!(whole.headers()["Content-Type"], "video/mp4");
        let piece = get(Some("bytes=4-7"), "?motion=1");
        assert_eq!(piece.body(), b"ftyp");
        assert_eq!(piece.headers()["Content-Range"], format!("bytes 4-7/{len}"));
        assert_eq!(get(None, "").status(), StatusCode::UNSUPPORTED_MEDIA_TYPE, "the photo itself is no video");
        assert_eq!(std::fs::read(&photo).unwrap(), bytes, "only read");
    }
}
