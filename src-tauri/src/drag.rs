//! Dragging photos out of the window (#72): into a Finder folder, a mail or
//! an upload field in the browser. Inside the window the page drags with
//! pointer events; when the pointer leaves it, the page hands over to a
//! macOS drag with the files.
//!
//! The drag offers only "copy": the Finder never moves an original, also
//! not on the same disk, and the Trash in the Dock refuses it. Edited
//! photos go out as their edited version, a JPEG rendered into the cache
//! (`drag/`), never next to the original.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use tauri::{AppHandle, Manager};

/// Emitted when a macOS drag ends; the payload says whether something took it.
pub const ENDED_EVENT: &str = "drag://ended";

/// Long edge of the pictures under the pointer, in pixels.
const IMAGE_PX: u32 = 160;
/// Only so many items get their own picture; the rest share the last one.
const IMAGES: usize = 4;

struct Prepared {
    files: Vec<PathBuf>,
    images: Vec<Vec<u8>>,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static PREPARED: Mutex<Option<HashMap<u64, Prepared>>> = Mutex::new(None);

fn drag_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_cache_dir().ok().map(|dir| dir.join("drag"))
}

/// Empties the cache folder of edited versions; at start, when no drag runs.
/// A form in the browser may still read a file after the drop, so this is
/// not done after each drag.
pub fn clear_cache(app: &AppHandle) {
    if let Some(dir) = drag_dir(app) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// The files that go out for `paths`: the original, or the edited version.
fn files_for(paths: &[String], dir: &Path) -> Vec<PathBuf> {
    paths
        .iter()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .enumerate()
        .map(|(i, path)| match crate::edit::export::edited_copy_in(&path, &dir.join(i.to_string())) {
            Ok(Some(edited)) => edited,
            _ => path,
        })
        .collect()
}

/// Gets a drag ready while the pointer is still in the window: renders the
/// edited versions and the pictures under the pointer. Returns its id for
/// `start_native_drag`.
#[tauri::command]
pub async fn prepare_native_drag(app: AppHandle, paths: Vec<String>) -> u64 {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    crate::blocking(move || {
        let dir = drag_dir(&app).unwrap_or_else(std::env::temp_dir).join(id.to_string());
        let files = files_for(&paths, &dir);
        let images = files.iter().take(IMAGES).filter_map(|file| image_of(file)).collect();
        let mut prepared = PREPARED.lock().expect("prepared drags lock");
        let map = prepared.get_or_insert_with(HashMap::new);
        // Only the newest drag is ever started.
        map.retain(|&other, _| other > id.saturating_sub(4));
        map.insert(id, Prepared { files, images });
    })
    .await;
    id
}

/// Of files dragged in from outside, the photos and videos (#75): what the
/// tray or an album can take. Folders and other files are left out.
#[tauri::command]
pub fn media_paths(paths: Vec<String>) -> Vec<String> {
    paths
        .into_iter()
        .filter(|path| {
            let path = Path::new(path);
            path.is_file() && path.file_name().and_then(|n| n.to_str()).and_then(crate::folder::kind_of).is_some()
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn image_of(file: &Path) -> Option<Vec<u8>> {
    let image = crate::thumbs::macos::photo(file, IMAGE_PX).ok()?;
    crate::thumbs::macos::jpeg(&image, 0.8).ok()
}

#[cfg(not(target_os = "macos"))]
fn image_of(_file: &Path) -> Option<Vec<u8>> {
    None
}

/// Starts the macOS drag for a prepared id. False if the mouse button is
/// up already (the drag would have nothing to follow) or nothing is left.
#[tauri::command]
pub async fn start_native_drag(app: AppHandle, window: tauri::WebviewWindow, id: u64) -> bool {
    let Some(prepared) = PREPARED.lock().expect("prepared drags lock").as_mut().and_then(|m| m.remove(&id)) else {
        return false;
    };
    if prepared.files.is_empty() {
        return false;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let handle = app.clone();
    let sent = app.run_on_main_thread(move || {
        let _ = tx.send(macos::begin(&handle, &window, prepared));
    });
    sent.is_ok() && crate::blocking(move || rx.recv().unwrap_or(false)).await
}

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent,
        NSEventModifierFlags, NSEventType, NSImage, NSWindow,
    };
    use objc2_foundation::{NSArray, NSData, NSPoint, NSProcessInfo, NSRect, NSSize, NSString, NSURL};
    use tauri::{AppHandle, Emitter};

    use super::{Prepared, ENDED_EVENT};

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; AppKit calls a
        // dragging source on the main thread only.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "LichtkastenDragSource"]
        #[ivars = AppHandle]
        struct Source;

        unsafe impl NSObjectProtocol for Source {}

        unsafe impl NSDraggingSource for Source {
            /// Copy only, wherever the photos go.
            #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
            fn operation_mask(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
                NSDragOperation::Copy
            }

            #[unsafe(method(draggingSession:endedAtPoint:operation:))]
            fn ended(&self, _session: &NSDraggingSession, _point: NSPoint, operation: NSDragOperation) {
                let _ = self.ivars().emit(ENDED_EVENT, operation != NSDragOperation::None);
            }
        }
    );

    impl Source {
        fn new(mtm: MainThreadMarker, app: AppHandle) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(app);
            // SAFETY: NSObject's init on a freshly allocated object.
            unsafe { msg_send![super(this), init] }
        }
    }

    thread_local! {
        /// The source of the running drag, kept alive until the next one.
        static SOURCE: RefCell<Option<Retained<Source>>> = const { RefCell::new(None) };
    }

    /// Side of the picture under the pointer, in points.
    const SIDE: f64 = 72.0;

    pub(super) fn begin(app: &AppHandle, window: &tauri::WebviewWindow, prepared: Prepared) -> bool {
        let Some(mtm) = MainThreadMarker::new() else { return false };
        if NSEvent::pressedMouseButtons() & 1 == 0 {
            return false;
        }
        let Ok(pointer) = window.ns_window() else { return false };
        // SAFETY: Tauri hands out the window's NSWindow; we are on the main
        // thread and use it only during this call.
        let ns_window: &NSWindow = unsafe { &*pointer.cast() };
        let Some(view) = ns_window.contentView() else { return false };
        let location = ns_window.mouseLocationOutsideOfEventStream();
        let Some(event) = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            NSEventType::LeftMouseDragged,
            location,
            NSEventModifierFlags::empty(),
            NSProcessInfo::processInfo().systemUptime(),
            ns_window.windowNumber(),
            None,
            0,
            1,
            1.0,
        ) else {
            return false;
        };

        let at = view.convertPoint_fromView(location, None);
        let images: Vec<Retained<NSImage>> = prepared
            .images
            .iter()
            .filter_map(|bytes| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes)))
            .collect();
        let items: Vec<Retained<NSDraggingItem>> = prepared
            .files
            .iter()
            .enumerate()
            .filter_map(|(i, file)| {
                let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?));
                let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*url));
                let offset = (i.min(super::IMAGES - 1) as f64) * 6.0;
                let frame = NSRect::new(
                    NSPoint::new(at.x - SIDE / 2.0 + offset, at.y - SIDE / 2.0 - offset),
                    NSSize::new(SIDE, SIDE),
                );
                let image = images.get(i).or(images.last());
                // SAFETY: an NSImage is valid contents for a dragging frame.
                unsafe { item.setDraggingFrame_contents(frame, image.map(|i| -> &AnyObject { i })) };
                Some(item)
            })
            .collect();
        if items.is_empty() {
            return false;
        }

        let source = Source::new(mtm, app.clone());
        let _session =
            view.beginDraggingSessionWithItems_event_source(&NSArray::from_retained_slice(&items), &event, ProtocolObject::from_ref(&*source));
        SOURCE.with(|s| *s.borrow_mut() = Some(source));
        true
    }
}

