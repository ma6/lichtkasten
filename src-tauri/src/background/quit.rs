//! ⌘Q while sorting in goes on in the background (#125): asks whether to
//! keep running, with "always" to remember it. ⌘Q a second time quits
//! completely, as in a browser. Only the app's own Quit item comes here;
//! the Dock, logging out and the restart after an update quit at once, so
//! the question never holds up shutting down the Mac. Main thread only.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication, NSControlStateValueOn, NSEvent,
    NSEventMask, NSEventModifierFlags,
};
use objc2_foundation::{NSRunLoop, NSString};
use tauri::{AppHandle, Manager};

use crate::intake::{self, Settings};
use crate::menu::Lang;

/// With "always", a second ⌘Q within this time quits completely. Until
/// then Lichtkasten stays in front, so the key does not reach the app
/// behind it.
const SECOND: Duration = Duration::from_millis(1200);

thread_local! {
    static ASKING: Cell<bool> = const { Cell::new(false) };
    /// When ⌘Q last left Lichtkasten running without asking.
    static LEFT: Cell<Option<Instant>> = const { Cell::new(None) };
    static MONITOR: RefCell<Option<objc2::rc::Retained<objc2::runtime::AnyObject>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Ask,
    /// Close the windows, go on sorting in.
    Keep,
    Quit,
}

/// What ⌘Q does. `again`: it was pressed just before.
fn step(active: bool, always: bool, again: bool) -> Step {
    match (active, always) {
        (false, _) => Step::Quit,
        (true, _) if again => Step::Quit,
        (true, true) => Step::Keep,
        (true, false) => Step::Ask,
    }
}

/// Holding ⌘Q a little too long is not a second press: key repeats of ⌘Q
/// are swallowed. Call once in setup.
pub fn start() {
    let handler = RcBlock::new(|event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit hands over a valid event.
        let e = unsafe { event.as_ref() };
        let quit = e.modifierFlags().contains(NSEventModifierFlags::Command)
            && e.charactersIgnoringModifiers().is_some_and(|c| c.to_string().eq_ignore_ascii_case("q"));
        if quit && e.isARepeat() { std::ptr::null_mut() } else { event.as_ptr() }
    });
    // SAFETY: the block returns the event it got, or null to swallow it.
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler) };
    MONITOR.set(monitor);
}

/// "Quit Lichtkasten" in the app menu, ⌘Q.
pub fn requested(app: &AppHandle) {
    if ASKING.get() {
        return now(app);
    }
    let again = LEFT.take().is_some_and(|at| at.elapsed() < SECOND);
    match step(super::active(app), intake::load(app).quit_keeps, again) {
        Step::Quit => app.exit(0),
        Step::Keep => {
            LEFT.set(Some(Instant::now()));
            close_windows(app);
        }
        Step::Ask => {
            ASKING.set(true);
            let app = app.clone();
            let ask = RcBlock::new(move || ask(&app));
            // Not from within the menu event: the dialog runs its own loop,
            // and windows and runs must go on behind it.
            // SAFETY: called and run on the main thread.
            unsafe { NSRunLoop::mainRunLoop().performBlock(&ask) };
        }
    }
}

/// Quits completely, also while the question is open.
pub fn now(app: &AppHandle) {
    if ASKING.get()
        && let Some(mtm) = MainThreadMarker::new()
    {
        NSApplication::sharedApplication(mtm).stopModalWithCode(NSAlertSecondButtonReturn);
        return;
    }
    app.exit(0);
}

/// How long to stay in front after the last window closed.
pub fn linger() -> Option<Duration> {
    LEFT.get().and_then(|at| SECOND.checked_sub(at.elapsed()))
}

fn close_windows(app: &AppHandle) {
    for window in app.webview_windows().values() {
        let _ = window.close();
    }
}

struct Texts {
    title: &'static str,
    text: &'static str,
    always: &'static str,
    keep: &'static str,
    quit: &'static str,
    cancel: &'static str,
}

fn texts(lang: Lang) -> Texts {
    match lang {
        Lang::De => Texts {
            title: "Neue Fotos weiter einsortieren?",
            text: "Lichtkasten kann im Hintergrund weiterlaufen. Noch einmal ⌘Q beendet es ganz. Das geht auch jederzeit über das Symbol in der Menüleiste.",
            always: "Immer im Hintergrund weiterlaufen",
            keep: "Im Hintergrund weiterlaufen",
            quit: "Ganz beenden",
            cancel: "Abbrechen",
        },
        Lang::En => Texts {
            title: "Keep sorting in new photos?",
            text: "Lichtkasten can keep running in the background. Press ⌘Q again to quit completely. You can also do that at any time with the icon in the menu bar.",
            always: "Always keep running in the background",
            keep: "Keep Running",
            quit: "Quit Completely",
            cancel: "Cancel",
        },
    }
}

fn ask(app: &AppHandle) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let texts = texts(super::menubar::lang(app));
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(texts.title));
    alert.setInformativeText(&NSString::from_str(texts.text));
    alert.addButtonWithTitle(&NSString::from_str(texts.keep));
    let quit = alert.addButtonWithTitle(&NSString::from_str(texts.quit));
    quit.setKeyEquivalent(&NSString::from_str("q"));
    quit.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
    let cancel = alert.addButtonWithTitle(&NSString::from_str(texts.cancel));
    cancel.setKeyEquivalent(&NSString::from_str("\u{1b}"));
    alert.setShowsSuppressionButton(true);
    let always = alert.suppressionButton();
    if let Some(always) = &always {
        always.setTitle(&NSString::from_str(texts.always));
    }
    let answer = alert.runModal();
    alert.window().orderOut(None);
    ASKING.set(false);
    if answer == NSAlertSecondButtonReturn {
        app.exit(0);
    } else if answer == NSAlertFirstButtonReturn {
        // Only together with "keep": with "quit" it would contradict itself.
        if always.is_some_and(|b| b.state() == NSControlStateValueOn) {
            intake::store(app, &Settings { quit_keeps: true, ..intake::load(app) });
        }
        close_windows(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_while_sorting_in_goes_on() {
        assert_eq!(step(false, false, false), Step::Quit);
        assert_eq!(step(false, true, false), Step::Quit);
        assert_eq!(step(true, false, false), Step::Ask);
        assert_eq!(step(true, true, false), Step::Keep);
    }

    #[test]
    fn a_second_press_quits() {
        assert_eq!(step(true, true, true), Step::Quit);
        assert_eq!(step(true, false, true), Step::Quit);
    }
}
