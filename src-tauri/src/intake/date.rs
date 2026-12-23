//! When a photo or video was taken, for sorting it in (#59): EXIF for
//! photos, the movie header (`mvhd`) for videos, else the file's
//! modification time. Only reads.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use super::plan::Taken;
use crate::folder::Kind;

/// Seconds from 1904-01-01 (QuickTime) to 1970-01-01 (Unix).
const QUICKTIME_EPOCH: u64 = 2_082_844_800;

pub fn taken(path: &Path, kind: Kind) -> Taken {
    let found = if kind.is_video() {
        movie_created(path).ok().flatten().and_then(local)
    } else {
        crate::thumbs::backend::system().info(path).and_then(|i| i.taken).and_then(|t| Taken::parse(&t))
    };
    found.unwrap_or_else(|| modified(path))
}

fn modified(path: &Path) -> Taken {
    let secs = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or_else(|_| SystemTime::now())
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    local(secs).unwrap_or(Taken { year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0 })
}

/// Unix seconds as the local clock shows them.
fn local(secs: u64) -> Option<Taken> {
    let time = libc::time_t::try_from(secs).ok()?;
    // SAFETY: localtime_r fills the zeroed struct and is only read on success.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&time, &mut tm).is_null() {
            return None;
        }
        tm
    };
    Some(Taken {
        year: u16::try_from(tm.tm_year + 1900).ok()?,
        month: (tm.tm_mon + 1) as u8,
        day: tm.tm_mday as u8,
        hour: tm.tm_hour as u8,
        minute: tm.tm_min as u8,
        second: tm.tm_sec.min(59) as u8,
    })
}

/// The creation time in the movie header, Unix seconds (UTC). `None` when
/// the file has none or says 0, as many cameras do without a set clock.
pub fn movie_created(path: &Path) -> io::Result<Option<u64>> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let Some((moov, moov_end)) = find_box(&mut file, 0, len, b"moov")? else { return Ok(None) };
    let Some((mvhd, _)) = find_box(&mut file, moov, moov_end, b"mvhd")? else { return Ok(None) };
    file.seek(SeekFrom::Start(mvhd))?;
    let mut head = [0u8; 12];
    file.read_exact(&mut head)?;
    let created = if head[0] == 1 {
        u64::from_be_bytes(head[4..12].try_into().expect("8 bytes"))
    } else {
        u64::from(u32::from_be_bytes(head[4..8].try_into().expect("4 bytes")))
    };
    Ok(created.checked_sub(QUICKTIME_EPOCH).filter(|s| *s > 0))
}

/// The content (start, end) of the first box of `kind` between `from` and `to`.
fn find_box(file: &mut File, from: u64, to: u64, kind: &[u8; 4]) -> io::Result<Option<(u64, u64)>> {
    let mut at = from;
    while at + 8 <= to {
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0u8; 8];
        file.read_exact(&mut head)?;
        let mut size = u64::from(u32::from_be_bytes(head[..4].try_into().expect("4 bytes")));
        let mut start = at + 8;
        if size == 1 {
            let mut large = [0u8; 8];
            file.read_exact(&mut large)?;
            size = u64::from_be_bytes(large);
            start += 8;
        } else if size == 0 {
            size = to - at;
        }
        if size < start - at {
            return Ok(None);
        }
        let end = (at + size).min(to);
        if &head[4..] == kind {
            return Ok(Some((start, end)));
        }
        at = end;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut out = ((content.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(content);
        out
    }

    #[test]
    fn reads_the_movie_header() {
        let unix = 1_765_619_780u64; // 2025-12-13T09:56:20Z
        let mut mvhd = vec![0u8, 0, 0, 0];
        mvhd.extend_from_slice(&((unix + QUICKTIME_EPOCH) as u32).to_be_bytes());
        mvhd.extend_from_slice(&[0u8; 20]);
        let mut file = boxed(b"ftyp", b"qt  ");
        file.extend(boxed(b"mdat", &[7u8; 100]));
        file.extend(boxed(b"moov", &boxed(b"mvhd", &mvhd)));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mov");
        std::fs::write(&path, file).unwrap();
        assert_eq!(movie_created(&path).unwrap(), Some(unix));
    }

    #[test]
    fn no_header_no_date() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mov");
        std::fs::write(&path, boxed(b"moov", &boxed(b"mvhd", &[0u8; 24]))).unwrap();
        assert_eq!(movie_created(&path).unwrap(), None);
        std::fs::write(&path, b"not a movie").unwrap();
        assert_eq!(movie_created(&path).unwrap(), None);
    }
}
