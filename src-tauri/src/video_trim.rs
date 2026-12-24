//! "Trim" for videos (#81): a shorter copy next to the original. AVFoundation
//! copies the chosen range without encoding again (passthrough), so it is
//! quick and keeps the quality; the start snaps to the key frame before it.
//! The original is only read. The copy is written to a hidden file first
//! and then linked to its name, which fails rather than replaces: nothing
//! is ever overwritten, also not a file that appears meanwhile.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use tauri::ipc::Channel;

use crate::edit::export::copy_names;

/// Why the shorter copy could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrimError {
    /// The video is gone.
    NotFound,
    /// The folder may not be written to.
    ReadOnly,
    /// AVFoundation cannot read the video or write its type.
    Unreadable,
    /// A file of the chosen name is there already; it is never replaced.
    Exists,
    /// Stopped with "Cancel"; no file is left.
    Cancelled,
    Other,
}

impl From<io::Error> for TrimError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => TrimError::ReadOnly,
            io::ErrorKind::NotFound => TrimError::NotFound,
            io::ErrorKind::AlreadyExists => TrimError::Exists,
            _ => TrimError::Other,
        }
    }
}

fn stem_and_extension(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.')?;
    Some((stem.to_owned(), ext.to_owned()))
}

/// The container a copy of this extension is written as; the same as the
/// original's, so a .mov stays a .mov.
fn container(ext: &str) -> Option<Container> {
    match ext.to_ascii_lowercase().as_str() {
        "mov" => Some(Container::QuickTime),
        "mp4" => Some(Container::Mpeg4),
        "m4v" => Some(Container::M4v),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Container {
    QuickTime,
    Mpeg4,
    M4v,
}

/// The name proposed: the first free `stem (suffix).ext` next to the video.
pub fn proposed_trim(path: &Path, suffix: &str) -> Result<PathBuf, TrimError> {
    let (stem, ext) = stem_and_extension(path).ok_or(TrimError::NotFound)?;
    let dir = path.parent().ok_or(TrimError::NotFound)?;
    copy_names(&stem, suffix, &ext).take(10_000).map(|name| dir.join(name)).find(|p| !p.exists()).ok_or(TrimError::Other)
}

/// Gives the finished hidden file `temp` the name `target`. A hard link
/// fails if the name is taken; where links are not possible (FAT, exFAT on
/// cards) the bytes are copied into a file created new.
fn put_in_place(temp: &Path, target: &Path) -> io::Result<()> {
    match fs::hard_link(temp, target) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        Err(_) => {
            let mut to = OpenOptions::new().write(true).create_new(true).open(target)?;
            let copied = fs::File::open(temp).and_then(|mut from| io::copy(&mut from, &mut to)).and_then(|_| to.sync_all());
            if let Err(e) = copied {
                drop(to);
                let _ = fs::remove_file(target);
                return Err(e);
            }
        }
    }
    let _ = fs::remove_file(temp);
    Ok(())
}

/// A sidecar another program left for the video (`clip.mov.xmp`) goes
/// with the copy as `clip (trimmed).mov.xmp`, if that name is free.
fn copy_foreign_sidecar(path: &Path, target: &Path) {
    let (Some(from), Some(to)) = (sidecar_of(path), sidecar_of(target)) else { return };
    if !from.is_file() {
        return;
    }
    if let Ok(mut out) = OpenOptions::new().write(true).create_new(true).open(&to)
        && fs::File::open(&from).and_then(|mut f| io::copy(&mut f, &mut out)).is_err()
    {
        drop(out);
        let _ = fs::remove_file(&to);
    }
}

fn sidecar_of(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    Some(path.with_file_name(format!("{name}.xmp")))
}

/// Writes the range `start`..`end` (seconds) of the video as the new file
/// `target`. `progress` gets 0 to 1; `cancelled` is asked while it runs.
pub fn trim_to(
    path: &Path,
    target: &Path,
    start: f64,
    end: f64,
    progress: &dyn Fn(f32),
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, TrimError> {
    if !path.is_file() {
        return Err(TrimError::NotFound);
    }
    if target.exists() || target == path {
        return Err(TrimError::Exists);
    }
    if !(start.is_finite() && end.is_finite() && start >= 0.0 && end > start) {
        return Err(TrimError::Other);
    }
    let (_, ext) = stem_and_extension(target).ok_or(TrimError::Other)?;
    let kind = container(&ext).ok_or(TrimError::Unreadable)?;
    let dir = target.parent().ok_or(TrimError::Other)?;
    let name = target.file_name().and_then(|n| n.to_str()).ok_or(TrimError::Other)?;
    static TEMP: AtomicU64 = AtomicU64::new(0);
    let temp = dir.join(format!(
        ".{name}.lichtkasten-{}-{}.{ext}",
        std::process::id(),
        TEMP.fetch_add(1, Ordering::SeqCst)
    ));
    let result = export(path, &temp, kind, start, end, progress, cancelled)
        .and_then(|()| put_in_place(&temp, target).map_err(TrimError::from));
    let _ = fs::remove_file(&temp);
    result?;
    copy_foreign_sidecar(path, target);
    Ok(target.to_path_buf())
}

#[cfg(target_os = "macos")]
fn export(
    path: &Path,
    temp: &Path,
    kind: Container,
    start: f64,
    end: f64,
    progress: &dyn Fn(f32),
    cancelled: &dyn Fn() -> bool,
) -> Result<(), TrimError> {
    use std::sync::mpsc;
    use std::time::Duration;

    use block2::RcBlock;
    use objc2_av_foundation::{
        AVAssetExportPresetPassthrough, AVAssetExportSession, AVAssetExportSessionStatus, AVFileTypeAppleM4V, AVFileTypeMPEG4,
        AVFileTypeQuickTimeMovie, AVURLAsset,
    };
    use objc2_core_media::{CMTime, CMTimeRange};
    use objc2_foundation::{NSString, NSURL};

    let source = path.to_str().ok_or(TrimError::NotFound)?;
    let output = temp.to_str().ok_or(TrimError::Other)?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(source));
    // SAFETY: a file URL and no options.
    let asset = unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) };
    // SAFETY: an asset and one of AVFoundation's own preset names.
    let session = unsafe { AVAssetExportSession::exportSessionWithAsset_presetName(&asset, AVAssetExportPresetPassthrough) }
        .ok_or(TrimError::Unreadable)?;
    // SAFETY: statics AVFoundation defines; None only on very old systems.
    let file_type = unsafe {
        match kind {
            Container::QuickTime => AVFileTypeQuickTimeMovie,
            Container::Mpeg4 => AVFileTypeMPEG4,
            Container::M4v => AVFileTypeAppleM4V,
        }
    }
    .ok_or(TrimError::Unreadable)?;
    // SAFETY: plain arithmetic on finite seconds.
    let range = unsafe {
        CMTimeRange {
            start: CMTime::with_seconds(start, 600),
            duration: CMTime::with_seconds(end - start, 600),
        }
    };
    // SAFETY: plain setters on a session we own, before it starts.
    unsafe {
        session.setOutputURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(output))));
        session.setOutputFileType(Some(file_type));
        session.setTimeRange(range);
    }
    if cancelled() {
        return Err(TrimError::Cancelled);
    }
    let (tx, rx) = mpsc::sync_channel::<()>(1);
    let handler = RcBlock::new(move || {
        let _ = tx.try_send(());
    });
    // SAFETY: the block is Send (only a SyncSender inside); AVFoundation copies it.
    unsafe { session.exportAsynchronouslyWithCompletionHandler(&handler) };
    let mut asked_to_stop = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !asked_to_stop && cancelled() {
                    asked_to_stop = true;
                    // SAFETY: allowed at any time; the handler still runs.
                    unsafe { session.cancelExport() };
                }
                // SAFETY: a plain getter.
                progress(unsafe { session.progress() });
            }
        }
    }
    // SAFETY: a plain getter, after the export ended.
    let status = unsafe { session.status() };
    if status == AVAssetExportSessionStatus::Completed {
        progress(1.0);
        Ok(())
    } else if status == AVAssetExportSessionStatus::Cancelled || asked_to_stop {
        Err(TrimError::Cancelled)
    } else {
        Err(TrimError::Unreadable)
    }
}