#[cfg(not(target_os = "macos"))]
mod macos {
    use super::Prepared;

    pub(super) fn begin(_app: &tauri::AppHandle, _window: &tauri::WebviewWindow, _prepared: Prepared) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{files_for, media_paths};

    #[test]
    fn takes_photos_and_videos_from_outside_but_no_folders() {
        let dir = std::env::temp_dir().join(format!("lk-media-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Urlaub.jpg")).unwrap();
        for name in ["a.JPG", "b.mov", "c.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let paths = ["a.JPG", "b.mov", "c.txt", "Urlaub.jpg", "gone.jpg"].map(|n| dir.join(n).to_string_lossy().into_owned());
        let media = media_paths(paths.to_vec());
        assert_eq!(media, paths[..2].to_vec());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unedited_photos_go_out_as_they_are_and_missing_ones_not_at_all() {
        let dir = std::env::temp_dir().join(format!("lk-drag-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("a.jpg");
        std::fs::write(&photo, b"not really a photo").unwrap();
        let paths = vec![photo.to_string_lossy().into_owned(), dir.join("gone.jpg").to_string_lossy().into_owned()];
        assert_eq!(files_for(&paths, &dir.join("out")), vec![photo]);
        assert!(!dir.join("out").exists(), "nothing rendered for an unedited photo");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
