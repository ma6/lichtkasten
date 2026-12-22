//! Stars in sidecar files next to the photos (#12): `photo.jpg.xmp`,
//! written by Lichtkasten, read by Lightroom, darktable and digiKam too.
//! `photo.xmp` (Lightroom, Capture One) is read when there is no own one,
//! but never written; the photo itself is never opened.
//!
//! Writing is atomic (a temporary file in the same folder, then a rename),
//! and a file is only touched if its bytes change. A sidecar comes into
//! being with the first star, never for a photo without any.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::xmp;

/// Why stars could not be saved for a photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SidecarError {
    /// The folder may not be written (locked card, read-only share).
    ReadOnly,
    /// The photo is gone (moved, deleted, card pulled).
    NotFound,
    /// The sidecar holds something that is not XMP: left alone.
    Unreadable,
    Other,
}

/// `photo.jpg.xmp`: the sidecar Lichtkasten writes.
pub fn own_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.xmp"))
}

/// `photo.xmp`: Lightroom's and Capture One's, only read.
pub fn foreign_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let (stem, _) = name.rsplit_once('.')?;
    Some(dir.join(format!("{stem}.xmp")))
}

/// The stars of a photo, 0 to 5, from its own sidecar or else the foreign
/// one. "Rejected" (-1) and no rating count as 0.
pub fn rating_of(dir: &Path, name: &str) -> u8 {
    let read = |path: PathBuf| fs::read(path).ok().and_then(|bytes| xmp::read_rating(&bytes));
    let own = own_path(dir, name);
    let rating = if own.is_file() { read(own) } else { foreign_path(dir, name).and_then(read) };
    rating.map_or(0, |r| r.max(0) as u8)
}

/// Gives a photo `stars` (0 removes them). Returns whether a file changed.
pub fn set_rating(dir: &Path, name: &str, stars: u8) -> Result<bool, SidecarError> {
    if !dir.join(name).is_file() {
        return Err(SidecarError::NotFound);
    }
    let stars = stars.min(5);
    let wanted = (stars > 0).then_some(stars);
    let own = own_path(dir, name);
    let current = match fs::read(&own) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(error_of(&e)),
    };
    let base = match current {
        Some(bytes) => Some(bytes),
        // No own sidecar: start from the foreign one, so its tags come
        // along. The foreign file itself stays as it is.
        None => foreign_path(dir, name).and_then(|p| fs::read(p).ok()),
    };
    let next = match (&base, wanted) {
        (Some(bytes), _) => xmp::with_rating(bytes, wanted).map_err(|_| SidecarError::Unreadable)?,
        (None, Some(stars)) => xmp::new_sidecar(stars),
        // No sidecar and no stars: nothing to write.
        (None, None) => return Ok(false),
    };
    if own.is_file() && fs::read(&own).is_ok_and(|bytes| bytes == next) {
        return Ok(false);
    }
    if !own.is_file() && wanted.is_none() {
        // Copying a foreign sidecar only to say "no stars" changes nothing.
        return Ok(false);
    }
    write_atomically(&own, &next).map_err(|e| error_of(&e))?;
    Ok(true)
}

fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Hidden, so the folder watcher (#11) and the Finder pass it by.
    let temp = dir.join(format!(".{name}.lk-{}.tmp", std::process::id()));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

fn error_of(error: &io::Error) -> SidecarError {
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => SidecarError::ReadOnly,
        io::ErrorKind::NotFound => SidecarError::NotFound,
        _ => SidecarError::Other,
    }
}

/// What happened to one photo of a `set_rating` call.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RatingResult {
    pub name: String,
    pub error: Option<SidecarError>,
}

/// Gives the photos `stars` (0 to 5). Every photo is tried; the result
/// says which failed and why.
#[tauri::command]
pub async fn rate_photos(folder: String, names: Vec<String>, stars: u8) -> Vec<RatingResult> {
    crate::blocking(move || {
        let dir = Path::new(&folder);
        names
            .into_iter()
            .map(|name| {
                let error = set_rating(dir, &name, stars).err();
                RatingResult { name, error }
            })
            .collect()
    })
    .await
}

