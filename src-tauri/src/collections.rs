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

/// Every photo and video in the photo folders (#47) and below that the index
/// knows, with the date it was taken (#31). The order is the grid's.
#[tauri::command]
pub async fn timeline_entries(app: AppHandle, index: State<'_, Arc<Index>>) -> Result<Vec<Entry>, ()> {
    let index = Arc::clone(&index);
    let roots = crate::photo_folders::roots(&app);
    Ok(crate::blocking(move || {
        let photos = index.photos_under(&roots);
        let mut labels = crate::labels::store::under(&index, &roots);
        let known: std::collections::HashMap<PathBuf, crate::index::Indexed> =
            photos.iter().map(|p| (p.path.clone(), p.clone())).collect();
        let paths: Vec<PathBuf> = photos.into_iter().map(|p| p.path).collect();
        folder::entries_at(&paths)
            .into_iter()
            .map(|(path, mut entry)| {
                if let Some(p) = known.get(&path) {
                    entry.taken.clone_from(&p.taken);
                    entry.place = crate::places::place_at(p.lat, p.lon);
                    entry.motion = p.motion;
                }
                entry.labels = labels.remove(&path).unwrap_or_default();
                named_by_path(&path, entry)
            })
            .collect()
    })
    .await)
}

/// A photo with a place, for the map (#29).
#[derive(Clone, Debug, serde::Serialize)]
pub struct MapPoint {
    pub path: String,
    pub lat: f64,
    pub lon: f64,
    pub taken: Option<String>,
    /// For the thumbnail URL, as `Entry::modified`.
    pub modified: u64,
    /// The town it was taken in (#85), for the label of a group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::places::Names>,
}

/// The photos of the photo folders that know where they were taken (#29).
#[tauri::command]
pub async fn map_points(app: AppHandle, index: State<'_, Arc<Index>>) -> Result<Vec<MapPoint>, ()> {
    let index = Arc::clone(&index);
    let roots = crate::photo_folders::roots(&app);
    Ok(crate::blocking(move || points_of(index.photos_under(&roots))).await)
}

fn points_of(photos: Vec<crate::index::Indexed>) -> Vec<MapPoint> {
    photos
        .into_iter()
        .filter_map(|p| {
            let (lat, lon) = (p.lat?, p.lon?);
            // 0/0 is where broken GPS data points, in the sea off Africa.
            let valid = lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0;
            (valid && (lat, lon) != (0.0, 0.0)).then(|| MapPoint {
                path: p.path.to_string_lossy().into_owned(),
                lat,
                lon,
                taken: p.taken,
                modified: p.mtime,
                place: crate::places::place_at(Some(lat), Some(lon)).and_then(|p| p.city.or(p.region)),
            })
        })
        .collect()
}

/// The entries of photos given by full path (a place on the map, a person).
#[tauri::command]
pub async fn collection_entries(index: State<'_, Arc<Index>>, paths: Vec<String>) -> Result<Vec<Entry>, ()> {
    let index = Arc::clone(&index);
    Ok(crate::blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let known = index.known_of(&paths);
        let mut labels = crate::labels::store::of(&index, &paths);
        folder::entries_at(&paths)
            .into_iter()
            .map(|(path, mut entry)| {
                if let Some((meta, motion)) = known.get(&path) {
                    entry.taken.clone_from(&meta.taken);
                    entry.place = crate::places::place_at(meta.lat, meta.lon);
                    entry.motion = *motion;
                }
                entry.labels = labels.remove(&path).unwrap_or_default();
                named_by_path(&path, entry)
            })
            .collect()
    })
    .await)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How long the index and the timeline take for a real folder (#87),
    /// with the database on disk as in the app: filling it cold, checking
    /// it again warm, then the timeline's query and entries. Make a test
    /// collection with scripts/make-big-folder.sh, then
    /// `LK_TIMELINE=<dir> cargo test --release timeline_timing -- --ignored --nocapture`.
    #[test]
    #[ignore = "measurement, see docs/entwicklung.md"]
    fn timeline_timing() {
        let Ok(root) = std::env::var("LK_TIMELINE") else { return };
        let root = PathBuf::from(root);
        let dir = tempfile::tempdir().unwrap();
        let index = Index::open(&dir.path().join("index.sqlite"));
        let backend = crate::thumbs::backend::system();
        let read = |path: &Path| {
            backend
                .info(path)
                .map(|i| crate::index::Meta { taken: i.taken, lat: i.latitude, lon: i.longitude })
                .unwrap_or_default()
        };
        let folders = crate::index::folders_below(&root);
        for pass in ["cold", "warm"] {
            let start = std::time::Instant::now();
            for dir in &folders {
                index.refresh(dir, &read, |_| {});
            }
            println!("index {pass}: {} folders in {:?}", folders.len(), start.elapsed());
        }
        let start = std::time::Instant::now();
        let photos = index.photos_under(std::slice::from_ref(&root));
        let with_place = photos.iter().filter(|p| p.lat.is_some()).count();
        println!("photos_under: {} photos ({with_place} with a place) in {:?}", photos.len(), start.elapsed());
        let start = std::time::Instant::now();
        let paths: Vec<PathBuf> = photos.into_iter().map(|p| p.path).collect();
        let entries = folder::entries_at(&paths);
        println!("entries_at: {} entries in {:?}", entries.len(), start.elapsed());
    }

    #[test]
    fn map_points_leave_out_photos_without_a_real_place() {
        let at = |lat: Option<f64>, lon: Option<f64>| crate::index::Indexed {
            motion: false,
            path: PathBuf::from("/a.jpg"),
            mtime: 0,
            taken: None,
            lat,
            lon,
        };
        let points = points_of(vec![
            at(Some(52.5), Some(13.4)),
            at(None, None),
            at(Some(0.0), Some(0.0)),
            at(Some(95.0), Some(10.0)),
        ]);
        assert_eq!(points.len(), 1);
        assert_eq!((points[0].lat, points[0].lon), (52.5, 13.4));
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
