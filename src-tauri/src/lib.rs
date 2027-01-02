mod ai;
mod albums;
mod awake;
mod background;
mod cleanup;
mod collections;
mod drag;
mod edit;
mod faces;
mod labels;
mod folder;
mod files;
mod handover;
mod folderfile;
mod index;
mod intake;
mod menu;
mod motion;
mod nextcloud;
mod paths;
mod recent;
mod photo_folders;
mod places;
mod saved;
mod sidecar;
mod watch;
mod xmp;
#[cfg(target_os = "macos")]
mod services;
mod thumbs;
mod trash;
mod tray;
mod video;
mod video_trim;
mod update;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

/// State shared by menu, commands and the open flow.
struct AppState {
    /// Language of the native menu, so it can be rebuilt at any time.
    menu_lang: Mutex<menu::Lang>,
    /// A folder waiting for the main window to pick it up (open_folder).
    pending_open: Mutex<Option<PendingOpen>>,
    /// Paths that macOS handed over while the app was still starting
    /// (Opened can come before setup has run); `None` once setup is done.
    early_open: Mutex<Option<Vec<PathBuf>>>,
    /// What the main window last reported for the menu (Move to Trash,
    /// Show/Hide Info), so a rebuilt menu keeps it.
    menu_state: Mutex<menu::MenuState>,
}

#[derive(Clone, serde::Serialize)]
struct PendingOpen {
    path: String,
    /// A photo to select in it, when a single photo was opened.
    select: Option<String>,
    /// Show that photo in the single view at once: only the debug switch
    /// `--view` asks for it, so the single view can be tested from the
    /// command line.
    view: bool,
}

/// Set once by `--view` on the command line of a debug build.
static VIEW_ON_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tells the main window that a folder waits in `take_pending_open`.
const FOLDER_PENDING_EVENT: &str = "folder://pending";

const SETTINGS_WINDOW: &str = "settings";
const ABOUT_WINDOW: &str = "about";

/// Sections of the settings window, see routes/settings/+page.svelte.
const SETTINGS_SECTIONS: [&str; 5] = ["appearance", "photos", "intake", "privacy", "updates"];

/// Opens the settings window, or focuses it if it is already open; with
/// `section`, at that section. The frontend passes the translated title.
#[tauri::command]
fn open_settings(app: AppHandle, title: Option<String>, section: Option<String>) -> Result<(), String> {
    show_settings(&app, title.as_deref(), section.as_deref()).map_err(|e| e.to_string())
}

fn show_settings(app: &AppHandle, title: Option<&str>, section: Option<&str>) -> tauri::Result<()> {
    let section = section.filter(|s| SETTINGS_SECTIONS.contains(s));
    if let Some(window) = app.get_webview_window(SETTINGS_WINDOW) {
        if let Some(section) = section {
            window.emit_to(SETTINGS_WINDOW, "settings://section", section)?;
        }
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    background::window_opens(app);
    let url = match section {
        Some(section) => format!("settings?section={section}"),
        None => "settings".into(),
    };
    let window = WebviewWindowBuilder::new(app, SETTINGS_WINDOW, WebviewUrl::App(url.into()))
        .title(title.unwrap_or("Settings"))
        .inner_size(720.0, 500.0)
        .min_inner_size(600.0, 400.0)
        .resizable(true)
        .minimizable(false)
        .maximizable(false);
    // The page says what it is; the title stays set for the Window menu
    // and VoiceOver.
    #[cfg(target_os = "macos")]
    let window = window.hidden_title(true);
    // Opened from the menu bar icon, another app is in front (#119).
    window.build()?.set_focus()?;
    Ok(())
}

/// Opens the About window with version and licences, or focuses it.
#[tauri::command]
fn open_about(app: AppHandle, title: Option<String>) -> Result<(), String> {
    show_about(&app, title.as_deref()).map_err(|e| e.to_string())
}

fn show_about(app: &AppHandle, title: Option<&str>) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(ABOUT_WINDOW) {
        window.show()?;
        window.set_focus()?;
        return Ok(());
    }
    background::window_opens(app);
    let fallback = format!("About {}", menu::APP_NAME);
    let window = WebviewWindowBuilder::new(app, ABOUT_WINDOW, WebviewUrl::App("about".into()))
        .title(title.unwrap_or(&fallback))
        // Compact at first; the page fits the height to its content and
        // grows the window while a licence text is shown.
        .inner_size(520.0, 400.0)
        .min_inner_size(420.0, 300.0)
        .resizable(true)
        .minimizable(false)
        .maximizable(false);
    // The page says what it is; the title stays set for the Window menu
    // and VoiceOver.
    #[cfg(target_os = "macos")]
    let window = window.hidden_title(true);
    window.build()?;
    Ok(())
}

