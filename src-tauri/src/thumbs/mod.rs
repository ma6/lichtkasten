//! Thumbnails for the grid (#6): made by the platform's ImageBackend, kept
//! in the cache, handed to the WebView over the lk-thumb scheme.
//!
//! The grid asks for `lk-thumb://localhost/<encoded path>?s=320&m=<mtime>`
//! (convertFileSrc). A cached thumbnail is answered at once; otherwise the
//! request waits in the queue for a worker. `m` only keeps the WebView
//! from showing an old thumbnail after the photo changed.

mod backend;
mod cache;
#[cfg(target_os = "macos")]
mod macos;
mod queue;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::http::{Request, Response, StatusCode};
use tauri::{AppHandle, Manager, UriSchemeResponder};

use backend::ImageBackend;
use cache::{Cache, Slot, SIZES};
use queue::Queue;

use crate::folder;

pub const SCHEME: &str = "lk-thumb";

pub struct Thumbs {
    cache: Cache,
    queue: Queue<UriSchemeResponder>,
    /// Thumbnails that could not be made, by slot key: not tried again
    /// until the file changes or the app restarts.
    failed: Mutex<HashSet<u64>>,
}

impl Thumbs {
    /// Starts one worker per core (at most eight: beyond that the disk,
    /// not the processor, is the limit).
    pub fn start(cache_dir: PathBuf) -> Arc<Thumbs> {
        let thumbs = Arc::new(Thumbs { cache: Cache::new(cache_dir), queue: Queue::new(), failed: Mutex::default() });
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
        for i in 0..workers {
            let thumbs = Arc::clone(&thumbs);
            let backend = backend::system();
            std::thread::Builder::new()
                .name(format!("thumbs-{i}"))
                .spawn(move || thumbs.work(backend.as_ref()))
                .expect("thumbnail worker");
        }
        thumbs
    }

    fn work(&self, backend: &dyn ImageBackend) -> ! {
        loop {
            let job = self.queue.next();
            let result = match self.cache.read(&job.slot) {
                Some(jpeg) => Ok(jpeg),
                None => backend.thumbnail(&job.path, job.kind, job.size),
            };
            let response = match result {
                Ok(jpeg) => {
                    first_thumbnail_served();
                    // A full disk only costs the cache, never the answer.
                    let _ = self.cache.write(&job.slot, &jpeg);
                    jpeg_response(jpeg)
                }
                Err(_) => {
                    self.failed.lock().expect("failed lock").insert(job.slot.key);
                    status(StatusCode::UNSUPPORTED_MEDIA_TYPE)
                }
            };
            for waiter in job.waiters {
                waiter.respond(response.clone());
            }
        }
    }

    fn serve(&self, request: &Request<Vec<u8>>, responder: UriSchemeResponder) {
        let Some((path, size)) = parse(request.uri().path(), request.uri().query()) else {
            return responder.respond(status(StatusCode::BAD_REQUEST));
        };
        let Some(kind) = path.file_name().and_then(|n| n.to_str()).and_then(folder::kind_of) else {
            return responder.respond(status(StatusCode::UNSUPPORTED_MEDIA_TYPE));
        };
        let slot: Slot = match self.cache.slot(&path, size) {
            Ok(slot) => slot,
            Err(_) => return responder.respond(status(StatusCode::NOT_FOUND)),
        };
        if self.failed.lock().expect("failed lock").contains(&slot.key) {
            return responder.respond(status(StatusCode::UNSUPPORTED_MEDIA_TYPE));
        }
        match self.cache.read(&slot) {
            Some(jpeg) => {
                first_thumbnail_served();
                responder.respond(jpeg_response(jpeg))
            }
            None => self.queue.push(path, kind, size, slot, responder),
        }
    }
}

/// The handler for the lk-thumb scheme. Runs the file work off the main
/// thread; answers 503 if the thumbnails are not set up yet.
pub fn handle(app: &AppHandle, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let Some(thumbs) = app.try_state::<Arc<Thumbs>>().map(|s| Arc::clone(&s)) else {
        return responder.respond(status(StatusCode::SERVICE_UNAVAILABLE));
    };
    tauri::async_runtime::spawn_blocking(move || thumbs.serve(&request, responder));
}

/// What the grid shows now, in reading order (paths of the rendered
/// cells). Requests for photos that scrolled away are answered with 410.
#[tauri::command]
pub fn thumbs_visible(app: AppHandle, paths: Vec<String>) {
    let Some(thumbs) = app.try_state::<Arc<Thumbs>>() else { return };
    for waiter in thumbs.queue.set_visible(paths.into_iter().map(PathBuf::from).collect()) {
        waiter.respond(status(StatusCode::GONE));
    }
}

fn jpeg_response(jpeg: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .header("Content-Type", "image/jpeg")
        // The URL carries the mtime: a changed photo gets a new URL.
        .header("Cache-Control", "max-age=86400")
        .body(jpeg)
        .expect("valid response")
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).expect("valid response")
}

/// `/<percent-encoded absolute path>` and `s=<size>` from the URL.
fn parse(uri_path: &str, query: Option<&str>) -> Option<(PathBuf, u32)> {
    let path = PathBuf::from(percent_decode(uri_path.strip_prefix('/')?)?);
    if !path.is_absolute() {
        return None;
    }
    let size = query?
        .split('&')
        .find_map(|pair| pair.strip_prefix("s="))
        .and_then(|s| s.parse().ok())
        .filter(|s| SIZES.contains(s))?;
    Some((path, size))
}

/// Decodes what encodeURIComponent made. None for broken escapes or
/// bytes that are not UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Debug builds print how long the first thumbnail of a folder took,
/// measured from scan_folder (the target: under half a second).
#[cfg(debug_assertions)]
static SCAN_STARTED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

pub fn scan_started() {
    #[cfg(debug_assertions)]
    {
        *SCAN_STARTED.lock().expect("timer lock") = Some(std::time::Instant::now());
    }
}

fn first_thumbnail_served() {
    #[cfg(debug_assertions)]
    if let Some(started) = SCAN_STARTED.lock().expect("timer lock").take() {
        eprintln!("erstes Vorschaubild nach {} ms", started.elapsed().as_millis());
    }
}

/// The thumbnail cache folder, ~/Library/Caches/<identifier>/thumbs.
pub fn cache_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_cache_dir()?.join("thumbs"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_convert_file_src_makes() {
        // encodeURIComponent("/Users/a/Urlaub 2023/Bild ä#1.jpg")
        let uri = "/%2FUsers%2Fa%2FUrlaub%202023%2FBild%20%C3%A4%231.jpg";
        assert_eq!(
            parse(uri, Some("s=320&m=17")),
            Some((PathBuf::from("/Users/a/Urlaub 2023/Bild ä#1.jpg"), 320))
        );
        assert_eq!(parse(uri, Some("m=17&s=640")).map(|(_, s)| s), Some(640));
    }

    #[test]
    fn refuses_odd_requests() {
        let uri = "/%2Fa.jpg";
        assert_eq!(parse(uri, None), None, "no size");
        assert_eq!(parse(uri, Some("s=1000")), None, "size we do not make");
        assert_eq!(parse("/a.jpg", Some("s=320")), None, "relative path");
        assert_eq!(parse("/%2Fa%2.jpg", Some("s=320")), None, "broken escape");
        assert_eq!(parse("/%2F%FF.jpg", Some("s=320")), None, "not UTF-8");
    }
}
