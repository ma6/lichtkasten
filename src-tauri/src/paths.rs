//! Show in Finder, Open with Default App and Copy Path from the context
//! menus (#38). From Rust, so the opener scope of the webview stays limited
//! to web links. None of them writes to a photo: opening hands the file to
//! the app macOS chooses for it, which is up to the user.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PathsError {
    /// A file or folder is no longer there (moved or deleted in the Finder).
    Gone { path: String },
    Other { message: String },
}

/// The paths, if every one of them still exists; otherwise the first that
/// does not, so nothing happens half way.
fn existing(paths: &[String]) -> Result<Vec<PathBuf>, PathsError> {
    if paths.is_empty() {
        return Err(PathsError::Other { message: "no paths".into() });
    }
    paths
        .iter()
        .map(|p| {
            let path = Path::new(p);
            if path.is_absolute() && path.exists() {
                Ok(path.to_path_buf())
            } else {
                Err(PathsError::Gone { path: p.clone() })
            }
        })
        .collect()
}

fn other(error: impl ToString) -> PathsError {
    PathsError::Other { message: error.to_string() }
}

/// Selects the files or folders in the Finder; several from one folder
/// share a window.
#[tauri::command]
pub fn reveal_paths(app: AppHandle, paths: Vec<String>) -> Result<(), PathsError> {
    let paths = existing(&paths)?;
    app.opener().reveal_items_in_dir(paths).map_err(other)
}

/// Opens each file in the app macOS uses for its type (usually Preview).
#[tauri::command]
pub fn open_with_default_app(app: AppHandle, paths: Vec<String>) -> Result<(), PathsError> {
    for path in existing(&paths)? {
        app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(other)?;
    }
    Ok(())
}

/// The paths as text on the clipboard, one per line.
#[tauri::command]
pub fn copy_paths(paths: Vec<String>) -> Result<(), PathsError> {
    let paths = existing(&paths)?;
    let text = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
    write_clipboard(&text)
}

#[cfg(target_os = "macos")]
pub(crate) fn write_clipboard(text: &str) -> Result<(), PathsError> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::NSString;

    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    // SAFETY: NSPasteboardTypeString is a constant AppKit defines.
    let written = pasteboard.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    if written {
        Ok(())
    } else {
        Err(other("the clipboard refused the text"))
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn write_clipboard(_text: &str) -> Result<(), PathsError> {
    Err(other("not yet on this platform"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_paths_that_exist() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        std::fs::write(&file, b"x").unwrap();
        let paths = vec![file.to_string_lossy().into_owned(), dir.path().to_string_lossy().into_owned()];
        assert_eq!(existing(&paths).unwrap(), vec![file, dir.path().to_path_buf()]);
    }

    #[test]
    fn refuses_all_if_one_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        std::fs::write(&file, b"x").unwrap();
        let gone = dir.path().join("b.jpg").to_string_lossy().into_owned();
        let paths = vec![file.to_string_lossy().into_owned(), gone.clone()];
        assert_eq!(existing(&paths), Err(PathsError::Gone { path: gone }));
    }

    #[test]
    fn refuses_relative_and_empty() {
        assert_eq!(existing(&["a.jpg".into()]), Err(PathsError::Gone { path: "a.jpg".into() }));
        assert!(matches!(existing(&[]), Err(PathsError::Other { .. })));
    }
}
