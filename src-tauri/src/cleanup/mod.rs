//! "Tidy Up" (#42, #43): finds similar shots of one subject and suggests the
//! one to keep, and finds blurry or badly exposed photos, so that the rest
//! can go to the Trash in one go. Measured on the device; the results are a
//! cache in the index (index.rs), keyed by size and modification time, and
//! are never the truth: the photos are not changed, and deleting is the
//! frontend's explicit command through trash.rs.

pub mod measure;
#[cfg(target_os = "macos")]
mod macos;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::Manager;

use crate::index::Index;
use measure::{flaw_of, groups, seconds_of, suggest, Analysis, Candidate, Flaw, Reason, Shot};

/// Raised when the way of measuring changes: older results are measured again.
pub const VERSION: i64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanupError {
    /// Not on this system yet (#33).
    Unsupported,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum AnalysisEvent {
    Progress { done: usize, total: usize },
    Finished { cancelled: bool },
}

static RUN: AtomicU64 = AtomicU64::new(0);

/// Size and modification time (ms) of a file, the key of its cached results.
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    Some((meta.len(), mtime))
}

/// What is known about `path`, measuring it if the cache has nothing valid.
fn measured(index: &Index, path: &Path) -> Option<Analysis> {
    let (size, mtime) = stamp(path)?;
    if let Some(known) = index.analysis(path, size, mtime, VERSION) {
        return Some(known);
    }
    let analysis = measure(path)?;
    index.put_analysis(path, size, mtime, VERSION, &analysis);
    Some(analysis)
}

#[cfg(target_os = "macos")]
fn measure(path: &Path) -> Option<Analysis> {
    std::panic::catch_unwind(|| crate::thumbs::macos::pooled(|| macos::analyze(path))).ok().flatten()
}

#[cfg(not(target_os = "macos"))]
fn measure(_path: &Path) -> Option<Analysis> {
    None
}

/// Measures the photos that the cache does not know yet, a few at a time,
/// reporting progress. A newer call or `cancel_analysis` stops it.
#[tauri::command]
pub async fn analyze_photos(
    app: tauri::AppHandle,
    paths: Vec<String>,
    on_event: Channel<AnalysisEvent>,
) -> Result<(), CleanupError> {
    if !cfg!(target_os = "macos") {
        return Err(CleanupError::Unsupported);
    }
    let run = RUN.fetch_add(1, Ordering::SeqCst) + 1;
    let index = app.state::<Arc<Index>>().inner().clone();
    crate::blocking(move || {
        let total = paths.len();
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4));
        let _ = on_event.send(AnalysisEvent::Progress { done: 0, total });
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    if RUN.load(Ordering::SeqCst) != run {
                        return;
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(path) = paths.get(i) else { return };
                    let _ = measured(&index, Path::new(path));
                    let finished = done.fetch_add(1, Ordering::SeqCst) + 1;
                    if finished.is_multiple_of(8) || finished == total {
                        let _ = on_event.send(AnalysisEvent::Progress { done: finished, total });
                    }
                });
            }
        });
        let cancelled = RUN.load(Ordering::SeqCst) != run;
        let _ = on_event.send(AnalysisEvent::Finished { cancelled });
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn cancel_analysis() {
    RUN.fetch_add(1, Ordering::SeqCst);
}

/// A photo as the plan needs it from the frontend.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanPhoto {
    pub path: String,
    pub rating: u8,
    pub taken: Option<String>,
    pub modified: Option<u64>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// In the order they were taken.
    pub paths: Vec<String>,
    pub keep: String,
    pub reason: Reason,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    pub path: String,
    pub flaw: Flaw,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub groups: Vec<Group>,
    /// Failed photos that are in no group (a group shows its own).
    pub failed: Vec<Failed>,
}

