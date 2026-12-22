//! Thumbnails on disk under ~/Library/Caches/<app>/thumbs. Only a copy of
//! what the backend makes from the originals: deleting the folder, even
//! while the app runs, costs nothing but the time to make them again.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

/// Long edge in pixels; the grid picks one by cell size × screen scale.
pub const SIZES: [u32; 2] = [320, 640];

pub struct Cache {
    dir: PathBuf,
}

/// Where a thumbnail lives, for one version of one file at one size.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    pub key: u64,
    pub file: PathBuf,
}

impl Cache {
    pub fn new(dir: PathBuf) -> Self {
        Cache { dir }
    }

    /// The slot for `path` as it is now. A changed file (other mtime or
    /// size) gets a new slot, so a stale thumbnail is never shown.
    /// Fails with NotFound if the original is gone. `edit` is the hash of
    /// the edit recipe (edit/mod.rs), 0 for an unedited photo.
    pub fn slot(&self, path: &Path, size: u32, edit: u64) -> io::Result<Slot> {
        let meta = fs::metadata(path)?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as u64);
        let key = key(path, size, modified, meta.len(), edit);
        let name = format!("{key:016x}");
        Ok(Slot { key, file: self.dir.join(&name[..2]).join(format!("{name}.jpg")) })
    }

    /// The cached JPEG, if there is one.
    pub fn read(&self, slot: &Slot) -> Option<Vec<u8>> {
        fs::read(&slot.file).ok()
    }

    /// Writes atomically: a temporary file, then a rename, so a reader
    /// never sees half a JPEG. Creates the folders, also after the cache
    /// was deleted.
    pub fn write(&self, slot: &Slot, jpeg: &[u8]) -> io::Result<()> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let parent = slot.file.parent().unwrap_or(&self.dir);
        fs::create_dir_all(parent)?;
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".{:016x}-{}-{n}.tmp", slot.key, std::process::id()));
        fs::write(&temp, jpeg)?;
        fs::rename(&temp, &slot.file).inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
    }
}

/// FNV-1a over the path and what changes with each version of the file.
/// Stable across Rust versions, unlike DefaultHasher, so the cache
/// survives an update.
fn key(path: &Path, size: u32, modified: u64, len: u64, edit: u64) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(PRIME);
        }
    };
    feed(path.as_os_str().as_encoded_bytes());
    feed(&[0]);
    feed(&size.to_le_bytes());
    feed(&modified.to_le_bytes());
    feed(&len.to_le_bytes());
    // Left out when unedited, so the thumbnails made before edits existed
    // stay valid.
    if edit != 0 {
        feed(&edit.to_le_bytes());
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_changes_with_every_part() {
        let base = key(Path::new("/a/b.jpg"), 320, 1, 100, 0);
        assert_eq!(base, key(Path::new("/a/b.jpg"), 320, 1, 100, 0));
        assert_ne!(base, key(Path::new("/a/c.jpg"), 320, 1, 100, 0));
        assert_ne!(base, key(Path::new("/a/b.jpg"), 640, 1, 100, 0));
        assert_ne!(base, key(Path::new("/a/b.jpg"), 320, 2, 100, 0));
        assert_ne!(base, key(Path::new("/a/b.jpg"), 320, 1, 101, 0));
        assert_ne!(base, key(Path::new("/a/b.jpg"), 320, 1, 100, 7));
    }

    #[test]
    fn key_is_stable() {
        // Changing the hash empties every cache: only on purpose.
        assert_eq!(key(Path::new("/a/b.jpg"), 320, 1, 100, 0), 0x2885_1745_84a3_459d);
    }

    #[test]
    fn writes_reads_and_survives_deleting_the_cache() {
        let originals = tempfile::tempdir().unwrap();
        let photo = originals.path().join("a.jpg");
        fs::write(&photo, b"photo").unwrap();
        let root = tempfile::tempdir().unwrap();
        let cache = Cache::new(root.path().join("thumbs"));

        let slot = cache.slot(&photo, 320, 0).unwrap();
        assert_eq!(cache.read(&slot), None);
        cache.write(&slot, b"jpeg").unwrap();
        assert_eq!(cache.read(&slot).as_deref(), Some(&b"jpeg"[..]));
        assert!(slot.file.starts_with(root.path().join("thumbs")));

        fs::remove_dir_all(root.path().join("thumbs")).unwrap();
        assert_eq!(cache.read(&slot), None);
        cache.write(&slot, b"again").unwrap();
        assert_eq!(cache.read(&slot).as_deref(), Some(&b"again"[..]));
        // No temporary files left behind.
        let dir = slot.file.parent().unwrap();
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }

    #[test]
    fn a_changed_file_gets_a_new_slot() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a.jpg");
        fs::write(&photo, b"one").unwrap();
        let cache = Cache::new(dir.path().join("thumbs"));
        let before = cache.slot(&photo, 320, 0).unwrap();
        fs::write(&photo, b"longer").unwrap();
        assert_ne!(before, cache.slot(&photo, 320, 0).unwrap());
    }

    #[test]
    fn a_missing_original_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path().join("thumbs"));
        let err = cache.slot(&dir.path().join("gone.jpg"), 320, 0).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }
}
