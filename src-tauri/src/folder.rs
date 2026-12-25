//! Reads the photos and videos of one folder, right where they are.
//!
//! Lists the folder with one `read_dir` and one `stat` per entry: files are
//! never opened, copied or changed (CLAUDE.md, Grundprinzip). Results go to
//! the frontend in batches, so a folder with 50,000 photos shows its first
//! ones at once.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::ipc::Channel;

/// Entries per `Batch` event.
pub const BATCH_SIZE: usize = 500;

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "heic", "heif", "tif", "tiff", "gif", "webp", "bmp"];
/// Shown with the standard rendering of macOS, never developed (docs/plaene/grundlagen.md).
const RAW_EXTENSIONS: &[&str] = &["dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2", "pef", "srw"];
/// What the webview can play (H.264, HEVC).
const VIDEO_EXTENSIONS: &[&str] = &["mov", "mp4", "m4v"];
/// Folders that Finder shows as one file: never part of the folder tree.
const PACKAGE_EXTENSIONS: &[&str] = &[
    "app",
    "bundle",
    "framework",
    "plugin",
    "photoslibrary",
    "lrdata",
    "lrlibrary",
    "fcpbundle",
    "imovielibrary",
    "rtfd",
];

/// Whether a directory entry is a folder the tree shows: a real folder (no
/// link, so no loops), not hidden, not a package.
pub fn is_listed_folder(name: &str, file_type: std::fs::FileType) -> bool {
    if !file_type.is_dir() || name.starts_with('.') {
        return false;
    }
    match name.rsplit_once('.') {
        Some((_, ext)) => !PACKAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()),
        None => true,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Image,
    Raw,
    Video,
}

impl Kind {
    pub fn is_video(self) -> bool {
        self == Kind::Video
    }
}

/// What kind of file a name is, by its extension in any case; `None` for
/// everything Lichtkasten does not show.
pub fn kind_of(name: &str) -> Option<Kind> {
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        Some(Kind::Image)
    } else if RAW_EXTENSIONS.contains(&ext.as_str()) {
        Some(Kind::Raw)
    } else if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        Some(Kind::Video)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// Last change, milliseconds since 1970; `None` if the file system has none.
    pub modified: Option<u64>,
    /// `name.xmp` or `stem.xmp` lies next to it (docs/plaene/grundlagen.md).
    pub has_sidecar: bool,
    /// Stars from the sidecar (#12), 0 to 5; 0 without one.
    pub rating: u8,
    /// When it was taken (`2023-08-12T14:32:10`), if the index knows it
    /// already; later ones come with `index://updated`.
    pub taken: Option<String>,
    /// Tags from the sidecar (#16).
    pub tags: Vec<String>,
    /// Ids of the albums it is in, from the sidecar (#19).
    pub albums: Vec<String>,
    /// The hash of the edit recipe in the sidecar (#20), None if unedited.
    /// The frontend puts it into the image URLs.
    pub edit: Option<String>,
    /// The names of the people in it, from the sidecar (#28).
    pub people: Vec<String>,
    /// Its caption, from the sidecar (#80).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Where it was taken (#85), from the coordinates the index read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::places::Place>,
    /// A Live Photo (#86): the name of its video in the same folder, which
    /// is not listed on its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<String>,
    /// A Motion Photo (#86): a video inside the JPEG, as the index found.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub motion: bool,
    /// What Vision saw in it (#84), from the index; empty until looked at.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
}

/// Why a folder could not be read; the frontend says what to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FailReason {
    NotFound,
    NotAFolder,
    /// macOS privacy protection (TCC) refused: EPERM.
    DeniedByMacos,
    /// No read permission on the folder: EACCES.
    NoPermission,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum ScanEvent {
    Started { path: String, name: String, writable: bool },
    Batch { entries: Vec<Entry> },
    Finished { images: usize, videos: usize, folders: usize },
    Failed { reason: FailReason },
}

