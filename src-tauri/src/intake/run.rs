//! Sorting a folder in (#59): finds the photos and videos, copies each into
//! its place, checks the copy and, only if the settings say so, puts the
//! original in the Trash. Never overwrites, never deletes for good.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

use super::memory::{self, Memory};
use super::plan::{self, Folders, Member, Naming};
use crate::folder::{self, Kind};

/// The settings one run works with, targets checked.
#[derive(Clone, Debug)]
pub struct Rules {
    pub photo_target: PathBuf,
    pub video_target: PathBuf,
    pub folders: Folders,
    pub naming: Naming,
    pub trash_originals: bool,
    /// "Sort In Anyway" (#88): what was sorted in before is copied again.
    pub ignore_memory: bool,
}

/// Why a file stayed where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// Its copy is in place, but the disk has no Trash.
    NoTrash,
    /// Its copy is in place, but the source folder may not be changed.
    SourceReadOnly,
    /// The target folder may not be changed.
    TargetReadOnly,
    /// The file could not be read.
    Unreadable,
    /// Something took the name meanwhile; the next run finds another.
    Occupied,
    /// The copy differed from the original or failed.
    CopyFailed,
    /// The file is still being written (automatic runs only).
    Busy,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub path: String,
    pub reason: Reason,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Photos and videos copied (sidecars not counted).
    pub copied: usize,
    /// Photos and videos that were in place already.
    pub same: usize,
    /// Originals put in the Trash.
    pub trashed: usize,
    pub kept: Vec<Kept>,
    /// Folders that got new files.
    pub targets: Vec<String>,
    /// Originals that are in place now and stayed where they were, for
    /// "Move Originals to Trash" afterwards.
    pub originals: Vec<String>,
    /// The files this run put in place, with their size: a second copy of
    /// the same photo in the source (a download saved twice) is not copied
    /// again under another date (#78).
    #[serde(skip)]
    pub placed: Vec<(u64, PathBuf)>,
    /// Originals left alone because they were sorted in before and their
    /// copy has gone since (#88), for "Sort In Anyway".
    pub known: Vec<String>,
}

/// Photos and videos of one folder that share a stem, with their sidecars:
/// IMG_1.jpg, IMG_1.dng, IMG_1.xmp, or a Live Photo's IMG_1.heic and
/// IMG_1.mov. They are sorted in together and keep one stem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub files: Vec<(PathBuf, Kind)>,
    pub sidecars: Vec<Member>,
    /// Only videos: they go to the video target.
    pub video: bool,
    pub stem: String,
    /// A Motion Photo (#86): with names by date it keeps the mark `.MP`
    /// (`IMG_20261213-095620.MP.jpg`), which some apps look for.
    pub motion: bool,
}

impl Group {
    /// Every file of the group with the suffix it gets. With names by date
    /// the extension is tidied (`.jpeg` → `.jpg`), unless two files of the
    /// group would then end alike.
    pub fn members(&self, naming: Naming) -> Vec<Member> {
        let mut members: Vec<Member> = self
            .files
            .iter()
            .map(|(path, _)| Member { source: path.clone(), suffix: format!(".{}", extension(path)) })
            .collect();
        members.extend(self.sidecars.iter().cloned());
        if naming == Naming::Date {
            let tidied: Vec<String> = members.iter().map(|m| tidy_suffix(&m.suffix)).collect();
            let mut seen = std::collections::HashSet::new();
            if tidied.iter().all(|s| seen.insert(s.as_str())) {
                for (member, suffix) in members.iter_mut().zip(tidied) {
                    member.suffix = suffix;
                }
            }
            if self.motion {
                for member in &mut members {
                    member.suffix = format!(".MP{}", member.suffix);
                }
            }
        }
        members
    }

    /// The file whose date counts: a photo before a video.
    fn dated(&self) -> &(PathBuf, Kind) {
        self.files.iter().find(|(_, kind)| !kind.is_video()).unwrap_or(&self.files[0])
    }
}

