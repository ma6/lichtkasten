//! Renaming, moving and copying photos (#27, #74), only on an explicit
//! command. The sidecars that belong to a photo go with it (trash.rs
//! `own_sidecars`), a name that is taken is never overwritten, and every
//! step can be taken back: the frontend keeps where things went and moves
//! them back, or puts copies in the Trash.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::folder;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileError {
    /// The photo is no longer there.
    NotFound,
    /// Something already has that name; we never overwrite.
    Occupied,
    /// The folder or disk may not be changed.
    ReadOnly,
    /// Empty, hidden, with a slash, or another extension.
    InvalidName,
    Other,
}

fn error_of(error: &io::Error) -> FileError {
    match error.kind() {
        io::ErrorKind::NotFound => FileError::NotFound,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => FileError::ReadOnly,
        io::ErrorKind::AlreadyExists => FileError::Occupied,
        _ => FileError::Other,
    }
}

fn extension(name: &str) -> Option<String> {
    name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase())
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Whether `new` may be the new name of `old`: a plain file name, not
/// hidden, with the same extension (the type of a file stays what it is).
pub fn valid_name(old: &str, new: &str) -> bool {
    let trimmed = new.trim();
    !trimmed.is_empty()
        && trimmed == new
        && !new.starts_with('.')
        && !new.contains(['/', ':', '\0'])
        && !stem(new).is_empty()
        && extension(new) == extension(old)
}

/// Whether `path` is taken by something other than `except` (a rename that
/// only changes case is the same file on the Mac's disks).
fn taken(path: &Path, except: &Path) -> bool {
    if fs::symlink_metadata(path).is_err() {
        return false;
    }
    match (fs::canonicalize(path), fs::canonicalize(except)) {
        (Ok(a), Ok(b)) => a != b,
        _ => true,
    }
}

/// What moves along with `name` in `dir`: (from, to file name) pairs for
/// the photo and its own sidecars, given the photo's new name.
fn with_sidecars(dir: &Path, name: &str, new_name: &str) -> Result<Vec<(PathBuf, String)>, FileError> {
    let names: Vec<String> = fs::read_dir(dir)
        .map_err(|e| error_of(&e))?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    let mut list = vec![(dir.join(name), new_name.to_owned())];
    let old_stem = stem(name);
    for sidecar in crate::trash::own_sidecars(&names, name) {
        // `name.xmp` becomes `new.xmp`; everything else keeps what follows
        // the stem: `stem.xmp` → `newstem.xmp`, a Live Photo's `stem.MOV`
        // → `newstem.MOV` (#86).
        let to = if sidecar.to_lowercase() == format!("{}.xmp", name.to_lowercase()) {
            format!("{new_name}.xmp")
        } else {
            format!("{}{}", stem(new_name), &sidecar[old_stem.len().min(sidecar.len())..])
        };
        list.push((dir.join(&sidecar), to));
    }
    Ok(list)
}

/// Renames the photo `name` in `dir` to `new_name`, sidecars included.
pub fn rename(dir: &Path, name: &str, new_name: &str) -> Result<(), FileError> {
    let (dir, name) = folder::split_name(dir, name);
    if !valid_name(&name, new_name) {
        return Err(FileError::InvalidName);
    }
    let photo = dir.join(&name);
    if !photo.is_file() {
        return Err(FileError::NotFound);
    }
    if new_name == name {
        return Ok(());
    }
    let list = with_sidecars(&dir, &name, new_name)?;
    // Everything is checked first: never half a photo.
    for (from, to) in &list {
        if taken(&dir.join(to), from) {
            return Err(FileError::Occupied);
        }
    }
    for (i, (from, to)) in list.iter().enumerate() {
        // A sidecar that does not move stays; the photo decides.
        if let Err(e) = fs::rename(from, dir.join(to))
            && i == 0
        {
            return Err(error_of(&e));
        }
    }
    Ok(())
}