/// Rebuilds the native menu in the chosen UI language.
#[tauri::command]
fn set_menu_language(app: AppHandle, lang: String) -> Result<(), String> {
    *app.state::<AppState>().menu_lang.lock().expect("menu language lock") = menu::Lang::parse(&lang);
    background::language_changed(&app);
    set_menu(&app).map_err(|e| e.to_string())
}

fn set_menu(app: &AppHandle) -> tauri::Result<()> {
    let lang = *app.state::<AppState>().menu_lang.lock().expect("menu language lock");
    let recent = recent::labels(&recent::load(app));
    let state = *app.state::<AppState>().menu_state.lock().expect("menu state lock");
    app.set_menu(menu::build(app, lang, &recent, state)?)?;
    Ok(())
}

/// "Print…" (#82): sets the orientation the print dialog starts with and
/// returns the paper's width and height in points. The pages are laid out
/// to this shape: WebKit prints them at the paper's width, but `vh` and
/// `orientation` in CSS still describe the window, not the paper.
#[tauri::command]
fn print_paper(landscape: bool) -> [f64; 2] {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSPaperOrientation, NSPrintInfo};
        let info = NSPrintInfo::sharedPrintInfo();
        info.setOrientation(if landscape { NSPaperOrientation::Landscape } else { NSPaperOrientation::Portrait });
        let size = info.paperSize();
        let (short, long) = (size.width.min(size.height), size.width.max(size.height));
        if short > 0.0 {
            return if landscape { [long, short] } else { [short, long] };
        }
    }
    // A4 where the system says nothing.
    if landscape { [842.0, 595.0] } else { [595.0, 842.0] }
}

/// "Print…" (#82): the system print dialog for what the window shows. The
/// frontend has laid out the pages for print (`@media print`) and waited
/// for the photos. Async, so the call is handed to the main thread.
#[tauri::command]
async fn print_page(window: tauri::WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| e.to_string())
}

