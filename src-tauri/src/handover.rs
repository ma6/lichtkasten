//! Handing photos to other apps: the clipboard (#115) and the share menu
//! of macOS (#116).
//!
//! What goes out is a copy, as when dragging out (#72): an edited photo as
//! its edited version, a JPEG rendered into the cache (`handover/`), any
//! other file as a clone there, so that "Move Item Here" in the Finder
//! (⌥⌘V) cannot take the original away. A clone takes no time and no space,
//! but works only on the disk the cache is on; from other disks the
//! original's own path goes out, rather than copying large files first.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum HandoverError {
    /// A photo is no longer there (moved or deleted in the Finder).
    NotFound,
    /// The edited version could not be rendered.
    Unreadable,
    Other,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn cache_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_cache_dir().ok().map(|dir| dir.join("handover"))
}

/// Empties the cache folder at start. Not sooner: another app may read the
/// files long after they were pasted or shared.
pub fn clear_cache(app: &AppHandle) {
    if let Some(dir) = cache_dir(app) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// The files that go out for `paths`, each in a folder of its own below
/// `dir`, so equal names from different folders do not meet. All or none.
fn files_for(paths: &[String], dir: &Path) -> Result<Vec<PathBuf>, HandoverError> {
    if paths.is_empty() || paths.iter().any(|p| !Path::new(p).is_file()) {
        return Err(HandoverError::NotFound);
    }
    paths
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let path = Path::new(path);
            let own = dir.join(i.to_string());
            match crate::edit::export::edited_copy_in(path, &own) {
                Ok(Some(edited)) => Ok(edited),
                Ok(None) => Ok(clone_in(path, &own).unwrap_or_else(|| path.to_path_buf())),
                Err(_) => Err(HandoverError::Unreadable),
            }
        })
        .collect()
}

/// An APFS clone of the file in `dir`; None where that does not work.
#[cfg(target_os = "macos")]
fn clone_in(path: &Path, dir: &Path) -> Option<PathBuf> {
    use std::ffi::CString;
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::ffi::OsStrExt;

    /// Only a placeholder is on the disk (iCloud, Nextcloud): not to be cloned.
    const SF_DATALESS: u32 = 0x4000_0000;
    if std::fs::metadata(path).ok()?.st_flags() & SF_DATALESS != 0 {
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;
    let target = dir.join(path.file_name()?);
    let from = CString::new(path.as_os_str().as_bytes()).ok()?;
    let to = CString::new(target.as_os_str().as_bytes()).ok()?;
    // SAFETY: both are NUL-terminated paths that outlive the calls.
    unsafe {
        if libc::clonefile(from.as_ptr(), to.as_ptr(), 0) != 0 {
            return None;
        }
        // A locked original gives a locked clone, which could not be deleted.
        libc::chflags(to.as_ptr(), 0);
    }
    Some(target)
}

#[cfg(not(target_os = "macos"))]
fn clone_in(_path: &Path, _dir: &Path) -> Option<PathBuf> {
    None
}

async fn prepared(app: &AppHandle, paths: Vec<String>) -> Result<Vec<PathBuf>, HandoverError> {
    let dir = cache_dir(app).ok_or(HandoverError::Other)?.join(NEXT.fetch_add(1, Ordering::SeqCst).to_string());
    crate::blocking(move || files_for(&paths, &dir)).await
}

/// Runs `work` on the main thread, where AppKit wants to be called.
async fn on_main(app: &AppHandle, work: impl FnOnce() -> bool + Send + 'static) -> Result<(), HandoverError> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let _ = tx.send(work());
    })
    .map_err(|_| HandoverError::Other)?;
    if crate::blocking(move || rx.recv().unwrap_or(false)).await { Ok(()) } else { Err(HandoverError::Other) }
}

/// ⌘C and "Copy" (#115): the photos as files on the clipboard.
#[tauri::command]
pub async fn copy_files(app: AppHandle, paths: Vec<String>) -> Result<(), HandoverError> {
    let files = prepared(&app, paths).await?;
    on_main(&app, move || macos::to_clipboard(&files)).await
}

