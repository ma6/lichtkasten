//! Watched folders (#60): new photos and videos there are sorted in on
//! their own while Lichtkasten runs, with or without a window (#119). FSEvents through `notify`; a folder
//! is sorted in once no event came for a few seconds, and the run itself
//! leaves alone what is still being written (see `stable` in mod.rs).
//! /Volumes is watched as well, so a memory card is sorted in when it is
//! plugged in.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Manager};

/// How long a watched folder must be quiet before it is sorted in.
const QUIET: Duration = Duration::from_secs(3);
const VOLUMES: &str = "/Volumes";

#[derive(Default)]
pub struct IntakeWatch {
    watcher: Mutex<Option<RecommendedWatcher>>,
    /// The watched folders as set and as the disk names them.
    roots: Mutex<Vec<(PathBuf, PathBuf)>>,
}

/// The watched folder an event at `path` belongs to.
fn root_of<'a>(roots: &'a [(PathBuf, PathBuf)], path: &Path) -> Option<&'a PathBuf> {
    roots.iter().find(|(_, real)| path.starts_with(real)).map(|(set, _)| set)
}

/// Waits until a folder has been quiet for `QUIET`, then hands it on.
#[derive(Default)]
struct Quiet {
    last: HashMap<PathBuf, Instant>,
}

impl Quiet {
    fn touch(&mut self, root: PathBuf, now: Instant) {
        self.last.insert(root, now);
    }

    fn due(&mut self, now: Instant) -> Vec<PathBuf> {
        let due: Vec<PathBuf> =
            self.last.iter().filter(|(_, t)| now.duration_since(**t) >= QUIET).map(|(p, _)| p.clone()).collect();
        for root in &due {
            self.last.remove(root);
        }
        due
    }

    /// How long until the next folder is due; None while none waits, so
    /// the thread sleeps until something happens.
    fn wait(&self, now: Instant) -> Option<Duration> {
        self.last.values().map(|t| QUIET.saturating_sub(now.duration_since(*t))).min()
    }
}

enum Signal {
    Paths(Vec<PathBuf>),
}

/// Watches what the settings say, or nothing. Every watched folder that is
/// there is sorted in once now: at launch, when switched on, when added.
pub fn refresh(app: &AppHandle) {
    let Some(state) = app.try_state::<IntakeWatch>() else { return };
    let settings = super::load(app);
    let mut slot = state.watcher.lock().expect("intake watch lock");
    *slot = None;
    let roots: Vec<(PathBuf, PathBuf)> = if settings.watching {
        settings.watched.iter().map(|p| (PathBuf::from(p), super::real(Path::new(p)))).collect()
    } else {
        Vec::new()
    };
    *state.roots.lock().expect("intake watch lock") = roots.clone();
    if roots.is_empty() {
        return;
    }
    let (tx, rx) = mpsc::channel::<Signal>();
    let Ok(mut watcher) = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event {
            let _ = tx.send(Signal::Paths(event.paths));
        }
    }) else {
        return;
    };
    for (set, _) in &roots {
        if set.is_dir() {
            let _ = watcher.watch(set, RecursiveMode::Recursive);
            super::enqueue(app, set.clone(), true);
        }
    }
    let _ = watcher.watch(Path::new(VOLUMES), RecursiveMode::NonRecursive);
    *slot = Some(watcher);
    let handle = app.clone();
    // Ends when the watcher (and with it the sender) is replaced.
    let _ = std::thread::Builder::new().name("intake-watch".into()).spawn(move || listen(&handle, &roots, &rx));
}

fn listen(app: &AppHandle, roots: &[(PathBuf, PathBuf)], rx: &mpsc::Receiver<Signal>) {
    let mut quiet = Quiet::default();
    loop {
        let signal = match quiet.wait(Instant::now()) {
            Some(wait) => rx.recv_timeout(wait),
            None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        match signal {
            Ok(Signal::Paths(paths)) => {
                for path in paths {
                    if path.parent() == Some(Path::new(VOLUMES)) {
                        // A disk came or went: watch what is there now.
                        let handle = app.clone();
                        let _ = handle.clone().run_on_main_thread(move || refresh(&handle));
                        return;
                    }
                    if let Some(root) = root_of(roots, &path) {
                        quiet.touch(root.clone(), Instant::now());
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        for root in quiet.due(Instant::now()) {
            super::enqueue(app, root, true);
        }
    }
}

/// Sorts `root` in again after a while: files were still being written.
pub fn later(app: &AppHandle, root: PathBuf) {
    let handle = app.clone();
    let _ = std::thread::Builder::new().name("intake-later".into()).spawn(move || {
        std::thread::sleep(QUIET);
        super::enqueue(&handle, root, true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_until_a_folder_is_quiet() {
        let mut quiet = Quiet::default();
        let start = Instant::now();
        quiet.touch(PathBuf::from("/card"), start);
        assert!(quiet.due(start + Duration::from_secs(1)).is_empty());
        assert_eq!(quiet.wait(start + Duration::from_secs(1)), Some(Duration::from_secs(2)));
        quiet.touch(PathBuf::from("/card"), start + Duration::from_secs(2));
        assert!(quiet.due(start + Duration::from_secs(4)).is_empty(), "the second file restarts the wait");
        assert_eq!(quiet.due(start + Duration::from_secs(5)), vec![PathBuf::from("/card")]);
        assert!(quiet.due(start + Duration::from_secs(9)).is_empty(), "once only");
        assert_eq!(quiet.wait(start + Duration::from_secs(9)), None, "nothing to wait for");
    }

    #[test]
    fn finds_the_watched_folder_of_a_file() {
        let roots = vec![(PathBuf::from("/tmp/in"), PathBuf::from("/private/tmp/in"))];
        assert_eq!(root_of(&roots, Path::new("/private/tmp/in/DCIM/a.jpg")), Some(&PathBuf::from("/tmp/in")));
        assert_eq!(root_of(&roots, Path::new("/private/tmp/other/a.jpg")), None);
    }
}