/// The main window reports what the menu should offer now (Move to Trash,
/// Show/Hide Info). Changes only those items: rebuilding the menu on every
/// arrow key would be wasteful.
#[tauri::command]
fn set_photo_menu(app: AppHandle, state: menu::MenuState) {
    *app.state::<AppState>().menu_state.lock().expect("menu state lock") = state;
    let lang = *app.state::<AppState>().menu_lang.lock().expect("menu language lock");
    let labels = menu::labels(lang);
    let Some(menu) = app.menu() else { return };
    let Ok(items) = menu.items() else { return };
    for submenu in items.iter().filter_map(|i| i.as_submenu()) {
        if let Some(item) = submenu.get(menu::TRASH_ID).as_ref().and_then(|i| i.as_menuitem()) {
            let _ = item.set_enabled(state.trash_enabled);
        }
        if let Some(item) = submenu.get(menu::MOVE_ID).as_ref().and_then(|i| i.as_menuitem()) {
            let _ = item.set_enabled(state.trash_enabled);
        }
        if let Some(item) = submenu.get(menu::RENAME_ID).as_ref().and_then(|i| i.as_menuitem()) {
            let _ = item.set_enabled(state.rename_enabled);
        }
        if let Some(item) = submenu.get(menu::INFO_ID).as_ref().and_then(|i| i.as_menuitem()) {
            let _ = item.set_text(menu::info_label(&labels, state.info_shown));
        }
        for (id, enabled) in [
            (menu::EDIT_PHOTO_ID, state.edit_enabled),
            (menu::ROTATE_RIGHT_ID, state.rotate_enabled),
            (menu::ROTATE_LEFT_ID, state.rotate_enabled),
            (menu::REVERT_ID, state.revert_enabled),
            (menu::SAVE_COPY_ID, state.copy_enabled),
            (menu::EXPORT_ID, state.export_enabled),
            (menu::PRINT_ID, state.print_enabled),
            (menu::TRIM_ID, state.trim_enabled),
            (menu::SLIDESHOW_ID, state.slideshow_enabled),
            (menu::CLEANUP_ID, state.cleanup_enabled && cfg!(target_os = "macos")),
            (menu::BACK_ID, state.back_enabled),
        ] {
            if let Some(item) = submenu.get(id).as_ref().and_then(|i| i.as_menuitem()) {
                let _ = item.set_enabled(enabled);
            }
        }
        if let Some(intake) = submenu.get(menu::INTAKE_MENU_ID).as_ref().and_then(|i| i.as_submenu()) {
            if let Some(item) = intake.get(menu::INTAKE_HERE_ID).as_ref().and_then(|i| i.as_menuitem()) {
                let _ = item.set_enabled(state.intake_here_enabled);
            }
        }
        if let Some(sort) = submenu.get(menu::SORT_MENU_ID).as_ref().and_then(|i| i.as_submenu()) {
            menu::check_sort(sort, state);
        }
        if let Some(item) = submenu.get(menu::SAVE_FOLDER_ID).as_ref().and_then(|i| i.as_menuitem()) {
            let _ = item.set_text(menu::save_folder_label(&labels, state.folder_saved));
            let _ = item.set_enabled(state.folder_open && !state.album_open);
        }
    }
}

/// Rebuilds the menu after the recent folders changed. A failure keeps the
/// old menu, which is only out of date.
pub(crate) fn refresh_menu(app: &AppHandle) {
    let _ = set_menu(app);
}

/// The one way a folder gets opened: from the menu, the button, and later
/// drag and drop (#4) and "Open With" (#5). Remembers it as recent and
/// hands it to the main window, creating the window if it was closed.
/// Nothing is copied: the path is all that moves.
pub(crate) fn open_folder(app: &AppHandle, path: PathBuf, select: Option<String>) {
    // Finder and the dock send folders with a trailing slash; drop it so
    // the recent list does not hold the same folder twice.
    let path: PathBuf = path.components().collect();
    let path = path.to_string_lossy().into_owned();
    recent::add(app, &path);
    refresh_menu(app);
    *app.state::<AppState>().pending_open.lock().expect("pending open lock") = Some(PendingOpen {
        path,
        select,
        view: VIEW_ON_START.swap(false, std::sync::atomic::Ordering::Relaxed),
    });
    match app.get_webview_window("main") {
        Some(window) => {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.emit_to("main", FOLDER_PENDING_EVENT, ());
        }
        // The new window asks for the pending folder when it has loaded.
        None => background::show_main(app),
    }
}

/// Paths handed over by macOS (Finder, dock, `open`, the Finder service).
/// While the app is still starting they wait for setup, which opens them
/// once the window exists.
pub(crate) fn receive_paths(app: &AppHandle, paths: Vec<PathBuf>) {
    if let Some(early) = app.state::<AppState>().early_open.lock().expect("early open lock").as_mut() {
        early.extend(paths);
        return;
    }
    open_paths_from_outside(app, &paths);
}

/// Opens what came from outside (Finder, dock, drop, command line).
/// Returns false if none of it is a folder, photo or video.
fn open_paths_from_outside(app: &AppHandle, paths: &[PathBuf]) -> bool {
    match folder::resolve_open(paths) {
        Some(target) => {
            open_folder(app, target.folder, target.select);
            true
        }
        None => false,
    }
}

/// Paths dropped on the window.
#[tauri::command]
async fn open_paths(app: AppHandle, paths: Vec<String>) -> bool {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    // resolve_open stats the paths: off the main thread.
    let handle = app.clone();
    blocking(move || open_paths_from_outside(&handle, &paths)).await
}

/// The folder waiting for the main window, once.
#[tauri::command]
fn take_pending_open(app: AppHandle) -> Option<PendingOpen> {
    app.state::<AppState>().pending_open.lock().expect("pending open lock").take()
}

