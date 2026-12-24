//! Sidecar files next to the photos: `photo.jpg.xmp` with stars (#12),
//! tags (#16), albums (#19) and edits (#20), written by Lichtkasten; stars
//! and tags are read by Lightroom, darktable and digiKam too.
//! `photo.xmp` (Lightroom, Capture One) is read when there is no own one,
//! but never written; the photo itself is never opened.
//!
//! Writing is atomic (a temporary file in the same folder, then a rename),
//! and a file is only touched if its bytes change. A sidecar comes into
//! being with the first star, tag, album or edit, never for a photo
//! without any.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::xmp::{self, Album, Fields, Prop, Value};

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

/// What the sidecar of a photo says: its own, or else the foreign one.
pub fn fields_of(dir: &Path, name: &str) -> Fields {
    let own = own_path(dir, name);
    let path = if own.is_file() { Some(own) } else { foreign_path(dir, name).filter(|p| p.is_file()) };
    path.and_then(|p| fs::read(p).ok()).map(|bytes| xmp::read(&bytes)).unwrap_or_default()
}

/// The stars of a photo, 0 to 5. "Rejected" (-1) and no rating count as 0.
#[cfg(test)]
pub fn rating_of(dir: &Path, name: &str) -> u8 {
    stars(&fields_of(dir, name))
}

pub fn stars(fields: &Fields) -> u8 {
    fields.rating.map_or(0, |r| r.max(0) as u8)
}

/// One change to the sidecars of some photos. Additions and removals work
/// on each photo's own list, so several photos keep their other tags.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    Rating { stars: u8 },
    AddTag { tag: String },
    RemoveTag { tag: String },
    SetTags { tags: Vec<String> },
    AddAlbum { album: Album },
    RemoveAlbum { id: String },
    RenameAlbum { album: Album },
    SetAlbums { albums: Vec<Album> },
    /// The edit recipe as JSON; None goes back to the original.
    Edit { recipe: Option<String> },
    /// The caption (#80), one line; empty takes it away.
    Caption { caption: String },
    /// Names the face in this area (#28), MWG's centre and size from 0 to
    /// 1; None takes the name away. `size`: the photo's pixels, for a
    /// sidecar that has no regions yet. `recognised` (#54): named by face
    /// recognition, which only adds a region where none is and never
    /// changes one; a name you give clears the mark.
    Face {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        name: Option<String>,
        size: Option<(u32, u32)>,
        #[serde(default)]
        recognised: bool,
    },
}

/// How much two areas overlap: the shared part of the smaller one, 0 to 1.
pub fn overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> f64 {
    let (ax0, ay0, ax1, ay1) = (a.0 - a.2 / 2.0, a.1 - a.3 / 2.0, a.0 + a.2 / 2.0, a.1 + a.3 / 2.0);
    let (bx0, by0, bx1, by1) = (b.0 - b.2 / 2.0, b.1 - b.3 / 2.0, b.0 + b.2 / 2.0, b.1 + b.3 / 2.0);
    let w = (ax1.min(bx1) - ax0.max(bx0)).max(0.0);
    let h = (ay1.min(by1) - ay0.max(by0)).max(0.0);
    let smaller = (a.2 * a.3).min(b.2 * b.3);
    if smaller <= 0.0 { 0.0 } else { (w * h / smaller).min(1.0) }
}

/// Two areas show the same face when they overlap this much.
pub const SAME_FACE: f64 = 0.4;

impl Change {
    fn prop(&self) -> Prop {
        match self {
            Change::Rating { .. } => Prop::Rating,
            Change::AddTag { .. } | Change::RemoveTag { .. } | Change::SetTags { .. } => Prop::Tags,
            Change::AddAlbum { .. }
            | Change::RemoveAlbum { .. }
            | Change::RenameAlbum { .. }
            | Change::SetAlbums { .. } => Prop::Albums,
            Change::Edit { .. } => Prop::Edit,
            Change::Face { .. } => Prop::Regions,
            Change::Caption { .. } => Prop::Caption,
        }
    }

