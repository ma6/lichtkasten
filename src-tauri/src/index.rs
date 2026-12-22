//! The index (docs/plaene/ordnen-bearbeiten.md, building block A): what
//! Lichtkasten has read from photos and sidecars, in SQLite under
//! ~/Library/Caches/<identifier>/index.sqlite. It spares opening 50,000
//! files again for the capture date (sorting, #13, and search, #17), and it
//! knows tags and albums across folders (#16, #19).
//!
//! It is only a cache: files and sidecars are the truth. A missing or
//! broken database is deleted and built again; nothing gets lost.
//!
//! A worker thread fills it in the background, the open folder first, then
//! the saved and recent ones. Each row remembers size and modification
//! time; a photo is read again only when those change.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::UNIX_EPOCH;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::xmp::Album;

/// Sent to the main window with capture dates read in the background.
pub const UPDATED_EVENT: &str = "index://updated";
/// Sent when the albums or tags known across folders may have changed.
pub const ALBUMS_EVENT: &str = "index://albums";

const SCHEMA_VERSION: i64 = 2;
/// Capture dates go out in batches of this many.
const BATCH: usize = 200;

/// What the index knows about one photo's file (not its sidecar).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub size: u64,
    pub mtime: u64,
    /// `2023-08-12T14:32:10`, as the camera's clock said.
    pub taken: Option<String>,
}

/// A capture date for the open folder's grid.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Taken {
    pub name: String,
    pub taken: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Updated {
    pub folder: String,
    pub entries: Vec<Taken>,
}

/// An album with the number of photos in it (#19).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumInfo {
    pub id: String,
    pub name: String,
    pub count: usize,
}

/// A tag with how often it is used, for suggestions (#16).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagInfo {
    pub tag: String,
    pub count: usize,
}

pub struct Index {
    db: Mutex<Connection>,
    queue: Mutex<VecDeque<PathBuf>>,
    wake: Condvar,
}