/// Moves a file, also to another disk: then it is copied, given the same
/// modification time, and only then removed where it was.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
            fs::copy(from, to)?;
            let modified = fs::metadata(from)?.modified()?;
            fs::File::options().write(true).open(to)?.set_modified(modified)?;
            fs::remove_file(from).inspect_err(|_| {
                let _ = fs::remove_file(to);
            })
        }
        other => other,
    }
}

/// Where one photo went, or why it stayed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub from: String,
    pub to: Option<String>,
    pub error: Option<FileError>,
}

/// Moves the photo at `path` into `target`, sidecars included.
pub fn move_into(path: &Path, target: &Path) -> Result<PathBuf, FileError> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Err(FileError::NotFound);
    };
    if !path.is_file() {
        return Err(FileError::NotFound);
    }
    if !target.is_dir() {
        return Err(FileError::NotFound);
    }
    if fs::canonicalize(dir).ok() == fs::canonicalize(target).ok() {
        return Ok(path.to_path_buf());
    }
    if !folder::is_writable(target) || !folder::is_writable(dir) {
        return Err(FileError::ReadOnly);
    }
    let list = with_sidecars(dir, name, name)?;
    for (_, to) in &list {
        if fs::symlink_metadata(target.join(to)).is_ok() {
            return Err(FileError::Occupied);
        }
    }
    for (i, (from, to)) in list.iter().enumerate() {
        if let Err(e) = move_file(from, &target.join(to))
            && i == 0
        {
            return Err(error_of(&e));
        }
    }
    Ok(target.join(name))
}

/// Copies a file to `to`, which must not exist yet (also not one that
/// appears meanwhile), with the original's modification time.
fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    let mut target = fs::File::options().write(true).create_new(true).open(to)?;
    let copied = io::copy(&mut source, &mut target).and_then(|_| {
        let modified = source.metadata()?.modified()?;
        target.set_modified(modified)
    });
    copied.inspect_err(|_| {
        let _ = fs::remove_file(to);
    })
}

/// Copies the photo at `path` into `target` (⌥-drag onto a folder, #74),
/// sidecars included, so stars and tags come along. Never overwrites.
pub fn copy_into(path: &Path, target: &Path) -> Result<PathBuf, FileError> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Err(FileError::NotFound);
    };
    if !path.is_file() || !target.is_dir() {
        return Err(FileError::NotFound);
    }
    if !folder::is_writable(target) {
        return Err(FileError::ReadOnly);
    }
    let list = with_sidecars(dir, name, name)?;
    for (_, to) in &list {
        if fs::symlink_metadata(target.join(to)).is_ok() {
            return Err(FileError::Occupied);
        }
    }
    for (i, (from, to)) in list.iter().enumerate() {
        if let Err(e) = copy_file(from, &target.join(to))
            && i == 0
        {
            return Err(error_of(&e));
        }
    }
    Ok(target.join(name))
}

/// Renames a photo of `folder` (#27). `name` may lie in a subfolder (#14).
#[tauri::command]
pub async fn rename_photo(app: tauri::AppHandle, folder: String, name: String, new_name: String) -> Result<(), FileError> {
    crate::blocking(move || {
        rename(Path::new(&folder), &name, &new_name)?;
        let (dir, _) = folder::split_name(Path::new(&folder), &name);
        reindex(&app, [dir]);
        Ok(())
    })
    .await
}

/// The index reads these folders again, so albums (#19) find moved photos.
fn reindex(app: &tauri::AppHandle, dirs: impl IntoIterator<Item = PathBuf>) {
    use tauri::Manager;
    if let Some(index) = app.try_state::<std::sync::Arc<crate::index::Index>>() {
        for dir in dirs {
            index.read_first(dir);
        }
    }
}