/// Counts scans; a scan stops as soon as a newer one starts or the folder
/// is closed (cancel_scan), so a deep tree is not walked for nothing.
static SCAN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Reads `path` and streams what it finds, with `deep` also its subfolders
/// (#14). Runs on the blocking pool.
#[tauri::command]
pub async fn scan_folder(app: tauri::AppHandle, path: String, deep: Option<bool>, on_event: Channel<ScanEvent>) {
    use std::sync::atomic::Ordering;
    use tauri::Manager;
    crate::thumbs::scan_started();
    let id = SCAN.fetch_add(1, Ordering::Relaxed) + 1;
    crate::blocking(move || {
        let dir = Path::new(&path);
        let index = app.try_state::<std::sync::Arc<crate::index::Index>>();
        // Capture dates the index already knows go out with the entries.
        type Known = (std::collections::HashMap<String, crate::index::Header>, std::collections::HashMap<String, Vec<String>>);
        let mut known: std::collections::HashMap<PathBuf, Known> = std::collections::HashMap::new();
        let mut subdirs: Vec<PathBuf> = Vec::new();
        let go_on = || SCAN.load(Ordering::Relaxed) == id;
        scan_with(dir, deep.unwrap_or(false), &go_on, |mut event| {
            if let ScanEvent::Batch { entries } = &mut event {
                for entry in entries {
                    let (sub, name) = split_name(dir, &entry.name);
                    let (headers, labels) = known.entry(sub.clone()).or_insert_with(|| {
                        if sub != dir {
                            subdirs.push(sub.clone());
                        }
                        index
                            .as_ref()
                            .map(|i| (i.headers(&sub), crate::labels::store::in_folder(i, &sub)))
                            .unwrap_or_default()
                    });
                    if let Some(header) = headers.get(&name)
                        && header.size == entry.size
                        && Some(header.mtime) == entry.modified
                    {
                        entry.taken.clone_from(&header.taken);
                        entry.place = crate::places::place_at(header.lat, header.lon);
                        entry.motion = header.motion;
                        entry.labels = labels.remove(&name).unwrap_or_default();
                    }
                }
            }
            // The window may have closed meanwhile; nothing to tell then.
            let _ = on_event.send(event);
        });
        crate::labels::opened(&app, dir);
        if let Some(index) = index {
            index.read_first(dir.to_path_buf());
            for sub in subdirs {
                index.read_later(sub);
            }
        }
    })
    .await
}

/// Stops the scan that is running, if any (the folder was closed).
#[tauri::command]
pub fn cancel_scan() {
    SCAN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// A name as the scan reports it, `IMG_1.jpg` or with subfolders
/// `2023/Urlaub/IMG_1.jpg`, as the folder it is in and its file name.
pub fn split_name(dir: &Path, name: &str) -> (PathBuf, String) {
    match name.rsplit_once('/') {
        Some((sub, file)) => (dir.join(sub), file.to_owned()),
        None => (dir.to_path_buf(), name.to_owned()),
    }
}

fn reason_of(error: &std::io::Error) -> FailReason {
    match (error.kind(), error.raw_os_error()) {
        (ErrorKind::NotFound, _) => FailReason::NotFound,
        (_, Some(libc::EPERM)) => FailReason::DeniedByMacos,
        (_, Some(libc::EACCES)) => FailReason::NoPermission,
        (ErrorKind::NotADirectory, _) => FailReason::NotAFolder,
        _ => FailReason::Other,
    }
}

/// The scan itself, independent of Tauri so tests can collect the events.
#[cfg(test)]
pub fn scan(path: &Path, emit: impl FnMut(ScanEvent)) {
    scan_with(path, false, &|| true, emit)
}

/// The scan; with `deep` it walks the subfolders too (never through links,
/// hidden folders or packages) and names their photos by their path below
/// `path`: `2023/IMG_1.jpg`. Stops quietly when `go_on` says no.
pub fn scan_with(path: &Path, deep: bool, go_on: &dyn Fn() -> bool, mut emit: impl FnMut(ScanEvent)) {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_dir() => return emit(ScanEvent::Failed { reason: FailReason::NotAFolder }),
        Ok(_) => {}
        Err(e) => return emit(ScanEvent::Failed { reason: reason_of(&e) }),
    }
    let read = match std::fs::read_dir(path) {
        Ok(read) => read,
        Err(e) => return emit(ScanEvent::Failed { reason: reason_of(&e) }),
    };

    emit(ScanEvent::Started {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned()),
        writable: is_writable(path),
    });

    let mut counts = Counts::default();
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut pending: Vec<(PathBuf, String)> = Vec::new();
    let top = scan_dir(path, read, "", deep, &mut counts, &mut batch, &mut pending, &mut emit);
    counts.folders = top;
    while let Some((dir, prefix)) = pending.pop() {
        if !go_on() {
            return;
        }
        // A subfolder that cannot be read is left out.
        if let Ok(read) = std::fs::read_dir(&dir) {
            scan_dir(&dir, read, &prefix, deep, &mut counts, &mut batch, &mut pending, &mut emit);
        }
    }
    if !go_on() {
        return;
    }
    if !batch.is_empty() {
        emit(ScanEvent::Batch { entries: batch });
    }
    emit(ScanEvent::Finished { images: counts.images, videos: counts.videos, folders: counts.folders });
}