/// `.jpeg` → `.jpg`, `.jpe` → `.jpg`, `.tiff` → `.tif`, also before
/// `.xmp`; every other suffix stays.
fn tidy_suffix(suffix: &str) -> String {
    let (ext, rest) = match suffix.strip_suffix(".xmp") {
        Some(base) if !base.is_empty() => (base, ".xmp"),
        _ => (suffix, ""),
    };
    let ext = match ext {
        ".jpeg" | ".jpe" => ".jpg",
        ".tiff" => ".tif",
        other => other,
    };
    format!("{ext}{rest}")
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Every group in `source` and its subfolders, in name order. Hidden files,
/// packages and the half copies of a run (`.lk-part-…`) are left alone.
pub fn groups(source: &Path) -> Vec<Group> {
    let mut out = Vec::new();
    let mut dirs = vec![source.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        let mut names = Vec::new();
        for entry in read.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let Ok(file_type) = entry.file_type() else { continue };
            if folder::is_listed_folder(&name, file_type) {
                dirs.push(entry.path());
            } else if file_type.is_file() && !name.starts_with('.') {
                names.push(name);
            }
        }
        out.extend(groups_in(&dir, &names));
    }
    out.sort_by(|a, b| a.files[0].0.cmp(&b.files[0].0));
    out
}

/// The groups among the file `names` of one folder.
pub fn groups_in(dir: &Path, names: &[String]) -> Vec<Group> {
    let mut by_stem: BTreeMap<String, Group> = BTreeMap::new();
    for name in names {
        let Some(kind) = folder::kind_of(name) else { continue };
        let Some((stem, _)) = name.rsplit_once('.') else { continue };
        let group = by_stem.entry(stem.to_lowercase()).or_insert_with(|| Group {
            files: Vec::new(),
            sidecars: Vec::new(),
            video: true,
            stem: stem.to_owned(),
            motion: false,
        });
        group.video &= kind.is_video();
        group.files.push((dir.join(name), kind));
    }
    for name in names {
        let lower = name.to_lowercase();
        let Some(base) = lower.strip_suffix(".xmp") else { continue };
        // IMG_1.jpg.xmp belongs to IMG_1.jpg, IMG_1.xmp to the stem.
        let (stem, suffix) = match base.rsplit_once('.') {
            Some((stem, ext)) if folder::kind_of(base).is_some() => (stem.to_owned(), format!(".{ext}.xmp")),
            _ => (base.to_owned(), ".xmp".to_owned()),
        };
        if let Some(group) = by_stem.get_mut(&stem) {
            group.sidecars.push(Member { source: dir.join(name), suffix });
        }
    }
    let mut groups: Vec<Group> = by_stem.into_values().collect();
    for group in &mut groups {
        group.files.sort_by(|a, b| a.0.cmp(&b.0));
        group.motion = group.files.len() == 1 && crate::motion::embedded_video(&group.files[0].0).is_some();
    }
    groups
}

/// Size and modification time (ms), to see whether a file changed.
pub fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    Some((meta.len(), mtime))
}

/// What sorting in needs from outside: the Trash and the memory of what
/// was sorted in already (both in mod.rs; tests bring their own).
pub trait Outside {
    fn trash(&self, path: &Path) -> Result<(), Reason>;
    /// Sorted in before and unchanged since (originals that stayed).
    fn done(&self, path: &Path, stamp: (u64, u64)) -> bool;
    fn mark_done(&self, path: &Path, stamp: (u64, u64));
    /// What was sorted in, kept in the target folders (#88).
    fn memory(&self) -> &Memory;
    /// Left alone as sorted in before and unchanged since (#88), so a
    /// watched folder does not read it again on every run.
    fn skipped(&self, path: &Path, stamp: (u64, u64)) -> bool;
    fn mark_skipped(&self, path: &Path, stamp: (u64, u64));
}