impl Index {
    /// Opens the database at `file`, building it again if it is broken.
    pub fn open(file: &Path) -> Index {
        let db = open_db(file).unwrap_or_else(|_| {
            // Broken or from a future version: start over, it is a cache.
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", file.display()));
            }
            open_db(file).unwrap_or_else(|_| memory_db())
        });
        Index { db: Mutex::new(db), queue: Mutex::new(VecDeque::new()), wake: Condvar::new() }
    }

    #[cfg(test)]
    pub fn in_memory() -> Index {
        Index { db: Mutex::new(memory_db()), queue: Mutex::new(VecDeque::new()), wake: Condvar::new() }
    }

    /// Capture dates of a folder's photos that are still valid.
    pub fn headers(&self, folder: &Path) -> HashMap<String, Header> {
        let db = self.db.lock().unwrap();
        let mut out = HashMap::new();
        let Ok(mut statement) = db.prepare_cached("SELECT name, size, mtime, taken FROM photos WHERE folder = ?1")
        else {
            return out;
        };
        let rows = statement.query_map(params![folder.to_string_lossy()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Header { size: row.get::<_, i64>(1)? as u64, mtime: row.get::<_, i64>(2)? as u64, taken: row.get(3)? },
            ))
        });
        if let Ok(rows) = rows {
            out.extend(rows.flatten());
        }
        out
    }

    fn put_header(&self, folder: &Path, name: &str, header: &Header) {
        let db = self.db.lock().unwrap();
        let _ = db.execute(
            "INSERT INTO photos (folder, name, size, mtime, taken) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (folder, name) DO UPDATE SET size = ?3, mtime = ?4, taken = ?5",
            params![folder.to_string_lossy(), name, header.size as i64, header.mtime as i64, header.taken],
        );
    }

    /// What "Tidy Up" measured for `path`, if still valid for this size,
    /// modification time and way of measuring.
    pub fn analysis(&self, path: &Path, size: u64, mtime: u64, version: i64) -> Option<crate::cleanup::measure::Analysis> {
        let (folder, name) = (path.parent()?.to_string_lossy(), path.file_name()?.to_string_lossy());
        let db = self.db.lock().unwrap();
        db.query_row(
            "SELECT sharpness, brightness, dark, bright, faces, aesthetics, utility, print FROM analysis
             WHERE folder = ?1 AND name = ?2 AND size = ?3 AND mtime = ?4 AND version = ?5",
            params![folder, name, size as i64, mtime as i64, version],
            |row| {
                Ok(crate::cleanup::measure::Analysis {
                    sharpness: row.get(0)?,
                    brightness: row.get(1)?,
                    dark: row.get(2)?,
                    bright: row.get(3)?,
                    faces: row.get(4)?,
                    aesthetics: row.get(5)?,
                    utility: row.get(6)?,
                    print: crate::cleanup::print_of(&row.get::<_, Vec<u8>>(7)?),
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn put_analysis(&self, path: &Path, size: u64, mtime: u64, version: i64, a: &crate::cleanup::measure::Analysis) {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return };
        let db = self.db.lock().unwrap();
        let _ = db.execute(
            "INSERT OR REPLACE INTO analysis
             (folder, name, size, mtime, version, sharpness, brightness, dark, bright, faces, aesthetics, utility, print)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                folder.to_string_lossy(),
                name.to_string_lossy(),
                size as i64,
                mtime as i64,
                version,
                a.sharpness,
                a.brightness,
                a.dark,
                a.bright,
                a.faces,
                a.aesthetics,
                a.utility,
                crate::cleanup::print_bytes(&a.print)
            ],
        );
    }

    /// Stores what a photo's sidecar says (tags and albums).
    pub fn put_sidecar(&self, folder: &Path, name: &str, tags: &[String], albums: &[Album], sidecar_mtime: Option<u64>) {
        let db = self.db.lock().unwrap();
        let tags = serde_json::to_string(tags).unwrap_or_else(|_| "[]".into());
        let albums = serde_json::to_string(albums).unwrap_or_else(|_| "[]".into());
        let _ = db.execute(
            "INSERT INTO photos (folder, name, size, mtime, tags, albums, sidecar_mtime) VALUES (?1, ?2, -1, -1, ?3, ?4, ?5)
             ON CONFLICT (folder, name) DO UPDATE SET tags = ?3, albums = ?4, sidecar_mtime = ?5",
            params![folder.to_string_lossy(), name, tags, albums, sidecar_mtime.map(|m| m as i64)],
        );
    }

    fn sidecar_mtimes(&self, folder: &Path) -> HashMap<String, Option<u64>> {
        let db = self.db.lock().unwrap();
        let mut out = HashMap::new();
        if let Ok(mut statement) = db.prepare_cached("SELECT name, sidecar_mtime FROM photos WHERE folder = ?1")
            && let Ok(rows) = statement.query_map(params![folder.to_string_lossy()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?.map(|m| m as u64)))
            })
        {
            out.extend(rows.flatten());
        }
        out
    }

    /// Forgets photos of `folder` that are no longer there; returns how many.
    fn keep_only(&self, folder: &Path, present: &HashSet<String>) -> usize {
        let known: Vec<String> = self.headers(folder).into_keys().collect();
        let db = self.db.lock().unwrap();
        let mut gone = 0;
        for name in known.iter().filter(|n| !present.contains(*n)) {
            gone += db
                .execute("DELETE FROM photos WHERE folder = ?1 AND name = ?2", params![folder.to_string_lossy(), name])
                .unwrap_or(0);
        }
        gone
    }

    /// All albums known across folders, by name.
    pub fn albums(&self) -> Vec<AlbumInfo> {
        let mut counts: HashMap<String, AlbumInfo> = HashMap::new();
        for (_, _, albums) in self.with_lists("albums") {
            for album in serde_json::from_str::<Vec<Album>>(&albums).unwrap_or_default() {
                counts
                    .entry(album.id.clone())
                    .and_modify(|a| a.count += 1)
                    .or_insert(AlbumInfo { id: album.id, name: album.name, count: 1 });
            }
        }
        let mut list: Vec<AlbumInfo> = counts.into_values().collect();
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
        list
    }

    /// Paths of the photos in an album.
    pub fn album_members(&self, id: &str) -> Vec<PathBuf> {
        self.with_lists("albums")
            .into_iter()
            .filter(|(_, _, albums)| serde_json::from_str::<Vec<Album>>(albums).unwrap_or_default().iter().any(|a| a.id == id))
            .map(|(folder, name, _)| Path::new(&folder).join(name))
            .collect()
    }

    /// Every tag in use, the most used first.
    pub fn tags(&self) -> Vec<TagInfo> {
        let mut counts: HashMap<String, TagInfo> = HashMap::new();
        for (_, _, tags) in self.with_lists("tags") {
            for tag in serde_json::from_str::<Vec<String>>(&tags).unwrap_or_default() {
                counts
                    .entry(tag.to_lowercase())
                    .and_modify(|t| t.count += 1)
                    .or_insert(TagInfo { tag, count: 1 });
            }
        }
        let mut list: Vec<TagInfo> = counts.into_values().collect();
        list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.to_lowercase().cmp(&b.tag.to_lowercase())));
        list
    }

    /// (folder, name, JSON list) of the rows whose `column` is not empty.
    fn with_lists(&self, column: &str) -> Vec<(String, String, String)> {
        let db = self.db.lock().unwrap();
        let sql = format!("SELECT folder, name, {column} FROM photos WHERE {column} != '[]'");
        let Ok(mut statement) = db.prepare(&sql) else { return Vec::new() };
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Reads `folder` in the background, before what is already waiting.
    pub fn read_first(&self, folder: PathBuf) {
        let mut queue = self.queue.lock().unwrap();
        queue.retain(|f| f != &folder);
        queue.push_front(folder);
        self.wake.notify_one();
    }

    /// Reads `folder` in the background after what is already waiting.
    pub fn read_later(&self, folder: PathBuf) {
        let mut queue = self.queue.lock().unwrap();
        if !queue.contains(&folder) {
            queue.push_back(folder);
            self.wake.notify_one();
        }
    }

    fn next(&self) -> PathBuf {
        let mut queue = self.queue.lock().unwrap();
        loop {
            if let Some(folder) = queue.pop_front() {
                return folder;
            }
            queue = self.wake.wait(queue).unwrap();
        }
    }

    /// Brings `folder` up to date: capture dates of new or changed photos,
    /// tags and albums of changed sidecars. `taken` reads a photo's date.
    pub fn refresh(
        &self,
        folder: &Path,
        taken: &dyn Fn(&Path) -> Option<String>,
        mut emit: impl FnMut(Vec<Taken>),
    ) -> bool {
        let read = match std::fs::read_dir(folder) {
            Ok(read) => read,
            Err(e) => {
                // A folder that is gone takes its rows along; one that is
                // only unreachable (unmounted disk) keeps them.
                if e.kind() == std::io::ErrorKind::NotFound && folder.parent().is_some_and(Path::exists) {
                    return self.keep_only(folder, &HashSet::new()) > 0;
                }
                return false;
            }
        };
        let mut photos = Vec::new();
        let mut names = HashSet::new();
        for entry in read.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            if name.starts_with('.') {
                continue;
            }
            names.insert(name.to_lowercase());
            let Some(kind) = crate::folder::kind_of(&name) else { continue };
            let Ok(meta) = std::fs::metadata(entry.path()) else { continue };
            if !meta.is_file() {
                continue;
            }
            photos.push((name, kind, meta.len(), mtime_of(&meta)));
        }
        let known = self.headers(folder);
        let sidecars = self.sidecar_mtimes(folder);
        let mut albums_changed = false;
        let mut batch = Vec::new();
        for (name, kind, size, mtime) in &photos {
            let current = known.get(name).filter(|h| h.size == *size && h.mtime == *mtime);
            if current.is_none() {
                let date = if kind.is_video() { None } else { taken(&folder.join(name)) };
                self.put_header(folder, name, &Header { size: *size, mtime: *mtime, taken: date.clone() });
                batch.push(Taken { name: name.clone(), taken: date });
                if batch.len() == BATCH {
                    emit(std::mem::take(&mut batch));
                }
            }
            if kind.is_video() {
                continue;
            }
            // Sidecars: read again when their modification time changed.
            let sidecar = sidecar_of(folder, name, &names);
            let sidecar_mtime = sidecar.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| mtime_of(&m));
            if sidecars.get(name).copied().flatten() != sidecar_mtime {
                let fields = crate::sidecar::fields_of(folder, name);
                albums_changed |= !fields.albums.is_empty() || !fields.tags.is_empty();
                self.put_sidecar(folder, name, &fields.tags, &fields.albums, sidecar_mtime);
            }
        }
        if !batch.is_empty() {
            emit(batch);
        }
        let present: HashSet<String> = photos.into_iter().map(|(name, ..)| name).collect();
        // Photos that went away may have been in albums.
        albums_changed |= self.keep_only(folder, &present) > 0;
        albums_changed
    }
}