/// Moves photos (full paths) into `target`. Every photo is tried; the
/// result says where each went or why it stayed.
#[tauri::command]
pub async fn move_photos(app: tauri::AppHandle, paths: Vec<String>, target: String) -> Vec<Moved> {
    crate::blocking(move || {
        let target = Path::new(&target);
        let moved: Vec<Moved> = paths
            .into_iter()
            .map(|from| match move_into(Path::new(&from), target) {
                Ok(to) => Moved { from, to: Some(to.to_string_lossy().into_owned()), error: None },
                Err(error) => Moved { from, to: None, error: Some(error) },
            })
            .collect();
        let mut dirs: Vec<PathBuf> = moved
            .iter()
            .filter(|m| m.to.is_some())
            .filter_map(|m| Path::new(&m.from).parent().map(Path::to_path_buf))
            .collect();
        dirs.sort();
        dirs.dedup();
        dirs.push(target.to_path_buf());
        reindex(&app, dirs);
        moved
    })
    .await
}

/// Copies photos (full paths) into `target`. Every photo is tried; `to`
/// is the copy's path.
#[tauri::command]
pub async fn copy_photos(app: tauri::AppHandle, paths: Vec<String>, target: String) -> Vec<Moved> {
    crate::blocking(move || {
        let target = Path::new(&target);
        let copied: Vec<Moved> = paths
            .into_iter()
            .map(|from| match copy_into(Path::new(&from), target) {
                Ok(to) => Moved { from, to: Some(to.to_string_lossy().into_owned()), error: None },
                Err(error) => Moved { from, to: None, error: Some(error) },
            })
            .collect();
        reindex(&app, [target.to_path_buf()]);
        copied
    })
    .await
}

