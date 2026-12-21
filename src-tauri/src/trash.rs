//! Moving a photo to the Trash (#36), only on an explicit command and only
//! to the Trash, never deleting for good. Its sidecar goes with it. Every
//! move is remembered for this session, so ⌘Z can put it back.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::folder::{self, Entry};

/// How many moves ⌘Z can take back, newest first.
const UNDO_STEPS: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrashError {
    /// The photo is no longer there.
    NotFound,
    /// The folder or disk may not be changed.
    ReadOnly,
    /// The disk has no Trash (many network shares); we never delete for good.
    NoTrash,
    NothingToUndo,
    /// Something else has the photo's name now; we never overwrite.
    Occupied,
    /// The Trash was emptied or the photo taken out of it.
    GoneFromTrash,
    Other,
}

/// One command's moves: the photo first, then its sidecars.
#[derive(Debug, Clone)]
struct Step {
    moves: Vec<(PathBuf, PathBuf)>,
}

#[derive(Default)]
pub struct TrashState {
    undo: Mutex<Vec<Step>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    folder: String,
    entry: Entry,
}

/// The sidecars that belong to `name` alone: `name.xmp` always, `stem.xmp`
/// only if no other photo or video shares the stem (IMG_1.jpg and
/// IMG_1.dng share IMG_1.xmp, which must then stay). Case is ignored, as
/// on the Mac's disks.
fn own_sidecars(names: &[String], name: &str) -> Vec<String> {
    let lower = name.to_lowercase();
    let stem = lower.rsplit_once('.').map(|(stem, _)| stem.to_owned());
    let stem_of = |n: &str| n.to_lowercase().rsplit_once('.').map(|(s, _)| s.to_owned());
    let shared = names
        .iter()
        .any(|n| n.to_lowercase() != lower && folder::kind_of(n).is_some() && stem_of(n) == stem);
    names
        .iter()
        .filter(|n| {
            let l = n.to_lowercase();
            l == format!("{lower}.xmp") || (!shared && stem.as_ref().is_some_and(|s| l == format!("{s}.xmp")))
        })
        .cloned()
        .collect()
}

/// Moves the photo and its sidecars with `mover`, which returns where a
/// file ended up. A sidecar that cannot move stays; the photo decides.
fn trash_with(
    dir: &Path,
    name: &str,
    mover: impl Fn(&Path) -> Result<PathBuf, TrashError>,
) -> Result<Step, TrashError> {
    let photo = dir.join(name);
    if !photo.is_file() {
        return Err(TrashError::NotFound);
    }
    if !folder::is_writable(dir) {
        return Err(TrashError::ReadOnly);
    }
    let names: Vec<String> =
        fs::read_dir(dir).map_err(|_| TrashError::Other)?.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
    let mut moves = vec![(photo.clone(), mover(&photo)?)];
    for sidecar in own_sidecars(&names, name) {
        let path = dir.join(sidecar);
        if let Ok(to) = mover(&path) {
            moves.push((path, to));
        }
    }
    Ok(Step { moves })
}

/// Puts a step back. Checks everything first, so it either all comes back
/// or nothing moves: never overwrites, never half a photo with no sidecar.
fn restore(step: &Step) -> Result<(), TrashError> {
    let (_, photo_in_trash) = step.moves.first().ok_or(TrashError::NothingToUndo)?;
    if !photo_in_trash.exists() {
        return Err(TrashError::GoneFromTrash);
    }
    if step.moves.iter().any(|(original, _)| original.exists()) {
        return Err(TrashError::Occupied);
    }
    for (original, trashed) in &step.moves {
        // A sidecar taken out of the Trash meanwhile is simply missing.
        if trashed.exists() {
            fs::rename(trashed, original).map_err(|_| TrashError::Other)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<PathBuf, TrashError> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    // Cocoa error codes (NSCocoaErrorDomain).
    const NO_SUCH_FILE: isize = 4;
    const WRITE_NO_PERMISSION: isize = 513;
    const WRITE_VOLUME_READ_ONLY: isize = 642;
    const FEATURE_UNSUPPORTED: isize = 3328;

    let text = path.to_str().ok_or(TrashError::Other)?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let mut resulting = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut resulting))
        .map_err(|error| match error.code() {
            NO_SUCH_FILE => TrashError::NotFound,
            WRITE_NO_PERMISSION | WRITE_VOLUME_READ_ONLY => TrashError::ReadOnly,
            FEATURE_UNSUPPORTED => TrashError::NoTrash,
            _ => TrashError::Other,
        })?;
    let trashed = resulting.and_then(|u| u.path()).ok_or(TrashError::Other)?;
    Ok(PathBuf::from(trashed.to_string()))
}

#[cfg(not(target_os = "macos"))]
fn move_to_trash(_: &Path) -> Result<PathBuf, TrashError> {
    // Windows and Linux follow with their backend (#33).
    Err(TrashError::NoTrash)
}

/// Moves one photo of `folder` to the Trash.
#[tauri::command]
pub async fn trash_photo(app: AppHandle, folder: String, name: String) -> Result<(), TrashError> {
    crate::blocking(move || {
        let step = trash_with(Path::new(&folder), &name, move_to_trash)?;
        let state = app.state::<TrashState>();
        let mut undo = state.undo.lock().expect("undo lock");
        undo.push(step);
        let excess = undo.len().saturating_sub(UNDO_STEPS);
        undo.drain(..excess);
        Ok(())
    })
    .await
}