fn open_db(file: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let db = Connection::open(file)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    migrate(&db)?;
    Ok(db)
}

fn memory_db() -> Connection {
    let db = Connection::open_in_memory().expect("SQLite in memory");
    migrate(&db).expect("schema in memory");
    db
}

fn migrate(db: &Connection) -> rusqlite::Result<()> {
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version == SCHEMA_VERSION {
        // A quick check that it is really ours and readable.
        db.query_row("SELECT count(*) FROM photos", [], |row| row.get::<_, i64>(0)).optional()?;
        return Ok(());
    }
    if version == 0 {
        db.execute_batch(
            "CREATE TABLE photos (
                folder TEXT NOT NULL,
                name TEXT NOT NULL,
                size INTEGER NOT NULL,
                mtime INTEGER NOT NULL,
                taken TEXT,
                tags TEXT NOT NULL DEFAULT '[]',
                albums TEXT NOT NULL DEFAULT '[]',
                sidecar_mtime INTEGER,
                PRIMARY KEY (folder, name)
            );",
        )?;
    } else if version != 1 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    // Version 2: what "Tidy Up" measured (#42, #43, cleanup/mod.rs).
    db.execute_batch(
        "CREATE TABLE analysis (
            folder TEXT NOT NULL,
            name TEXT NOT NULL,
            size INTEGER NOT NULL,
            mtime INTEGER NOT NULL,
            version INTEGER NOT NULL,
            sharpness REAL NOT NULL,
            brightness REAL NOT NULL,
            dark REAL NOT NULL,
            bright REAL NOT NULL,
            faces REAL,
            aesthetics REAL,
            utility INTEGER NOT NULL,
            print BLOB NOT NULL,
            PRIMARY KEY (folder, name)
        );
        PRAGMA user_version = 2;",
    )
}

