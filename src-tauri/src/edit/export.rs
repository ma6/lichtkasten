//! New image files (#24, #25): "Save as Copy" next to the original and
//! "Export" into a chosen folder. Both render through the edit path, so the
//! file looks as the photo does in Lichtkasten, and both only ever create
//! files: a name that is taken gets a number, nothing is overwritten.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

use super::{recipe_of, Recipe};

/// Why a new file could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportError {
    /// The photo is gone.
    NotFound,
    /// The folder may not be written to.
    ReadOnly,
    /// The photo cannot be decoded or the format not written.
    Unreadable,
    /// A file of the chosen name is there already; it is never replaced.
    Exists,
    Other,
}

impl From<io::Error> for ExportError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => ExportError::ReadOnly,
            io::ErrorKind::NotFound => ExportError::NotFound,
            io::ErrorKind::AlreadyExists => ExportError::Exists,
            _ => ExportError::Other,
        }
    }
}

/// The formats Export offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Jpeg,
    Heic,
    Png,
}

impl Format {
    fn uti(self) -> &'static str {
        match self {
            Format::Jpeg => "public.jpeg",
            Format::Heic => "public.heic",
            Format::Png => "public.png",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Heic => "heic",
            Format::Png => "png",
        }
    }
}

/// What the export dialog chose.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    /// Long edge in pixels; None keeps the photo's size.
    pub long_edge: Option<u32>,
    pub format: Format,
    /// 0 to 1, for JPEG and HEIC.
    pub quality: f64,
    pub strip_location: bool,
    pub target: String,
}

/// `stem (suffix).ext`, then `stem (suffix 2).ext` …: the names "Save as
/// Copy" tries in turn.
pub(crate) fn copy_names<'a>(stem: &'a str, suffix: &'a str, ext: &'a str) -> impl Iterator<Item = String> + 'a {
    (1..).map(move |n| if n == 1 { format!("{stem} ({suffix}).{ext}") } else { format!("{stem} ({suffix} {n}).{ext}") })
}

/// `stem.ext`, then `stem 2.ext` …, as the Finder numbers copies.
fn export_names<'a>(stem: &'a str, ext: &'a str) -> impl Iterator<Item = String> + 'a {
    (1..).map(move |n| if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") })
}

/// Writes `bytes` under the first of `names` that is free in `dir`. Never
/// replaces a file, also not one that appears meanwhile.
fn write_new(dir: &Path, names: impl Iterator<Item = String>, bytes: &[u8]) -> io::Result<PathBuf> {
    for name in names.take(10_000) {
        let path = dir.join(&name);
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        return Ok(path);
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "no free name"))
}

/// Writes `bytes` as the new file `target`; `Exists` if it is taken.
pub(crate) fn write_new_file(target: &Path, bytes: &[u8]) -> Result<PathBuf, ExportError> {
    let dir = target.parent().ok_or(ExportError::Other)?;
    let name = target.file_name().and_then(|n| n.to_str()).ok_or(ExportError::Other)?.to_owned();
    Ok(write_new(dir, std::iter::once(name), bytes)?)
}

fn stem_and_extension(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    Some((stem.to_owned(), ext.to_owned()))
}

