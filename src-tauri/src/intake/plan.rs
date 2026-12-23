//! Where a file goes when it is sorted in (#59): its folder and name from the
//! date and the settings, a free name when the first is taken, and whether
//! the same file is there already. Reads the target folder, writes nothing.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How the target is divided into folders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Folders {
    /// `2026/12`
    #[default]
    Ym,
    /// `2026/2026-12-13`
    Ymd,
    /// `2026`
    Y,
    /// Everything in the target itself.
    Flat,
}

/// How the files are named.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Naming {
    /// `IMG_20261213-095620`, videos `VID_…`
    #[default]
    Date,
    /// The name it came with.
    Original,
}

/// When a file was taken, as the camera's clock said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Taken {
    /// From `2026-12-13T09:56:20`, as the index and the backend give it.
    pub fn parse(text: &str) -> Option<Taken> {
        let b = text.as_bytes();
        if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
            return None;
        }
        let num = |from: usize, to: usize| text.get(from..to)?.parse::<u16>().ok();
        let taken = Taken {
            year: num(0, 4)?,
            month: num(5, 7)? as u8,
            day: num(8, 10)? as u8,
            hour: num(11, 13)? as u8,
            minute: num(14, 16)? as u8,
            second: num(17, 19)? as u8,
        };
        let valid = taken.year >= 1900
            && (1..=12).contains(&taken.month)
            && (1..=31).contains(&taken.day)
            && taken.hour < 24
            && taken.minute < 60
            && taken.second < 61;
        valid.then_some(taken)
    }
}

/// The folder below the target.
pub fn subfolder(folders: Folders, t: &Taken) -> PathBuf {
    match folders {
        Folders::Ym => PathBuf::from(format!("{:04}", t.year)).join(format!("{:02}", t.month)),
        Folders::Ymd => {
            PathBuf::from(format!("{:04}", t.year)).join(format!("{:04}-{:02}-{:02}", t.year, t.month, t.day))
        }
        Folders::Y => PathBuf::from(format!("{:04}", t.year)),
        Folders::Flat => PathBuf::new(),
    }
}

/// The new name without extension and counter.
pub fn stem(naming: Naming, video: bool, t: &Taken, original: &str) -> String {
    match naming {
        Naming::Date => format!(
            "{}_{:04}{:02}{:02}-{:02}{:02}{:02}",
            if video { "VID" } else { "IMG" },
            t.year,
            t.month,
            t.day,
            t.hour,
            t.minute,
            t.second
        ),
        Naming::Original => original.to_owned(),
    }
}

/// `stem` for the first try, then `stem-1`, `stem-2`, …
pub fn numbered(stem: &str, n: u32) -> String {
    if n == 0 { stem.to_owned() } else { format!("{stem}-{n}") }
}

/// What a name in the target holds.
#[derive(Debug, PartialEq, Eq)]
pub enum Slot {
    Free,
    /// The same file, byte for byte.
    Same,
    Taken,
}

/// Whether `target` is free, holds `source` already or something else.
pub fn slot(source: &Path, target: &Path) -> io::Result<Slot> {
    let Ok(there) = fs::symlink_metadata(target) else { return Ok(Slot::Free) };
    if !there.is_file() || there.len() != fs::metadata(source)?.len() {
        return Ok(Slot::Taken);
    }
    Ok(if same_content(source, target)? { Slot::Same } else { Slot::Taken })
}