    /// The property's new value, given what the sidecar says now.
    fn value(&self, now: &Fields) -> Value {
        let mut tags = now.tags.clone();
        let mut albums = now.albums.clone();
        match self {
            Change::Rating { stars } => {
                let stars = (*stars).min(5);
                return Value::Simple((stars > 0).then(|| stars.to_string()));
            }
            Change::Edit { recipe } => return Value::Simple(recipe.clone().filter(|r| !r.is_empty())),
            Change::Caption { caption } => return Value::Simple(Some(one_line(caption)).filter(|c| !c.is_empty())),
            Change::Face { x, y, w, h, name, size, recognised } => {
                let area = (*x, *y, *w, *h);
                let mut regions = now.regions.clone();
                let same = regions
                    .iter()
                    .position(|r| r.kind == "Face" && overlap((r.x, r.y, r.w, r.h), area) >= SAME_FACE);
                let name = name.as_deref().map(str::trim).filter(|n| !n.is_empty());
                match (same, name) {
                    (Some(_), _) if *recognised => {}
                    (Some(i), Some(name)) => {
                        regions[i].name = name.to_owned();
                        regions[i].recognised = false;
                    }
                    (Some(i), None) => {
                        regions.remove(i);
                    }
                    (None, Some(name)) => regions.push(xmp::Region {
                        name: name.to_owned(),
                        kind: "Face".to_owned(),
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                        recognised: *recognised,
                    }),
                    (None, None) => {}
                }
                return Value::Regions(regions, now.region_size.or(*size));
            }
            Change::AddTag { tag } => {
                let tag = tag.trim();
                if !tag.is_empty() && !tags.iter().any(|t| same_tag(t, tag)) {
                    tags.push(tag.to_owned());
                }
            }
            Change::RemoveTag { tag } => tags.retain(|t| !same_tag(t, tag.trim())),
            Change::SetTags { tags: new } => tags = new.clone(),
            Change::AddAlbum { album } => {
                if !albums.iter().any(|a| a.id == album.id) {
                    albums.push(album.clone());
                }
            }
            Change::RemoveAlbum { id } => albums.retain(|a| &a.id != id),
            Change::RenameAlbum { album } => {
                for a in albums.iter_mut().filter(|a| a.id == album.id) {
                    a.name = album.name.clone();
                }
            }
            Change::SetAlbums { albums: new } => albums = new.clone(),
        }
        match self.prop() {
            Prop::Tags => Value::Bag(tags),
            _ => Value::Bag(xmp::album_items(&albums)),
        }
    }
}

/// A caption as one line: line breaks and runs of spaces become one space.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tags are the same when they differ only in case ("Meer", "meer", "ÜBER", "über").
fn same_tag(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The value a sidecar has now for `prop`, in the form `Change::value` gives.
fn current(prop: Prop, now: &Fields) -> Value {
    match prop {
        Prop::Rating => Value::Simple(now.rating.filter(|r| *r != 0).map(|r| r.to_string())),
        Prop::Edit => Value::Simple(now.edit.clone()),
        Prop::Caption => Value::Simple(now.caption.clone()),
        Prop::Tags => Value::Bag(now.tags.clone()),
        Prop::Albums => Value::Bag(xmp::album_items(&now.albums)),
        Prop::Regions => Value::Regions(now.regions.clone(), now.region_size),
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Simple(v) => v.is_none(),
        Value::Bag(items) => items.is_empty(),
        Value::Regions(regions, _) => regions.is_empty(),
    }
}

/// Applies `change` to a photo's sidecar. Returns whether a file changed.
pub fn apply(dir: &Path, name: &str, change: &Change) -> Result<bool, SidecarError> {
    if !dir.join(name).is_file() {
        return Err(SidecarError::NotFound);
    }
    let own = own_path(dir, name);
    let mine = match fs::read(&own) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(error_of(&e)),
    };
    let has_own = mine.is_some();
    let base = match mine {
        Some(bytes) => Some(bytes),
        // No own sidecar: start from the foreign one, so its tags come
        // along. The foreign file itself stays as it is.
        None => foreign_path(dir, name).and_then(|p| fs::read(p).ok()),
    };
    let now = base.as_deref().map(xmp::read).unwrap_or_default();
    let prop = change.prop();
    let value = change.value(&now);
    if !has_own && value == current(prop, &now) {
        // Copying a foreign sidecar (or making a new one) only to say what
        // is already true changes nothing.
        return Ok(false);
    }
    if base.is_none() && is_empty(&value) {
        return Ok(false);
    }
    let start = base.unwrap_or_else(xmp::empty_sidecar);
    let next = xmp::with(&start, prop, &value).map_err(|_| SidecarError::Unreadable)?;
    if has_own && next == start {
        return Ok(false);
    }
    write_atomically(&own, &next).map_err(|e| error_of(&e))?;
    Ok(true)
}

/// Gives a photo `stars` (0 removes them). Returns whether a file changed.
#[cfg(test)]
pub fn set_rating(dir: &Path, name: &str, stars: u8) -> Result<bool, SidecarError> {
    apply(dir, name, &Change::Rating { stars })
}

pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Hidden, so the folder watcher (#11) and the Finder pass it by.
    let temp = dir.join(format!(".{name}.lk-{}.tmp", std::process::id()));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

pub(crate) fn error_of(error: &io::Error) -> SidecarError {
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => SidecarError::ReadOnly,
        io::ErrorKind::NotFound => SidecarError::NotFound,
        _ => SidecarError::Other,
    }
}

/// What happened to one photo of a sidecar change.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RatingResult {
    pub name: String,
    pub error: Option<SidecarError>,
}

/// Applies one change to the sidecars of the photos. Every photo is tried;
/// the result says which failed and why.
#[tauri::command]
pub async fn update_sidecars(app: tauri::AppHandle, folder: String, names: Vec<String>, change: Change) -> Vec<RatingResult> {
    crate::blocking(move || {
        let dir = Path::new(&folder);
        let results = names
            .into_iter()
            .map(|name| {
                let error = apply(dir, &name, &change).err();
                RatingResult { name, error }
            })
            .collect::<Vec<_>>();
        crate::index::sidecars_changed(&app, dir, results.iter().filter(|r| r.error.is_none()).map(|r| r.name.as_str()));
        results
    })
    .await
}

/// What the sidecars say now, for photos whose failed change was discarded
/// or whose step is undone.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarFields {
    pub name: String,
    pub rating: u8,
    pub tags: Vec<String>,
    pub albums: Vec<Album>,
    pub edit: Option<String>,
    pub caption: Option<String>,
}

impl SidecarFields {
    pub fn of(name: String, fields: Fields) -> Self {
        SidecarFields {
            rating: stars(&fields),
            tags: fields.tags,
            albums: fields.albums,
            edit: fields.edit,
            caption: fields.caption,
            name,
        }
    }
}

