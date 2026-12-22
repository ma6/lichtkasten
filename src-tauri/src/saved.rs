//! Saved folders (#10): the ones you want in the sidebar for good, in your
//! order. Paths only, in the app's own store (`state.json`), like the
//! recent folders: no bookmarks (no sandbox), no photo data. A folder on a
//! disk that is not plugged in stays in the list as unavailable.

use std::path::Path;

use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_store::StoreExt;

use crate::recent::{self, RecentFolder};

const STORE: &str = "state.json";
const KEY: &str = "savedFolders";
/// Tells the main window that the list changed.
pub const CHANGED_EVENT: &str = "saved://changed";

/// `list` with `path` at the end, unless it is already in it.
pub fn with_added(list: &[String], path: &str) -> Vec<String> {
    let mut list = list.to_vec();
    if !list.iter().any(|p| p == path) {
        list.push(path.to_owned());
    }
    list
}

/// `order` if it holds exactly the saved paths, else the list as it was:
/// a reorder from a stale sidebar must not drop or add folders.
pub fn reordered(list: &[String], order: &[String]) -> Vec<String> {
    let mut a = list.to_vec();
    let mut b = order.to_vec();
    a.sort();
    b.sort();
    if a == b { order.to_vec() } else { list.to_vec() }
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    app.store(STORE)
        .ok()
        .and_then(|store| store.get(KEY))
        .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, list: &[String]) {
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(list));
        let _ = store.save();
    }
    crate::refresh_menu(app);
    crate::watch::refresh(app);
    let _ = app.emit_to("main", CHANGED_EVENT, ());
}

#[tauri::command]
pub async fn saved_folders(app: AppHandle) -> Vec<RecentFolder> {
    let list = load(&app);
    // A stat on an unplugged network volume can hang: off the main thread.
    crate::blocking(move || {
        let labels = recent::labels(&list);
        list.into_iter()
            .zip(labels)
            .map(|(path, label)| RecentFolder { available: Path::new(&path).is_dir(), path, label })
            .collect()
    })
    .await
}

#[tauri::command]
pub fn save_folder(app: AppHandle, path: String) {
    save(&app, &with_added(&load(&app), &path));
    // For the timeline and the map (#31, #29).
    crate::index::read_tree(&app, std::path::PathBuf::from(path));
    crate::faces::kick(&app);
}

#[tauri::command]
pub fn unsave_folder(app: AppHandle, path: String) {
    let list: Vec<String> = load(&app).into_iter().filter(|p| *p != path).collect();
    save(&app, &list);
}

#[tauri::command]
pub fn reorder_saved(app: AppHandle, paths: Vec<String>) {
    save(&app, &reordered(&load(&app), &paths));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn adds_at_the_end_once() {
        let list = paths(&["/a", "/b"]);
        assert_eq!(with_added(&list, "/c"), paths(&["/a", "/b", "/c"]));
        assert_eq!(with_added(&list, "/a"), list);
    }

    #[test]
    fn reorders_only_the_same_folders() {
        let list = paths(&["/a", "/b", "/c"]);
        assert_eq!(reordered(&list, &paths(&["/c", "/a", "/b"])), paths(&["/c", "/a", "/b"]));
        assert_eq!(reordered(&list, &paths(&["/c", "/a"])), list, "one missing");
        assert_eq!(reordered(&list, &paths(&["/c", "/a", "/b", "/d"])), list, "one too many");
    }
}
