//! Collections: photos from many folders shown as one virtual folder `/`
//! (albums #14, the timeline #31, a place on the map #29, a person #28).
//! The entries are named by their full path below `/`, so the grid, the
//! single view and every action treat them like one folder's photos.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::folder::{self, Entry};
use crate::index::Index;

/// `entry` named by its path below `/`.
pub fn named_by_path(path: &Path, mut entry: Entry) -> Entry {
    entry.name = path.to_string_lossy().trim_start_matches('/').to_owned();
    entry
}

/// The saved folders as paths.
fn saved_roots(app: &AppHandle) -> Vec<PathBuf> {
    crate::saved::load(app).into_iter().map(PathBuf::from).collect()
}

/// Every photo and video in the saved folders and below that the index
/// knows, with the date it was taken (#31). The order is the grid's.
#[tauri::command]
pub async fn timeline_entries(app: AppHandle, index: State<'_, Arc<Index>>) -> Result<Vec<Entry>, ()> {
    let index = Arc::clone(&index);
    let roots = saved_roots(&app);
    Ok(crate::blocking(move || {
        let photos = index.photos_under(&roots);
        let taken: std::collections::HashMap<PathBuf, Option<String>> =
            photos.iter().map(|p| (p.path.clone(), p.taken.clone())).collect();
        let paths: Vec<PathBuf> = photos.into_iter().map(|p| p.path).collect();
        folder::entries_at(&paths)
            .into_iter()
            .map(|(path, mut entry)| {
                entry.taken = taken.get(&path).cloned().flatten();
                named_by_path(&path, entry)
            })
            .collect()
    })
    .await)
}

/// The entries of photos given by full path (a place on the map, a person).
#[tauri::command]
pub async fn collection_entries(index: State<'_, Arc<Index>>, paths: Vec<String>) -> Result<Vec<Entry>, ()> {
    let index = Arc::clone(&index);
    Ok(crate::blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let taken = index.taken_of(&paths);
        folder::entries_at(&paths)
            .into_iter()
            .map(|(path, mut entry)| {
                entry.taken = taken.get(&path).cloned();
                named_by_path(&path, entry)
            })
            .collect()
    })
    .await)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How long the timeline takes for a real folder, cold and warm:
    /// `LK_TIMELINE=<dir> cargo test --release timeline_timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn timeline_timing() {
        let Ok(root) = std::env::var("LK_TIMELINE") else { return };
        let root = PathBuf::from(root);
        let index = Index::in_memory();
        let backend = crate::thumbs::backend::system();
        let read = |path: &Path| {
            backend
                .info(path)
                .map(|i| crate::index::Meta { taken: i.taken, lat: i.latitude, lon: i.longitude })
                .unwrap_or_default()
        };
        let start = std::time::Instant::now();
        let folders = crate::index::folders_below(&root);
        for dir in &folders {
            index.refresh(dir, &read, |_| {});
        }
        println!("index filled: {} folders in {:?}", folders.len(), start.elapsed());
        let start = std::time::Instant::now();
        let photos = index.photos_under(std::slice::from_ref(&root));
        let with_place = photos.iter().filter(|p| p.lat.is_some()).count();
        let paths: Vec<PathBuf> = photos.into_iter().map(|p| p.path).collect();
        let entries = folder::entries_at(&paths);
        println!("timeline: {} entries ({with_place} with a place) in {:?}", entries.len(), start.elapsed());
    }

    #[test]
    fn names_are_paths_below_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.jpg");
        std::fs::write(&a, b"x").unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let b = sub.join("b.png");
        std::fs::write(&b, b"y").unwrap();
        let gone = dir.path().join("gone.jpg");
        let entries = folder::entries_at(&[b.clone(), gone, a.clone(), dir.path().join("notes.txt")]);
        let names: Vec<String> = entries.into_iter().map(|(p, e)| named_by_path(&p, e).name).collect();
        let want: Vec<String> =
            [&b, &a].iter().map(|p| p.to_string_lossy().trim_start_matches('/').to_owned()).collect();
        assert_eq!(names, want, "in the given order, without gone files and non-photos");
    }
}