#[derive(Default)]
struct Counts {
    images: usize,
    videos: usize,
    folders: usize,
}

/// Lists one folder into `batch`; subfolders go to `pending` when `deep`.
/// Returns how many subfolders it has.
#[allow(clippy::too_many_arguments)]
fn scan_dir(
    path: &Path,
    read: std::fs::ReadDir,
    prefix: &str,
    deep: bool,
    counts: &mut Counts,
    batch: &mut Vec<Entry>,
    pending: &mut Vec<(PathBuf, String)>,
    emit: &mut impl FnMut(ScanEvent),
) -> usize {
    // All names first: whether a sidecar exists is then a lookup, not a stat.
    let mut names = Vec::new();
    for entry in read.flatten() {
        // APFS and HFS+ names are always UTF-8; anything else could not be
        // opened again by its name, so it is left out.
        if let Ok(name) = entry.file_name().into_string() {
            names.push((name, entry));
        }
    }
    let lower: HashSet<String> = names.iter().map(|(n, _)| n.to_lowercase()).collect();
    // Live Photos (#86): the video goes with its photo, not into the grid.
    let live = crate::motion::live_pairs(names.iter().map(|(n, _)| n.as_str()));
    let live_videos: HashSet<&str> = live.values().map(String::as_str).collect();

    let mut folders = 0;
    for (name, entry) in names {
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else { continue };
        if file_type.is_dir() {
            if is_listed_folder(&name, file_type) {
                folders += 1;
                if deep {
                    pending.push((entry.path(), format!("{prefix}{name}/")));
                }
            }
            continue;
        }
        let Some(kind) = kind_of(&name) else { continue };
        if live_videos.contains(name.as_str()) {
            continue;
        }
        // A link to a file counts as the file; links to folders are never
        // followed (no loops).
        let meta = if file_type.is_symlink() {
            match std::fs::metadata(entry.path()) {
                Ok(m) if m.is_file() => m,
                _ => continue,
            }
        } else {
            match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            }
        };
        if kind.is_video() {
            counts.videos += 1;
        } else {
            counts.images += 1;
        }
        let mut found = entry_for(path, name, kind, &meta, &lower);
        found.live = live.get(&found.name).cloned();
        if !prefix.is_empty() {
            found.name = format!("{prefix}{}", found.name);
        }
        batch.push(found);
        if batch.len() == BATCH_SIZE {
            emit(ScanEvent::Batch { entries: std::mem::replace(batch, Vec::with_capacity(BATCH_SIZE)) });
        }
    }
    folders
}

/// What to show for paths handed in from outside (Finder, dock, drop,
/// command line): a folder, and optionally the photo to select in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenTarget {
    pub folder: PathBuf,
    pub select: Option<String>,
}