/// Takes the newest move back.
#[tauri::command]
pub async fn undo_trash(app: AppHandle) -> Result<Restored, TrashError> {
    crate::blocking(move || {
        let state = app.state::<TrashState>();
        let step = state.undo.lock().expect("undo lock").pop().ok_or(TrashError::NothingToUndo)?;
        match restore(&step) {
            Ok(()) => {
                let photo = &step.moves[0].0;
                let entry = folder::entry_at(photo).ok_or(TrashError::Other)?;
                let folder = photo.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                Ok(Restored { folder, entry })
            }
            // The name may be free again later: keep the step.
            Err(TrashError::Occupied) => {
                state.undo.lock().expect("undo lock").push(step);
                Err(TrashError::Occupied)
            }
            Err(error) => Err(error),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn takes_the_sidecars_that_belong_to_the_photo() {
        let all = names(&["IMG_1.jpg", "IMG_1.jpg.xmp", "IMG_1.xmp", "IMG_2.jpg", "IMG_2.xmp"]);
        assert_eq!(own_sidecars(&all, "IMG_1.jpg"), ["IMG_1.jpg.xmp", "IMG_1.xmp"]);
        assert_eq!(own_sidecars(&all, "IMG_2.jpg"), ["IMG_2.xmp"]);
        assert!(own_sidecars(&names(&["a.jpg"]), "a.jpg").is_empty());
    }

    #[test]
    fn leaves_a_sidecar_another_photo_shares() {
        let all = names(&["IMG_1.JPG", "IMG_1.dng", "IMG_1.xmp", "IMG_1.JPG.XMP"]);
        assert_eq!(own_sidecars(&all, "IMG_1.JPG"), ["IMG_1.JPG.XMP"]);
        // A non-photo with the same stem does not share it.
        let with_text = names(&["IMG_1.jpg", "IMG_1.txt", "IMG_1.xmp"]);
        assert_eq!(own_sidecars(&with_text, "IMG_1.jpg"), ["IMG_1.xmp"]);
    }

    /// Moves into a "trash" folder next to the photos instead of the real one.
    fn fake_trash(trash: &Path) -> impl Fn(&Path) -> Result<PathBuf, TrashError> + '_ {
        move |path| {
            let to = trash.join(path.file_name().unwrap());
            fs::rename(path, &to).map_err(|_| TrashError::Other)?;
            Ok(to)
        }
    }

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let photos = root.path().join("photos");
        let trash = root.path().join("trash");
        fs::create_dir_all(&photos).unwrap();
        fs::create_dir_all(&trash).unwrap();
        for name in ["a.jpg", "a.jpg.xmp", "b.jpg"] {
            fs::write(photos.join(name), name).unwrap();
        }
        (root, photos, trash)
    }

    #[test]
    fn moves_photo_and_sidecar_and_puts_them_back() {
        let (_root, photos, trash) = setup();
        let step = trash_with(&photos, "a.jpg", fake_trash(&trash)).unwrap();
        assert_eq!(step.moves.len(), 2);
        assert!(!photos.join("a.jpg").exists() && !photos.join("a.jpg.xmp").exists());
        assert!(photos.join("b.jpg").exists());
        restore(&step).unwrap();
        assert_eq!(fs::read(photos.join("a.jpg")).unwrap(), b"a.jpg");
        assert!(photos.join("a.jpg.xmp").exists());
    }

    #[test]
    fn never_overwrites_when_putting_back() {
        let (_root, photos, trash) = setup();
        let step = trash_with(&photos, "a.jpg", fake_trash(&trash)).unwrap();
        fs::write(photos.join("a.jpg"), b"new").unwrap();
        assert_eq!(restore(&step), Err(TrashError::Occupied));
        assert_eq!(fs::read(photos.join("a.jpg")).unwrap(), b"new");
        assert!(trash.join("a.jpg").exists(), "the trashed photo stays in the Trash");
    }

    #[test]
    fn says_so_when_the_trash_was_emptied() {
        let (_root, photos, trash) = setup();
        let step = trash_with(&photos, "a.jpg", fake_trash(&trash)).unwrap();
        fs::remove_file(trash.join("a.jpg")).unwrap();
        assert_eq!(restore(&step), Err(TrashError::GoneFromTrash));
        assert!(!photos.join("a.jpg.xmp").exists(), "nothing comes back half");
    }

    #[test]
    fn refuses_missing_photos() {
        let (_root, photos, trash) = setup();
        assert_eq!(trash_with(&photos, "gone.jpg", fake_trash(&trash)).unwrap_err(), TrashError::NotFound);
        assert_eq!(restore(&Step { moves: vec![] }), Err(TrashError::NothingToUndo));
    }

    /// Uses the real Trash: cargo test real_trash -- --ignored
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn real_trash_round_trip() {
        let dir = tempfile::tempdir_in(std::env::var("HOME").unwrap()).unwrap();
        fs::write(dir.path().join("lichtkasten-test.jpg"), b"x").unwrap();
        let step = trash_with(dir.path(), "lichtkasten-test.jpg", move_to_trash).unwrap();
        assert!(step.moves[0].1.to_string_lossy().contains(".Trash"));
        restore(&step).unwrap();
        assert!(dir.path().join("lichtkasten-test.jpg").exists());
    }
}
