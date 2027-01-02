//! Native application menu, localized for the UI languages (de, en).
//!
//! macOS gets the usual app menu (About, Settings … ⌘,, Services, Hide,
//! Quit). Windows and Linux put Settings, About and Quit into the File menu
//! instead, so the menu follows each platform's convention.
//!
//! Texts follow docs/sprache.md: an item that opens a dialog or window ends
//! with "…", in German after a narrow no-break space (U+202F); English menu
//! items are in Title Case.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Runtime};

/// The app's name: same in every language, never translated.
pub const APP_NAME: &str = "Lichtkasten";

pub const SETTINGS_ID: &str = "settings";
/// Our own About window: the standard panel cannot show the licence texts.
pub const ABOUT_ID: &str = "about";
pub const CLOSE_WINDOW_ID: &str = "close-window";
/// Our own Quit on macOS: the predefined one ends the app without asking
/// whether sorting in should go on (#125).
#[cfg(target_os = "macos")]
pub const QUIT_ID: &str = "quit";
pub const OPEN_FOLDER_ID: &str = "open-folder";
/// Followed by the index into the recent folders list.
pub const RECENT_PREFIX: &str = "recent:";
pub const CLEAR_RECENT_ID: &str = "clear-recent";
/// Move the selected photo to the Trash (#36); the frontend does it.
pub const TRASH_ID: &str = "trash";
/// Rename the selected photo, move the selected photos (#27); the frontend does it.
pub const RENAME_ID: &str = "rename";
pub const MOVE_ID: &str = "move";
/// Our own Undo, so ⌘Z can also take a move to the Trash back.
pub const UNDO_ID: &str = "undo";
/// Our own Select All: all photos in the grid, text in a text field (#37).
pub const SELECT_ALL_ID: &str = "select-all";
/// Our own Copy: the selected photos, or text where text is meant (#115).
pub const COPY_ID: &str = "copy";

/// Save the folder shown, or stop saving it (#10); the frontend does it.
pub const SAVE_FOLDER_ID: &str = "save-folder";

/// Show or hide the photo's details in the single view (#8).
pub const INFO_ID: &str = "info";

/// View › Sort By (#13). Its items are `sort:name`, `sort:taken`,
/// `sort:size`, `sort:asc` and `sort:desc`; the frontend sorts.
pub const SORT_MENU_ID: &str = "sort-menu";
pub const SORT_PREFIX: &str = "sort:";

/// Edit › Find (#17): puts the focus in the search field.
pub const FIND_ID: &str = "find";

/// Our own Redo: undoes an undo in the edit view (#20), text elsewhere.
pub const REDO_ID: &str = "redo";
/// Image › Edit Photo, Rotate, Revert to Original (#20); the frontend does it.
pub const EDIT_PHOTO_ID: &str = "edit-photo";
pub const ROTATE_RIGHT_ID: &str = "rotate:right";
pub const ROTATE_LEFT_ID: &str = "rotate:left";
pub const ROTATE_PREFIX: &str = "rotate:";
pub const REVERT_ID: &str = "revert";
/// "Trim…" for the video shown (#81): the frontend opens the trim bar.
pub const TRIM_ID: &str = "trim";
/// File › Save as Copy…, Export… (#24, #25); the frontend does it.
pub const SAVE_COPY_ID: &str = "save-copy";
pub const EXPORT_ID: &str = "export";
/// "Print…" (#82): the frontend opens its dialog for the photos chosen.
pub const PRINT_ID: &str = "print";
/// View › Slideshow (#26); the frontend shows it.
pub const SLIDESHOW_ID: &str = "slideshow";
/// View › Tidy Up… (#42, #43); the frontend shows it.
pub const CLEANUP_ID: &str = "cleanup";
/// File › Sort In Folder… (#59); the frontend asks which folder.
/// The submenu with the three ways to sort in photos (#108).
pub const INTAKE_MENU_ID: &str = "intake-menu";
pub const INTAKE_ID: &str = "intake";
pub const INTAKE_TO_ID: &str = "intake-to";
/// File › Sort In This Folder… (#93): the open folder, without asking.
pub const INTAKE_HERE_ID: &str = "intake-here";
/// Back to the screen this one was opened from (#97).
pub const BACK_ID: &str = "back";
/// The overviews of the saved folders (#31, #29, #28).
pub const TIMELINE_ID: &str = "timeline";
pub const ON_THIS_DAY_ID: &str = "on-this-day";
pub const MAP_ID: &str = "map";
pub const PEOPLE_ID: &str = "people";