/// The first of `paths` Lichtkasten can show: a folder as itself, a photo
/// or video as its folder with the file selected. `None` if none fits.
pub fn resolve_open(paths: &[PathBuf]) -> Option<OpenTarget> {
    paths.iter().find_map(|path| {
        let meta = std::fs::metadata(path).ok()?;
        if meta.is_dir() {
            return Some(OpenTarget { folder: path.clone(), select: None });
        }
        let name = path.file_name()?.to_str()?;
        kind_of(name)?;
        Some(OpenTarget { folder: path.parent()?.to_path_buf(), select: Some(name.to_owned()) })
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Subfolder {
    pub name: String,
    pub path: String,
}

/// The folders directly inside `path`, as the tree shows them; unsorted.
pub fn subfolders(path: &Path) -> Result<Vec<Subfolder>, FailReason> {
    let read = std::fs::read_dir(path).map_err(|e| reason_of(&e))?;
    Ok(read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let file_type = entry.file_type().ok()?;
            is_listed_folder(&name, file_type)
                .then(|| Subfolder { path: entry.path().to_string_lossy().into_owned(), name })
        })
        .collect())
}

#[tauri::command]
pub async fn list_subfolders(path: String) -> Result<Vec<Subfolder>, FailReason> {
    crate::blocking(move || subfolders(Path::new(&path))).await
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStat {
    pub path: String,
    pub images: usize,
    pub videos: usize,
    pub has_subfolders: bool,
    pub readable: bool,
}

/// Counts photos, videos and subfolders by name and entry type only: no
/// stat, so even 50,000 files take a few milliseconds.
pub fn stat(path: &Path) -> FolderStat {
    let mut result = FolderStat {
        path: path.to_string_lossy().into_owned(),
        images: 0,
        videos: 0,
        has_subfolders: false,
        readable: false,
    };
    let Ok(read) = std::fs::read_dir(path) else { return result };
    result.readable = true;
    let mut names = Vec::new();
    for entry in read.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        let Ok(file_type) = entry.file_type() else { continue };
        if file_type.is_dir() {
            result.has_subfolders |= is_listed_folder(&name, file_type);
        } else if !name.starts_with('.') {
            // Links count by name; scan checks their target when listing.
            match kind_of(&name) {
                Some(Kind::Video) => result.videos += 1,
                Some(_) => result.images += 1,
                None => {}
            }
            names.push(name);
        }
    }
    // A Live Photo counts once, as a photo (#86).
    result.videos -= crate::motion::live_pairs(names.iter().map(String::as_str)).len();
    result
}

/// Counts for the folders the tree shows, one message per folder.
#[tauri::command]
pub async fn folder_stats(paths: Vec<String>, on_stat: Channel<FolderStat>) {
    crate::blocking(move || {
        for path in paths {
            if on_stat.send(stat(Path::new(&path))).is_err() {
                break;
            }
        }
    })
    .await
}

/// `photo.jpg.xmp` (Lichtkasten, darktable) or `photo.xmp` (Lightroom),
/// compared without case, as on the default macOS file systems.
/// The entry for one photo or video, as the scan reports it.
fn entry_for(dir: &Path, name: String, kind: Kind, meta: &std::fs::Metadata, lower_names: &HashSet<String>) -> Entry {
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64);
    let has_sidecar = !kind.is_video() && has_sidecar(&name, lower_names);
    // Only photos with a sidecar cost a read, and those are few.
    let fields = if has_sidecar { crate::sidecar::fields_of(dir, &name) } else { Default::default() };
    let people = fields.people();
    Entry {
        people,
        rating: crate::sidecar::stars(&fields),
        taken: None,
        albums: fields.albums.into_iter().map(|a| a.id).collect(),
        edit: crate::edit::tag_of(fields.edit.as_deref()),
        tags: fields.tags.clone(),
        caption: fields.caption,
        place: None,
        live: None,
        motion: false,
        labels: Vec::new(),
        name,
        kind,
        size: meta.len(),
        modified,
        has_sidecar,
    }
}

/// The entry for a single file, the same the scan would report (used when
/// a photo comes back from the Trash). None if it is not a photo or video.
pub fn entry_at(path: &Path) -> Option<Entry> {
    let name = path.file_name()?.to_str()?.to_owned();
    let kind = kind_of(&name)?;
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let names: Vec<String> =
        std::fs::read_dir(path.parent()?).ok()?.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
    let lower: HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let mut entry = entry_for(path.parent()?, name, kind, &meta, &lower);
    entry.live = crate::motion::live_pairs(names.iter().map(String::as_str)).remove(&entry.name);
    Some(entry)
}

/// The entries for many files in many folders, each folder read once
/// (albums, the timeline #31). Files that are gone or no photo are left
/// out; the order of `paths` stays.
pub fn entries_at(paths: &[PathBuf]) -> Vec<(PathBuf, Entry)> {
    /// One folder's names in lower case and its Live Photos (#86).
    type Listing = (HashSet<String>, std::collections::HashMap<String, String>, HashSet<String>);
    let mut folders: std::collections::HashMap<PathBuf, Option<Listing>> = Default::default();
    paths
        .iter()
        .filter_map(|path| {
            let dir = path.parent()?;
            let name = path.file_name()?.to_str()?.to_owned();
            let kind = kind_of(&name)?;
            let listing = folders.entry(dir.to_path_buf()).or_insert_with(|| {
                let names: Vec<String> =
                    std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
                let live = crate::motion::live_pairs(names.iter().map(String::as_str));
                let videos = live.values().cloned().collect();
                Some((names.iter().map(|n| n.to_lowercase()).collect(), live, videos))
            });
            let (lower, live, videos) = listing.as_ref()?;
            if !lower.contains(&name.to_lowercase()) || videos.contains(&name) {
                return None;
            }
            let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
            let mut entry = entry_for(dir, name, kind, &meta, lower);
            entry.live = live.get(&entry.name).cloned();
            Some((path.clone(), entry))
        })
        .collect()
}