/// Sorts one group in and adds what happened to `summary`.
pub fn sort_group(group: &Group, rules: &Rules, outside: &dyn Outside, summary: &mut Summary) {
    let keep = |summary: &mut Summary, reason: Reason| {
        for (path, _) in &group.files {
            summary.kept.push(Kept { path: path.to_string_lossy().into_owned(), reason });
        }
    };
    let stamps: Vec<Option<(u64, u64)>> = group.files.iter().map(|(p, _)| stamp(p)).collect();
    if stamps.iter().any(Option::is_none) {
        return keep(summary, Reason::Unreadable);
    }
    let stamps: Vec<(u64, u64)> = stamps.into_iter().flatten().collect();
    if !rules.ignore_memory {
        let all = |seen: &dyn Fn(&Path, (u64, u64)) -> bool| group.files.iter().zip(&stamps).all(|((p, _), s)| seen(p, *s));
        if (!rules.trash_originals && all(&|p, s| outside.done(p, s))) || all(&|p, s| outside.skipped(p, s)) {
            return;
        }
    }
    let (dated, kind) = group.dated();
    let taken = super::date::taken(dated, *kind);
    let root = if group.video { &rules.video_target } else { &rules.photo_target };
    let dir = root.join(plan::subfolder(rules.folders, &taken));
    if fs::create_dir_all(&dir).is_err() || !folder::is_writable(&dir) {
        return keep(summary, Reason::TargetReadOnly);
    }
    let hashes: Vec<memory::Hash> = match group.files.iter().map(|(p, _)| memory::hash_file(p)).collect() {
        Ok(hashes) => hashes,
        Err(_) => return keep(summary, Reason::Unreadable),
    };
    // The same photo under another name, in its target folder or put in
    // place by this run: nothing to copy (#78).
    let present = group.files.iter().all(|(path, _)| already_there(path, &dir, &summary.placed));
    // Sorted in before and gone from the target since (#88): it stays
    // gone. The original stays too, never trashed: it may be the last copy.
    if !present && !rules.ignore_memory && hashes.iter().all(|h| outside.memory().knows(root, h)) {
        for ((path, _), s) in group.files.iter().zip(&stamps) {
            outside.mark_skipped(path, *s);
            summary.known.push(path.to_string_lossy().into_owned());
        }
        return;
    }
    // Only without sidecars, so no sidecar of the original is left uncopied.
    if present && group.sidecars.is_empty() {
        summary.same += group.files.len();
    } else if let Err(reason) = place_and_copy(group, rules, &taken, &dir, summary) {
        return keep(summary, reason);
    }
    for hash in hashes {
        outside.memory().remember(root, hash);
    }
    // The originals must be as they were when copied.
    if group.files.iter().zip(&stamps).any(|((p, _), s)| stamp(p) != Some(*s)) {
        return keep(summary, Reason::Busy);
    }
    if !rules.trash_originals {
        for ((path, _), s) in group.files.iter().zip(&stamps) {
            outside.mark_done(path, *s);
            summary.originals.push(path.to_string_lossy().into_owned());
        }
        return;
    }
    for (path, _) in &group.files {
        match outside.trash(path) {
            Ok(()) => summary.trashed += 1,
            Err(reason) => summary.kept.push(Kept { path: path.to_string_lossy().into_owned(), reason }),
        }
    }
    for sidecar in &group.sidecars {
        let _ = outside.trash(&sidecar.source);
    }
}

