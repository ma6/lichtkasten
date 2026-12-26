//! Recently opened folders: paths only, in the app's own store
//! (`state.json` in Application Support). No photo data lives here, so the
//! Grundprinzip holds; a deleted store only empties the list.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_store::StoreExt;

const STORE: &str = "state.json";
const KEY: &str = "recentFolders";
/// Tells the main window that the list changed.
pub const CHANGED_EVENT: &str = "recent://changed";
/// Entries kept, newest first.
pub const MAX: usize = 10;

/// `list` with `path` in front, without duplicates, at most `MAX` long.
pub fn with_added(list: &[String], path: &str) -> Vec<String> {
    std::iter::once(path.to_owned())
        .chain(list.iter().filter(|p| p.as_str() != path).cloned())
        .take(MAX)
        .collect()
}

/// Whether `path` is a Trash or inside one: `~/.Trash`, or `.Trashes` on
/// other disks. Such folders never count as recently opened (#109).
fn in_trash(path: &str) -> bool {
    Path::new(path).components().any(|c| c.as_os_str() == ".Trash" || c.as_os_str() == ".Trashes")
}

/// The folder's name; for two folders with the same name, the parent's
/// name follows ("Urlaub — 2023"), as macOS does in its own recent menus.
pub fn labels(paths: &[String]) -> Vec<String> {
    let name = |p: &str| {
        Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.to_owned())
    };
    let parent = |p: &str| {
        Path::new(p)
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
    };
    paths
        .iter()
        .map(|p| {
            let own = name(p);
            let shared = paths.iter().filter(|q| name(q) == own).count() > 1;
            match parent(p) {
                Some(parent) if shared => format!("{own} — {parent}"),
                _ => own,
            }
        })
        .collect()
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    app.store(STORE)
        .ok()
        .and_then(|store| store.get(KEY))
        .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
        .map(|mut list| {
            list.retain(|p| !in_trash(p));
            list.truncate(MAX);
            list
        })
        .unwrap_or_default()
}

pub fn save<R: Runtime>(app: &AppHandle<R>, list: &[String]) {
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(list));
        // Losing the list is harmless; it fills again as folders are opened.
        let _ = store.save();
    }
}

pub fn add<R: Runtime>(app: &AppHandle<R>, path: &str) {
    if !in_trash(path) {
        save(app, &with_added(&load(app), path));
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFolder {
    pub path: String,
    pub label: String,
    /// The folder exists right now (an external disk may be unplugged).
    pub available: bool,
}

#[tauri::command]
pub async fn recent_folders(app: AppHandle) -> Vec<RecentFolder> {
    let list = load(&app);
    // A stat on an unplugged network volume can hang: off the main thread.
    crate::blocking(move || {
        let labels = labels(&list);
        list.into_iter()
            .zip(labels)
            .map(|(path, label)| RecentFolder { available: Path::new(&path).is_dir(), path, label })
            .collect()
    })
    .await
}

#[tauri::command]
pub fn remove_recent_folder(app: AppHandle, path: String) {
    let list: Vec<String> = load(&app).into_iter().filter(|p| *p != path).collect();
    save(&app, &list);
    crate::refresh_menu(&app);
    let _ = app.emit_to("main", CHANGED_EVENT, ());
}

#[tauri::command]
pub fn clear_recent_folders(app: AppHandle) {
    save(&app, &[]);
    crate::refresh_menu(&app);
    let _ = app.emit_to("main", CHANGED_EVENT, ());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn puts_the_newest_first_without_duplicates() {
        let list = paths(&["/a", "/b", "/c"]);
        assert_eq!(with_added(&list, "/b"), paths(&["/b", "/a", "/c"]));
        assert_eq!(with_added(&list, "/d"), paths(&["/d", "/a", "/b", "/c"]));
    }

    #[test]
    fn knows_the_trash() {
        assert!(in_trash("/Users/lucja/.Trash"));
        assert!(in_trash("/Users/lucja/.Trash/Urlaub"));
        assert!(in_trash("/Volumes/Karte/.Trashes/501"));
        assert!(!in_trash("/Users/lucja/Pictures/Trash"));
    }

    #[test]
    fn keeps_at_most_ten() {
        let list: Vec<String> = (0..MAX).map(|i| format!("/f{i}")).collect();
        let added = with_added(&list, "/new");
        assert_eq!(added.len(), MAX);
        assert_eq!(added[0], "/new");
        assert!(!added.contains(&format!("/f{}", MAX - 1)));
    }

    #[test]
    fn tells_folders_with_the_same_name_apart() {
        let list = paths(&["/Fotos/2023/Urlaub", "/Fotos/2024/Urlaub", "/Fotos/Geburtstag Łucja"]);
        assert_eq!(labels(&list), ["Urlaub — 2023", "Urlaub — 2024", "Geburtstag Łucja"]);
    }
}
