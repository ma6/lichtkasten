//! The faces in the index (#28): a cache like everything there. Names are
//! never kept here; they live in the sidecars (`mwg-rs:Regions`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::params;

use super::FoundFace;
use crate::index::Index;

/// A face as the index keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredFace {
    pub path: PathBuf,
    pub idx: i64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub quality: f32,
    pub print: Vec<f32>,
}

fn root_args(root: &Path) -> (String, String) {
    let text = root.to_string_lossy().trim_end_matches('/').to_owned();
    let below = format!("{text}/");
    (text, below)
}

/// Photos in `roots` and below whose faces were not looked for yet, or
/// that changed since: path, size, mtime.
pub fn pending(index: &Index, roots: &[PathBuf]) -> Vec<(PathBuf, i64, i64)> {
    let db = index.db();
    let Ok(mut statement) = db.prepare_cached(
        "SELECT p.folder, p.name, p.size, p.mtime FROM photos p
         LEFT JOIN face_scans s ON s.folder = p.folder AND s.name = p.name
         WHERE (p.folder = ?1 OR substr(p.folder, 1, length(?2)) = ?2)
         AND p.size >= 0 AND (s.name IS NULL OR s.size != p.size OR s.mtime != p.mtime)
         ORDER BY p.folder, p.name",
    ) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for root in roots {
        let (a, b) = root_args(root);
        let rows = statement.query_map(params![a, b], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, i64>(3)?))
        });
        for (folder, name, size, mtime) in rows.into_iter().flatten().flatten() {
            // Only photos; videos have no faces to look for here.
            if crate::folder::kind_of(&name).is_none_or(|k| k.is_video()) {
                continue;
            }
            let path = Path::new(&folder).join(&name);
            if seen.insert(path.clone()) {
                out.push((path, size, mtime));
            }
        }
    }
    out
}