/// What the grid is sorted by, as the frontend reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortKey {
    #[default]
    Name,
    Taken,
    Size,
}

impl SortKey {
    pub const ALL: [SortKey; 3] = [SortKey::Name, SortKey::Taken, SortKey::Size];

    pub fn id(self) -> &'static str {
        match self {
            SortKey::Name => "sort:name",
            SortKey::Taken => "sort:taken",
            SortKey::Size => "sort:size",
        }
    }
}

pub const SORT_ASC_ID: &str = "sort:asc";
pub const SORT_DESC_ID: &str = "sort:desc";

/// What the main window reports for the menu: which items work now and
/// how stateful ones read. Kept in AppState so a rebuilt menu keeps it.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuState {
    /// A photo is selected in a folder that may be changed.
    pub trash_enabled: bool,
    /// Exactly one photo is selected there (Rename works).
    pub rename_enabled: bool,
    /// The details panel is shown.
    pub info_shown: bool,
    /// A folder is shown in the content (Save Folder works).
    pub folder_open: bool,
    /// That folder is saved (the item reads Remove from Saved).
    pub folder_saved: bool,
    /// An album is shown instead (#19): Save Folder does not apply.
    pub album_open: bool,
    /// The grid's order (#13), checked in View › Sort By.
    pub sort_key: SortKey,
    pub sort_desc: bool,
    /// One photo is chosen or shown and may be edited (#20).
    pub edit_enabled: bool,
    /// Photos are chosen that may be rotated.
    pub rotate_enabled: bool,
    /// The photo that may be edited has an edit to take back.
    pub revert_enabled: bool,
    /// One edited photo is chosen or shown (Save as Copy works).
    pub copy_enabled: bool,
    /// Photos are chosen that may be exported.
    pub export_enabled: bool,
    /// Photos are chosen or shown that may be printed.
    pub print_enabled: bool,
    /// A playable video is shown that may be trimmed.
    pub trim_enabled: bool,
    /// There are photos to show in a slideshow.
    pub slideshow_enabled: bool,
    /// A folder with photos is open and Tidy Up works on this system.
    pub cleanup_enabled: bool,
    /// A real folder is open, no album or collection (#93).
    pub intake_here_enabled: bool,
    /// There is a screen to go back to (#97).
    pub back_enabled: bool,
}

/// Zoom in the single view, thumbnail size in the grid (#7). Followed by
/// in, out, actual or fit; the frontend decides what it means where.
pub const ZOOM_PREFIX: &str = "zoom:";

/// Supported UI languages. Anything else falls back to English.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    De,
    En,
}

impl Lang {
    pub fn parse(code: &str) -> Self {
        if code.to_ascii_lowercase().starts_with("de") {
            Lang::De
        } else {
            Lang::En
        }
    }
}

