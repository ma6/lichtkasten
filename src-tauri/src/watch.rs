//! Watching folders (#11): changes made in the Finder or by other apps
//! reach the grid and the folder tree without reloading. FSEvents through
//! `notify` watches the saved folders with their subfolders and the open
//! folder on its own (unless it lies in a saved one).
//!
//! Events are bundled: collected until 300 ms pass without one, at most
//! for a second, then sent as one `fs://changed` with the folders they
//! touched. Copying 5,000 photos thus costs a handful of re-reads, not
//! 5,000.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter, Manager};

/// Sent to the main window with the changed folders.
pub const CHANGED_EVENT: &str = "fs://changed";
const QUIET: Duration = Duration::from_millis(300);
const LONGEST: Duration = Duration::from_secs(1);

pub struct Watch {
    inner: Mutex<Inner>,
}

struct Inner {
    watcher: Option<RecommendedWatcher>,
    /// What is watched now, and how.
    watched: Vec<(PathBuf, RecursiveMode)>,
    /// The folder the main window shows.
    open: Option<PathBuf>,
    /// It is shown with its subfolders (#14): watch them too.
    open_deep: bool,
}

impl Watch {
    /// Starts the watcher and the thread that bundles its events. Without
    /// a watcher (FSEvents refused) the app works as before, only without
    /// live updates.
    pub fn start(app: AppHandle) -> Watch {
        let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event {
                let _ = tx.send(event.paths);
            }
        })
        .ok();
        std::thread::Builder::new()
            .name("watch".into())
            .spawn(move || bundle(rx, |dirs| {
                // Without a window (#119) all is read when one opens.
                if crate::background::resting() {
                    return;
                }
                // The index catches up with saved folders that are not open.
                if let Some(index) = app.try_state::<std::sync::Arc<crate::index::Index>>() {
                    for dir in &dirs {
                        index.read_later(PathBuf::from(dir));
                    }
                }
                let _ = app.emit_to("main", CHANGED_EVENT, dirs);
            }))
            .expect("watch thread");
        Watch { inner: Mutex::new(Inner { watcher, watched: Vec::new(), open: None, open_deep: false }) }
    }
}