/// The system dialog for choosing where photos go.
#[tauri::command]
pub async fn choose_target_folder(app: tauri::AppHandle, title: String, start: Option<String>) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    crate::blocking(move || {
        let mut dialog = app.dialog().file().set_title(title);
        if let Some(start) = start {
            dialog = dialog.set_directory(start);
        }
        dialog.blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            fs::write(dir.path().join(file), file.as_bytes()).unwrap();
        }
        dir
    }

    #[test]
    fn checks_new_names() {
        assert!(valid_name("a.jpg", "Strand.jpg"));
        assert!(valid_name("a.jpg", "Strand.JPG"));
        assert!(!valid_name("a.jpg", "Strand.png"), "the type stays");
        assert!(!valid_name("a.jpg", ".jpg"));
        assert!(!valid_name("a.jpg", "x/y.jpg"));
        assert!(!valid_name("a.jpg", " b.jpg"));
        assert!(!valid_name("a.jpg", ".b.jpg"));
    }

    #[test]
    fn renames_the_photo_and_its_sidecars() {
        let dir = setup(&["a.jpg", "a.jpg.xmp", "a.xmp"]);
        rename(dir.path(), "a.jpg", "Strand.jpg").unwrap();
        for name in ["Strand.jpg", "Strand.jpg.xmp", "Strand.xmp"] {
            assert!(dir.path().join(name).exists(), "{name}");
        }
        assert!(!dir.path().join("a.jpg").exists());
    }

    #[test]
    fn leaves_a_shared_sidecar_and_never_overwrites() {
        let dir = setup(&["a.jpg", "a.dng", "a.xmp", "b.jpg"]);
        rename(dir.path(), "a.jpg", "c.jpg").unwrap();
        assert!(dir.path().join("a.xmp").exists(), "a.dng still needs it");
        assert_eq!(rename(dir.path(), "c.jpg", "b.jpg"), Err(FileError::Occupied));
        assert_eq!(fs::read(dir.path().join("b.jpg")).unwrap(), b"b.jpg");
        assert_eq!(rename(dir.path(), "gone.jpg", "x.jpg"), Err(FileError::NotFound));
    }

    #[test]
    fn changes_only_the_case() {
        let dir = setup(&["a.jpg"]);
        rename(dir.path(), "a.jpg", "A.jpg").unwrap();
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["A.jpg"]);
    }

    #[test]
    fn moves_with_sidecars_and_back() {
        let dir = setup(&["a.jpg", "a.jpg.xmp", "b.jpg"]);
        let target = dir.path().join("Ziel");
        fs::create_dir(&target).unwrap();
        let to = move_into(&dir.path().join("a.jpg"), &target).unwrap();
        assert_eq!(to, target.join("a.jpg"));
        assert!(target.join("a.jpg.xmp").exists());
        assert!(!dir.path().join("a.jpg").exists());
        fs::write(dir.path().join("a.jpg"), b"new").unwrap();
        assert_eq!(move_into(&to, dir.path()), Err(FileError::Occupied), "never overwrites");
        fs::remove_file(dir.path().join("a.jpg")).unwrap();
        move_into(&to, dir.path()).unwrap();
        assert!(dir.path().join("a.jpg.xmp").exists());
    }

    #[test]
    fn copies_with_sidecars_and_never_overwrites() {
        let dir = setup(&["a.jpg", "a.jpg.xmp"]);
        let target = dir.path().join("Ziel");
        fs::create_dir(&target).unwrap();
        let to = copy_into(&dir.path().join("a.jpg"), &target).unwrap();
        assert_eq!(to, target.join("a.jpg"));
        assert_eq!(fs::read(&to).unwrap(), b"a.jpg");
        assert_eq!(fs::read(target.join("a.jpg.xmp")).unwrap(), b"a.jpg.xmp", "stars and tags come along");
        assert!(dir.path().join("a.jpg").exists(), "the original stays");
        let original = fs::metadata(dir.path().join("a.jpg")).unwrap().modified().unwrap();
        assert_eq!(fs::metadata(&to).unwrap().modified().unwrap(), original);
        fs::write(target.join("a.jpg"), b"other").unwrap();
        assert_eq!(copy_into(&dir.path().join("a.jpg"), &target), Err(FileError::Occupied));
        assert_eq!(fs::read(target.join("a.jpg")).unwrap(), b"other");
        assert_eq!(copy_into(&dir.path().join("a.jpg"), dir.path()), Err(FileError::Occupied), "not onto itself");
        assert_eq!(copy_into(&dir.path().join("gone.jpg"), &target), Err(FileError::NotFound));
    }

    #[test]
    fn a_live_photo_is_renamed_moved_and_copied_whole() {
        let dir = setup(&["IMG_1.HEIC", "IMG_1.MOV", "IMG_1.MOV.xmp"]);
        rename(dir.path(), "IMG_1.HEIC", "Strand.HEIC").unwrap();
        for name in ["Strand.HEIC", "Strand.MOV", "Strand.MOV.xmp"] {
            assert!(dir.path().join(name).exists(), "{name}");
        }
        let target = dir.path().join("Ziel");
        fs::create_dir(&target).unwrap();
        move_into(&dir.path().join("Strand.HEIC"), &target).unwrap();
        assert!(target.join("Strand.MOV").exists() && !dir.path().join("Strand.MOV").exists());
        copy_into(&target.join("Strand.HEIC"), dir.path()).unwrap();
        assert!(dir.path().join("Strand.MOV").exists() && target.join("Strand.MOV").exists());
        // A taken video name stops the whole rename: never half a photo.
        fs::write(target.join("Meer.MOV"), b"other").unwrap();
        assert_eq!(rename(&target, "Strand.HEIC", "Meer.HEIC"), Err(FileError::Occupied));
        assert!(target.join("Strand.HEIC").exists());
    }

    #[test]
    fn the_caption_survives_rename_move_and_copy() {
        use crate::sidecar::{apply, fields_of, Change};
        let dir = setup(&["a.jpg"]);
        apply(dir.path(), "a.jpg", &Change::Caption { caption: "Am Hafen".into() }).unwrap();
        rename(dir.path(), "a.jpg", "b.jpg").unwrap();
        assert_eq!(fields_of(dir.path(), "b.jpg").caption.as_deref(), Some("Am Hafen"));
        let target = dir.path().join("Ziel");
        fs::create_dir(&target).unwrap();
        move_into(&dir.path().join("b.jpg"), &target).unwrap();
        assert_eq!(fields_of(&target, "b.jpg").caption.as_deref(), Some("Am Hafen"));
        copy_into(&target.join("b.jpg"), dir.path()).unwrap();
        assert_eq!(fields_of(dir.path(), "b.jpg").caption.as_deref(), Some("Am Hafen"));
    }
}
