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
    /// The sidecar holds an edit recipe (#20).
    pub edited: bool,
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

/// Reads `path` and streams what it finds. Runs on the blocking pool.
#[tauri::command]
pub async fn scan_folder(app: tauri::AppHandle, path: String, on_event: Channel<ScanEvent>) {
    use tauri::Manager;
    crate::thumbs::scan_started();
    crate::blocking(move || {
        let dir = Path::new(&path);
        let index = app.try_state::<std::sync::Arc<crate::index::Index>>();
        // Capture dates the index already knows go out with the entries.
        let known = index.as_ref().map(|i| i.headers(dir)).unwrap_or_default();
        scan(dir, |mut event| {
            if let ScanEvent::Batch { entries } = &mut event {
                for entry in entries {
                    if let Some(header) = known.get(&entry.name)
                        && header.size == entry.size
                        && Some(header.mtime) == entry.modified
                    {
                        entry.taken.clone_from(&header.taken);
                    }
                }
            }
            // The window may have closed meanwhile; nothing to tell then.
            let _ = on_event.send(event);
        });
        if let Some(index) = index {
            index.read_first(dir.to_path_buf());
        }
    })
    .await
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
pub fn scan(path: &Path, mut emit: impl FnMut(ScanEvent)) {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_dir() => return emit(ScanEvent::Failed { reason: FailReason::NotAFolder }),
        Ok(_) => {}
        Err(e) => return emit(ScanEvent::Failed { reason: reason_of(&e) }),
    }
    let read = match std::fs::read_dir(path) {
        Ok(read) => read,
        Err(e) => return emit(ScanEvent::Failed { reason: reason_of(&e) }),
    };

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

    emit(ScanEvent::Started {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned()),
        writable: is_writable(path),
    });

    let (mut images, mut videos, mut folders) = (0, 0, 0);
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    for (name, entry) in names {
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else { continue };
        if file_type.is_dir() {
            if is_listed_folder(&name, file_type) {
                folders += 1;
            }
            continue;
        }
        let Some(kind) = kind_of(&name) else { continue };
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
            videos += 1;
        } else {
            images += 1;
        }
        batch.push(entry_for(path, name, kind, &meta, &lower));
        if batch.len() == BATCH_SIZE {
            emit(ScanEvent::Batch { entries: std::mem::replace(&mut batch, Vec::with_capacity(BATCH_SIZE)) });
        }
    }
    if !batch.is_empty() {
        emit(ScanEvent::Batch { entries: batch });
    }
    emit(ScanEvent::Finished { images, videos, folders });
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
        }
    }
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
    Entry {
        rating: crate::sidecar::stars(&fields),
        taken: None,
        albums: fields.albums.into_iter().map(|a| a.id).collect(),
        edited: fields.edit.is_some(),
        tags: fields.tags,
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
    let lower: HashSet<String> = std::fs::read_dir(path.parent()?)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .map(|n| n.to_lowercase())
        .collect();
    Some(entry_for(path.parent()?, name, kind, &meta, &lower))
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