/// Where the share menu opens: a button or the pointer, in CSS pixels of
/// the window, from its top left corner.
#[derive(Clone, Copy, serde::Deserialize)]
pub struct Anchor {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// "Share…" (#116): the share menu of macOS for the photos. Lichtkasten
/// only hands over the files; the app chosen there sends them.
#[tauri::command]
pub async fn share_files(
    app: AppHandle,
    window: tauri::WebviewWindow,
    paths: Vec<String>,
    anchor: Anchor,
) -> Result<(), HandoverError> {
    let files = prepared(&app, paths).await?;
    on_main(&app, move || macos::share(&window, &files, anchor)).await
}

/// A share link (#117) as text on the clipboard.
pub async fn copy_link(app: &AppHandle, link: String) -> Result<(), HandoverError> {
    on_main(app, move || crate::paths::write_clipboard(&link).is_ok()).await
}

/// ⌘C while text is meant: what the system's own "Copy" does.
#[tauri::command]
pub fn copy_text(app: AppHandle) {
    let _ = app.run_on_main_thread(macos::copy_text);
}

/// The same for the menu, which runs on the main thread already.
pub fn copy_text_now() {
    macos::copy_text();
}

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, sel, AllocAnyThread, DefinedClass, MainThreadMarker};
    use objc2_app_kit::{
        NSApplication, NSPasteboard, NSPasteboardItem, NSPasteboardItemDataProvider, NSPasteboardType,
        NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardWriting, NSSharingServicePicker, NSWindow,
    };
    use objc2_foundation::{NSArray, NSData, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};

    use super::Anchor;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements.
        #[unsafe(super(NSObject))]
        #[name = "LichtkastenPictureProvider"]
        #[ivars = PathBuf]
        struct Picture;

        unsafe impl NSObjectProtocol for Picture {}

        unsafe impl NSPasteboardItemDataProvider for Picture {
            /// Rendered only when an app asks for the picture itself.
            #[unsafe(method(pasteboard:item:provideDataForType:))]
            fn provide(&self, _pasteboard: Option<&NSPasteboard>, item: &NSPasteboardItem, kind: &NSPasteboardType) {
                if let Some(png) = crate::edit::export::png_of(self.ivars()) {
                    item.setData_forType(&NSData::with_bytes(&png), kind);
                }
            }
        }
    );

    impl Picture {
        fn new(file: &Path) -> Retained<Self> {
            let this = Self::alloc().set_ivars(file.to_path_buf());
            // SAFETY: NSObject's init on a freshly allocated object.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// The files as URLs, which the Finder, Mail and Messages take; a
    /// single photo also as a picture, for apps that take no files.
    pub(super) fn to_clipboard(files: &[PathBuf]) -> bool {
        write_to(&NSPasteboard::generalPasteboard(), files)
    }

    fn write_to(pasteboard: &NSPasteboard, files: &[PathBuf]) -> bool {
        let picture = |file: &Path| {
            let kind = file.file_name().and_then(|n| n.to_str()).and_then(crate::folder::kind_of);
            kind.is_some_and(|k| !k.is_video())
        };
        let mut items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = Vec::new();
        for file in files {
            let Some(path) = file.to_str() else { return false };
            let Some(url) = NSURL::fileURLWithPath(&NSString::from_str(path)).absoluteString() else { return false };
            let item = NSPasteboardItem::new();
            // SAFETY: the types are constants AppKit defines.
            unsafe {
                if !item.setString_forType(&url, NSPasteboardTypeFileURL) {
                    return false;
                }
                if files.len() == 1 && picture(file) {
                    let provider = Picture::new(file);
                    item.setDataProvider_forTypes(
                        ProtocolObject::from_ref(&*provider),
                        &NSArray::from_slice(&[NSPasteboardTypePNG]),
                    );
                }
            }
            items.push(ProtocolObject::from_retained(item));
        }
        pasteboard.clearContents();
        pasteboard.writeObjects(&NSArray::from_retained_slice(&items))
    }

    thread_local! {
        /// The share menu shown last, kept alive while it is open.
        static PICKER: RefCell<Option<Retained<NSSharingServicePicker>>> = const { RefCell::new(None) };
    }

    pub(super) fn share(window: &tauri::WebviewWindow, files: &[PathBuf], anchor: Anchor) -> bool {
        let Ok(pointer) = window.ns_window() else { return false };
        // SAFETY: Tauri hands out the window's NSWindow; we are on the main
        // thread and use it only during this call.
        let ns_window: &NSWindow = unsafe { &*pointer.cast() };
        let Some(view) = ns_window.contentView() else { return false };
        let urls: Vec<Retained<AnyObject>> = files
            .iter()
            .filter_map(|file| Some(NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?)).into()))
            .collect();
        // SAFETY: file URLs are items every sharing service knows.
        let picker = unsafe {
            NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &NSArray::from_retained_slice(&urls))
        };
        // CSS counts from the top, AppKit from the bottom unless flipped.
        let flipped = view.isFlipped();
        let y = if flipped { anchor.y } else { view.bounds().size.height - anchor.y - anchor.height };
        let rect = NSRect::new(NSPoint::new(anchor.x, y), NSSize::new(anchor.width.max(1.0), anchor.height.max(1.0)));
        let below = if flipped { NSRectEdge::MaxY } else { NSRectEdge::MinY };
        picker.showRelativeToRect_ofView_preferredEdge(rect, &view, below);
        PICKER.with(|p| *p.borrow_mut() = Some(picker));
        true
    }

    pub(super) fn copy_text() {
        let Some(mtm) = MainThreadMarker::new() else { return };
        // SAFETY: `copy:` is a standard action; nil goes to the first responder.
        unsafe { NSApplication::sharedApplication(mtm).sendAction_to_from(sel!(copy:), None, None) };
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// On a pasteboard of its own, so the user's stays as it is.
        #[test]
        fn puts_files_and_one_picture_on_the_clipboard() {
            let dir = tempfile::tempdir().unwrap();
            // 1 × 1 pixel, as a GIF: ImageIO reads it.
            let photo = dir.path().join("a b.gif");
            std::fs::write(&photo, b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;").unwrap();
            let other = dir.path().join("b.jpg");
            std::fs::write(&other, b"x").unwrap();
            let board = NSPasteboard::pasteboardWithUniqueName();
            // SAFETY: the types are constants AppKit defines.
            let (url, png) = unsafe { (NSPasteboardTypeFileURL, NSPasteboardTypePNG) };

            assert!(write_to(&board, std::slice::from_ref(&photo)));
            assert!(board.stringForType(url).unwrap().to_string().ends_with("/a%20b.gif"));
            assert!(board.dataForType(png).unwrap().to_vec().starts_with(b"\x89PNG"));

            assert!(write_to(&board, &[photo, other]));
            assert_eq!(board.pasteboardItems().unwrap().len(), 2);
            assert!(board.dataForType(png).is_none(), "no picture for several");
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod macos {
    pub(super) fn share(_window: &tauri::WebviewWindow, _files: &[std::path::PathBuf], _anchor: super::Anchor) -> bool {
        false
    }

    pub(super) fn to_clipboard(_files: &[std::path::PathBuf]) -> bool {
        false
    }

    pub(super) fn copy_text() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_out_a_copy_and_never_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a.jpg");
        std::fs::write(&photo, b"not really a photo").unwrap();
        let out = dir.path().join("out");
        let files = files_for(&[photo.to_string_lossy().into_owned()], &out).unwrap();
        // The temporary folder is on APFS on every Mac this runs on.
        if cfg!(target_os = "macos") {
            assert_eq!(files, [out.join("0/a.jpg")]);
            std::fs::remove_file(&files[0]).unwrap();
        }
        assert_eq!(std::fs::read(&photo).unwrap(), b"not really a photo");
    }

    #[test]
    fn equal_names_stay_apart() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<String> = ["x", "y"]
            .map(|sub| {
                std::fs::create_dir(dir.path().join(sub)).unwrap();
                let file = dir.path().join(sub).join("a.jpg");
                std::fs::write(&file, sub).unwrap();
                file.to_string_lossy().into_owned()
            })
            .to_vec();
        let files = files_for(&paths, &dir.path().join("out")).unwrap();
        assert_eq!(files.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect::<Vec<_>>(), ["x", "y"]);
    }

    #[test]
    fn nothing_goes_out_if_one_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a.jpg");
        std::fs::write(&photo, b"x").unwrap();
        let paths = [photo.to_string_lossy().into_owned(), dir.path().join("gone.jpg").to_string_lossy().into_owned()];
        assert_eq!(files_for(&paths, &dir.path().join("out")), Err(HandoverError::NotFound));
        assert_eq!(files_for(&[], &dir.path().join("out")), Err(HandoverError::NotFound));
    }
}
