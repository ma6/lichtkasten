//! Finding photos by what is in them (#84): "dog", "beach", "snow". On by
//! default (the setting `labels`). A worker of its own looks at every photo
//! the index knows, the open folder first, one after another and with low
//! priority, and keeps Vision's labels in the index (store.rs). Only a
//! cache: nothing goes into the sidecars. The frontend matches search words
//! against the labels' names in German and English (src/lib/search/).
//! Plan: docs/plaene/inhalt-suchen.md.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::index::{Index, Taken, Updated, UPDATED_EVENT};

#[cfg(target_os = "macos")]
pub mod macos;
pub mod store;

/// Sent while the worker looks: `{ done, total }`.
pub const PROGRESS_EVENT: &str = "labels://progress";

#[derive(Default)]
pub struct Labels {
    enabled: AtomicBool,
    /// Something new to look at.
    kicked: Mutex<bool>,
    wake: Condvar,
    /// The open folder: its photos are looked at first.
    first: Mutex<Option<PathBuf>>,
    /// Another folder opened: the pass starts again with that one.
    restart: AtomicBool,
    /// Photos whose file was gone, skipped until their folder is opened.
    missing: Mutex<std::collections::HashSet<PathBuf>>,
    progress: Mutex<Progress>,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    /// The photos looked at and all of them, while it looks.
    pub done: usize,
    pub total: usize,
}

impl Labels {
    fn kick(&self) {
        *self.kicked.lock().unwrap() = true;
        self.wake.notify_one();
    }
}

/// Something may be new to look at: the index read a folder.
pub fn kick(app: &AppHandle) {
    if let Some(labels) = app.try_state::<Arc<Labels>>()
        && labels.enabled.load(Ordering::Relaxed)
    {
        labels.kick();
    }
}

/// A folder was opened: its photos come first, also those that were gone.
pub fn opened(app: &AppHandle, folder: &Path) {
    if let Some(labels) = app.try_state::<Arc<Labels>>() {
        labels.missing.lock().unwrap().retain(|p| !p.starts_with(folder));
        let mut first = labels.first.lock().unwrap();
        if first.as_deref() != Some(folder) {
            *first = Some(folder.to_path_buf());
            labels.restart.store(true, Ordering::Relaxed);
        }
    }
}

/// Whether the setting is on, read from the settings store at launch.
fn setting_on(app: &AppHandle) -> bool {
    use tauri_plugin_store::StoreExt;
    app.store("settings.json").ok().and_then(|s| s.get("labels")).and_then(|v| v.as_bool()).unwrap_or(true)
}

/// Starts the worker; call once in setup, after the index.
pub fn start(app: &AppHandle) -> tauri::Result<Arc<Labels>> {
    let labels = Arc::new(Labels::default());
    labels.enabled.store(setting_on(app), Ordering::Relaxed);
    *labels.kicked.lock().unwrap() = true;
    let worker = Arc::clone(&labels);
    let handle = app.clone();
    std::thread::Builder::new().name("labels".into()).spawn(move || {
        lower_priority();
        loop {
            {
                let mut kicked = worker.kicked.lock().unwrap();
                while !(*kicked && worker.enabled.load(Ordering::Relaxed) && !crate::background::resting()) {
                    kicked = worker.wake.wait(kicked).unwrap();
                }
                *kicked = false;
            }
            // A pass that stopped for another folder goes on with that one.
            while look(&handle, &worker) {}
        }
    })?;
    Ok(labels)
}

/// The worker yields to everything the person is doing.
fn lower_priority() {
    #[cfg(target_os = "macos")]
    // SAFETY: sets the quality of service of the calling thread only.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
}