/// Stores the faces found in a photo (none is an answer too).
pub fn put(index: &Index, path: &Path, size: i64, mtime: i64, faces: &[FoundFace]) {
    let (Some(folder), Some(name)) = (path.parent().map(|f| f.to_string_lossy().into_owned()), path.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    let mut db = index.db();
    let Ok(tx) = db.transaction() else { return };
    let _ = tx.execute("DELETE FROM faces WHERE folder = ?1 AND name = ?2", params![folder, name]);
    for (idx, f) in faces.iter().enumerate() {
        let _ = tx.execute(
            "INSERT INTO faces (folder, name, idx, x, y, w, h, quality, print) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![folder, name, idx as i64, f.x, f.y, f.w, f.h, f.quality, crate::cleanup::print_bytes(&f.print)],
        );
    }
    let _ = tx.execute(
        "INSERT INTO face_scans (folder, name, size, mtime) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (folder, name) DO UPDATE SET size = ?3, mtime = ?4",
        params![folder, name, size, mtime],
    );
    let _ = tx.commit();
}

/// The faces of the photos in `roots` and below.
pub fn faces_under(index: &Index, roots: &[PathBuf]) -> Vec<StoredFace> {
    let db = index.db();
    let Ok(mut statement) = db.prepare_cached(
        "SELECT folder, name, idx, x, y, w, h, quality, print FROM faces
         WHERE folder = ?1 OR substr(folder, 1, length(?2)) = ?2",
    ) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for root in roots {
        let (a, b) = root_args(root);
        let rows = statement.query_map(params![a, b], |row| {
            let folder: String = row.get(0)?;
            let name: String = row.get(1)?;
            let bytes: Vec<u8> = row.get(8)?;
            Ok(StoredFace {
                path: Path::new(&folder).join(name),
                idx: row.get(2)?,
                x: row.get(3)?,
                y: row.get(4)?,
                w: row.get(5)?,
                h: row.get(6)?,
                quality: row.get::<_, f64>(7)? as f32,
                print: crate::cleanup::print_of(&bytes),
            })
        });
        for face in rows.into_iter().flatten().flatten() {
            if seen.insert((face.path.clone(), face.idx)) {
                out.push(face);
            }
        }
    }
    out
}

/// Whether a photo needs looking at (#51): never looked at, or changed
/// since. Size and mtime come from the index, else from the file.
pub fn needs_look(index: &Index, path: &Path) -> Option<(i64, i64)> {
    let (Some(folder), Some(name)) = (path.parent().map(|f| f.to_string_lossy().into_owned()), path.file_name().and_then(|n| n.to_str())) else {
        return None;
    };
    let db = index.db();
    let photo: Option<(i64, i64)> =
        db.query_row("SELECT size, mtime FROM photos WHERE folder = ?1 AND name = ?2 AND size >= 0", params![folder, name], |r| Ok((r.get(0)?, r.get(1)?))).ok();
    let scan: Option<(i64, i64)> =
        db.query_row("SELECT size, mtime FROM face_scans WHERE folder = ?1 AND name = ?2", params![folder, name], |r| Ok((r.get(0)?, r.get(1)?))).ok();
    drop(db);
    let now = photo.or_else(|| {
        let meta = std::fs::metadata(path).ok()?;
        Some((meta.len() as i64, crate::index::mtime_of(&meta) as i64))
    })?;
    match scan {
        Some(seen) if seen == now => None,
        _ => Some(now),
    }
}

/// The faces of exactly these photos (#51).
pub fn faces_of(index: &Index, paths: &[PathBuf]) -> Vec<StoredFace> {
    let db = index.db();
    let Ok(mut statement) = db.prepare_cached("SELECT idx, x, y, w, h, quality, print FROM faces WHERE folder = ?1 AND name = ?2 ORDER BY idx") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for path in paths {
        let (Some(folder), Some(name)) = (path.parent().map(|f| f.to_string_lossy().into_owned()), path.file_name().and_then(|n| n.to_str())) else {
            continue;
        };
        if !seen.insert(path) {
            continue;
        }
        let rows = statement.query_map(params![folder, name], |row| {
            let bytes: Vec<u8> = row.get(6)?;
            Ok(StoredFace {
                path: path.clone(),
                idx: row.get(0)?,
                x: row.get(1)?,
                y: row.get(2)?,
                w: row.get(3)?,
                h: row.get(4)?,
                quality: row.get::<_, f64>(5)? as f32,
                print: crate::cleanup::print_of(&bytes),
            })
        });
        out.extend(rows.into_iter().flatten().flatten());
    }
    out
}

/// "Not this person": the face stays out of `person` ("" for any group
/// without a name).
pub fn reject(index: &Index, path: &Path, idx: i64, person: &str) {
    let (Some(folder), Some(name)) = (path.parent().map(|f| f.to_string_lossy().into_owned()), path.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    let _ = index.db().execute(
        "INSERT OR IGNORE INTO face_rejects (folder, name, idx, person) VALUES (?1, ?2, ?3, ?4)",
        params![folder, name, idx, person],
    );
}

/// Every "not this person": path, face, person.
pub fn rejects(index: &Index) -> HashSet<(PathBuf, i64, String)> {
    let db = index.db();
    let Ok(mut statement) = db.prepare_cached("SELECT folder, name, idx, person FROM face_rejects") else {
        return HashSet::new();
    };
    statement
        .query_map([], |row| {
            let folder: String = row.get(0)?;
            let name: String = row.get(1)?;
            Ok((Path::new(&folder).join(name), row.get(2)?, row.get(3)?))
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

/// Faces of photos the index no longer knows go too.
pub fn prune(index: &Index) {
    let _ = index.db().execute_batch(
        "DELETE FROM faces WHERE NOT EXISTS (SELECT 1 FROM photos p WHERE p.folder = faces.folder AND p.name = faces.name);
         DELETE FROM face_scans WHERE NOT EXISTS (SELECT 1 FROM photos p WHERE p.folder = face_scans.folder AND p.name = face_scans.name);",
    );
}

/// Switched off: everything about faces leaves the cache.
pub fn forget_all(index: &Index) {
    let _ = index.db().execute_batch("DELETE FROM faces; DELETE FROM face_scans; DELETE FROM face_rejects;");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(x: f64) -> FoundFace {
        FoundFace { x, y: 0.1, w: 0.1, h: 0.1, quality: 0.8, print: vec![0.6, 0.8] }
    }

    #[test]
    fn keeps_faces_until_the_photo_changes_or_goes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"photo").unwrap();
        std::fs::write(dir.path().join("b.mov"), b"video").unwrap();
        let index = Index::in_memory();
        index.refresh(dir.path(), &|_| crate::index::Meta::default(), |_| {});
        let roots = [dir.path().to_path_buf()];
        let todo = pending(&index, &roots);
        assert_eq!(todo.iter().map(|t| t.0.clone()).collect::<Vec<_>>(), [dir.path().join("a.jpg")], "no videos");
        let (path, size, mtime) = todo[0].clone();
        put(&index, &path, size, mtime, &[face(0.1), face(0.5)]);
        assert!(pending(&index, &roots).is_empty(), "looked at once");
        let found = faces_under(&index, &roots);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].print, [0.6, 0.8]);
        reject(&index, &path, 1, "Anna");
        assert!(rejects(&index).contains(&(path.clone(), 1, "Anna".to_owned())));

        std::fs::remove_file(&path).unwrap();
        index.refresh(dir.path(), &|_| crate::index::Meta::default(), |_| {});
        prune(&index);
        assert!(faces_under(&index, &roots).is_empty(), "gone with the photo");
        forget_all(&index);
        assert!(rejects(&index).is_empty());
    }

    #[test]
    fn faces_of_some_photos_and_whether_to_look() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["a.jpg", "b.jpg", "c.jpg"] {
            std::fs::write(dir.path().join(n), b"photo").unwrap();
        }
        let index = Index::in_memory();
        index.refresh(dir.path(), &|_| crate::index::Meta::default(), |_| {});
        let (a, b, c) = (dir.path().join("a.jpg"), dir.path().join("b.jpg"), dir.path().join("c.jpg"));
        let (size, mtime) = needs_look(&index, &a).expect("not looked at yet");
        put(&index, &a, size, mtime, &[face(0.1), face(0.5)]);
        let (size, mtime) = needs_look(&index, &b).unwrap();
        put(&index, &b, size, mtime, &[face(0.3)]);
        assert_eq!(needs_look(&index, &a), None);
        assert!(needs_look(&index, &c).is_some());
        let found = faces_of(&index, &[a.clone(), c.clone(), a.clone()]);
        assert_eq!(found.iter().map(|f| (f.path.clone(), f.idx)).collect::<Vec<_>>(), [(a.clone(), 0), (a, 1)]);
    }
}