/// Gives the group its names in `dir` and copies what is not there yet.
fn place_and_copy(group: &Group, rules: &Rules, taken: &plan::Taken, dir: &Path, summary: &mut Summary) -> Result<(), Reason> {
    let stem = plan::stem(rules.naming, group.video, taken, &group.stem);
    let members = group.members(rules.naming);
    let placed = match plan::place(dir, &stem, &members) {
        Ok(Some(placed)) => placed,
        Ok(None) => return Err(Reason::Occupied),
        Err(_) => return Err(Reason::Unreadable),
    };
    let mut copied_any = false;
    for (i, (member, target)) in members.iter().zip(&placed.targets).enumerate() {
        let media = i < group.files.len();
        let Some(target) = target else {
            if media {
                summary.same += 1;
            }
            continue;
        };
        match copy_checked(&member.source, target) {
            Ok(()) => {
                copied_any = true;
                if media {
                    summary.copied += 1;
                    if let Ok(meta) = fs::metadata(target) {
                        summary.placed.push((meta.len(), target.clone()));
                    }
                }
            }
            // A sidecar that does not copy stays; the photo decides.
            Err(_) if !media => {}
            Err(e) => {
                return Err(if e.kind() == io::ErrorKind::AlreadyExists { Reason::Occupied } else { Reason::CopyFailed });
            }
        }
    }
    if copied_any {
        let dir = dir.to_string_lossy().into_owned();
        if !summary.targets.contains(&dir) {
            summary.targets.push(dir);
        }
    }
    Ok(())
}

/// Whether a file with the content of `source` is in `dir` already, under
/// any name, or among the files this run `placed`. Sizes first, bytes only
/// where they match.
fn already_there(source: &Path, dir: &Path, placed: &[(u64, PathBuf)]) -> bool {
    let Ok(size) = fs::metadata(source).map(|m| m.len()) else { return false };
    let same = |other: &Path| plan::same_content(source, other).unwrap_or(false);
    if placed.iter().any(|(len, path)| *len == size && same(path)) {
        return true;
    }
    let Ok(read) = fs::read_dir(dir) else { return false };
    read.flatten().any(|entry| {
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        let fits = entry.metadata().is_ok_and(|m| m.is_file() && m.len() == size);
        !hidden && fits && same(&entry.path())
    })
}

