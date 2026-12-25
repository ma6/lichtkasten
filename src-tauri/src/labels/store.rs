//! What Vision saw in the photos (#84), in the index: a cache like
//! everything there, never written into sidecars. A row counts only while
//! size and modification time still match the photo's row in `photos`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::params;

use crate::index::Index;

fn root_args(root: &Path) -> (String, String) {
    let text = root.to_string_lossy().trim_end_matches('/').to_owned();
    let below = format!("{text}/");
    (text, below)
}

fn split(ids: &str) -> Vec<String> {
    ids.split(' ').filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// Photos the index knows that were not looked at yet, or changed since:
/// path, size, mtime. Those in `first` and below come first.
pub fn pending(index: &Index, first: Option<&Path>) -> Vec<(PathBuf, i64, i64)> {
    let db = index.db();
    let Ok(mut statement) = db.prepare_cached(
        "SELECT p.folder, p.name, p.size, p.mtime FROM photos p
         LEFT JOIN labels l ON l.folder = p.folder AND l.name = p.name
         WHERE p.size >= 0 AND (l.name IS NULL OR l.size != p.size OR l.mtime != p.mtime)
         ORDER BY p.folder, p.name",
    ) else {
        return Vec::new();
    };
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, i64>(3)?))
    });
    let mut out: Vec<(PathBuf, i64, i64)> = rows
        .into_iter()
        .flatten()
        .flatten()
        // Only photos: videos are not looked at.
        .filter(|(_, name, ..)| crate::folder::kind_of(name).is_some_and(|k| !k.is_video()))
        .map(|(folder, name, size, mtime)| (Path::new(&folder).join(name), size, mtime))
        .collect();
    if let Some(first) = first {
        // Stable: the open folder's photos first, each part in its order.
        out.sort_by_key(|(path, ..)| !path.starts_with(first));
    }
    out
}

/// Stores what was seen in a photo (nothing is an answer too).
pub fn put(index: &Index, path: &Path, size: i64, mtime: i64, ids: &[String]) {
    let (Some(folder), Some(name)) = (path.parent().map(|f| f.to_string_lossy().into_owned()), path.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    let _ = index.db().execute(
        "INSERT INTO labels (folder, name, size, mtime, ids) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (folder, name) DO UPDATE SET size = ?3, mtime = ?4, ids = ?5",
        params![folder, name, size, mtime, ids.join(" ")],
    );
}

/// The valid labels of the photos in `folder` (not below), by name.
pub fn in_folder(index: &Index, folder: &Path) -> HashMap<String, Vec<String>> {
    let db = index.db();
    let Ok(mut statement) = db.prepare_cached(
        "SELECT l.name, l.ids FROM labels l JOIN photos p
         ON p.folder = l.folder AND p.name = l.name AND p.size = l.size AND p.mtime = l.mtime
         WHERE l.folder = ?1 AND l.ids != ''",
    ) else {
        return HashMap::new();
    };
    statement
        .query_map(params![folder.to_string_lossy()], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map(|rows| rows.flatten().map(|(name, ids)| (name, split(&ids))).collect())
        .unwrap_or_default()
}

/// The valid labels of the photos in `roots` and below, by path.
pub fn under(index: &Index, roots: &[PathBuf]) -> HashMap<PathBuf, Vec<String>> {
    let db = index.db();
    let Ok(mut statement) = db.prepare_cached(
        "SELECT l.folder, l.name, l.ids FROM labels l JOIN photos p
         ON p.folder = l.folder AND p.name = l.name AND p.size = l.size AND p.mtime = l.mtime
         WHERE (l.folder = ?1 OR substr(l.folder, 1, length(?2)) = ?2) AND l.ids != ''",
    ) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    for root in roots {
        let (a, b) = root_args(root);
        let rows = statement.query_map(params![a, b], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
        });
        for (folder, name, ids) in rows.into_iter().flatten().flatten() {
            out.insert(Path::new(&folder).join(name), split(&ids));
        }
    }
    out
}

/// The valid labels of `paths`, for albums and other collections.
pub fn of(index: &Index, paths: &[PathBuf]) -> HashMap<PathBuf, Vec<String>> {
    let folders: HashSet<&Path> = paths.iter().filter_map(|p| p.parent()).collect();
    let wanted: HashSet<&PathBuf> = paths.iter().collect();
    let mut out = HashMap::new();
    for folder in folders {
        for (name, ids) in in_folder(index, folder) {
            let path = folder.join(name);
            if wanted.contains(&path) {
                out.insert(path, ids);
            }
        }
    }
    out
}

/// Labels of photos the index no longer knows go too.
pub fn prune(index: &Index) {
    let _ = index
        .db()
        .execute("DELETE FROM labels WHERE NOT EXISTS (SELECT 1 FROM photos p WHERE p.folder = labels.folder AND p.name = labels.name)", []);
}

/// Switched off: every label leaves the cache.
pub fn forget_all(index: &Index) {
    let _ = index.db().execute("DELETE FROM labels", []);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_labels_until_the_photo_changes_or_goes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"photo").unwrap();
        std::fs::write(dir.path().join("b.jpg"), b"photo").unwrap();
        std::fs::write(dir.path().join("c.mov"), b"video").unwrap();
        let index = Index::in_memory();
        index.refresh(dir.path(), &|_| crate::index::Meta::default(), |_| {});
        let todo = pending(&index, None);
        assert_eq!(todo.len(), 2, "no videos");
        let (a, size, mtime) = todo[0].clone();
        put(&index, &a, size, mtime, &["dog".into(), "animal".into()]);
        let (b, size_b, mtime_b) = todo[1].clone();
        put(&index, &b, size_b, mtime_b, &[]);
        assert!(pending(&index, None).is_empty(), "looked at once, also when nothing was seen");
        assert_eq!(in_folder(&index, dir.path())["a.jpg"], ["dog", "animal"]);
        assert!(!in_folder(&index, dir.path()).contains_key("b.jpg"));
        assert_eq!(under(&index, &[dir.path().to_path_buf()])[&a], ["dog", "animal"]);
        assert_eq!(of(&index, std::slice::from_ref(&a))[&a], ["dog", "animal"]);

        // Changed: not valid any more, and looked at again.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&a, b"another photo").unwrap();
        index.refresh(dir.path(), &|_| crate::index::Meta::default(), |_| {});
        assert!(in_folder(&index, dir.path()).is_empty());
        assert_eq!(pending(&index, None).len(), 1);

        // Gone: pruned.
        std::fs::remove_file(&a).unwrap();
        index.refresh(dir.path(), &|_| crate::index::Meta::default(), |_| {});
        prune(&index);
        assert_eq!(index.db().query_row("SELECT count(*) FROM labels", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        forget_all(&index);
        assert_eq!(pending(&index, None).len(), 1);
    }

    #[test]
    fn the_open_folder_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["a", "b"] {
            std::fs::create_dir(dir.path().join(sub)).unwrap();
            std::fs::write(dir.path().join(sub).join("x.jpg"), b"photo").unwrap();
        }
        let index = Index::in_memory();
        for sub in ["a", "b"] {
            index.refresh(&dir.path().join(sub), &|_| crate::index::Meta::default(), |_| {});
        }
        let b = dir.path().join("b");
        assert_eq!(pending(&index, Some(&b))[0].0, b.join("x.jpg"));
    }
}
