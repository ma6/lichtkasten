//! Sorting in with the window closed (#119): with the switch on, closing
//! the last window leaves Lichtkasten running without a Dock icon, with an
//! icon in the menu bar. The windows are really closed, not hidden, so
//! nothing of them stays in memory. Starting Lichtkasten again by hand
//! brings the main window back. macOS only; elsewhere the switch is not
//! offered and the last window ends the app.

mod journal;
#[cfg(target_os = "macos")]
mod login;
#[cfg(target_os = "macos")]
mod menubar;
#[cfg(target_os = "macos")]
mod notify;
#[cfg(target_os = "macos")]
mod quit;
#[cfg(target_os = "macos")]
mod update;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager};

use crate::intake::Settings;
use journal::Journal;
pub use journal::Outcome;

/// No main window: finding faces and contents waits, saved folders are not
/// read again. True from launch until the first window opens.
static RESTING: AtomicBool = AtomicBool::new(true);

pub fn resting() -> bool {
    RESTING.load(Ordering::Relaxed)
}

#[derive(Default)]
pub struct Background {
    journal: Mutex<Journal>,
}

/// Whether the settings ask to go on without a window. Without a watched
/// folder there would be nothing to do.
fn wanted(settings: &Settings) -> bool {
    settings.background && settings.watching && !settings.watched.is_empty()
}

pub fn active(app: &AppHandle) -> bool {
    cfg!(target_os = "macos") && wanted(&crate::intake::load(app))
}

/// The settings changed from `was`: what follows from turning it on or off.
pub fn changed(app: &AppHandle, was: &Settings, now: &Settings) {
    #[cfg(target_os = "macos")]
    if wanted(was) != wanted(now) {
        login::set(wanted(now));
        if wanted(now) {
            notify::ask();
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (was, now);
    apply(app);
}

/// Whether to start without a window: started by macOS at login, or by
/// Lichtkasten itself after an update. Every other start is one by hand.
/// Ask during setup only, once.
pub fn starts_quietly(app: &AppHandle) -> bool {
    #[cfg(target_os = "macos")]
    {
        let after_update = update::restarted_quietly(app);
        (after_update || login::launched_at_login()) && active(app)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        false
    }
}

/// Whether Lichtkasten starts with the Mac, for the settings; None where
/// that cannot be said.
#[tauri::command]
pub async fn background_login() -> Option<bool> {
    #[cfg(target_os = "macos")]
    return crate::blocking(login::enabled).await;
    #[cfg(not(target_os = "macos"))]
    None
}

/// Switches starting with the Mac on again after it was switched off in
/// System Settings, or shows the place there.
#[tauri::command]
pub async fn background_login_repair() {
    #[cfg(target_os = "macos")]
    crate::blocking(login::repair).await;
}

/// Brings the menu bar icon in line with the settings, and ends the app if
/// it was switched off and no window is open. Call once the first window
/// is there (or the quiet start decided), and when the settings change.
pub fn apply(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let settings = crate::intake::load(&handle);
        handle.state::<Background>().journal.lock().expect("journal lock").keep_only(&settings.watched);
        #[cfg(target_os = "macos")]
        menubar::sync(&handle, active(&handle));
        end_if_unused(&handle);
    });
}

/// Ends the app when nothing keeps it: no window, not switched on. Waits
/// for the runs under way.
fn end_if_unused(app: &AppHandle) {
    let unused = |app: &AppHandle| app.webview_windows().is_empty() && !active(app);
    if !unused(app) {
        return;
    }
    crate::intake::when_idle(app, move |app| {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            // A window may have opened meanwhile, or the switch is on again.
            if unused(&handle) {
                handle.exit(0);
            }
        });
    });
}

/// A window is about to open: back into the Dock.
pub fn window_opens(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// The main window is there: what waited goes on.
pub fn main_opened(app: &AppHandle) {
    RESTING.store(false, Ordering::Relaxed);
    crate::index::read_known(app);
    crate::faces::kick(app);
    crate::labels::kick(app);
}

/// The main window is gone, whether or not the app goes on.
pub fn main_closed(app: &AppHandle) {
    RESTING.store(true, Ordering::Relaxed);
    // A slideshow that ended with its window.
    crate::awake::keep_awake(false);
    crate::watch::watch_folder(app.clone(), None, None);
    *app.state::<crate::AppState>().menu_state.lock().expect("menu state lock") = Default::default();
    crate::refresh_menu(app);
}

/// Our own Quit item (⌘Q, #125): asks first if sorting in would go on.
#[cfg(target_os = "macos")]
pub fn quit_requested(app: &AppHandle) {
    quit::requested(app);
}

/// The last window closed and the app goes on: out of the Dock. After ⌘Q a
/// moment later, so a second ⌘Q still comes here.
pub fn windows_gone(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    match quit::linger() {
        None => {
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        }
        Some(wait) => {
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(wait);
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if handle.webview_windows().is_empty() {
                        let _ = handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
                    }
                });
            });
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    restart_for_update(app);
}

/// Without a window Lichtkasten may run for weeks: an update that waits for
/// quitting is installed soon after the last window closed, with a restart
/// that opens none. Does nothing if no update waits or a window is open.
pub fn restart_for_update(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    update::restart_when_unused(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Lichtkasten was started by hand, or opened from the menu bar: the main
/// window, new or brought to the front.
pub fn show_main(app: &AppHandle) {
    match app.get_webview_window("main") {
        Some(window) => {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        None => {
            if let Ok(window) = crate::create_main_window(app) {
                let _ = window.set_focus();
            }
        }
    }
}

/// Call in setup, before the first window.
pub fn start(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        notify::start(app);
        quit::start();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// The settings at "Sort In".
#[cfg(target_os = "macos")]
fn show_settings(app: &AppHandle) {
    let title = match menubar::lang(app) {
        crate::menu::Lang::De => "Einstellungen",
        crate::menu::Lang::En => "Settings",
    };
    let _ = crate::show_settings(app, Some(title), Some("intake"));
}

/// A run ended: the menu bar icon says so, and without a main window a
/// notification (with one, its own notice does).
pub fn finished(app: &AppHandle, outcome: Outcome) {
    let news = app.state::<Background>().journal.lock().expect("journal lock").note(outcome);
    #[cfg(target_os = "macos")]
    if let Some(news) = news.filter(|_| resting()) {
        notify::show(&news.message(menubar::lang(app)));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = news;
    refresh_status(app);
}

fn refresh_status(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || menubar::refresh_status(&handle));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// The language changed: the menu in the new one.
pub fn language_changed(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    menubar::rebuild(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Handles the items of the icon's menu; false for any other item.
pub fn menu_event(app: &AppHandle, id: &str) -> bool {
    #[cfg(target_os = "macos")]
    return menubar::event(app, id);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, id);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_the_switch_the_watching_and_a_folder() {
        let all = Settings { background: true, watching: true, watched: vec!["/in".into()], ..Settings::default() };
        assert!(wanted(&all));
        assert!(!wanted(&Settings { background: false, ..all.clone() }));
        assert!(!wanted(&Settings { watching: false, ..all.clone() }));
        assert!(!wanted(&Settings { watched: Vec::new(), ..all }));
    }
}
