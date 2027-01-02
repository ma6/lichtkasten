//! Installing an update while Lichtkasten goes on without a window (#126):
//! a restart that opens none. macOS only.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use tauri::{AppHandle, Manager};

/// Left behind for the next start, which then opens no window.
const MARK_FILE: &str = "restart-quietly";
/// An older mark is from a restart that never came; the start is one by hand.
const MARK_AGE: Duration = Duration::from_secs(60);
/// Time to open the window again, or to press ⌘Q a second time (#125).
const PAUSE: Duration = Duration::from_secs(10);

/// Waits a moment and for the sorting in under way, then restarts, if
/// there is still an update and no window.
pub fn restart_when_unused(app: &AppHandle) {
    if !unused(app) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(PAUSE);
        crate::intake::when_idle(&app, |app| {
            let (tell, answer) = mpsc::channel();
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let restart = unused(&handle) && leave_mark(&handle);
                if restart {
                    handle.request_restart();
                }
                let _ = tell.send(restart);
            });
            // This is the thread that sorts in: it starts nothing new now.
            if answer.recv() == Ok(true) {
                loop {
                    std::thread::park();
                }
            }
        });
    });
}

fn unused(app: &AppHandle) -> bool {
    app.webview_windows().is_empty() && super::active(app) && crate::update::ready(app)
}

fn mark_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|dir| dir.join(MARK_FILE))
}

/// False if it cannot be written: then the update waits for quitting.
fn leave_mark(app: &AppHandle) -> bool {
    mark_file(app).is_some_and(|file| std::fs::write(file, "").is_ok())
}

/// Whether this start is such a restart. Takes the mark away.
pub fn restarted_quietly(app: &AppHandle) -> bool {
    mark_file(app).is_some_and(|file| take_mark(&file, MARK_AGE))
}

fn take_mark(file: &Path, max_age: Duration) -> bool {
    let Ok(written) = std::fs::metadata(file).and_then(|m| m.modified()) else { return false };
    let removed = std::fs::remove_file(file).is_ok();
    removed && written.elapsed().is_ok_and(|age| age <= max_age)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_counts_once_and_only_when_fresh() {
        let file = std::env::temp_dir().join(format!("lichtkasten-mark-{}", std::process::id()));
        assert!(!take_mark(&file, MARK_AGE));
        std::fs::write(&file, "").unwrap();
        assert!(take_mark(&file, MARK_AGE));
        assert!(!take_mark(&file, MARK_AGE));
        std::fs::write(&file, "").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        assert!(!take_mark(&file, Duration::from_millis(5)));
        assert!(!file.exists());
    }
}