#[cfg(not(target_os = "macos"))]
fn export(
    _path: &Path,
    _temp: &Path,
    _kind: Container,
    _start: f64,
    _end: f64,
    _progress: &dyn Fn(f32),
    _cancelled: &dyn Fn() -> bool,
) -> Result<(), TrimError> {
    Err(TrimError::Unreadable)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum TrimEvent {
    /// The save dialog closed with a name; the copy is being written.
    Started,
    Progress { fraction: f32 },
}

static TRIM: AtomicU64 = AtomicU64::new(0);

/// "Save as Copy" of the trim bar: the system's save dialog, starting next
/// to the video with a free name, then the shorter copy. None if the
/// dialog was cancelled.
#[tauri::command]
pub async fn trim_video(
    app: tauri::AppHandle,
    path: String,
    start: f64,
    end: f64,
    suffix: String,
    title: String,
    on_event: Channel<TrimEvent>,
) -> Result<Option<String>, TrimError> {
    use tauri_plugin_dialog::DialogExt;
    let mine = TRIM.fetch_add(1, Ordering::SeqCst) + 1;
    crate::blocking(move || {
        let path = PathBuf::from(path);
        if !path.is_file() {
            return Err(TrimError::NotFound);
        }
        let proposal = proposed_trim(&path, suffix.trim())?;
        let (dir, name) = (proposal.parent().unwrap_or(Path::new("/")), proposal.file_name().unwrap_or_default());
        let ext = proposal.extension().and_then(|e| e.to_str()).unwrap_or("mov").to_owned();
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
        let _ = on_event.send(TrimEvent::Started);
        let send = |fraction: f32| {
            let _ = on_event.send(TrimEvent::Progress { fraction });
        };
        let copy = trim_to(&path, &target, start, end, &send, &|| TRIM.load(Ordering::SeqCst) != mine)?;
        crate::edit::export::reindex(&app, &copy);
        Ok(Some(copy.to_string_lossy().into_owned()))
    })
    .await
}

#[tauri::command]
pub fn cancel_trim() {
    TRIM.fetch_add(1, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposes_a_free_name_with_the_same_extension() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.MOV");
        fs::write(&clip, b"video").unwrap();
        assert_eq!(proposed_trim(&clip, "gekürzt").unwrap(), dir.path().join("clip (gekürzt).MOV"));
        fs::write(dir.path().join("clip (gekürzt).MOV"), b"taken").unwrap();
        assert_eq!(proposed_trim(&clip, "gekürzt").unwrap(), dir.path().join("clip (gekürzt 2).MOV"));
    }

    #[test]
    fn writes_the_type_of_the_original() {
        assert_eq!(container("MOV"), Some(Container::QuickTime));
        assert_eq!(container("mp4"), Some(Container::Mpeg4));
        assert_eq!(container("m4v"), Some(Container::M4v));
        assert_eq!(container("avi"), None);
    }

    #[test]
    fn never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.mov");
        let taken = dir.path().join("taken.mov");
        fs::write(&clip, b"video").unwrap();
        fs::write(&taken, b"mine").unwrap();
        let none = |_: f32| {};
        assert_eq!(trim_to(&clip, &taken, 0.0, 1.0, &none, &|| false), Err(TrimError::Exists));
        assert_eq!(trim_to(&clip, &clip, 0.0, 1.0, &none, &|| false), Err(TrimError::Exists));
        assert_eq!(fs::read(&taken).unwrap(), b"mine");
        // The finished file never replaces one that appeared meanwhile.
        let temp = dir.path().join(".temp.mov");
        fs::write(&temp, b"new").unwrap();
        assert_eq!(put_in_place(&temp, &taken).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&taken).unwrap(), b"mine");
    }

    #[test]
    fn takes_a_foreign_sidecar_along() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.mov");
        let copy = dir.path().join("clip (trimmed).mov");
        fs::write(dir.path().join("clip.mov.xmp"), b"<x:xmpmeta/>").unwrap();
        copy_foreign_sidecar(&clip, &copy);
        assert_eq!(fs::read(dir.path().join("clip (trimmed).mov.xmp")).unwrap(), b"<x:xmpmeta/>");
    }

    #[test]
    fn leaves_nothing_behind_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.mov");
        fs::write(&clip, b"not a video").unwrap();
        let target = dir.path().join("clip (trimmed).mov");
        let result = trim_to(&clip, &target, 0.0, 1.0, &|_| {}, &|| false);
        assert!(result.is_err());
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["clip.mov"]);
    }

    /// A real video, written by scripts/make-test-video.swift: 4 seconds,
    /// trimmed to 1 to 3.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "compiles a Swift script; run with --ignored"]
    fn trims_a_real_video_without_touching_it() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.mov");
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/make-test-video.swift");
        let made = std::process::Command::new("swift").arg(&script).arg(&clip).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let before = fs::read(&clip).unwrap();
        let target = dir.path().join("clip (trimmed).mov");
        let seen = std::cell::Cell::new(0.0f32);
        let copy = trim_to(&clip, &target, 1.0, 3.0, &|f| seen.set(f), &|| false).unwrap();
        assert_eq!(seen.get(), 1.0);
        assert_eq!(fs::read(&clip).unwrap(), before);
        let length = duration(&copy);
        assert!((1.9..=2.6).contains(&length), "{length}");
        let mut names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["clip (trimmed).mov", "clip.mov"]);
        // Cancelled at once: no file is left.
        let other = dir.path().join("other.mov");
        assert_eq!(trim_to(&clip, &other, 0.0, 4.0, &|_| {}, &|| true), Err(TrimError::Cancelled));
        assert!(!other.exists());
    }

    #[cfg(target_os = "macos")]
    fn duration(path: &Path) -> f64 {
        use objc2_av_foundation::AVURLAsset;
        use objc2_foundation::{NSString, NSURL};
        let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str().unwrap()));
        // SAFETY: a file URL and no options; a plain getter.
        let d = unsafe { AVURLAsset::URLAssetWithURL_options(&url, None).duration() };
        d.value as f64 / f64::from(d.timescale)
    }
}