/// Collects events and hands on each bundle, until the watcher is gone.
fn bundle(rx: mpsc::Receiver<Vec<PathBuf>>, mut send: impl FnMut(Vec<String>)) {
    let mut bundler = Bundler::default();
    loop {
        // Nothing collected: sleep until something happens.
        let event = if bundler.last.is_some() {
            rx.recv_timeout(Duration::from_millis(50))
        } else {
            rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match event {
            Ok(paths) => bundler.add(Instant::now(), &paths),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if let Some(dirs) = bundler.take_if_due(Instant::now()) {
            send(dirs);
        }
    }
}

/// The folders touched by events since the last bundle, and when.
#[derive(Default)]
pub struct Bundler {
    dirs: BTreeSet<PathBuf>,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Bundler {
    /// Notes the folders these paths are in. Hidden files (.DS_Store, our
    /// own temporary files) are left out: the Finder writes them all the
    /// time, and they change nothing the app shows.
    pub fn add(&mut self, now: Instant, paths: &[PathBuf]) {
        let mut any = false;
        for path in paths {
            let hidden = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
            if hidden {
                continue;
            }
            if let Some(parent) = path.parent() {
                self.dirs.insert(parent.to_path_buf());
            }
            // A folder that appeared or went: the folder itself too.
            self.dirs.insert(path.clone());
            any = true;
        }
        if any {
            self.first.get_or_insert(now);
            self.last = Some(now);
        }
    }

    /// The bundle, once it has been quiet for QUIET or collecting for LONGEST.
    pub fn take_if_due(&mut self, now: Instant) -> Option<Vec<String>> {
        let (first, last) = (self.first?, self.last?);
        if now.duration_since(last) < QUIET && now.duration_since(first) < LONGEST {
            return None;
        }
        self.first = None;
        self.last = None;
        let dirs = std::mem::take(&mut self.dirs);
        Some(dirs.into_iter().map(|d| d.to_string_lossy().into_owned()).collect())
    }
}

/// What should be watched: saved folders with their subfolders, the open
/// folder alone (with `deep` its subfolders too) if it is not inside one of
/// them.
pub fn wanted(saved: &[String], open: Option<&Path>, deep: bool) -> Vec<(PathBuf, RecursiveMode)> {
    let mut list: Vec<(PathBuf, RecursiveMode)> =
        saved.iter().map(|p| (PathBuf::from(p), RecursiveMode::Recursive)).collect();
    if let Some(open) = open
        && !saved.iter().any(|p| open.starts_with(p))
    {
        let mode = if deep { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
        list.push((open.to_path_buf(), mode));
    }
    list
}

/// Brings the watcher in line with the saved folders, the photo folders
/// (#47) and the open one.
/// A folder that is not there (disk unplugged) is skipped and tried again
/// on the next call.
pub fn refresh(app: &AppHandle) {
    let Some(watch) = app.try_state::<Watch>() else { return };
    let saved = crate::photo_folders::outermost(&[&crate::photo_folders::load(app), &crate::saved::load(app)]);
    let mut inner = watch.inner.lock().expect("watch lock");
    let wanted = wanted(&saved, inner.open.as_deref(), inner.open_deep);
    let current = std::mem::take(&mut inner.watched);
    let Some(watcher) = inner.watcher.as_mut() else { return };
    for (path, mode) in &current {
        if !wanted.contains(&(path.clone(), *mode)) {
            let _ = watcher.unwatch(path);
        }
    }
    let mut watched = Vec::new();
    for (path, mode) in wanted {
        let ok = current.contains(&(path.clone(), mode)) || watcher.watch(&path, mode).is_ok();
        if ok {
            watched.push((path, mode));
        }
    }
    inner.watched = watched;
}

/// The main window shows this folder now (or none). Returns its real path
/// (links resolved, /tmp as /private/tmp), as FSEvents will name it.
#[tauri::command]
pub fn watch_folder(app: AppHandle, path: Option<String>, deep: Option<bool>) -> Option<String> {
    let real = path.as_ref().map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p)));
    if let Some(watch) = app.try_state::<Watch>() {
        let mut inner = watch.inner.lock().expect("watch lock");
        inner.open = real.clone();
        inner.open_deep = deep.unwrap_or(false);
    }
    refresh(&app);
    real.map(|p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn bundles_until_it_is_quiet() {
        let start = Instant::now();
        let mut b = Bundler::default();
        b.add(start, &paths(&["/Fotos/a.jpg", "/Fotos/b.jpg"]));
        b.add(start + Duration::from_millis(100), &paths(&["/Fotos/2023/c.jpg"]));
        assert_eq!(b.take_if_due(start + Duration::from_millis(200)), None, "still busy");
        let dirs = b.take_if_due(start + Duration::from_millis(450)).unwrap();
        assert!(dirs.contains(&"/Fotos".to_string()));
        assert!(dirs.contains(&"/Fotos/2023".to_string()));
        assert_eq!(b.take_if_due(start + Duration::from_secs(5)), None, "nothing new");
    }

    #[test]
    fn sends_at_least_every_second_while_busy() {
        let start = Instant::now();
        let mut b = Bundler::default();
        for i in 0..20 {
            b.add(start + Duration::from_millis(i * 60), &paths(&[&format!("/Fotos/{i}.jpg")]));
        }
        assert!(b.take_if_due(start + Duration::from_millis(1_100)).is_some());
    }

    #[test]
    fn ignores_hidden_files() {
        let mut b = Bundler::default();
        b.add(Instant::now(), &paths(&["/Fotos/.DS_Store", "/Fotos/.a.jpg.xmp.lk-tmp"]));
        assert_eq!(b.take_if_due(Instant::now() + Duration::from_secs(2)), None);
    }

    #[test]
    fn watches_saved_folders_deep_and_the_open_one_alone() {
        let saved = vec!["/Fotos".to_string()];
        assert_eq!(
            wanted(&saved, Some(Path::new("/Karte/DCIM")), false),
            vec![
                (PathBuf::from("/Fotos"), RecursiveMode::Recursive),
                (PathBuf::from("/Karte/DCIM"), RecursiveMode::NonRecursive)
            ]
        );
        assert_eq!(wanted(&saved, Some(Path::new("/Fotos/2023")), false).len(), 1, "inside a saved one");
        assert_eq!(wanted(&[], Some(Path::new("/Karte")), true), vec![(PathBuf::from("/Karte"), RecursiveMode::Recursive)]);
    }
}