fn mtime_of(meta: &std::fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

/// The sidecar a photo has, own first (names compared without case).
fn sidecar_of(folder: &Path, name: &str, lower_names: &HashSet<String>) -> Option<PathBuf> {
    let lower = name.to_lowercase();
    if lower_names.contains(&format!("{lower}.xmp")) {
        return Some(crate::sidecar::own_path(folder, name));
    }
    let (stem, _) = lower.rsplit_once('.')?;
    lower_names.contains(&format!("{stem}.xmp")).then(|| crate::sidecar::foreign_path(folder, name)).flatten()
}

/// Starts the worker; call once in setup.
pub fn start(app: &AppHandle) -> tauri::Result<Arc<Index>> {
    let file = app.path().app_cache_dir()?.join("index.sqlite");
    let index = Arc::new(Index::open(&file));
    let worker = Arc::clone(&index);
    let handle = app.clone();
    std::thread::Builder::new().name("index".into()).spawn(move || {
        let backend = crate::thumbs::backend::system();
        let taken = |path: &Path| backend.info(path).and_then(|i| i.taken);
        loop {
            let folder = worker.next();
            let name = folder.to_string_lossy().into_owned();
            let albums = worker.refresh(&folder, &taken, |entries| {
                let _ = handle.emit_to("main", UPDATED_EVENT, Updated { folder: name.clone(), entries });
            });
            if albums {
                let _ = handle.emit_to("main", ALBUMS_EVENT, ());
            }
        }
    })?;
    Ok(index)
}

/// Queues the saved and recent folders, to know their albums and tags.
pub fn read_known(app: &AppHandle) {
    let Some(index) = app.try_state::<Arc<Index>>() else { return };
    for path in crate::saved::load(app).into_iter().chain(crate::recent::load(app)) {
        index.read_later(PathBuf::from(path));
    }
}

/// After Lichtkasten changed sidecars: store what they say now.
pub fn sidecars_changed<'a>(app: &AppHandle, folder: &Path, names: impl Iterator<Item = &'a str>) {
    let Some(index) = app.try_state::<Arc<Index>>() else { return };
    for name in names {
        // With subfolders (#14) a name can be `2023/IMG_1.jpg`.
        let (dir, file) = crate::folder::split_name(folder, name);
        let fields = crate::sidecar::fields_of(&dir, &file);
        let mtime = std::fs::metadata(crate::sidecar::own_path(&dir, &file)).ok().map(|m| mtime_of(&m));
        index.put_sidecar(&dir, &file, &fields.tags, &fields.albums, mtime);
    }
    let _ = app.emit_to("main", ALBUMS_EVENT, ());
}