/// Shows the system dialog for choosing a folder, then opens it.
fn show_folder_dialog(app: &AppHandle) {
    let handle = app.clone();
    app.dialog().file().pick_folder(move |picked| {
        if let Some(path) = picked.and_then(|p| p.into_path().ok()) {
            open_folder(&handle, path, None);
        }
    });
}

/// "Open Folder…" in the main window.
#[tauri::command]
fn choose_folder(app: AppHandle) {
    show_folder_dialog(&app);
}

/// A folder from the recent list on the start screen.
#[tauri::command]
fn open_recent_folder(app: AppHandle, path: String) {
    open_folder(&app, PathBuf::from(path), None);
}

/// System Settings at Privacy & Security › Files and Folders, where the
/// user allows what macOS refused (TCC). Opened from Rust, so the opener
/// scope of the webview stays limited to web links.
#[tauri::command]
fn open_privacy_settings(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders",
            None::<&str>,
        )
        .map_err(|e| e.to_string())
}

/// The app's own licence ("license") or the third-party notices ("notices"),
/// read from the bundle; during development from the repository.
#[tauri::command]
async fn licence_text(app: AppHandle, kind: String) -> Result<String, String> {
    let name = match kind.as_str() {
        "license" => "LICENSE",
        "notices" => "THIRD_PARTY_NOTICES.md",
        _ => return Err("unknown licence text".into()),
    };
    let bundled = app
        .path()
        .resolve(name, tauri::path::BaseDirectory::Resource)
        .ok()
        .filter(|p| p.is_file());
    let path = bundled.unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name));
    blocking(move || std::fs::read_to_string(&path).map_err(|e| e.to_string())).await
}

/// The language of the operating system. The webview's navigator.language
/// follows the app bundle instead, so the frontend asks here.
#[tauri::command]
fn system_locale() -> String {
    sys_locale_lang()
}

fn sys_locale_lang() -> String {
    sys_locale::get_locale().unwrap_or_else(|| "en".into())
}

/// The language chosen in the settings, else the system's. The frontend
/// says it again once it has loaded; without a window (#119) nobody would.
fn chosen_lang(app: &AppHandle) -> menu::Lang {
    use tauri_plugin_store::StoreExt;
    let chosen = app.store("settings.json").ok().and_then(|s| s.get("uiLanguage"));
    match chosen.as_ref().and_then(|v| v.as_str()) {
        Some(code) if code != "system" => menu::Lang::parse(code),
        _ => menu::Lang::parse(&sys_locale_lang()),
    }
}

/// Runs file, process or keychain work on the blocking pool, so the main
/// thread keeps drawing the window. A command without `async` runs on the
/// main thread; see docs/entwicklung.md, "Befehle und Hauptthread". A panic
/// in `f` is passed on to the caller as if `f` had run here.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    match tauri::async_runtime::spawn_blocking(f).await {
        Ok(value) => value,
        Err(tauri::Error::JoinError(error)) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        Err(error) => panic!("blocking task did not finish: {error}"),
    }
}

