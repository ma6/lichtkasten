//! Albums (#19): virtual collections. Which album a photo is in lives in
//! its own sidecar (`lichtkasten:albums`, id and name); the list of albums
//! is built from the index of the folders Lichtkasten knows. An album that
//! has no photo yet is kept in `state.json` until it gets one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_store::StoreExt;

use crate::folder::{self, Entry};
use crate::index::{AlbumInfo, Index};
use crate::sidecar::{self, Change, RatingResult};
use crate::xmp::Album;

const STORE: &str = "state.json";
const KEY: &str = "albums";

fn load<R: Runtime>(app: &AppHandle<R>) -> Vec<Album> {
    app.store(STORE)
        .ok()
        .and_then(|store| store.get(KEY))
        .and_then(|value| serde_json::from_value::<Vec<Album>>(value).ok())
        .unwrap_or_default()
}

fn save<R: Runtime>(app: &AppHandle<R>, list: &[Album]) {
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(list));
        let _ = store.save();
    }
}

/// The albums of the index and the ones created here, by name.
pub fn merged(indexed: Vec<AlbumInfo>, created: &[Album]) -> Vec<AlbumInfo> {
    let mut list = indexed;
    for album in created {
        if !list.iter().any(|a| a.id == album.id) {
            list.push(AlbumInfo { id: album.id.clone(), name: album.name.clone(), count: 0 });
        }
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    list
}

#[tauri::command]
pub fn albums(app: AppHandle, index: State<'_, Arc<Index>>) -> Vec<AlbumInfo> {
    merged(index.albums(), &load(&app))
}

/// A new, empty album; it lives in state.json until it gets a photo.
#[tauri::command]
pub fn create_album(app: AppHandle, name: String) -> Album {
    let album = Album { id: uuid::Uuid::new_v4().to_string(), name: name.trim().to_owned() };
    let mut list = load(&app);
    list.push(album.clone());
    save(&app, &list);
    album
}

/// The photos of an album as entries named by their path below `/`, so the
/// grid can treat `/` as the folder they are in (#14).
#[tauri::command]
pub async fn album_entries(index: State<'_, Arc<Index>>, id: String) -> Result<Vec<Entry>, ()> {
    let paths = index.album_members(&id);
    let index = Arc::clone(&index);
    Ok(crate::blocking(move || {
        let mut labels = crate::labels::store::of(&index, &paths);
        folder::entries_at(&paths)
            .into_iter()
            // Only photos the sidecar still puts into the album.
            .filter(|(_, entry)| entry.albums.contains(&id))
            .map(|(path, mut entry)| {
                entry.labels = labels.remove(&path).unwrap_or_default();
                crate::collections::named_by_path(&path, entry)
            })
            .collect()
    })
    .await)
}

/// Applies `change` to the sidecars of photos given by full path, folder
/// by folder, and tells the index.
pub fn change_at(app: &AppHandle, paths: &[String], change: &Change) -> Vec<RatingResult> {
    let mut by_dir: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for path in paths {
        let path = Path::new(path);
        if let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) {
            by_dir.entry(dir.to_path_buf()).or_default().push(name.to_owned());
        }
    }
    let mut results = Vec::new();
    for (dir, names) in by_dir {
        let done: Vec<RatingResult> = names
            .into_iter()
            .map(|name| {
                let error = sidecar::apply(&dir, &name, change).err();
                RatingResult { name: dir.join(&name).to_string_lossy().into_owned(), error }
            })
            .collect();
        let ok: Vec<String> = done
            .iter()
            .filter(|r| r.error.is_none())
            .filter_map(|r| Path::new(&r.name).file_name().and_then(|n| n.to_str()).map(str::to_owned))
            .collect();
        crate::index::sidecars_changed(app, &dir, ok.iter().map(String::as_str));
        results.extend(done);
    }
    results
}

/// Puts photos (full paths) into an album, or takes them out.
#[tauri::command]
pub async fn change_album(app: AppHandle, paths: Vec<String>, change: Change) -> Vec<RatingResult> {
    crate::blocking(move || change_at(&app, &paths, &change)).await
}

/// Renames an album in every sidecar of its photos and in state.json.
#[tauri::command]
pub async fn rename_album(app: AppHandle, id: String, name: String) -> Vec<RatingResult> {
    let album = Album { id: id.clone(), name: name.trim().to_owned() };
    let mut list = load(&app);
    for a in list.iter_mut().filter(|a| a.id == id) {
        a.name.clone_from(&album.name);
    }
    save(&app, &list);
    let paths = members(&app, &id);
    crate::blocking(move || change_at(&app, &paths, &Change::RenameAlbum { album })).await
}

/// Dissolves an album: its entry leaves every sidecar; no photo is touched.
#[tauri::command]
pub async fn dissolve_album(app: AppHandle, id: String) -> Vec<RatingResult> {
    let list: Vec<Album> = load(&app).into_iter().filter(|a| a.id != id).collect();
    save(&app, &list);
    let paths = members(&app, &id);
    crate::blocking(move || change_at(&app, &paths, &Change::RemoveAlbum { id })).await
}

fn members(app: &AppHandle, id: &str) -> Vec<String> {
    app.try_state::<Arc<Index>>()
        .map(|index| index.album_members(id))
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_new_albums_beside_the_indexed_ones() {
        let indexed = vec![AlbumInfo { id: "1".into(), name: "Sommer".into(), count: 3 }];
        let created = [Album { id: "1".into(), name: "Sommer".into() }, Album { id: "2".into(), name: "anfang".into() }];
        let list = merged(indexed, &created);
        assert_eq!(list.iter().map(|a| (a.name.as_str(), a.count)).collect::<Vec<_>>(), [("anfang", 0), ("Sommer", 3)]);
    }
}