fn has_sidecar(name: &str, lower_names: &HashSet<String>) -> bool {
    let name = name.to_lowercase();
    if lower_names.contains(&format!("{name}.xmp")) {
        return true;
    }
    match name.rsplit_once('.') {
        Some((stem, _)) => lower_names.contains(&format!("{stem}.xmp")),
        None => false,
    }
}

/// Whether Lichtkasten may write next to the photos, checked without
/// writing: a test file would wake Dropbox, iCloud or Time Machine on every
/// open. The first real write (sidecars, #12) has the final word.
#[cfg(unix)]
pub fn is_writable(path: &Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: c_path is a valid NUL-terminated string; statfs fills the
    // zeroed struct and is only read on success.
    unsafe {
        let mut fs: libc::statfs = std::mem::zeroed();
        if libc::statfs(c_path.as_ptr(), &mut fs) == 0 && (fs.f_flags as u64 & libc::MNT_RDONLY as u64) != 0 {
            return false;
        }
        libc::access(c_path.as_ptr(), libc::W_OK) == 0
    }
}

#[cfg(not(unix))]
pub fn is_writable(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| !m.permissions().readonly()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn collect(path: &Path) -> Vec<ScanEvent> {
        let mut events = Vec::new();
        scan(path, |e| events.push(e));
        events
    }

    fn entries(events: &[ScanEvent]) -> Vec<Entry> {
        events
            .iter()
            .filter_map(|e| match e {
                ScanEvent::Batch { entries } => Some(entries.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn touch(dir: &Path, name: &str) {
        fs::write(dir.join(name), b"x").unwrap();
    }

    #[test]
    fn classifies_by_extension_in_any_case() {
        assert_eq!(kind_of("IMG_0001.JPG"), Some(Kind::Image));
        assert_eq!(kind_of("Søren Kühn.heic"), Some(Kind::Image));
        assert_eq!(kind_of("DSC_1.NEF"), Some(Kind::Raw));
        assert_eq!(kind_of("clip.Mov"), Some(Kind::Video));
        assert_eq!(kind_of("notes.txt"), None);
        assert_eq!(kind_of("photo.jpg.xmp"), None);
        assert_eq!(kind_of("jpg"), None);
    }

    #[test]
    fn lists_photos_and_videos_and_skips_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "b.HEIC", "c.cr3", "d.mp4", "e.txt", ".hidden.jpg", "f.jpg.xmp"] {
            touch(dir.path(), name);
        }
        fs::create_dir(dir.path().join("Urlaub 2024")).unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();

        let events = collect(dir.path());
        let mut names: Vec<_> = entries(&events).into_iter().map(|e| e.name).collect();
        names.sort();
        assert_eq!(names, ["a.jpg", "b.HEIC", "c.cr3", "d.mp4"]);
        assert!(matches!(events.first(), Some(ScanEvent::Started { writable: true, .. })));
        assert_eq!(events.last(), Some(&ScanEvent::Finished { images: 3, videos: 1, folders: 1 }));
    }

    #[test]
    fn shows_a_live_photo_as_one_photo() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["IMG_1.HEIC", "IMG_1.MOV", "CLIP.mov"] {
            touch(dir.path(), name);
        }
        let events = collect(dir.path());
        let mut list = entries(&events);
        list.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<_> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["CLIP.mov", "IMG_1.HEIC"], "the Live Photo's video is not listed on its own");
        assert_eq!(list[1].live.as_deref(), Some("IMG_1.MOV"));
        assert_eq!(list[0].live, None);
        assert_eq!(events.last(), Some(&ScanEvent::Finished { images: 1, videos: 1, folders: 0 }));
        let at = entries_at(&[dir.path().join("IMG_1.HEIC"), dir.path().join("IMG_1.MOV")]);
        assert_eq!(at.len(), 1);
        assert_eq!(at[0].1.live.as_deref(), Some("IMG_1.MOV"));
        assert_eq!(entry_at(&dir.path().join("IMG_1.HEIC")).unwrap().live.as_deref(), Some("IMG_1.MOV"));
    }

    #[test]
    fn walks_subfolders_but_not_links_hidden_folders_or_packages() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for sub in ["2023/Urlaub", ".versteckt", "Fotos.photoslibrary"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        for file in ["a.jpg", "2023/b.jpg", "2023/Urlaub/c.mov", ".versteckt/d.jpg", "Fotos.photoslibrary/e.jpg"] {
            std::fs::write(root.join(file), b"x").unwrap();
        }
        std::os::unix::fs::symlink(root, root.join("2023/schleife")).unwrap();
        let mut events = Vec::new();
        scan_with(root, true, &|| true, |e| events.push(e));
        let mut names: Vec<String> = entries(&events).into_iter().map(|e| e.name).collect();
        names.sort();
        assert_eq!(names, ["2023/Urlaub/c.mov", "2023/b.jpg", "a.jpg"]);
        assert!(matches!(events.last(), Some(ScanEvent::Finished { images: 2, videos: 1, folders: 1 })));
    }

    #[test]
    fn stops_when_told_to() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/a.jpg"), b"x").unwrap();
        let mut events = Vec::new();
        scan_with(dir.path(), true, &|| false, |e| events.push(e));
        assert!(matches!(events.as_slice(), [ScanEvent::Started { .. }]), "no Finished after a cancel");
    }

    #[test]
    fn splits_names_with_subfolders() {
        let dir = Path::new("/Fotos");
        assert_eq!(split_name(dir, "a.jpg"), (PathBuf::from("/Fotos"), "a.jpg".to_owned()));
        assert_eq!(split_name(dir, "2023/Urlaub/a.jpg"), (PathBuf::from("/Fotos/2023/Urlaub"), "a.jpg".to_owned()));
    }

    #[test]
    fn notices_sidecars_of_both_naming_styles() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["own.jpg", "own.jpg.xmp", "lr.CR2", "lr.xmp", "none.jpg", "clip.mov", "clip.xmp"] {
            touch(dir.path(), name);
        }
        let found: Vec<_> = entries(&collect(dir.path())).into_iter().map(|e| (e.name, e.has_sidecar)).collect();
        let sidecar = |n: &str| found.iter().find(|(name, _)| name == n).unwrap().1;
        assert!(sidecar("own.jpg"));
        assert!(sidecar("lr.CR2"));
        assert!(!sidecar("none.jpg"));
        assert!(!sidecar("clip.mov"), "videos have no sidecar");
    }

    #[test]
    fn reports_size_and_modification_time() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.png"), vec![0u8; 1234]).unwrap();
        let entry = &entries(&collect(dir.path()))[0];
        assert_eq!(entry.size, 1234);
        assert!(entry.modified.unwrap() > 1_600_000_000_000);
    }

    #[test]
    fn sends_large_folders_in_batches() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..(BATCH_SIZE * 2 + 1) {
            touch(dir.path(), &format!("IMG_{i}.jpg"));
        }
        let events = collect(dir.path());
        let sizes: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                ScanEvent::Batch { entries } => Some(entries.len()),
                _ => None,
            })
            .collect();
        assert_eq!(sizes, [BATCH_SIZE, BATCH_SIZE, 1]);
    }

    #[test]
    fn says_why_a_folder_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            collect(&dir.path().join("gone")),
            [ScanEvent::Failed { reason: FailReason::NotFound }]
        );
        touch(dir.path(), "a.jpg");
        assert_eq!(
            collect(&dir.path().join("a.jpg")),
            [ScanEvent::Failed { reason: FailReason::NotAFolder }]
        );
    }

    #[cfg(unix)]
    #[test]
    fn notices_folders_without_write_permission() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        touch(&locked, "a.jpg");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let events = collect(&locked);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(events.first(), Some(ScanEvent::Started { writable: false, .. })));
        assert_eq!(entries(&events).len(), 1, "a read-only folder is still shown");
    }

    #[cfg(unix)]
    #[test]
    fn reports_missing_read_permission() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let closed = dir.path().join("closed");
        fs::create_dir(&closed).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let events = collect(&closed);
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(events, [ScanEvent::Failed { reason: FailReason::NoPermission }]);
    }

    #[test]
    fn the_tree_shows_real_folders_only() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Urlaub 2024", "Geburtstag Łucja", ".git", "Fotos.photoslibrary", "Tool.APP", "v1.2"] {
            fs::create_dir(dir.path().join(name)).unwrap();
        }
        touch(dir.path(), "a.jpg");
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path().join("Urlaub 2024"), dir.path().join("Verknüpfung")).unwrap();

        let mut names: Vec<_> = subfolders(dir.path()).unwrap().into_iter().map(|s| s.name).collect();
        names.sort();
        assert_eq!(names, ["Geburtstag Łucja", "Urlaub 2024", "v1.2"]);
        assert_eq!(
            collect(dir.path()).last(),
            Some(&ScanEvent::Finished { images: 1, videos: 0, folders: 3 }),
            "packages and hidden folders are no subfolders in the summary either"
        );
        assert_eq!(subfolders(&dir.path().join("gone")), Err(FailReason::NotFound));
    }

    #[test]
    fn counts_photos_videos_and_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "b.NEF", "c.mov", "d.txt", ".e.jpg"] {
            touch(dir.path(), name);
        }
        let st = stat(dir.path());
        assert_eq!((st.images, st.videos, st.has_subfolders, st.readable), (2, 1, false, true));
        fs::create_dir(dir.path().join("Library.photoslibrary")).unwrap();
        assert!(!stat(dir.path()).has_subfolders, "a package is no subfolder");
        fs::create_dir(dir.path().join("2024")).unwrap();
        assert!(stat(dir.path()).has_subfolders);
    }

    #[cfg(unix)]
    #[test]
    fn marks_folders_without_access_as_unreadable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let closed = dir.path().join("closed");
        fs::create_dir(&closed).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let st = stat(&closed);
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!st.readable);
    }

    #[test]
    fn resolves_what_was_handed_in() {
        let dir = tempfile::tempdir().unwrap();
        let photos = dir.path().join("Urlaub");
        fs::create_dir(&photos).unwrap();
        for name in ["IMG_1.jpg", "clip.mov", "Bericht.pdf"] {
            touch(&photos, name);
        }
        let folder = |path: &Path| OpenTarget { folder: path.to_path_buf(), select: None };
        let photo = |name: &str| OpenTarget { folder: photos.clone(), select: Some(name.into()) };

        assert_eq!(resolve_open(std::slice::from_ref(&photos)), Some(folder(&photos)));
        assert_eq!(resolve_open(&[photos.join("IMG_1.jpg")]), Some(photo("IMG_1.jpg")));
        assert_eq!(resolve_open(&[photos.join("clip.mov")]), Some(photo("clip.mov")));
        assert_eq!(resolve_open(&[photos.join("Bericht.pdf")]), None);
        assert_eq!(resolve_open(&[dir.path().join("gone")]), None);
        assert_eq!(resolve_open(&[]), None);
        assert_eq!(
            resolve_open(&[photos.join("Bericht.pdf"), dir.path().join("gone"), photos.join("IMG_1.jpg")]),
            Some(photo("IMG_1.jpg")),
            "the first one that can be shown wins"
        );
    }

    /// `cargo test --release -- --ignored counts_50000_photos_quickly --nocapture`
    #[test]
    #[ignore = "measurement, see docs/entwicklung.md"]
    fn counts_50000_photos_quickly() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..50_000 {
            fs::File::create(dir.path().join(format!("IMG_{i:05}.jpg"))).unwrap();
        }
        let start = std::time::Instant::now();
        let st = stat(dir.path());
        let took = start.elapsed();
        println!("counted {} after {took:?}", st.images);
        assert_eq!(st.images, 50_000);
        assert!(took.as_millis() < 100, "took {took:?}");
    }

    /// `cargo test --release -- --ignored scans_50000_photos_quickly --nocapture`
    #[test]
    #[ignore = "measurement, see docs/entwicklung.md"]
    fn scans_50000_photos_quickly() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..50_000 {
            fs::File::create(dir.path().join(format!("IMG_{i:05}.jpg"))).unwrap();
        }
        let start = std::time::Instant::now();
        let mut first = None;
        let mut count = 0;
        scan(dir.path(), |e| {
            if let ScanEvent::Batch { entries } = e {
                first.get_or_insert_with(|| start.elapsed());
                count += entries.len();
            }
        });
        let total = start.elapsed();
        println!("first batch after {:?}, all {count} after {total:?}", first.unwrap());
        assert_eq!(count, 50_000);
        assert!(total.as_millis() < 500, "took {total:?}");
    }
}