/// The main window, from the config, with the macOS sidebar material.
pub(crate) fn create_main_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .expect("tauri.conf.json declares the main window")
        .clone();
    background::window_opens(app);
    let window = WebviewWindowBuilder::from_config(app, &config)?.build()?;
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{NSVisualEffectMaterial, apply_vibrancy};
        apply_vibrancy(&window, NSVisualEffectMaterial::Sidebar, None, None)
            .expect("vibrancy is supported on every macOS version Tauri runs on");
    }
    background::main_opened(app);
    Ok(window)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // Managed before setup: Opened may arrive first when Finder or the
        // lichtkasten command launches the app.
        .manage(AppState {
            // Setup reads the chosen one; the main window rebuilds the menu
            // when the user picks another.
            menu_lang: Mutex::new(menu::Lang::parse(&sys_locale_lang())),
            pending_open: Mutex::new(None),
            early_open: Mutex::new(Some(Vec::new())),
            menu_state: Mutex::new(menu::MenuState::default()),
        })
        .manage(trash::TrashState::default())
        .manage(background::Background::default())
        .manage(update::Prepared::default())
        .register_asynchronous_uri_scheme_protocol(thumbs::SCHEME, |ctx, request, responder| {
            thumbs::handle(ctx.app_handle(), request, responder)
        })
        .register_asynchronous_uri_scheme_protocol(thumbs::IMAGE_SCHEME, |ctx, request, responder| {
            thumbs::handle_image(ctx.app_handle(), request, responder)
        })
        .register_asynchronous_uri_scheme_protocol(video::SCHEME, |_ctx, request, responder| {
            video::handle(request, responder)
        })
        .setup(|app| {
            *app.state::<AppState>().menu_lang.lock().expect("menu language lock") = chosen_lang(app.handle());
            // Before the window: its first thumbnails ask for this.
            app.manage(thumbs::Thumbs::start(thumbs::cache_dir(app.handle())?));
            drag::clear_cache(app.handle());
            handover::clear_cache(app.handle());
            #[cfg(target_os = "macos")]
            services::register(app.handle());
            background::start(app.handle());
            app.manage(watch::Watch::start(app.handle().clone()));
            app.manage(index::start(app.handle())?);
            if let Ok(dir) = app.path().resource_dir() {
                places::set_path(dir.join("places.bin"));
            }
            app.manage(faces::start(app.handle())?);
            app.manage(labels::start(app.handle())?);
            app.manage(intake::start(app.handle()));
            app.manage(intake::watch::IntakeWatch::default());
            intake::watch::refresh(app.handle());
            // Started by macOS at login (#119): no window until asked for.
            if background::starts_quietly(app.handle()) {
                background::windows_gone(app.handle());
            } else {
                create_main_window(app.handle())?;
            }
            set_menu(app.handle())?;
            background::apply(app.handle());
            if cfg!(debug_assertions) && std::env::args().any(|a| a == "--view") {
                VIEW_ON_START.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            // Paths on the command line (mostly the dev build; the
            // lichtkasten command and Finder use Opened below).
            let mut paths: Vec<PathBuf> = std::env::args_os()
                .skip(1)
                .filter(|a| !a.to_string_lossy().starts_with('-'))
                .filter_map(|a| std::path::absolute(a).ok())
                .collect();
            let early = app.state::<AppState>().early_open.lock().expect("early open lock").take();
            paths.extend(early.unwrap_or_default());
            open_paths_from_outside(app.handle(), &paths);
            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if background::menu_event(app, id) {
                return;
            }
            #[cfg(target_os = "macos")]
            if id == menu::QUIT_ID {
                background::quit_requested(app);
                return;
            }
            if id == menu::OPEN_FOLDER_ID {
                show_folder_dialog(app);
            } else if let Some(index) = id.strip_prefix(menu::RECENT_PREFIX) {
                let list = recent::load(app);
                if let Some(path) = index.parse::<usize>().ok().and_then(|i| list.get(i)) {
                    open_folder(app, PathBuf::from(path), None);
                }
            } else if id == menu::CLEAR_RECENT_ID {
                recent::save(app, &[]);
                refresh_menu(app);
                let _ = app.emit_to("main", recent::CHANGED_EVENT, ());
            } else if id == menu::TRASH_ID {
                let _ = app.emit_to("main", "menu://trash", ());
            } else if id == menu::RENAME_ID {
                let _ = app.emit_to("main", "menu://rename", ());
            } else if id == menu::MOVE_ID {
                let _ = app.emit_to("main", "menu://move", ());
            } else if id == menu::SAVE_FOLDER_ID {
                let _ = app.emit_to("main", "menu://save-folder", ());
            } else if id == menu::INFO_ID {
                let _ = app.emit_to("main", "menu://info", ());
            } else if let Some(sort) = id.strip_prefix(menu::SORT_PREFIX) {
                // macOS ticks a check item on its own; put back what holds
                // until the frontend reports the new order.
                let state = *app.state::<AppState>().menu_state.lock().expect("menu state lock");
                if let Some(menu) = app.menu()
                    && let Ok(items) = menu.items()
                {
                    for submenu in items.iter().filter_map(|i| i.as_submenu()) {
                        if let Some(s) = submenu.get(menu::SORT_MENU_ID).as_ref().and_then(|i| i.as_submenu()) {
                            menu::check_sort(s, state);
                        }
                    }
                }
                let _ = app.emit_to("main", "menu://sort", sort);
            } else if id == menu::FIND_ID {
                let _ = app.emit_to("main", "menu://find", ());
            } else if id == menu::EDIT_PHOTO_ID {
                let _ = app.emit_to("main", "menu://edit-photo", ());
            } else if let Some(direction) = id.strip_prefix(menu::ROTATE_PREFIX) {
                let _ = app.emit_to("main", "menu://rotate", direction);
            } else if id == menu::REVERT_ID {
                let _ = app.emit_to("main", "menu://revert", ());
            } else if id == menu::SAVE_COPY_ID {
                let _ = app.emit_to("main", "menu://save-copy", ());
            } else if id == menu::EXPORT_ID {
                let _ = app.emit_to("main", "menu://export", ());
            } else if id == menu::TRIM_ID {
                let _ = app.emit_to("main", "menu://trim", ());
            } else if id == menu::PRINT_ID {
                let _ = app.emit_to("main", "menu://print", ());
            } else if id == menu::SLIDESHOW_ID {
                let _ = app.emit_to("main", "menu://slideshow", ());
            } else if id == menu::INTAKE_ID {
                let _ = app.emit_to("main", "menu://intake", ());
            } else if id == menu::INTAKE_TO_ID {
                let _ = app.emit_to("main", "menu://intake-to", ());
            } else if id == menu::INTAKE_HERE_ID {
                let _ = app.emit_to("main", "menu://intake-here", ());
            } else if id == menu::CLEANUP_ID {
                let _ = app.emit_to("main", "menu://cleanup", ());
            } else if id == menu::BACK_ID {
                let _ = app.emit_to("main", "menu://back", ());
            } else if id == menu::TIMELINE_ID {
                let _ = app.emit_to("main", "menu://timeline", ());
            } else if id == menu::ON_THIS_DAY_ID {
                let _ = app.emit_to("main", "menu://on-this-day", ());
            } else if id == menu::MAP_ID {
                let _ = app.emit_to("main", "menu://map", ());
            } else if id == menu::PEOPLE_ID {
                let _ = app.emit_to("main", "menu://people", ());
            } else if let Some(step) = id.strip_prefix(menu::ZOOM_PREFIX) {
                let _ = app.emit_to("main", "menu://zoom", step);
            } else if id == menu::UNDO_ID || id == menu::REDO_ID || id == menu::SELECT_ALL_ID {
                // To the window in front: it knows whether a text field has
                // the focus (text) or not (the main window undoes a move to
                // the Trash or selects all photos).
                let event = match id {
                    menu::UNDO_ID => "menu://undo",
                    menu::REDO_ID => "menu://redo",
                    _ => "menu://select-all",
                };
                let windows = app.webview_windows();
                if let Some(window) = windows.values().find(|w| w.is_focused().unwrap_or(false)) {
                    let _ = window.emit_to(window.label(), event, ());
                }
            } else if id == menu::COPY_ID {
                // The main window knows whether photos or text are meant (#115);
                // everywhere else it is text.
                match app.get_webview_window("main").filter(|w| w.is_focused().unwrap_or(false)) {
                    Some(window) => {
                        let _ = window.emit_to("main", "menu://copy", ());
                    }
                    None => handover::copy_text_now(),
                }
            } else if event.id() == menu::SETTINGS_ID {
                // The frontend owns the translated window title; ask it to
                // open the window so the title matches the UI language.
                if app.get_webview_window("main").is_none() || app.emit_to("main", "menu://open-settings", ()).is_err() {
                    let _ = show_settings(app, None, None);
                }
            } else if event.id() == menu::ABOUT_ID {
                if app.get_webview_window("main").is_none() || app.emit_to("main", "menu://open-about", ()).is_err() {
                    let _ = show_about(app, None);
                }
            } else if event.id() == menu::CLOSE_WINDOW_ID {
                let windows = app.webview_windows();
                if let Some(window) = windows.values().find(|w| w.is_focused().unwrap_or(false)) {
                    let _ = window.close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            drag::prepare_native_drag,
            drag::start_native_drag,
            drag::media_paths,
            files::copy_photos,
            open_settings,
            open_about,
            set_menu_language,
            licence_text,
            system_locale,
            take_pending_open,
            open_paths,
            choose_folder,
            open_recent_folder,
            open_privacy_settings,
            folder::scan_folder,
            folder::cancel_scan,
            folder::list_subfolders,
            folder::folder_stats,
            folderfile::folder_settings,
            folderfile::set_folder_setting,
            thumbs::thumbs_visible,
            thumbs::photo_size,
            thumbs::photo_info,
            edit::edit_preview,
            edit::edit_preview_done,
            edit::save_edit,
            edit::edit_recipe,
            edit::rotate_photos,
            edit::export::save_copy,
            edit::collage::save_collage,
            edit::export::export_photos,
            edit::export::cancel_export,
            video_trim::trim_video,
            video_trim::cancel_trim,
            cleanup::analyze_photos,
            cleanup::cancel_analysis,
            cleanup::cleanup_plan,
            awake::keep_awake,
            set_photo_menu,
            print_page,
            print_paper,
            trash::trash_photos,
            tray::tray_items,
            tray::set_tray,
            files::rename_photo,
            files::move_photos,
            files::choose_target_folder,
            trash::undo_trash,
            recent::recent_folders,
            recent::remove_recent_folder,
            photo_folders::photo_folders,
            photo_folders::add_photo_folder,
            photo_folders::remove_photo_folder,
            saved::saved_folders,
            saved::save_folder,
            saved::unsave_folder,
            saved::reorder_saved,
            watch::watch_folder,
            sidecar::update_sidecars,
            sidecar::sidecar_fields,
            index::known_tags,
            albums::albums,
            albums::create_album,
            albums::album_entries,
            collections::timeline_entries,
            collections::collection_entries,
            collections::map_points,
            faces::faces_enable,
            labels::labels_enable,
            labels::labels_status,
            faces::faces_status,
            faces::people_list,
            faces::name_faces,
            faces::faces_of_photos,
            faces::hide_people,
            faces::reject_face,
            faces::reject_faces,
            faces::person_suggestions,
            albums::change_album,
            albums::rename_album,
            albums::dissolve_album,
            paths::reveal_paths,
            paths::open_with_default_app,
            paths::copy_paths,
            handover::copy_files,
            handover::copy_text,
            handover::share_files,
            nextcloud::nextcloud_covers,
            nextcloud::nextcloud_guess,
            nextcloud::nextcloud_connect,
            nextcloud::nextcloud_cancel,
            nextcloud::nextcloud_link,
            nextcloud::nextcloud_accounts,
            nextcloud::nextcloud_disconnect,
            intake::intake_settings,
            intake::set_intake_settings,
            intake::intake_preview,
            intake::intake_start,
            intake::intake_check,
            intake::intake_trash_originals,
            intake::intake_again,
            intake::intake_forget,
            background::background_login,
            background::background_login_repair,
            update::update_prepare,
            update::update_discard
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| match event {
            // Finder ("Open With", double-click), the dock icon, `open` and
            // the lichtkasten command (see Info.plist, document types).
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => {
                receive_paths(app, urls.iter().filter_map(|u| u.to_file_path().ok()).collect());
            }
            // Started again while it runs: Spotlight, Dock, Finder (#119).
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { has_visible_windows, .. } => {
                let main = app.get_webview_window("main");
                let away = main.is_none_or(|w| w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(true));
                if away || !has_visible_windows {
                    background::show_main(app);
                }
            }
            tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } if label == "main" => {
                background::main_closed(app);
            }
            // The last window closed (#119). Quit and the restart after an
            // update come with a code, or not at all, and are never held up.
            tauri::RunEvent::ExitRequested { code: None, api, .. } if background::active(app) => {
                api.prevent_exit();
                background::windows_gone(app);
            }
            tauri::RunEvent::Exit => update::install_prepared(app),
            _ => {}
        });
}