/// One pass over everything not looked at yet. True if it stopped because
/// another folder was opened.
fn look(app: &AppHandle, labels: &Labels) -> bool {
    let Some(index) = app.try_state::<Arc<Index>>() else { return false };
    labels.restart.store(false, Ordering::Relaxed);
    let first = labels.first.lock().unwrap().clone();
    let pending: Vec<_> = {
        let missing = labels.missing.lock().unwrap();
        store::pending(&index, first.as_deref()).into_iter().filter(|(path, ..)| !missing.contains(path)).collect()
    };
    if pending.is_empty() {
        return false;
    }
    let total = pending.len();
    let mut last = std::time::Instant::now();
    let mut seen: BTreeMap<PathBuf, Vec<(String, Vec<String>)>> = BTreeMap::new();
    let mut restarted = false;
    for (done, (path, size, mtime)) in pending.into_iter().enumerate() {
        // Switched off, or the window closed: the rest once one opens (#119).
        if !labels.enabled.load(Ordering::Relaxed) || crate::background::resting() {
            break;
        }
        if labels.restart.load(Ordering::Relaxed) {
            restarted = true;
            break;
        }
        *labels.progress.lock().unwrap() = Progress { done, total };
        if last.elapsed().as_millis() > 500 {
            last = std::time::Instant::now();
            let _ = app.emit_to("main", PROGRESS_EVENT, Progress { done, total });
            send(app, &index, std::mem::take(&mut seen));
        }
        // Gone since the index read it (a disk that went away, a folder
        // deleted): skipped until the folder is opened again or the next
        // launch, not stored, so its photos are looked at once the disk is
        // back. Unreadable
        // otherwise: left for the next pass.
        if !path.exists() {
            labels.missing.lock().unwrap().insert(path);
            continue;
        }
        let Some(found) = classify(&path) else { continue };
        // Switched off meanwhile: nothing more goes into the cache.
        if !labels.enabled.load(Ordering::Relaxed) {
            break;
        }
        store::put(&index, &path, size, mtime, &found);
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) {
            seen.entry(folder.to_path_buf()).or_default().push((name.to_owned(), found));
        }
    }
    send(app, &index, seen);
    *labels.progress.lock().unwrap() = Progress::default();
    if !restarted {
        store::prune(&index);
    }
    let _ = app.emit_to("main", PROGRESS_EVENT, Progress::default());
    restarted
}

/// Tells the open grid what was seen, as news from the index: with the
/// capture date and place it already has, so nothing of that is lost.
fn send(app: &AppHandle, index: &Index, seen: BTreeMap<PathBuf, Vec<(String, Vec<String>)>>) {
    for (folder, found) in seen {
        let headers = index.headers(&folder);
        let entries = found
            .into_iter()
            .filter_map(|(name, labels)| {
                let h = headers.get(&name)?;
                Some(Taken {
                    place: crate::places::place_at(h.lat, h.lon),
                    taken: h.taken.clone(),
                    motion: h.motion,
                    labels,
                    name,
                })
            })
            .collect();
        let _ = app.emit_to("main", UPDATED_EVENT, Updated { folder: folder.to_string_lossy().into_owned(), entries });
    }
}

fn classify(path: &Path) -> Option<Vec<String>> {
    #[cfg(target_os = "macos")]
    return std::panic::catch_unwind(|| crate::thumbs::macos::pooled(|| macos::labels_of(path))).ok().flatten();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

// --- Commands -------------------------------------------------------------------

/// Switches finding photos by what is in them on or off. Off stops the
/// worker and takes every label out of the cache.
#[tauri::command]
pub async fn labels_enable(labels: State<'_, Arc<Labels>>, index: State<'_, Arc<Index>>, on: bool) -> Result<(), ()> {
    labels.enabled.store(on, Ordering::Relaxed);
    if on {
        labels.kick();
    } else {
        let index = Arc::clone(&index);
        crate::blocking(move || store::forget_all(&index)).await;
        *labels.progress.lock().unwrap() = Progress::default();
    }
    Ok(())
}

#[tauri::command]
pub fn labels_status(labels: State<'_, Arc<Labels>>) -> Status {
    let p = *labels.progress.lock().unwrap();
    Status { enabled: labels.enabled.load(Ordering::Relaxed), done: p.done, total: p.total }
}
