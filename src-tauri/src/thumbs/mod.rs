//! Thumbnails for the grid (#6): made by the platform's ImageBackend, kept
//! in the cache, handed to the WebView over the lk-thumb scheme.
//!
//! The grid asks for `lk-thumb://localhost/<encoded path>?s=320&m=<mtime>`
//! (convertFileSrc). A cached thumbnail is answered at once; otherwise the
//! request waits in the queue for a worker. `m` only keeps the WebView
//! from showing an old thumbnail after the photo changed.
//!
//! The single view (#7) asks for `lk-image://localhost/<encoded path>?s=…`
//! the same way. Formats WebKit shows itself go out as they are on disk;
//! the others (HEIC, TIFF, RAW) are turned into a JPEG by the backend,
//! at screen size or full size, and cached like thumbnails. These never
//! wait in the thumbnail queue: the photo looked at comes first.
//!
//! An edited photo (#20) carries `e=<recipe hash>` in both URLs: it is then
//! rendered with its recipe (edit/), never sent as it is on disk, and its
//! cache slot depends on the recipe too.

pub(crate) mod backend;
mod cache;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
mod queue;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::http::{Request, Response, StatusCode};
use tauri::{AppHandle, Manager, UriSchemeResponder};

use backend::ImageBackend;
use cache::{Cache, Slot, SIZES};
use queue::Queue;

use crate::{edit, folder};

pub const SCHEME: &str = "lk-thumb";
pub const IMAGE_SCHEME: &str = "lk-image";

/// Long edges the single view may ask for: the window's long edge times
/// the screen scale, rounded up to one of these, so a few cached copies
/// serve every window size.
const RENDITION_SIZES: [u32; 4] = [1280, 2560, 3840, 5120];
/// The cache size of a full-size rendition.
const FULL: u32 = 0;
/// Shown by WebKit as they are, with EXIF orientation: sent unchanged.
const WEB_FORMATS: [(&str, &str); 5] = [
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("png", "image/png"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
];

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
            let result = match (self.cache.read(&job.slot), &job.recipe) {
                (Some(jpeg), _) => Ok(jpeg),
                (None, Some(recipe)) => edit::render(&job.path, recipe, Some(job.size), edit::Use::Thumbnail),
                (None, None) => backend.thumbnail(&job.path, job.kind, job.size),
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
        let query = request.uri().query();
        let Some((path, size)) = parse(request.uri().path(), query) else {
            return responder.respond(status(StatusCode::BAD_REQUEST));
        };
        let Some(kind) = path.file_name().and_then(|n| n.to_str()).and_then(folder::kind_of) else {
            return responder.respond(status(StatusCode::UNSUPPORTED_MEDIA_TYPE));
        };
        let recipe = recipe_for(&path, query).filter(|_| !kind.is_video());
        let slot: Slot = match self.cache.slot(&path, size, recipe.as_ref().map_or(0, |r| r.hash())) {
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
            None => self.queue.push(path, kind, size, slot, recipe, responder),
        }
    }
}

impl Thumbs {
    fn serve_image(&self, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
        let Some((path, size)) = parse_image(request.uri().path(), request.uri().query()) else {
            return status(StatusCode::BAD_REQUEST);
        };
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return status(StatusCode::BAD_REQUEST);
        };
        match folder::kind_of(name) {
            Some(kind) if !kind.is_video() => {}
            _ => return status(StatusCode::UNSUPPORTED_MEDIA_TYPE),
        }
        let recipe = recipe_for(&path, request.uri().query());
        if let (Some(mime), None) = (web_format(name), &recipe) {
            return match std::fs::read(&path) {
                Ok(bytes) => image_response(bytes, mime),
                Err(_) => status(StatusCode::NOT_FOUND),
            };
        }
        let edit = recipe.as_ref().map_or(0, |r| r.hash());
        let Ok(slot) = self.cache.slot(&path, size, edit) else { return status(StatusCode::NOT_FOUND) };
        if let Some(jpeg) = self.cache.read(&slot) {
            return image_response(jpeg, "image/jpeg");
        }
        let max_px = (size != FULL).then_some(size);
        let made = match &recipe {
            Some(recipe) => edit::render(&path, recipe, max_px, edit::Use::Rendition),
            None => backend::system().rendition(&path, max_px),
        };
        match made {
            Ok(jpeg) => {
                let _ = self.cache.write(&slot, &jpeg);
                image_response(jpeg, "image/jpeg")
            }
            Err(_) => status(StatusCode::UNSUPPORTED_MEDIA_TYPE),
        }
    }
}

/// The handler for the lk-image scheme, off the main thread.
pub fn handle_image(app: &AppHandle, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let Some(thumbs) = app.try_state::<Arc<Thumbs>>().map(|s| Arc::clone(&s)) else {
        return responder.respond(status(StatusCode::SERVICE_UNAVAILABLE));
    };
    tauri::async_runtime::spawn_blocking(move || responder.respond(thumbs.serve_image(&request)));
}

/// Width and height of a photo as shown, for the zoom of the single view
/// (the photo it shows may be smaller than the original), after its edit.
/// None if unknown.
#[tauri::command]
pub async fn photo_size(path: String) -> Option<(u32, u32)> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = std::path::Path::new(&path);
        let (w, h) = backend::system().size(path)?;
        Some(edit::recipe_of(path).map_or((w, h), |r| r.shown_size(w, h)))
    })
    .await
    .ok()
    .flatten()
}