/// Groups and failed photos among those already measured.
pub fn plan_of(photos: &[PlanPhoto], known: &[Option<Analysis>]) -> Plan {
    let measured: Vec<usize> = (0..photos.len()).filter(|&i| known[i].is_some()).collect();
    let time = |i: usize| {
        let photo = &photos[i];
        photo.taken.as_deref().and_then(seconds_of).or(photo.modified.map(|ms| (ms / 1000) as i64)).unwrap_or(0)
    };
    let shots: Vec<Shot> =
        measured.iter().map(|&i| Shot { time: time(i), print: &known[i].as_ref().unwrap().print }).collect();
    let mut grouped = vec![false; photos.len()];
    let mut plan = Plan::default();
    for members in groups(&shots) {
        let members: Vec<usize> = members.into_iter().map(|k| measured[k]).collect();
        let candidates: Vec<Candidate> = members
            .iter()
            .map(|&i| Candidate { rating: photos[i].rating, analysis: known[i].as_ref().unwrap() })
            .collect();
        let (keep, reason) = suggest(&candidates);
        members.iter().for_each(|&i| grouped[i] = true);
        plan.groups.push(Group {
            paths: members.iter().map(|&i| photos[i].path.clone()).collect(),
            keep: photos[members[keep]].path.clone(),
            reason,
        });
    }
    for &i in &measured {
        if let Some(flaw) = flaw_of(known[i].as_ref().unwrap()).filter(|_| !grouped[i]) {
            plan.failed.push(Failed { path: photos[i].path.clone(), flaw });
        }
    }
    plan
}

/// The plan from what the cache knows now; photos not measured yet are left
/// out, so the frontend can ask again while measuring goes on.
#[tauri::command]
pub async fn cleanup_plan(app: tauri::AppHandle, photos: Vec<PlanPhoto>) -> Plan {
    let index = app.state::<Arc<Index>>().inner().clone();
    crate::blocking(move || {
        let known: Vec<Option<Analysis>> = photos
            .iter()
            .map(|p| {
                let path = PathBuf::from(&p.path);
                stamp(&path).and_then(|(size, mtime)| index.analysis(&path, size, mtime, VERSION))
            })
            .collect();
        plan_of(&photos, &known)
    })
    .await
}

/// A feature print as bytes for the cache, and back.
pub fn print_bytes(print: &[f32]) -> Vec<u8> {
    print.iter().flat_map(|v| v.to_le_bytes()).collect()
}

pub fn print_of(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(path: &str, taken: &str, rating: u8) -> PlanPhoto {
        PlanPhoto { path: path.into(), rating, taken: Some(taken.into()), modified: None }
    }

    fn analysis(sharpness: f32, print: &[f32]) -> Option<Analysis> {
        Some(Analysis { sharpness, brightness: 118.0, print: measure::unit(print.to_vec()), ..Analysis::default() })
    }

    #[test]
    fn plans_groups_and_failed_photos() {
        let photos = [
            photo("/a/1.jpg", "2024-05-01T10:00:00", 0),
            photo("/a/2.jpg", "2024-05-01T10:00:05", 0),
            photo("/a/3.jpg", "2024-05-01T10:00:09", 0),
            photo("/a/4.jpg", "2024-05-01T12:00:00", 0),
            photo("/a/5.jpg", "2024-05-01T13:00:00", 0),
        ];
        let known = [
            analysis(300.0, &[1.0, 0.0]),
            analysis(900.0, &[1.0, 0.1]),
            analysis(5.0, &[1.0, 0.05]),
            analysis(5.0, &[0.0, 1.0]),
            None,
        ];
        let plan = plan_of(&photos, &known);
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].paths, ["/a/1.jpg", "/a/2.jpg", "/a/3.jpg"]);
        assert_eq!(plan.groups[0].keep, "/a/2.jpg");
        assert_eq!(plan.groups[0].reason, Reason::Sharpest);
        // 3 is blurry too, but shows in its group; 5 is not measured yet.
        assert_eq!(plan.failed, [Failed { path: "/a/4.jpg".into(), flaw: Flaw::Blurry }]);
    }

    #[test]
    fn prints_survive_the_cache() {
        let print = vec![0.25, -1.5, 3.0];
        assert_eq!(print_of(&print_bytes(&print)), print);
    }

    #[test]
    fn the_index_keeps_results_until_the_file_changes() {
        let index = Index::in_memory();
        let path = Path::new("/a/1.jpg");
        let a = Analysis { sharpness: 12.5, faces: Some(0.5), print: vec![0.6, 0.8], ..Analysis::default() };
        index.put_analysis(path, 10, 20, VERSION, &a);
        assert_eq!(index.analysis(path, 10, 20, VERSION), Some(a));
        assert_eq!(index.analysis(path, 10, 21, VERSION), None, "changed file");
        assert_eq!(index.analysis(path, 10, 20, VERSION + 1), None, "measured differently now");
    }
}