#[tauri::command]
pub fn known_tags(index: tauri::State<'_, Arc<Index>>) -> Vec<TagInfo> {
    index.tags()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_index_of_version_1_gains_the_tidy_up_table() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE photos (folder TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL,
             mtime INTEGER NOT NULL, taken TEXT, tags TEXT NOT NULL DEFAULT '[]',
             albums TEXT NOT NULL DEFAULT '[]', sidecar_mtime INTEGER, PRIMARY KEY (folder, name));
             INSERT INTO photos (folder, name, size, mtime) VALUES ('/a', '1.jpg', 1, 2);
             PRAGMA user_version = 1;",
        )
        .unwrap();
        migrate(&db).unwrap();
        let photos: i64 = db.query_row("SELECT count(*) FROM photos", [], |r| r.get(0)).unwrap();
        let analysis: i64 = db.query_row("SELECT count(*) FROM analysis", [], |r| r.get(0)).unwrap();
        assert_eq!((photos, analysis), (1, 0), "dates kept, new table empty");
        migrate(&db).unwrap();
    }

    fn photo(dir: &Path, name: &str) {
        std::fs::write(dir.join(name), b"photo").unwrap();
    }

    #[test]
    fn reads_capture_dates_once() {
        let dir = tempfile::tempdir().unwrap();
        photo(dir.path(), "a.jpg");
        photo(dir.path(), "b.mov");
        let index = Index::in_memory();
        let reads = std::cell::Cell::new(0);
        let taken = |_: &Path| {
            reads.set(reads.get() + 1);
            Some("2023-08-12T14:32:10".to_owned())
        };
        let mut sent = Vec::new();
        index.refresh(dir.path(), &taken, |batch| sent.extend(batch));
        assert_eq!(reads.get(), 1, "videos are not opened");
        assert_eq!(sent.len(), 2);
        assert_eq!(index.headers(dir.path())["a.jpg"].taken.as_deref(), Some("2023-08-12T14:32:10"));

        let mut again = Vec::new();
        index.refresh(dir.path(), &taken, |batch| again.extend(batch));
        assert_eq!(reads.get(), 1, "unchanged photos are not read again");
        assert!(again.is_empty());
    }

    #[test]
    fn forgets_photos_that_are_gone() {
        let dir = tempfile::tempdir().unwrap();
        photo(dir.path(), "a.jpg");
        photo(dir.path(), "b.jpg");
        let index = Index::in_memory();
        index.refresh(dir.path(), &|_| None, |_| {});
        std::fs::remove_file(dir.path().join("b.jpg")).unwrap();
        index.refresh(dir.path(), &|_| None, |_| {});
        assert_eq!(index.headers(dir.path()).into_keys().collect::<Vec<_>>(), ["a.jpg"]);
    }

    #[test]
    fn knows_albums_and_tags_across_folders() {
        let one = tempfile::tempdir().unwrap();
        let two = tempfile::tempdir().unwrap();
        photo(one.path(), "a.jpg");
        photo(two.path(), "b.jpg");
        let summer = Album { id: "s1".into(), name: "Sommer".into() };
        crate::sidecar::apply(one.path(), "a.jpg", &crate::sidecar::Change::AddAlbum { album: summer.clone() }).unwrap();
        crate::sidecar::apply(two.path(), "b.jpg", &crate::sidecar::Change::AddAlbum { album: summer }).unwrap();
        crate::sidecar::apply(two.path(), "b.jpg", &crate::sidecar::Change::AddTag { tag: "Meer".into() }).unwrap();
        let index = Index::in_memory();
        index.refresh(one.path(), &|_| None, |_| {});
        index.refresh(two.path(), &|_| None, |_| {});
        assert_eq!(index.albums(), [AlbumInfo { id: "s1".into(), name: "Sommer".into(), count: 2 }]);
        let mut members = index.album_members("s1");
        members.sort();
        let mut expected = vec![one.path().join("a.jpg"), two.path().join("b.jpg")];
        expected.sort();
        assert_eq!(members, expected);
        assert_eq!(index.tags(), [TagInfo { tag: "Meer".into(), count: 1 }]);
    }

    #[test]
    fn a_broken_database_is_built_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("index.sqlite");
        std::fs::write(&file, b"this is not a database").unwrap();
        let index = Index::open(&file);
        photo(dir.path(), "a.jpg");
        index.refresh(dir.path(), &|_| Some("2020-01-01T00:00:00".into()), |_| {});
        assert_eq!(index.headers(dir.path()).len(), 1);
        drop(index);
        let again = Index::open(&file);
        assert_eq!(again.headers(dir.path()).len(), 1, "kept between runs");
    }
}
