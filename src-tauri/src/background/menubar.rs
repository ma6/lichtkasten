//! The icon in the menu bar and its menu (#119). Main thread only.

use std::sync::Mutex;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

use super::Background;
use crate::menu::{self, APP_NAME, Lang};

const TRAY_ID: &str = "background";
const STATUS_ID: &str = "background:status";
const OPEN_ID: &str = "background:open";
const SWITCH_ID: &str = "background:switch";
const SETTINGS_ID: &str = "background:settings";
const QUIT_ID: &str = "background:quit";

/// The first line, changed in place: a new menu would close an open one.
static STATUS: Mutex<Option<MenuItem<Wry>>> = Mutex::new(None);

fn lang(app: &AppHandle) -> Lang {
    *app.state::<crate::AppState>().menu_lang.lock().expect("menu language lock")
}

fn status(app: &AppHandle) -> String {
    app.state::<Background>().journal.lock().expect("journal lock").status(lang(app))
}

fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let lang = lang(app);
    let labels = menu::labels(lang);
    let (open, switch) = match lang {
        Lang::De => (format!("{APP_NAME} öffnen"), "Im Hintergrund einsortieren"),
        Lang::En => (format!("Open {APP_NAME}"), "Sort In with Window Closed"),
    };
    let line = MenuItem::with_id(app, STATUS_ID, status(app), false, None::<&str>)?;
    *STATUS.lock().expect("status lock") = Some(line.clone());
    Menu::with_items(
        app,
        &[
            &line,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, OPEN_ID, open, true, None::<&str>)?,
            &CheckMenuItem::with_id(app, SWITCH_ID, switch, true, true, None::<&str>)?,
            &MenuItem::with_id(app, SETTINGS_ID, labels.settings, true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, QUIT_ID, labels.quit, true, None::<&str>)?,
        ],
    )
}

/// Shows the icon or takes it away. A failure leaves the app without one;
/// starting it again by hand still opens the window.
pub fn sync(app: &AppHandle, on: bool) {
    match (on, app.tray_by_id(TRAY_ID)) {
        (true, None) => {
            let Ok(menu) = build(app) else { return };
            let _ = TrayIconBuilder::with_id(TRAY_ID)
                .icon_templated(tauri::include_image!("icons/menubar.png"))
                .tooltip(APP_NAME)
                .menu(&menu)
                .build(app);
        }
        (true, Some(_)) => refresh_status(app),
        (false, Some(_)) => {
            app.remove_tray_by_id(TRAY_ID);
            *STATUS.lock().expect("status lock") = None;
        }
        (false, None) => {}
    }
}

pub fn refresh_status(app: &AppHandle) {
    if let Some(line) = STATUS.lock().expect("status lock").as_ref() {
        let _ = line.set_text(status(app));
    }
}

pub fn rebuild(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID)
        && let Ok(menu) = build(app)
    {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn event(app: &AppHandle, id: &str) -> bool {
    match id {
        OPEN_ID => super::show_main(app),
        SWITCH_ID => {
            let settings = crate::intake::Settings { background: false, ..crate::intake::load(app) };
            crate::intake::store(app, &settings);
        }
        SETTINGS_ID => {
            let title = match lang(app) {
                Lang::De => "Einstellungen",
                Lang::En => "Settings",
            };
            let _ = crate::show_settings(app, Some(title), Some("intake"));
        }
        QUIT_ID => app.exit(0),
        _ => return false,
    }
    true
}