#[tauri::command]
pub async fn sidecar_fields(folder: String, names: Vec<String>) -> Vec<SidecarFields> {
    crate::blocking(move || {
        let dir = Path::new(&folder);
        names.into_iter().map(|name| SidecarFields::of(name.clone(), fields_of(dir, &name))).collect()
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

    #[test]
    fn adds_and_removes_tags_without_case_twice() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.jpg"), b"photo").unwrap();
        let add = |tag: &str| apply(dir.path(), "a.jpg", &Change::AddTag { tag: tag.into() });
        assert_eq!(add("Über"), Ok(true));
        assert_eq!(add(" über "), Ok(false), "the same tag in another case");
        assert_eq!(add("Meer & Strand"), Ok(true));
        assert_eq!(fields_of(dir.path(), "a.jpg").tags, ["Über", "Meer & Strand"]);
        assert_eq!(apply(dir.path(), "a.jpg", &Change::RemoveTag { tag: "ÜBER".into() }), Ok(true));
        assert_eq!(fields_of(dir.path(), "a.jpg").tags, ["Meer & Strand"]);
    }

    #[test]
    fn keeps_albums_and_the_recipe_beside_the_stars() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.jpg"), b"photo").unwrap();
        let summer = Album { id: "1b2c".into(), name: "Sommer 2024".into() };
        set_rating(dir.path(), "a.jpg", 4).unwrap();
        apply(dir.path(), "a.jpg", &Change::AddAlbum { album: summer.clone() }).unwrap();
        apply(dir.path(), "a.jpg", &Change::Edit { recipe: Some(r#"{"v":1,"rotate":90}"#.into()) }).unwrap();
        let renamed = Album { id: "1b2c".into(), name: "Sommer in Italien".into() };
        apply(dir.path(), "a.jpg", &Change::RenameAlbum { album: renamed.clone() }).unwrap();
        let fields = fields_of(dir.path(), "a.jpg");
        assert_eq!(fields.rating, Some(4));
        assert_eq!(fields.albums, [renamed]);
        assert_eq!(fields.edit.as_deref(), Some(r#"{"v":1,"rotate":90}"#));
        apply(dir.path(), "a.jpg", &Change::RemoveAlbum { id: summer.id }).unwrap();
        apply(dir.path(), "a.jpg", &Change::Edit { recipe: None }).unwrap();
        let fields = fields_of(dir.path(), "a.jpg");
        assert!(fields.albums.is_empty() && fields.edit.is_none());
        assert_eq!(fields.rating, Some(4));
    }

    #[test]
    fn sets_changes_and_removes_a_caption() {
        let dir = folder_with(&["a.jpg"]);
        let caption = |text: &str| apply(dir.path(), "a.jpg", &Change::Caption { caption: text.into() });
        assert_eq!(caption("  "), Ok(false));
        assert_eq!(names(dir.path()), ["a.jpg"], "no sidecar for no caption");
        assert_eq!(caption(" Oma &\n Opa  am Strand "), Ok(true));
        assert_eq!(fields_of(dir.path(), "a.jpg").caption.as_deref(), Some("Oma & Opa am Strand"));
        assert_eq!(caption("Oma & Opa am Strand"), Ok(false), "same text: file untouched");
        set_rating(dir.path(), "a.jpg", 3).unwrap();
        assert_eq!(caption(""), Ok(true));
        let fields = fields_of(dir.path(), "a.jpg");
        assert_eq!((fields.caption, fields.rating), (None, Some(3)));
        assert_eq!(fs::read(dir.path().join("a.jpg")).unwrap(), b"photo bytes", "photo untouched");
        let change: Change = serde_json::from_str(r#"{"kind":"caption","caption":"Hafen"}"#).unwrap();
        assert_eq!(change, Change::Caption { caption: "Hafen".into() });
    }

    #[test]
    fn reads_changes_as_the_frontend_sends_them() {
        let change: Change = serde_json::from_str(r#"{"kind":"addAlbum","album":{"id":"x","name":"Y"}}"#).unwrap();
        assert_eq!(change, Change::AddAlbum { album: Album { id: "x".into(), name: "Y".into() } });
        let change: Change = serde_json::from_str(r#"{"kind":"rating","stars":3}"#).unwrap();
        assert_eq!(change, Change::Rating { stars: 3 });
    }

    #[test]
    fn names_a_face_renames_it_and_takes_the_name_away() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"photo").unwrap();
        let name = |n: Option<&str>, x: f64| Change::Face {
            x,
            y: 0.3,
            w: 0.1,
            h: 0.1,
            name: n.map(str::to_owned),
            size: Some((400, 300)),
            recognised: false,
        };
        assert!(apply(dir.path(), "a.jpg", &name(Some("Anna"), 0.5)).unwrap());
        assert!(apply(dir.path(), "a.jpg", &name(Some("Ben"), 0.2)).unwrap());
        assert_eq!(fields_of(dir.path(), "a.jpg").people(), ["Anna", "Ben"]);
        // Nearly the same area: the same face, a new name.
        assert!(apply(dir.path(), "a.jpg", &name(Some("Anne"), 0.51)).unwrap());
        assert_eq!(fields_of(dir.path(), "a.jpg").people(), ["Anne", "Ben"]);
        assert_eq!(fields_of(dir.path(), "a.jpg").region_size, Some((400, 300)));
        assert!(apply(dir.path(), "a.jpg", &name(None, 0.2)).unwrap());
        assert_eq!(fields_of(dir.path(), "a.jpg").people(), ["Anne"]);
        assert!(!apply(dir.path(), "a.jpg", &name(None, 0.8)).unwrap(), "no face there: nothing to change");
    }

    #[test]
    fn a_recognised_name_never_replaces_one_and_yours_clears_the_mark() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"photo").unwrap();
        let face = |n: &str, x: f64, recognised: bool| Change::Face {
            x,
            y: 0.3,
            w: 0.1,
            h: 0.1,
            name: Some(n.to_owned()),
            size: Some((400, 300)),
            recognised,
        };
        assert!(apply(dir.path(), "a.jpg", &face("Anna", 0.5, false)).unwrap());
        assert!(!apply(dir.path(), "a.jpg", &face("Ben", 0.5, true)).unwrap(), "Anna stays");
        assert!(apply(dir.path(), "a.jpg", &face("Ben", 0.2, true)).unwrap());
        let regions = fields_of(dir.path(), "a.jpg").regions;
        assert_eq!(regions.iter().map(|r| (r.name.as_str(), r.recognised)).collect::<Vec<_>>(), [("Anna", false), ("Ben", true)]);
        assert!(apply(dir.path(), "a.jpg", &face("Ben", 0.2, false)).unwrap(), "confirmed by you");
        assert!(!fields_of(dir.path(), "a.jpg").regions[1].recognised);
    }

    #[test]
    fn areas_overlap() {
        assert!((overlap((0.5, 0.5, 0.2, 0.2), (0.5, 0.5, 0.2, 0.2)) - 1.0).abs() < 1e-9);
        assert_eq!(overlap((0.2, 0.5, 0.1, 0.1), (0.8, 0.5, 0.1, 0.1)), 0.0);
        assert!((overlap((0.5, 0.5, 0.2, 0.2), (0.55, 0.5, 0.2, 0.2)) - 0.75).abs() < 1e-9);
    }
}