/// All menu labels for one language. Some are used on one platform only.
#[allow(dead_code)]
pub struct Labels {
    pub about: String,
    pub settings: &'static str,
    pub services: &'static str,
    pub hide: String,
    pub hide_others: &'static str,
    pub show_all: &'static str,
    pub quit: String,
    pub file: &'static str,
    pub open_folder: &'static str,
    pub open_recent: &'static str,
    pub clear_recent: &'static str,
    pub close_window: &'static str,
    pub trash: &'static str,
    pub rename: &'static str,
    pub move_to: &'static str,
    pub save_copy: &'static str,
    pub export: &'static str,
    pub print: &'static str,
    pub save_folder: &'static str,
    pub unsave_folder: &'static str,
    pub edit: &'static str,
    pub undo: &'static str,
    pub redo: &'static str,
    pub cut: &'static str,
    pub copy: &'static str,
    pub paste: &'static str,
    pub select_all: &'static str,
    pub view: &'static str,
    pub fullscreen: &'static str,
    pub zoom_in: &'static str,
    pub zoom_out: &'static str,
    pub actual_size: &'static str,
    pub zoom_to_fit: &'static str,
    pub show_info: &'static str,
    pub hide_info: &'static str,
    pub sort_by: &'static str,
    pub sort_name: &'static str,
    pub sort_taken: &'static str,
    pub sort_size: &'static str,
    pub ascending: &'static str,
    pub descending: &'static str,
    pub find: &'static str,
    pub slideshow: &'static str,
    pub cleanup: &'static str,
    pub intake_menu: &'static str,
    pub intake: &'static str,
    pub intake_to: &'static str,
    pub intake_here: &'static str,
    pub back: &'static str,
    pub timeline: &'static str,
    pub on_this_day: &'static str,
    pub map: &'static str,
    pub people: &'static str,
    pub image: &'static str,
    pub edit_photo: &'static str,
    pub rotate_right: &'static str,
    pub rotate_left: &'static str,
    pub revert: &'static str,
    pub trim: &'static str,
    pub window: &'static str,
    pub minimize: &'static str,
    pub zoom: &'static str,
}