/// The stars as the files say now, after a failed write was discarded.
#[tauri::command]
pub async fn ratings_of(folder: String, names: Vec<String>) -> Vec<(String, u8)> {
    crate::blocking(move || {
        let dir = Path::new(&folder);
        names.into_iter().map(|name| (rating_of(dir, &name), name)).map(|(stars, name)| (name, stars)).collect()
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(photos: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for photo in photos {
            fs::write(dir.path().join(photo), b"photo bytes").unwrap();
        }
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut list: Vec<String> =
            fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        list.sort();
        list
    }

    #[test]
    fn creates_a_sidecar_with_the_first_star_only() {
        let dir = folder_with(&["a.jpg"]);
        assert_eq!(set_rating(dir.path(), "a.jpg", 0), Ok(false));
        assert_eq!(names(dir.path()), ["a.jpg"], "no sidecar for no stars");
        assert_eq!(set_rating(dir.path(), "a.jpg", 4), Ok(true));
        assert_eq!(names(dir.path()), ["a.jpg", "a.jpg.xmp"]);
        assert_eq!(rating_of(dir.path(), "a.jpg"), 4);
        assert_eq!(fs::read(dir.path().join("a.jpg")).unwrap(), b"photo bytes", "photo untouched");
    }

    #[test]
    fn touches_the_file_only_when_something_changes() {
        let dir = folder_with(&["a.jpg"]);
        set_rating(dir.path(), "a.jpg", 3).unwrap();
        let sidecar = own_path(dir.path(), "a.jpg");
        let before = fs::metadata(&sidecar).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(set_rating(dir.path(), "a.jpg", 3), Ok(false));
        assert_eq!(fs::metadata(&sidecar).unwrap().modified().unwrap(), before);
    }

    #[test]
    fn clearing_keeps_the_rest_of_the_sidecar() {
        let dir = folder_with(&["a.jpg"]);
        let xml = String::from_utf8(xmp::new_sidecar(2)).unwrap().replace("xmp:Rating", "xmp:Label=\"Rot\" xmp:Rating");
        fs::write(own_path(dir.path(), "a.jpg"), &xml).unwrap();
        assert_eq!(set_rating(dir.path(), "a.jpg", 0), Ok(true));
        let after = fs::read_to_string(own_path(dir.path(), "a.jpg")).unwrap();
        assert!(after.contains("xmp:Label=\"Rot\""));
        assert_eq!(rating_of(dir.path(), "a.jpg"), 0);
    }

    #[test]
    fn reads_a_foreign_sidecar_and_never_writes_it() {
        let dir = folder_with(&["IMG_1.CR2"]);
        let foreign = dir.path().join("IMG_1.xmp");
        let xml = String::from_utf8(xmp::new_sidecar(5)).unwrap().replace("x:xmptk=\"Lichtkasten\"", "x:xmptk=\"Lightroom\"");
        fs::write(&foreign, &xml).unwrap();
        assert_eq!(rating_of(dir.path(), "IMG_1.CR2"), 5);
        assert_eq!(set_rating(dir.path(), "IMG_1.CR2", 2), Ok(true));
        assert_eq!(fs::read_to_string(&foreign).unwrap(), xml, "foreign sidecar unchanged");
        let own = fs::read_to_string(own_path(dir.path(), "IMG_1.CR2")).unwrap();
        assert!(own.contains("Lightroom"), "started from the foreign one");
        assert_eq!(rating_of(dir.path(), "IMG_1.CR2"), 2, "own wins");
    }

    #[test]
    fn leaves_a_sidecar_it_cannot_read_alone() {
        let dir = folder_with(&["a.jpg"]);
        fs::write(own_path(dir.path(), "a.jpg"), b"not xmp <").unwrap();
        assert_eq!(set_rating(dir.path(), "a.jpg", 3), Err(SidecarError::Unreadable));
        assert_eq!(fs::read(own_path(dir.path(), "a.jpg")).unwrap(), b"not xmp <");
    }

    #[test]
    fn says_when_the_photo_is_gone() {
        let dir = folder_with(&[]);
        assert_eq!(set_rating(dir.path(), "gone.jpg", 3), Err(SidecarError::NotFound));
    }

    #[cfg(unix)]
    #[test]
    fn says_when_the_folder_is_read_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder_with(&["a.jpg"]);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let result = set_rating(dir.path(), "a.jpg", 3);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(result, Err(SidecarError::ReadOnly));
        assert_eq!(names(dir.path()), ["a.jpg"], "no temporary file left");
    }
}