/// Copies `from` to `to` through a hidden file beside it, checks the copy
/// byte for byte and only then gives it its name, failing with
/// `AlreadyExists` rather than overwriting. A failed copy leaves nothing.
pub fn copy_checked(from: &Path, to: &Path) -> io::Result<()> {
    let dir = to.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let part = dir.join(format!(".lk-part-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        fs::copy(from, &part)?;
        let modified = fs::metadata(from)?.modified()?;
        fs::File::options().write(true).open(&part)?.set_modified(modified)?;
        if !plan::same_content(from, &part)? {
            return Err(io::Error::other("copy differs"));
        }
        rename_exclusive(&part, to)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// Renames without ever replacing what is at `to`.
fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c_from = CString::new(from.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidInput)?;
        let c_to = CString::new(to.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: both are valid NUL-terminated paths.
        if unsafe { libc::renamex_np(c_from.as_ptr(), c_to.as_ptr(), libc::RENAME_EXCL) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            // Disks that cannot do it (some exFAT, network shares): below.
            Some(libc::ENOTSUP | libc::EINVAL) => {}
            _ => return Err(error),
        }
    }
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) if fs::symlink_metadata(to).is_ok() => Err(io::ErrorKind::AlreadyExists.into()),
        Err(_) => fs::rename(from, to),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        trashed: RefCell<Vec<PathBuf>>,
        done: RefCell<HashMap<PathBuf, (u64, u64)>>,
        skipped: RefCell<HashMap<PathBuf, (u64, u64)>>,
        memory: Memory,
    }

    impl Outside for Fake {
        fn trash(&self, path: &Path) -> Result<(), Reason> {
            fs::remove_file(path).map_err(|_| Reason::NoTrash)?;
            self.trashed.borrow_mut().push(path.to_path_buf());
            Ok(())
        }
        fn done(&self, path: &Path, stamp: (u64, u64)) -> bool {
            self.done.borrow().get(path) == Some(&stamp)
        }
        fn mark_done(&self, path: &Path, stamp: (u64, u64)) {
            self.done.borrow_mut().insert(path.to_path_buf(), stamp);
        }
        fn memory(&self) -> &Memory {
            &self.memory
        }
        fn skipped(&self, path: &Path, stamp: (u64, u64)) -> bool {
            self.skipped.borrow().get(path) == Some(&stamp)
        }
        fn mark_skipped(&self, path: &Path, stamp: (u64, u64)) {
            self.skipped.borrow_mut().insert(path.to_path_buf(), stamp);
        }
    }

    fn rules(target: &Path, trash: bool) -> Rules {
        Rules {
            photo_target: target.to_path_buf(),
            video_target: target.join("Videos"),
            folders: Folders::Flat,
            naming: Naming::Original,
            trash_originals: trash,
            ignore_memory: false,
        }
    }

    /// The files in `dir`, without the memory of what was sorted in.
    fn visible(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect()
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn groups_photos_raws_sidecars_and_live_photos() {
        let dir = Path::new("/x");
        let groups = groups_in(
            dir,
            &names(&["IMG_1.JPG", "IMG_1.dng", "IMG_1.xmp", "IMG_1.JPG.xmp", "IMG_2.heic", "IMG_2.mov", "CLIP.mp4", "a.txt"]),
        );
        assert_eq!(groups.len(), 3);
        let clip = &groups[0];
        assert!(clip.video);
        let one = &groups[1];
        assert_eq!(one.stem, "IMG_1");
        assert!(!one.video);
        assert_eq!(one.files.len(), 2);
        let suffixes: Vec<&str> = one.sidecars.iter().map(|m| m.suffix.as_str()).collect();
        assert_eq!(suffixes, [".xmp", ".jpg.xmp"]);
        assert!(!groups[2].video, "a Live Photo stays with its photo");
    }

    fn suffixes(group: &Group, naming: Naming) -> Vec<String> {
        group.members(naming).into_iter().map(|m| m.suffix).collect()
    }

    #[test]
    fn names_by_date_tidy_the_extension() {
        let groups = groups_in(Path::new("/x"), &names(&["A.JPEG", "A.jpeg.xmp", "B.tiff", "C.HEIC", "C.xmp"]));
        assert_eq!(suffixes(&groups[0], Naming::Date), [".jpg", ".jpg.xmp"]);
        assert_eq!(suffixes(&groups[0], Naming::Original), [".jpeg", ".jpeg.xmp"]);
        assert_eq!(suffixes(&groups[1], Naming::Date), [".tif"]);
        assert_eq!(suffixes(&groups[2], Naming::Date), [".heic", ".xmp"]);
    }

    #[test]
    fn two_files_that_would_end_alike_keep_their_extensions() {
        let groups = groups_in(Path::new("/x"), &names(&["A.jpg", "A.jpeg"]));
        assert_eq!(suffixes(&groups[0], Naming::Date), [".jpeg", ".jpg"]);
    }

    fn setup() -> (tempfile::TempDir, tempfile::TempDir) {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(src.path().join("DSC_1.JPG"), b"photo").unwrap();
        fs::write(src.path().join("DSC_1.JPG.xmp"), b"<xmp/>").unwrap();
        (src, dst)
    }

    #[test]
    fn copies_and_keeps_the_original_by_default() {
        let (src, dst) = setup();
        let fake = Fake::default();
        let mut summary = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules(dst.path(), false), &fake, &mut summary);
        }
        assert_eq!((summary.copied, summary.trashed), (1, 0));
        assert_eq!(summary.originals, [src.path().join("DSC_1.JPG").to_string_lossy()]);
        assert_eq!(fs::read(dst.path().join("DSC_1.jpg")).unwrap(), b"photo");
        assert_eq!(fs::read(dst.path().join("DSC_1.jpg.xmp")).unwrap(), b"<xmp/>");
        assert!(src.path().join("DSC_1.JPG").exists());
        // No half copies left over.
        let hidden = fs::read_dir(dst.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".lk-part"));
        assert!(!hidden);
        // A second run touches nothing.
        let mut again = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules(dst.path(), false), &fake, &mut again);
        }
        assert_eq!((again.copied, again.same), (0, 0));
    }

    #[test]
    fn the_caption_comes_along() {
        use crate::sidecar::{apply, fields_of, Change};
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(src.path().join("DSC_2.JPG"), b"photo").unwrap();
        apply(src.path(), "DSC_2.JPG", &Change::Caption { caption: "Am Hafen".into() }).unwrap();
        let mut summary = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules(dst.path(), false), &Fake::default(), &mut summary);
        }
        assert_eq!(fields_of(dst.path(), "DSC_2.jpg").caption.as_deref(), Some("Am Hafen"));
    }

    #[test]
    fn a_motion_photo_keeps_its_mark_when_named_by_date() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let bytes = crate::motion::tests::motion_photo(true);
        fs::write(src.path().join("PXL_20261213_095620123.MP.jpg"), &bytes).unwrap();
        fs::write(src.path().join("IMG_2.jpg"), b"plain photo").unwrap();
        let groups = groups(src.path());
        assert!(groups.iter().any(|g| g.motion) && groups.iter().any(|g| !g.motion));
        let motion = groups.iter().find(|g| g.motion).unwrap();
        assert_eq!(suffixes(motion, Naming::Date), [".MP.jpg"]);
        assert_eq!(suffixes(motion, Naming::Original), [".jpg"], "the original stem has it already");
        let mut summary = Summary::default();
        let mut by_date = rules(dst.path(), false);
        by_date.naming = Naming::Date;
        sort_group(motion, &by_date, &Fake::default(), &mut summary);
        let copied = visible(dst.path());
        assert_eq!(copied.len(), 1);
        assert!(copied[0].starts_with("IMG_") && copied[0].ends_with(".MP.jpg"), "{copied:?}");
        assert_eq!(fs::read(dst.path().join(&copied[0])).unwrap(), bytes, "byte for byte");
    }

    #[test]
    fn same_file_is_not_copied_twice_even_without_memory() {
        let (src, dst) = setup();
        let mut summary = Summary::default();
        for _ in 0..2 {
            for group in groups(src.path()) {
                sort_group(&group, &rules(dst.path(), false), &Fake::default(), &mut summary);
            }
        }
        assert_eq!((summary.copied, summary.same), (1, 1));
        assert_eq!(visible(dst.path()).len(), 2);
    }

    #[test]
    fn a_photo_saved_twice_is_copied_once() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        let dated = |name: &str, secs: u64| {
            let path = src.path().join(name);
            fs::write(&path, b"same picture").unwrap();
            let time = UNIX_EPOCH + std::time::Duration::from_secs(secs);
            fs::File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
        };
        // No EXIF: the dates differ, so would the new names.
        dated("photo.png", 1_780_000_000);
        dated("photo (1).png", 1_780_000_090);
        dated("photo (2).png", 1_790_000_000);
        let mut rules = rules(dst.path(), false);
        rules.naming = Naming::Date;
        rules.folders = Folders::Ym;
        let mut summary = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules, &Fake::default(), &mut summary);
        }
        assert_eq!((summary.copied, summary.same), (1, 2));
        assert_eq!(summary.originals.len(), 3, "all three count as sorted in");
    }

    #[test]
    fn the_same_photo_under_another_name_is_not_copied() {
        let (src, dst) = setup();
        fs::remove_file(src.path().join("DSC_1.JPG.xmp")).unwrap();
        fs::write(dst.path().join("renamed.jpg"), b"photo").unwrap();
        let mut summary = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules(dst.path(), false), &Fake::default(), &mut summary);
        }
        assert_eq!((summary.copied, summary.same), (0, 1));
        assert_eq!(visible(dst.path()).len(), 1);
    }

    #[test]
    fn a_deleted_copy_is_not_sorted_in_again_until_asked() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(src.path().join("DSC_1.JPG"), b"photo").unwrap();
        let sort = |rules: &Rules, fake: &Fake| {
            let mut summary = Summary::default();
            for group in groups(src.path()) {
                sort_group(&group, rules, fake, &mut summary);
            }
            summary
        };
        assert_eq!(sort(&rules(dst.path(), false), &Fake::default()).copied, 1);
        // Deleted from the target by hand; the original renamed, its date
        // changed, the cache gone.
        fs::remove_file(dst.path().join("DSC_1.jpg")).unwrap();
        fs::rename(src.path().join("DSC_1.JPG"), src.path().join("P1.JPG")).unwrap();
        let mut trashing = rules(dst.path(), true);
        let fake = Fake::default();
        let summary = sort(&trashing, &fake);
        assert_eq!((summary.copied, summary.trashed), (0, 0), "not copied, the original never trashed");
        assert_eq!(summary.known, [src.path().join("P1.JPG").to_string_lossy()]);
        assert!(src.path().join("P1.JPG").exists());
        assert!(visible(dst.path()).is_empty());
        assert!(sort(&trashing, &fake).known.is_empty(), "said once per run of the app");
        // Sort In Anyway.
        trashing.trash_originals = false;
        trashing.ignore_memory = true;
        let summary = sort(&trashing, &fake);
        assert_eq!((summary.copied, summary.known.len()), (1, 0));
        // Forgotten: the memory file gone, it comes back as new.
        fs::remove_file(dst.path().join("P1.jpg")).unwrap();
        fs::remove_file(dst.path().join(memory::FILE)).unwrap();
        assert_eq!(sort(&rules(dst.path(), false), &Fake::default()).copied, 1);
    }

    #[test]
    fn trashes_originals_and_sidecars_when_asked() {
        let (src, dst) = setup();
        let fake = Fake::default();
        let mut summary = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules(dst.path(), true), &fake, &mut summary);
        }
        assert_eq!((summary.copied, summary.trashed), (1, 1));
        assert_eq!(fake.trashed.borrow().len(), 2);
        assert_eq!(fs::read_dir(src.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_name_taken_by_another_file_gets_a_counter() {
        let (src, dst) = setup();
        fs::write(dst.path().join("DSC_1.jpg"), b"other").unwrap();
        let mut summary = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules(dst.path(), true), &Fake::default(), &mut summary);
        }
        assert_eq!(fs::read(dst.path().join("DSC_1.jpg")).unwrap(), b"other");
        assert_eq!(fs::read(dst.path().join("DSC_1-1.jpg")).unwrap(), b"photo");
        assert!(dst.path().join("DSC_1-1.jpg.xmp").exists());
    }

    #[test]
    fn videos_go_to_their_own_target() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(src.path().join("clip.MOV"), b"movie").unwrap();
        fs::create_dir(dst.path().join("Videos")).unwrap();
        let mut summary = Summary::default();
        for group in groups(src.path()) {
            sort_group(&group, &rules(dst.path(), false), &Fake::default(), &mut summary);
        }
        assert!(dst.path().join("Videos/clip.mov").exists());
    }

    /// Sorts in copies of real photos and videos and prints where they went:
    /// `LK_INTAKE=<dir> cargo test --lib sorts_in_real_files -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn sorts_in_real_files() {
        let Ok(dir) = std::env::var("LK_INTAKE") else { return };
        let dst = tempfile::tempdir().unwrap();
        let mut rules = rules(dst.path(), false);
        (rules.folders, rules.naming) = (Folders::Ym, Naming::Date);
        fs::create_dir(&rules.video_target).unwrap();
        let fake = Fake::default();
        let mut summary = Summary::default();
        for group in groups(Path::new(&dir)) {
            sort_group(&group, &rules, &fake, &mut summary);
        }
        println!("{summary:#?}");
        let mut stack = vec![dst.path().to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).unwrap().flatten() {
                if e.file_type().unwrap().is_dir() {
                    stack.push(e.path());
                } else {
                    println!("{}", e.path().strip_prefix(dst.path()).unwrap().display());
                }
            }
        }
    }

    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, b"new").unwrap();
        fs::write(&b, b"old").unwrap();
        let error = copy_checked(&a, &b).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&b).unwrap(), b"old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "the half copy is gone");
    }
}