/// EXIF and GPS details of a photo for the info panel (#8). None for
/// videos and files ImageIO cannot read.
#[tauri::command]
pub async fn photo_info(path: String) -> Option<backend::PhotoInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = std::path::Path::new(&path);
        let mut info = backend::system().info(path)?;
        info.ai = crate::ai::ai_of(path);
        Some(info)
    })
        .await
        .ok()
        .flatten()
}

fn web_format(name: &str) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    WEB_FORMATS.iter().find(|(e, _)| *e == ext).map(|(_, mime)| *mime)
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
    image_response(jpeg, "image/jpeg")
}

fn image_response(bytes: Vec<u8>, mime: &str) -> Response<Vec<u8>> {
    Response::builder()
        .header("Content-Type", mime)
        // The URL carries the mtime: a changed photo gets a new URL.
        .header("Cache-Control", "max-age=86400")
        .body(bytes)
        .expect("valid response")
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).expect("valid response")
}

/// `/<percent-encoded absolute path>` and `s=<size>` from the URL.
fn parse(uri_path: &str, query: Option<&str>) -> Option<(PathBuf, u32)> {
    let path = absolute_path(uri_path)?;
    let size = size_param(query)?.parse().ok().filter(|s| SIZES.contains(s))?;
    Some((path, size))
}

/// Like parse, for lk-image: `s=<one of RENDITION_SIZES>` or `s=full`.
fn parse_image(uri_path: &str, query: Option<&str>) -> Option<(PathBuf, u32)> {
    let path = absolute_path(uri_path)?;
    let size = match size_param(query)? {
        "full" => FULL,
        s => s.parse().ok().filter(|s| RENDITION_SIZES.contains(s))?,
    };
    Some((path, size))
}

pub(crate) fn absolute_path(uri_path: &str) -> Option<PathBuf> {
    Some(PathBuf::from(percent_decode(uri_path.strip_prefix('/')?)?)).filter(|p| p.is_absolute())
}

fn size_param(query: Option<&str>) -> Option<&str> {
    query?.split('&').find_map(|pair| pair.strip_prefix("s="))
}

/// The edit recipe of a photo whose URL says it is edited (`e=<hash>`,
/// which only keeps the WebView from showing an old picture). Read from
/// the sidecar, the source of truth: None once the edit is gone.
fn recipe_for(path: &std::path::Path, query: Option<&str>) -> Option<edit::Recipe> {
    query?.split('&').any(|pair| pair.starts_with("e="))
        .then(|| edit::recipe_of(path))
        .flatten()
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

    #[test]
    fn parses_image_requests() {
        let uri = "/%2Fa%2Fb.heic";
        assert_eq!(parse_image(uri, Some("s=2560&m=1")), Some((PathBuf::from("/a/b.heic"), 2560)));
        assert_eq!(parse_image(uri, Some("s=full")), Some((PathBuf::from("/a/b.heic"), FULL)));
        assert_eq!(parse_image(uri, Some("s=320")), None, "thumbnail size");
        assert_eq!(parse_image(uri, None), None, "no size");
        assert_eq!(parse_image("/b.heic", Some("s=full")), None, "relative path");
    }

    #[test]
    fn sends_web_formats_unchanged() {
        assert_eq!(web_format("IMG_1.JPG"), Some("image/jpeg"));
        assert_eq!(web_format("a.webp"), Some("image/webp"));
        assert_eq!(web_format("a.heic"), None);
        assert_eq!(web_format("a.cr3"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn serves_originals_and_renditions() {
        let dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let thumbs = Thumbs { cache: Cache::new(cache.path().to_path_buf()), queue: Queue::new(), failed: Mutex::default() };
        let bmp = dir.path().join("a.bmp");
        std::fs::write(&bmp, macos_test_bmp()).unwrap();
        let get = |name: &str, s: &str| {
            let path = dir.path().join(name);
            let encoded: String = path.to_str().unwrap().bytes().map(|b| format!("%{b:02X}")).collect();
            let request = Request::builder().uri(format!("lk-image://localhost/{encoded}?s={s}")).body(Vec::new()).unwrap();
            thumbs.serve_image(&request)
        };
        std::fs::write(dir.path().join("a.jpg"), b"jpeg bytes").unwrap();
        let original = get("a.jpg", "2560");
        assert_eq!(original.body(), b"jpeg bytes", "JPEG goes out unchanged");
        assert_eq!(original.headers()["Content-Type"], "image/jpeg");

        let rendition = get("a.bmp", "full");
        assert_eq!(rendition.status(), StatusCode::OK);
        assert_eq!(&rendition.body()[..2], &[0xFF, 0xD8], "BMP becomes a JPEG");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "nothing written next to the photos");

        std::fs::write(dir.path().join("a.mov"), b"video").unwrap();
        assert_eq!(get("a.mov", "full").status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(get("gone.heic", "full").status(), StatusCode::NOT_FOUND);
    }

    /// A tiny 24-bit BMP, 4×2 px.
    #[cfg(target_os = "macos")]
    fn macos_test_bmp() -> Vec<u8> {
        let (width, height) = (4u32, 2u32);
        let pixels = width * 3 * height;
        let mut out = Vec::new();
        out.extend(b"BM");
        out.extend((54 + pixels).to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(24u16.to_le_bytes());
        out.extend([0u8; 24]);
        out.extend(std::iter::repeat_n(128u8, pixels as usize));
        out
    }
}
