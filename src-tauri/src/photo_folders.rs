//! Photo folders (#47): where your photos are. The timeline, the map and
//! the people show everything in these folders and below. Paths only, in
//! the app's own store (`state.json`); without a choice of your own it is
//! the Pictures folder. Saved folders (#10) stay bookmarks for the sidebar.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_store::StoreExt;

use crate::recent::{self, RecentFolder};

const STORE: &str = "state.json";
const KEY: &str = "photoFolders";
/// Tells every window that the list changed.
pub const CHANGED_EVENT: &str = "photo-folders://changed";

/// Whether `path` is `root` or lies below it.
fn inside(path: &str, root: &str) -> bool {
    Path::new(path).starts_with(root)
}

/// `list` with `path` at the end. A folder already inside one of the list
/// is not added; folders inside the new one give way to it.
pub fn with_added(list: &[String], path: &str) -> Vec<String> {
    if list.iter().any(|p| inside(path, p)) {
        return list.to_vec();
    }
    let mut list: Vec<String> = list.iter().filter(|p| !inside(p, path)).cloned().collect();
    list.push(path.to_owned());
    list
}

/// The folders of `lists` without those inside another one, for walking
/// and watching each photo once.
pub fn outermost(lists: &[&[String]]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in lists.iter().flat_map(|l| l.iter()) {
        out = with_added(&out, path);
    }
    out
}

/// The stored list, or `default` if there is none yet.
fn chosen_or(stored: Option<Vec<String>>, default: Option<PathBuf>) -> Vec<String> {
    stored.unwrap_or_else(|| {
        default.filter(|d| d.is_dir()).map(|d| vec![d.to_string_lossy().into_owned()]).unwrap_or_default()
    })
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let stored = app
        .store(STORE)
        .ok()
        .and_then(|store| store.get(KEY))
        .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok());
    chosen_or(stored, app.path().picture_dir().ok())
}

/// The photo folders as paths.
pub fn roots<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
    load(app).into_iter().map(PathBuf::from).collect()
}

fn save(app: &AppHandle, list: &[String]) {
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(list));
        let _ = store.save();
    }
    crate::watch::refresh(app);
    crate::faces::kick(app);
    let _ = app.emit(CHANGED_EVENT, ());
}

#[tauri::command]
pub async fn photo_folders(app: AppHandle) -> Vec<RecentFolder> {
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
pub fn add_photo_folder(app: AppHandle, path: String) {
    save(&app, &with_added(&load(&app), &path));
    crate::index::read_tree(&app, PathBuf::from(path));
}

#[tauri::command]
pub fn remove_photo_folder(app: AppHandle, path: String) {
    let list: Vec<String> = load(&app).into_iter().filter(|p| *p != path).collect();
    save(&app, &list);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn adds_a_folder_once_and_not_one_inside() {
        let list = paths(&["/Fotos", "/Nextcloud/Bilder"]);
        assert_eq!(with_added(&list, "/Karte"), paths(&["/Fotos", "/Nextcloud/Bilder", "/Karte"]));
        assert_eq!(with_added(&list, "/Fotos"), list);
        assert_eq!(with_added(&list, "/Fotos/2024"), list, "inside one");
        assert_eq!(with_added(&list, "/Foto"), paths(&["/Fotos", "/Nextcloud/Bilder", "/Foto"]), "only a common prefix");
    }

    #[test]
    fn a_folder_above_replaces_those_inside() {
        let list = paths(&["/Nextcloud/Bilder", "/Fotos", "/Nextcloud/Kamera"]);
        assert_eq!(with_added(&list, "/Nextcloud"), paths(&["/Fotos", "/Nextcloud"]));
    }

    #[test]
    fn walks_each_folder_once() {
        let photo = paths(&["/Nextcloud"]);
        let saved = paths(&["/Nextcloud/2024", "/Karte"]);
        assert_eq!(outermost(&[&photo, &saved]), paths(&["/Nextcloud", "/Karte"]));
    }

    #[test]
    fn pictures_until_you_choose() {
        let pictures = tempfile::tempdir().unwrap();
        let path = pictures.path().to_string_lossy().into_owned();
        assert_eq!(chosen_or(None, Some(pictures.path().to_path_buf())), vec![path]);
        assert_eq!(chosen_or(Some(vec![]), Some(pictures.path().to_path_buf())), Vec::<String>::new(), "emptied by you");
        assert_eq!(chosen_or(None, Some(PathBuf::from("/gibt/es/nicht"))), Vec::<String>::new());
        assert_eq!(chosen_or(None, None), Vec::<String>::new());
    }
}
