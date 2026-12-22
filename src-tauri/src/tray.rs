//! The tray (#18): photos collected from any folder, to look at, put into
//! an album, export or show together. Paths only, in the app's own store
//! (`state.json`), like the saved folders; the photos stay where they are.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

const STORE: &str = "state.json";
const KEY: &str = "tray";

pub fn load<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    app.store(STORE)
        .ok()
        .and_then(|store| store.get(KEY))
        .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
        .unwrap_or_default()
}

/// One photo in the tray, as the bar shows it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayItem {
    pub path: String,
    /// False if the photo was moved or deleted outside Lichtkasten.
    pub exists: bool,
    pub video: bool,
    /// Milliseconds since 1970, for the thumbnail URL.
    pub modified: Option<u64>,
    /// The edit tag for the thumbnail URL (#20), None if unedited.
    pub edit: Option<String>,
}

fn item(path: String) -> TrayItem {
    let meta = std::fs::metadata(&path).ok().filter(|m| m.is_file());
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64);
    let video = Path::new(&path)
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(crate::folder::kind_of)
        .is_some_and(|k| k.is_video());
    let edit = if video { None } else { crate::edit::recipe_of(Path::new(&path)).map(|r| r.tag()) };
    TrayItem { exists: meta.is_some(), video, modified, edit, path }
}

#[tauri::command]
pub async fn tray_items(app: AppHandle) -> Vec<TrayItem> {
    let list = load(&app);
    crate::blocking(move || list.into_iter().map(item).collect()).await
}

/// Stores the tray as the frontend has it now, and says what each is.
#[tauri::command]
pub async fn set_tray(app: AppHandle, paths: Vec<String>) -> Vec<TrayItem> {
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(paths));
        let _ = store.save();
    }
    crate::blocking(move || paths.into_iter().map(item).collect()).await
}