pub fn labels(lang: Lang) -> Labels {
    match lang {
        Lang::De => Labels {
            about: format!("Über {APP_NAME}"),
            settings: "Einstellungen\u{202f}…",
            services: "Dienste",
            hide: format!("{APP_NAME} ausblenden"),
            hide_others: "Andere ausblenden",
            show_all: "Alle einblenden",
            quit: format!("{APP_NAME} beenden"),
            file: "Datei",
            open_folder: "Ordner öffnen\u{202f}…",
            open_recent: "Zuletzt geöffnet",
            clear_recent: "Liste leeren",
            close_window: "Fenster schließen",
            trash: "In den Papierkorb legen",
            rename: "Umbenennen\u{202f}…",
            move_to: "Verschieben nach\u{202f}…",
            save_copy: "Als Kopie speichern\u{202f}…",
            export: "Exportieren\u{202f}…",
            print: "Drucken\u{202f}…",
            save_folder: "Ordner merken",
            unsave_folder: "Nicht mehr merken",
            edit: "Bearbeiten",
            undo: "Widerrufen",
            redo: "Wiederholen",
            cut: "Ausschneiden",
            copy: "Kopieren",
            paste: "Einsetzen",
            select_all: "Alles auswählen",
            view: "Darstellung",
            fullscreen: "Vollbildmodus",
            zoom_in: "Vergrößern",
            zoom_out: "Verkleinern",
            actual_size: "Originalgröße",
            zoom_to_fit: "Einpassen",
            show_info: "Informationen einblenden",
            hide_info: "Informationen ausblenden",
            sort_by: "Sortieren nach",
            sort_name: "Name",
            sort_taken: "Aufnahmedatum",
            sort_size: "Größe",
            ascending: "Aufsteigend",
            descending: "Absteigend",
            find: "Suchen",
            slideshow: "Diashow",
            cleanup: "Aufräumen\u{202f}…",
            intake_menu: "Einsortieren",
            intake: "Ordner einsortieren\u{202f}…",
            intake_to: "Ordner einsortieren nach\u{202f}…",
            intake_here: "Diesen Ordner einsortieren\u{202f}…",
            back: "Zurück",
            timeline: "Zeitleiste",
            on_this_day: "An diesem Tag",
            map: "Karte",
            people: "Personen",
            image: "Bild",
            edit_photo: "Foto bearbeiten",
            rotate_right: "Nach rechts drehen",
            rotate_left: "Nach links drehen",
            revert: "Auf Original zurücksetzen",
            trim: "Video kürzen\u{202f}…",
            window: "Fenster",
            minimize: "Im Dock ablegen",
            zoom: "Zoomen",
        },
        Lang::En => Labels {
            about: format!("About {APP_NAME}"),
            settings: "Settings…",
            services: "Services",
            hide: format!("Hide {APP_NAME}"),
            hide_others: "Hide Others",
            show_all: "Show All",
            quit: format!("Quit {APP_NAME}"),
            file: "File",
            open_folder: "Open Folder…",
            open_recent: "Open Recent",
            clear_recent: "Clear Menu",
            close_window: "Close Window",
            trash: "Move to Trash",
            rename: "Rename…",
            move_to: "Move To…",
            save_copy: "Save as Copy…",
            export: "Export…",
            print: "Print…",
            save_folder: "Save Folder",
            unsave_folder: "Remove from Saved",
            edit: "Edit",
            undo: "Undo",
            redo: "Redo",
            cut: "Cut",
            copy: "Copy",
            paste: "Paste",
            select_all: "Select All",
            view: "View",
            fullscreen: "Enter Full Screen",
            zoom_in: "Zoom In",
            zoom_out: "Zoom Out",
            actual_size: "Actual Size",
            zoom_to_fit: "Zoom to Fit",
            show_info: "Show Info",
            hide_info: "Hide Info",
            sort_by: "Sort By",
            sort_name: "Name",
            sort_taken: "Date Taken",
            sort_size: "Size",
            ascending: "Ascending",
            descending: "Descending",
            find: "Find",
            slideshow: "Slideshow",
            cleanup: "Tidy Up…",
            intake_menu: "Sort In",
            intake: "Sort In Folder…",
            intake_to: "Sort In Folder To…",
            intake_here: "Sort In This Folder…",
            back: "Back",
            timeline: "Timeline",
            on_this_day: "On This Day",
            map: "Map",
            people: "People",
            image: "Image",
            edit_photo: "Edit Photo",
            rotate_right: "Rotate Clockwise",
            rotate_left: "Rotate Anticlockwise",
            revert: "Revert to Original",
            trim: "Trim Video…",
            window: "Window",
            minimize: "Minimize",
            zoom: "Zoom",
        },
    }
}

/// "Save Folder" or "Remove from Saved", for the folder shown.
pub fn save_folder_label(l: &Labels, saved: bool) -> &'static str {
    if saved { l.unsave_folder } else { l.save_folder }
}

/// Ticks the sort order the grid has now (#13).
pub fn check_sort<R: Runtime>(sort: &Submenu<R>, state: MenuState) {
    let _ = sort.set_enabled(state.folder_open);
    let mut checks = SortKey::ALL.map(|key| (key.id(), state.sort_key == key)).to_vec();
    checks.push((SORT_ASC_ID, !state.sort_desc));
    checks.push((SORT_DESC_ID, state.sort_desc));
    for (id, checked) in checks {
        if let Some(item) = sort.get(id).as_ref().and_then(|i| i.as_check_menuitem()) {
            let _ = item.set_checked(checked);
        }
    }
}

/// "Show Info" or "Hide Info", as the panel is now.
pub fn info_label(l: &Labels, shown: bool) -> &'static str {
    if shown { l.hide_info } else { l.show_info }
}

