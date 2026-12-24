//! What was sorted in (#88): a hidden file in the target folder with a
//! fingerprint (SHA-256) of every photo and video sorted in there. A photo
//! you deleted from the target is not sorted in again, whatever its name,
//! path or date in the source. The file lies with the photos (CLAUDE.md,
//! rule 3): it survives a deleted cache, other disks and syncing.
//!
//! One line per fingerprint, appended as files are placed. Copies a sync
//! service makes on a conflict (`.lichtkasten-einsortiert (conflict …)`)
//! are read as well.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The file's name in the target folder.
pub const FILE: &str = ".lichtkasten-einsortiert";

const HEADER: &str = "# Lichtkasten: fingerprints (SHA-256) of the photos and videos sorted in \
into this folder, so that photos you delete here are not sorted in again. \
Deleting this file makes Lichtkasten forget.\n";

pub type Hash = [u8; 32];

/// The fingerprint of a file's content.
pub fn hash_file(path: &Path) -> io::Result<Hash> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

/// The memory files in `root`: the file itself and conflicted copies.
pub fn files(root: &Path) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(root) else { return Vec::new() };
    let mut out: Vec<PathBuf> = read
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(FILE))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// Every fingerprint the files in `root` hold. Lines that are not one are
/// left out.
pub fn load(root: &Path) -> HashSet<Hash> {
    let mut out = HashSet::new();
    for file in files(root) {
        let Ok(text) = fs::read_to_string(&file) else { continue };
        out.extend(text.lines().filter_map(parse));
    }
    out
}

fn parse(line: &str) -> Option<Hash> {
    let line = line.trim();
    if line.len() != 64 {
        return None;
    }
    let mut hash = [0u8; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(line.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(hash)
}

fn hex(hash: &Hash) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Adds a fingerprint to `root`'s file, which comes into being with its
/// explanation on the first.
pub fn append(root: &Path, hash: &Hash) -> io::Result<()> {
    let path = root.join(FILE);
    let new = !path.exists();
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path)?;
    let mut line = String::new();
    if new {
        line.push_str(HEADER);
    }
    line.push_str(&hex(hash));
    line.push('\n');
    file.write_all(line.as_bytes())
}

/// The memories of the targets of one run, read once per target.
#[derive(Default)]
pub struct Memory {
    roots: std::cell::RefCell<HashMap<PathBuf, HashSet<Hash>>>,
}

impl Memory {
    pub fn knows(&self, root: &Path, hash: &Hash) -> bool {
        let mut roots = self.roots.borrow_mut();
        roots.entry(root.to_path_buf()).or_insert_with(|| load(root)).contains(hash)
    }

    /// Remembers `hash` for `root`; a failed write only costs the memory.
    pub fn remember(&self, root: &Path, hash: Hash) {
        let mut roots = self.roots.borrow_mut();
        let known = roots.entry(root.to_path_buf()).or_insert_with(|| load(root));
        if known.insert(hash) {
            let _ = append(root, &hash);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_across_runs_and_reads_conflicted_copies() {
        let root = tempfile::tempdir().unwrap();
        let photo = root.path().join("a.jpg");
        fs::write(&photo, b"picture").unwrap();
        let hash = hash_file(&photo).unwrap();
        let memory = Memory::default();
        assert!(!memory.knows(root.path(), &hash));
        memory.remember(root.path(), hash);
        memory.remember(root.path(), hash);
        let text = fs::read_to_string(root.path().join(FILE)).unwrap();
        assert!(text.starts_with("# Lichtkasten"));
        assert_eq!(text.lines().count(), 2, "the explanation and one fingerprint");
        assert!(Memory::default().knows(root.path(), &hash), "a new run reads the file");

        fs::rename(root.path().join(FILE), root.path().join(format!("{FILE} (conflicted copy)"))).unwrap();
        assert!(Memory::default().knows(root.path(), &hash));
        fs::write(root.path().join(FILE), "nonsense\n").unwrap();
        assert_eq!(load(root.path()).len(), 1);
    }
}