/// The bytes of a new file of `path` as it shows in Lichtkasten.
fn encoded(path: &Path, recipe: &Recipe, long_edge: Option<u32>, uti: &str, quality: f64, strip: bool) -> Result<Vec<u8>, ExportError> {
    if !path.is_file() {
        return Err(ExportError::NotFound);
    }
    #[cfg(target_os = "macos")]
    {
        crate::thumbs::macos::pooled(|| {
            let image = super::macos::rendered(path, recipe, long_edge).map_err(|_| ExportError::Unreadable)?;
            super::macos::encode(path, &image, uti, quality, strip).map_err(|_| ExportError::Unreadable)
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (recipe, long_edge, uti, quality, strip);
        Err(ExportError::Unreadable)
    }
}

/// The type a copy keeps: the original's if it can be written (not RAW),
/// else JPEG. With the extension it gets.
fn copy_type(path: &Path, ext: &str) -> (String, String) {
    #[cfg(target_os = "macos")]
    if let Some(uti) = super::macos::type_of(path).filter(|t| super::macos::can_write(t)) {
        let raw = path.file_name().and_then(|n| n.to_str()).and_then(crate::folder::kind_of) == Some(crate::folder::Kind::Raw);
        if !raw {
            return (uti, ext.to_owned());
        }
    }
    let _ = (path, ext);
    ("public.jpeg".to_owned(), "jpg".to_owned())
}

/// The name "Save as Copy" proposes: the first free `stem (suffix).ext`
/// next to the original, with the extension of the type the copy gets.
pub fn proposed_copy(path: &Path, suffix: &str) -> Result<PathBuf, ExportError> {
    let (stem, ext) = stem_and_extension(path).ok_or(ExportError::NotFound)?;
    let dir = path.parent().ok_or(ExportError::NotFound)?;
    let (_, ext) = copy_type(path, &ext);
    copy_names(&stem, suffix, &ext).take(10_000).map(|name| dir.join(name)).find(|p| !p.exists()).ok_or(ExportError::Other)
}

/// Saves the photo with its edit as the new file `target`. Never replaces a
/// file: if `target` is taken (also the original), the result is `Exists`.
pub fn save_copy_to(path: &Path, target: &Path) -> Result<PathBuf, ExportError> {
    let (_, ext) = stem_and_extension(path).ok_or(ExportError::NotFound)?;
    let dir = target.parent().ok_or(ExportError::Other)?;
    let name = target.file_name().and_then(|n| n.to_str()).ok_or(ExportError::Other)?.to_owned();
    if target.exists() {
        return Err(ExportError::Exists);
    }
    let recipe = recipe_of(path).unwrap_or_default();
    let (uti, _) = copy_type(path, &ext);
    let quality = if uti == "public.jpeg" { 0.92 } else { 0.9 };
    let bytes = encoded(path, &recipe, None, &uti, quality, false)?;
    Ok(write_new(dir, std::iter::once(name), &bytes)?)
}

/// "Save as Copy": the system's save dialog, starting next to the original
/// with a free name, then the new file. None if the dialog was cancelled.
#[tauri::command]
pub async fn save_copy(
    app: tauri::AppHandle,
    path: String,
    suffix: String,
    title: String,
) -> Result<Option<String>, ExportError> {
    use tauri_plugin_dialog::DialogExt;
    crate::blocking(move || {
        let path = PathBuf::from(path);
        if !path.is_file() {
            return Err(ExportError::NotFound);
        }
        let proposal = proposed_copy(&path, suffix.trim())?;
        let (dir, name) = (proposal.parent().unwrap_or(Path::new("/")), proposal.file_name().unwrap_or_default());
        let ext = proposal.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_owned();
        let picked = app
            .dialog()
            .file()
            .set_title(title)
            .set_directory(dir)
            .set_file_name(name.to_string_lossy())
            .add_filter(ext.to_uppercase(), &[ext.as_str()])
            .blocking_save_file();
        let Some(target) = picked.and_then(|p| p.into_path().ok()) else {
            return Ok(None);
        };
        let copy = save_copy_to(&path, &target)?;
        reindex(&app, &copy);
        Ok(Some(copy.to_string_lossy().into_owned()))
    })
    .await
}

pub(crate) fn reindex(app: &tauri::AppHandle, file: &Path) {
    use tauri::Manager;
    if let (Some(index), Some(dir)) = (app.try_state::<std::sync::Arc<crate::index::Index>>(), file.parent()) {
        index.read_first(dir.to_path_buf());
    }
}

/// The edited version of a photo for dragging out (#72): a full-size JPEG
/// in `dir` with the original's stem. None if the photo is unedited.
pub(crate) fn edited_copy_in(path: &Path, dir: &Path) -> Result<Option<PathBuf>, ExportError> {
    let Some(recipe) = recipe_of(path) else { return Ok(None) };
    let (stem, _) = stem_and_extension(path).ok_or(ExportError::NotFound)?;
    let bytes = encoded(path, &recipe, None, "public.jpeg", 0.9, false)?;
    fs::create_dir_all(dir)?;
    let file = dir.join(format!("{stem}.jpg"));
    fs::write(&file, bytes)?;
    Ok(Some(file))
}

/// The file as a PNG at full size, for apps that take a picture from the
/// clipboard but no file (#115).
pub(crate) fn png_of(path: &Path) -> Option<Vec<u8>> {
    encoded(path, &Recipe::default(), None, "public.png", 1.0, false).ok()
}

/// Exports one photo into the target folder. Returns the new file's path.
pub fn export_one(path: &Path, options: &ExportOptions) -> Result<PathBuf, ExportError> {
    let (stem, _) = stem_and_extension(path).ok_or(ExportError::NotFound)?;
    let recipe = recipe_of(path).unwrap_or_default();
    let format = options.format;
    let bytes = encoded(path, &recipe, options.long_edge, format.uti(), options.quality, options.strip_location)?;
    Ok(write_new(Path::new(&options.target), export_names(&stem, format.extension()), &bytes)?)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    pub path: String,
    pub error: ExportError,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum ExportEvent {
    Progress { done: usize, total: usize },
    Finished { written: Vec<String>, failed: Vec<Failed>, cancelled: bool },
}

static EXPORT: AtomicU64 = AtomicU64::new(0);

/// Exports the photos one after another, reporting progress; stops after
/// the photo in work when `cancel_export` is called.
#[tauri::command]
pub async fn export_photos(app: tauri::AppHandle, paths: Vec<String>, options: ExportOptions, on_event: Channel<ExportEvent>) {
    let mine = EXPORT.fetch_add(1, Ordering::SeqCst) + 1;
    crate::blocking(move || {
        let total = paths.len();
        let mut written = Vec::new();
        let mut failed = Vec::new();
        let mut cancelled = false;
        for (i, path) in paths.into_iter().enumerate() {
            if EXPORT.load(Ordering::SeqCst) != mine {
                cancelled = true;
                break;
            }
            match export_one(Path::new(&path), &options) {
                Ok(file) => written.push(file.to_string_lossy().into_owned()),
                Err(error) => {
                    let stop = error == ExportError::ReadOnly;
                    failed.push(Failed { path, error });
                    if stop {
                        // The target folder refuses every photo alike.
                        break;
                    }
                }
            }
            let _ = on_event.send(ExportEvent::Progress { done: i + 1, total });
        }
        if let Some(first) = written.first() {
            reindex(&app, Path::new(first));
        }
        let _ = on_event.send(ExportEvent::Finished { written, failed, cancelled });
    })
    .await
}

#[tauri::command]
pub fn cancel_export() {
    EXPORT.fetch_add(1, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_names_like_the_finder() {
        let copies: Vec<_> = copy_names("Strand", "bearbeitet", "jpg").take(2).collect();
        assert_eq!(copies, ["Strand (bearbeitet).jpg", "Strand (bearbeitet 2).jpg"]);
        let exports: Vec<_> = export_names("Strand", "heic").take(2).collect();
        assert_eq!(exports, ["Strand.heic", "Strand 2.heic"]);
    }

    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.jpg"), b"mine").unwrap();
        let path = write_new(dir.path(), export_names("a", "jpg"), b"new").unwrap();
        assert_eq!(path, dir.path().join("a 2.jpg"));
        assert_eq!(fs::read(dir.path().join("a.jpg")).unwrap(), b"mine");
        assert_eq!(fs::read(path).unwrap(), b"new");
    }

    #[cfg(target_os = "macos")]
    fn photo(dir: &Path) -> PathBuf {
        let bmp = dir.join("src.bmp");
        let (w, h) = (40u32, 20u32);
        let pixels = w * 3 * h;
        let mut out = Vec::new();
        out.extend(b"BM");
        out.extend((54 + pixels).to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(w.to_le_bytes());
        out.extend(h.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(24u16.to_le_bytes());
        out.extend([0u8; 24]);
        out.extend(std::iter::repeat_n(100u8, pixels as usize));
        fs::write(&bmp, out).unwrap();
        let jpg = dir.join("Strand.jpg");
        let ok = std::process::Command::new("sips")
            .args(["-s", "format", "jpeg"])
            .arg(&bmp)
            .arg("--out")
            .arg(&jpg)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok);
        fs::remove_file(bmp).unwrap();
        jpg
    }

    #[cfg(target_os = "macos")]
    fn size_of(path: &Path) -> (u32, u32) {
        let out = std::process::Command::new("sips").args(["-g", "pixelWidth", "-g", "pixelHeight"]).arg(path).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let num = |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(key)).unwrap().trim().parse().unwrap();
        (num("pixelWidth:"), num("pixelHeight:"))
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn saves_an_edited_copy_next_to_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let jpg = photo(dir.path());
        let before = fs::read(&jpg).unwrap();
        let recipe = Recipe { rotate: 90, ..Recipe::default() }.clamped();
        crate::sidecar::apply(dir.path(), "Strand.jpg", &crate::sidecar::Change::Edit { recipe: Some(recipe.to_json()) })
            .unwrap();
        let proposal = proposed_copy(&jpg, "bearbeitet").unwrap();
        assert_eq!(proposal, dir.path().join("Strand (bearbeitet).jpg"));
        let copy = save_copy_to(&jpg, &proposal).unwrap();
        assert_eq!(copy, proposal);
        assert_eq!(size_of(&copy), (20, 40), "the copy is turned");
        assert_eq!(proposed_copy(&jpg, "bearbeitet").unwrap(), dir.path().join("Strand (bearbeitet 2).jpg"));
        let elsewhere = tempfile::tempdir().unwrap();
        let chosen = elsewhere.path().join("Urlaub.jpg");
        assert_eq!(save_copy_to(&jpg, &chosen).unwrap(), chosen, "any chosen place and name");
        let copied = fs::read(&copy).unwrap();
        assert_eq!(save_copy_to(&jpg, &copy), Err(ExportError::Exists), "a taken name is never replaced");
        assert_eq!(fs::read(&copy).unwrap(), copied);
        assert_eq!(save_copy_to(&jpg, &jpg), Err(ExportError::Exists), "nor the original");
        assert_eq!(fs::read(&jpg).unwrap(), before, "the original stays as it was");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn exports_in_the_chosen_size_and_format() {
        let dir = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let jpg = photo(dir.path());
        let options = ExportOptions {
            long_edge: Some(20),
            format: Format::Png,
            quality: 0.85,
            strip_location: true,
            target: target.path().to_string_lossy().into_owned(),
        };
        let file = export_one(&jpg, &options).unwrap();
        assert_eq!(file, target.path().join("Strand.png"));
        assert_eq!(size_of(&file), (20, 10));
        assert_eq!(export_one(&jpg, &options).unwrap(), target.path().join("Strand 2.png"));
        let gone = export_one(&dir.path().join("gone.jpg"), &options).unwrap_err();
        assert_eq!(gone, ExportError::NotFound);
    }
}