/// The menu in `lang`; `recent` are the labels of the recently opened
/// folders, newest first (see recent.rs).
/// `state`: what the main window last reported (see MenuState).
pub fn build<R: Runtime>(
    app: &AppHandle<R>,
    lang: Lang,
    recent: &[String],
    state: MenuState,
) -> tauri::Result<Menu<R>> {
    let l = labels(lang);
    let open_folder = MenuItem::with_id(app, OPEN_FOLDER_ID, l.open_folder, true, Some("CmdOrCtrl+O"))?;
    let intake_here = MenuItem::with_id(app, INTAKE_HERE_ID, l.intake_here, state.intake_here_enabled, None::<&str>)?;
    let intake = MenuItem::with_id(app, INTAKE_ID, l.intake, true, None::<&str>)?;
    let intake_to = MenuItem::with_id(app, INTAKE_TO_ID, l.intake_to, true, None::<&str>)?;
    let intake_menu =
        Submenu::with_id_and_items(app, INTAKE_MENU_ID, l.intake_menu, true, &[&intake_here, &intake, &intake_to])?;
    let open_recent = Submenu::new(app, l.open_recent, true)?;
    for (i, label) in recent.iter().enumerate() {
        open_recent.append(&MenuItem::with_id(app, format!("{RECENT_PREFIX}{i}"), label, true, None::<&str>)?)?;
    }
    if !recent.is_empty() {
        open_recent.append(&PredefinedMenuItem::separator(app)?)?;
    }
    open_recent.append(&MenuItem::with_id(app, CLEAR_RECENT_ID, l.clear_recent, !recent.is_empty(), None::<&str>)?)?;
    let settings = MenuItem::with_id(app, SETTINGS_ID, l.settings, true, Some("CmdOrCtrl+,"))?;
    let about = MenuItem::with_id(app, ABOUT_ID, &l.about, true, None::<&str>)?;
    // Not the predefined item, so the app decides what ⌘W closes.
    let close_window = MenuItem::with_id(app, CLOSE_WINDOW_ID, l.close_window, true, Some("CmdOrCtrl+W"))?;
    let save_folder = MenuItem::with_id(
        app,
        SAVE_FOLDER_ID,
        save_folder_label(&l, state.folder_saved),
        state.folder_open && !state.album_open,
        None::<&str>,
    )?;
    // ⌘⌫ as in the Finder.
    let trash = MenuItem::with_id(app, TRASH_ID, l.trash, state.trash_enabled, Some("CmdOrCtrl+Backspace"))?;
    let rename = MenuItem::with_id(app, RENAME_ID, l.rename, state.rename_enabled, None::<&str>)?;
    let move_to = MenuItem::with_id(app, MOVE_ID, l.move_to, state.trash_enabled, None::<&str>)?;
    let save_copy = MenuItem::with_id(app, SAVE_COPY_ID, l.save_copy, state.copy_enabled, Some("CmdOrCtrl+Shift+S"))?;
    let export = MenuItem::with_id(app, EXPORT_ID, l.export, state.export_enabled, Some("CmdOrCtrl+Shift+E"))?;
    let print = MenuItem::with_id(app, PRINT_ID, l.print, state.print_enabled, Some("CmdOrCtrl+P"))?;
    // Not the predefined item: that goes to the WebView's text editing
    // only. The frontend undoes text in a field and photo moves elsewhere.
    let undo = MenuItem::with_id(app, UNDO_ID, l.undo, true, Some("CmdOrCtrl+Z"))?;
    let copy = MenuItem::with_id(app, COPY_ID, l.copy, true, Some("CmdOrCtrl+C"))?;
    let select_all = MenuItem::with_id(app, SELECT_ALL_ID, l.select_all, true, Some("CmdOrCtrl+A"))?;

    let edit = Submenu::with_items(
        app,
        l.edit,
        true,
        &[
            &undo,
            // Ours as well: the edit view (#20) redoes its own steps.
            &MenuItem::with_id(app, REDO_ID, l.redo, true, Some("CmdOrCtrl+Shift+Z"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some(l.cut))?,
            &copy,
            &PredefinedMenuItem::paste(app, Some(l.paste))?,
            &select_all,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, FIND_ID, l.find, true, Some("CmdOrCtrl+F"))?,
        ],
    )?;

    let sort_label = |key: SortKey| match key {
        SortKey::Name => l.sort_name,
        SortKey::Taken => l.sort_taken,
        SortKey::Size => l.sort_size,
    };
    let sort = Submenu::with_id(app, SORT_MENU_ID, l.sort_by, state.folder_open)?;
    for key in SortKey::ALL {
        sort.append(&CheckMenuItem::with_id(app, key.id(), sort_label(key), true, state.sort_key == key, None::<&str>)?)?;
    }
    sort.append(&PredefinedMenuItem::separator(app)?)?;
    sort.append(&CheckMenuItem::with_id(app, SORT_ASC_ID, l.ascending, true, !state.sort_desc, None::<&str>)?)?;
    sort.append(&CheckMenuItem::with_id(app, SORT_DESC_ID, l.descending, true, state.sort_desc, None::<&str>)?)?;

    let view = Submenu::with_items(
        app,
        l.view,
        true,
        &[
            // As in Safari and the Finder; macOS moves it to ⌘Ö on a German keyboard.
            &MenuItem::with_id(app, BACK_ID, l.back, state.back_enabled, Some("CmdOrCtrl+["))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, TIMELINE_ID, l.timeline, true, None::<&str>)?,
            &MenuItem::with_id(app, ON_THIS_DAY_ID, l.on_this_day, true, None::<&str>)?,
            &MenuItem::with_id(app, MAP_ID, l.map, true, None::<&str>)?,
            &MenuItem::with_id(app, PEOPLE_ID, l.people, true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            // As in Preview. ⌘= is where + sits on a US keyboard; macOS
            // moves it to + on others, and the WebView takes ⌘+ as well.
            &MenuItem::with_id(app, format!("{ZOOM_PREFIX}in"), l.zoom_in, true, Some("CmdOrCtrl+="))?,
            &MenuItem::with_id(app, format!("{ZOOM_PREFIX}out"), l.zoom_out, true, Some("CmdOrCtrl+-"))?,
            &MenuItem::with_id(app, format!("{ZOOM_PREFIX}actual"), l.actual_size, true, Some("CmdOrCtrl+0"))?,
            &MenuItem::with_id(app, format!("{ZOOM_PREFIX}fit"), l.zoom_to_fit, true, Some("CmdOrCtrl+9"))?,
            &PredefinedMenuItem::separator(app)?,
            &sort,
            &PredefinedMenuItem::separator(app)?,
            // ⌥⌘P as in Apple Photos.
            &MenuItem::with_id(app, SLIDESHOW_ID, l.slideshow, state.slideshow_enabled, Some("CmdOrCtrl+Alt+P"))?,
            &MenuItem::with_id(app, CLEANUP_ID, l.cleanup, state.cleanup_enabled, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            // ⌘I as in Apple Photos.
            &MenuItem::with_id(app, INFO_ID, info_label(&l, state.info_shown), true, Some("CmdOrCtrl+I"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, Some(l.fullscreen))?,
        ],
    )?;

    // As in Apple Photos: ⌘R and ⌥⌘R turn the photo.
    let image = Submenu::with_items(
        app,
        l.image,
        true,
        &[
            &MenuItem::with_id(app, EDIT_PHOTO_ID, l.edit_photo, state.edit_enabled, Some("CmdOrCtrl+E"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, ROTATE_RIGHT_ID, l.rotate_right, state.rotate_enabled, Some("CmdOrCtrl+R"))?,
            &MenuItem::with_id(app, ROTATE_LEFT_ID, l.rotate_left, state.rotate_enabled, Some("CmdOrCtrl+Alt+R"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, REVERT_ID, l.revert, state.revert_enabled, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, TRIM_ID, l.trim, state.trim_enabled, Some("CmdOrCtrl+T"))?,
        ],
    )?;

    let window = Submenu::with_items(
        app,
        l.window,
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some(l.minimize))?,
            &PredefinedMenuItem::maximize(app, Some(l.zoom))?,
        ],
    )?;

    #[cfg(target_os = "macos")]
    {
        let first = Submenu::with_items(
            app,
            APP_NAME,
            true,
            &[
                &about,
                &PredefinedMenuItem::separator(app)?,
                &settings,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::services(app, Some(l.services))?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::hide(app, Some(&l.hide))?,
                &PredefinedMenuItem::hide_others(app, Some(l.hide_others))?,
                &PredefinedMenuItem::show_all(app, Some(l.show_all))?,
                &PredefinedMenuItem::separator(app)?,
                &MenuItem::with_id(app, QUIT_ID, &l.quit, true, Some("CmdOrCtrl+Q"))?,
            ],
        )?;
        let file = Submenu::with_items(
            app,
            l.file,
            true,
            &[
                &open_folder,
                &open_recent,
                &PredefinedMenuItem::separator(app)?,
                &intake_menu,
                &PredefinedMenuItem::separator(app)?,
                &save_folder,
                &PredefinedMenuItem::separator(app)?,
                &rename,
                &move_to,
                &PredefinedMenuItem::separator(app)?,
                &save_copy,
                &export,
                &print,
                &PredefinedMenuItem::separator(app)?,
                &trash,
                &PredefinedMenuItem::separator(app)?,
                &close_window,
            ],
        )?;
        Menu::with_items(app, &[&first, &file, &edit, &image, &view, &window])
    }

    #[cfg(not(target_os = "macos"))]
    {
        let first = Submenu::with_items(
            app,
            l.file,
            true,
            &[
                &open_folder,
                &open_recent,
                &PredefinedMenuItem::separator(app)?,
                &intake_menu,
                &PredefinedMenuItem::separator(app)?,
                &save_folder,
                &PredefinedMenuItem::separator(app)?,
                &rename,
                &move_to,
                &PredefinedMenuItem::separator(app)?,
                &save_copy,
                &export,
                &print,
                &PredefinedMenuItem::separator(app)?,
                &trash,
                &PredefinedMenuItem::separator(app)?,
                &close_window,
                &PredefinedMenuItem::separator(app)?,
                &settings,
                &about,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::quit(app, Some(&l.quit))?,
            ],
        )?;
        Menu::with_items(app, &[&first, &edit, &image, &view, &window])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_codes() {
        assert_eq!(Lang::parse("de"), Lang::De);
        assert_eq!(Lang::parse("de-AT"), Lang::De);
        assert_eq!(Lang::parse("en-GB"), Lang::En);
        assert_eq!(Lang::parse("fr"), Lang::En);
    }

    #[test]
    fn app_menu_names_the_app() {
        for lang in [Lang::De, Lang::En] {
            let l = labels(lang);
            assert!(l.about.contains(APP_NAME));
            assert!(l.quit.contains(APP_NAME));
        }
    }

    #[test]
    fn file_menu_has_its_current_macos_name() {
        // macOS calls the menu "Datei" today, no longer "Ablage".
        assert_eq!(labels(Lang::De).file, "Datei");
        assert_eq!(labels(Lang::En).file, "File");
    }

    #[test]
    fn items_with_a_further_step_end_with_ellipsis() {
        // An ellipsis signals that a further step follows (docs/sprache.md).
        let de = labels(Lang::De);
        for item in [de.settings, de.open_folder, de.rename, de.move_to, de.save_copy, de.export, de.print, de.trim, de.cleanup, de.intake, de.intake_to, de.intake_here] {
            assert!(item.ends_with("\u{202f}…"), "{item}");
        }
        let en = labels(Lang::En);
        for item in [en.settings, en.open_folder, en.rename, en.move_to, en.save_copy, en.export, en.print, en.trim, en.cleanup, en.intake, en.intake_to, en.intake_here] {
            assert!(item.ends_with('…') && !item.ends_with(" …"), "{item}");
        }
    }
}