/// Compares two files byte for byte.
pub fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (fs::File::open(a)?, fs::File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let mut buf_a = vec![0u8; 1 << 20];
    let mut buf_b = vec![0u8; 1 << 20];
    loop {
        let n = read_full(&mut a, &mut buf_a)?;
        let m = read_full(&mut b, &mut buf_b)?;
        if n != m || buf_a[..n] != buf_b[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

fn read_full(file: &mut fs::File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// One file of a group and the name it gets: `{stem}{suffix}`, for
/// example `.jpg` for the photo and `.jpg.xmp` for its sidecar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub source: PathBuf,
    pub suffix: String,
}

/// Where each member of a group goes: `None` where the same file is there
/// already, so nothing needs copying.
#[derive(Debug, PartialEq, Eq)]
pub struct Placed {
    pub stem: String,
    pub targets: Vec<Option<PathBuf>>,
}

/// The other spellings of a tidied suffix: `.jpeg` and `.jpe` for `.jpg`,
/// `.tiff` for `.tif`, also before `.xmp`.
fn spellings(suffix: &str) -> Vec<String> {
    let (ext, rest) = match suffix.strip_suffix(".xmp") {
        Some(base) if !base.is_empty() => (base, ".xmp"),
        _ => (suffix, ""),
    };
    let others: &[&str] = match ext {
        ".jpg" => &[".jpeg", ".jpe"],
        ".tif" => &[".tiff"],
        _ => &[],
    };
    others.iter().map(|o| format!("{o}{rest}")).collect()
}

/// The highest counter tried before giving up (a full folder).
const MOST: u32 = 9999;

/// Finds the first counter at which every member's name is free or holds
/// the same file. Files that belong together (photo, RAW, sidecars) thus
/// keep one stem.
pub fn place(dir: &Path, stem: &str, members: &[Member]) -> io::Result<Option<Placed>> {
    'next: for n in 0..=MOST {
        let candidate = numbered(stem, n);
        let mut targets = Vec::with_capacity(members.len());
        for member in members {
            let target = dir.join(format!("{candidate}{}", member.suffix));
            let mut found = slot(&member.source, &target)?;
            // Sorted in before under the other spelling (IMG_1.jpeg for
            // IMG_1.jpg): the same file there counts, another takes the name.
            for other in spellings(&member.suffix) {
                if found == Slot::Same {
                    break;
                }
                match slot(&member.source, &dir.join(format!("{candidate}{other}")))? {
                    Slot::Free => {}
                    there => found = there,
                }
            }
            match found {
                Slot::Free => targets.push(Some(target)),
                Slot::Same => targets.push(None),
                Slot::Taken => continue 'next,
            }
        }
        return Ok(Some(Placed { stem: candidate, targets }));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Taken = Taken { year: 2026, month: 12, day: 13, hour: 9, minute: 56, second: 20 };

    #[test]
    fn reads_the_date() {
        assert_eq!(Taken::parse("2026-12-13T09:56:20"), Some(T));
        assert_eq!(Taken::parse("2026-13-13T09:56:20"), None);
        assert_eq!(Taken::parse("0000-00-00T00:00:00"), None);
        assert_eq!(Taken::parse("2026-12-13"), None);
    }

    #[test]
    fn makes_folders_and_names() {
        assert_eq!(subfolder(Folders::Ym, &T), PathBuf::from("2026/12"));
        assert_eq!(subfolder(Folders::Ymd, &T), PathBuf::from("2026/2026-12-13"));
        assert_eq!(subfolder(Folders::Y, &T), PathBuf::from("2026"));
        assert_eq!(subfolder(Folders::Flat, &T), PathBuf::new());
        assert_eq!(stem(Naming::Date, false, &T, "DSC_1"), "IMG_20261213-095620");
        assert_eq!(stem(Naming::Date, true, &T, "DSC_1"), "VID_20261213-095620");
        assert_eq!(stem(Naming::Original, false, &T, "DSC_1"), "DSC_1");
        assert_eq!(numbered("IMG_1", 0), "IMG_1");
        assert_eq!(numbered("IMG_1", 2), "IMG_1-2");
    }

    fn member(dir: &Path, name: &str, content: &[u8], suffix: &str) -> Member {
        let source = dir.join(name);
        fs::write(&source, content).unwrap();
        Member { source, suffix: suffix.to_owned() }
    }

    #[test]
    fn finds_the_same_file_under_the_old_extension() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(dst.path().join("IMG_1.jpeg"), b"photo").unwrap();
        fs::write(dst.path().join("IMG_1.jpeg.xmp"), b"side").unwrap();
        let m = member(src.path(), "a.jpeg", b"photo", ".jpg");
        let x = member(src.path(), "a.jpeg.xmp", b"side", ".jpg.xmp");
        let placed = place(dst.path(), "IMG_1", &[m, x]).unwrap().unwrap();
        assert_eq!(placed.targets, vec![None, None]);
    }

    #[test]
    fn another_file_under_the_old_extension_takes_the_name() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(dst.path().join("IMG_1.tiff"), b"other").unwrap();
        let m = member(src.path(), "a.TIFF", b"photo", ".tif");
        let placed = place(dst.path(), "IMG_1", &[m]).unwrap().unwrap();
        assert_eq!(placed.targets, vec![Some(dst.path().join("IMG_1-1.tif"))]);
        assert_eq!(spellings(".heic"), Vec::<String>::new());
    }

    #[test]
    fn counts_up_past_other_files() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(dst.path().join("IMG_1.jpg"), b"other").unwrap();
        fs::write(dst.path().join("IMG_1-1.jpg"), b"another").unwrap();
        let m = member(src.path(), "a.JPG", b"photo", ".jpg");
        let placed = place(dst.path(), "IMG_1", &[m]).unwrap().unwrap();
        assert_eq!(placed.stem, "IMG_1-2");
        assert_eq!(placed.targets, vec![Some(dst.path().join("IMG_1-2.jpg"))]);
    }

    #[test]
    fn finds_the_same_file_behind_a_counter() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(dst.path().join("IMG_1.jpg"), b"other").unwrap();
        fs::write(dst.path().join("IMG_1-1.jpg"), b"photo").unwrap();
        let m = member(src.path(), "a.jpg", b"photo", ".jpg");
        let placed = place(dst.path(), "IMG_1", &[m]).unwrap().unwrap();
        assert_eq!(placed, Placed { stem: "IMG_1-1".into(), targets: vec![None] });
    }

    #[test]
    fn same_size_other_bytes_is_not_the_same() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(dst.path().join("IMG_1.jpg"), b"photX").unwrap();
        let m = member(src.path(), "a.jpg", b"photo", ".jpg");
        assert_eq!(place(dst.path(), "IMG_1", &[m]).unwrap().unwrap().stem, "IMG_1-1");
    }

    #[test]
    fn keeps_photo_raw_and_sidecar_on_one_stem() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        // Only the RAW's name is taken: all three move on together.
        fs::write(dst.path().join("IMG_1.dng"), b"other raw").unwrap();
        let members = [
            member(src.path(), "a.jpg", b"photo", ".jpg"),
            member(src.path(), "a.dng", b"raw", ".dng"),
            member(src.path(), "a.xmp", b"<xmp/>", ".xmp"),
        ];
        let placed = place(dst.path(), "IMG_1", &members).unwrap().unwrap();
        assert_eq!(placed.stem, "IMG_1-1");
        assert!(placed.targets.iter().all(|t| t.as_ref().unwrap().starts_with(dst.path())));
    }
}
