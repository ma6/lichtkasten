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

const SCHEMA_VERSION: i64 = 9;
/// Capture dates go out in batches of this many.
const BATCH: usize = 200;

/// What the index knows about one photo's file (not its sidecar).
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub size: u64,
    pub mtime: u64,
    /// `2023-08-12T14:32:10`, as the camera's clock said.
    pub taken: Option<String>,
    /// Where it was taken (#29), degrees.
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// A Motion Photo with a video inside (#86).
    pub motion: bool,
}

/// What the worker reads from a photo's file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub taken: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

/// A photo of the photo folders, for the timeline (#31) and the map (#29).
#[derive(Clone, Debug, PartialEq)]
pub struct Indexed {
    pub path: PathBuf,
    pub mtime: u64,
    pub taken: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub motion: bool,
}

/// A capture date for the open folder's grid.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Taken {
    pub name: String,
    pub taken: Option<String>,
    /// Where it was taken (#85), worked out from the coordinates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::places::Place>,
    /// A Motion Photo (#86).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub motion: bool,
    /// What Vision saw in it (#84), `dog`, `beach`; empty until looked at.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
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
        let Ok(mut statement) =
            db.prepare_cached("SELECT name, size, mtime, taken, lat, lon, motion FROM photos WHERE folder = ?1")
        else {
            return out;
        };
        let rows = statement.query_map(params![folder.to_string_lossy()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Header {
                    size: row.get::<_, i64>(1)? as u64,
                    mtime: row.get::<_, i64>(2)? as u64,
                    taken: row.get(3)?,
                    lat: row.get(4)?,
                    lon: row.get(5)?,
                    motion: row.get::<_, Option<i64>>(6)?.unwrap_or(0) > 0,
                },
            ))
        });
        if let Ok(rows) = rows {
            out.extend(rows.flatten());
        }
        out
    }

    /// Writes the headers of photos in `folder`, all in one transaction.
    fn put_headers<'a>(&self, folder: &Path, headers: impl Iterator<Item = (&'a str, &'a Header)>) {
        let mut db = self.db.lock().unwrap();
        let Ok(tx) = db.transaction() else { return };
        {
            let Ok(mut statement) = tx.prepare_cached(
                "INSERT INTO photos (folder, name, size, mtime, taken, lat, lon, motion) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (folder, name) DO UPDATE SET size = ?3, mtime = ?4, taken = ?5, lat = ?6, lon = ?7, motion = ?8",
            ) else {
                return;
            };
            let folder = folder.to_string_lossy();
            for (name, header) in headers {
                let _ = statement.execute(params![
                    folder,
                    name,
                    header.size as i64,
                    header.mtime as i64,
                    header.taken,
                    header.lat,
                    header.lon,
                    header.motion as i64
                ]);
            }
        }
        let _ = tx.commit();
    }

    /// The photos and videos in `roots` and every folder below them that
    /// the index has read (the timeline, #31, and the map, #29).
    pub fn photos_under(&self, roots: &[PathBuf]) -> Vec<Indexed> {
        let db = self.db.lock().unwrap();
        let Ok(mut statement) = db.prepare_cached(
            "SELECT folder, name, mtime, taken, lat, lon, motion FROM photos
             WHERE folder = ?1 OR substr(folder, 1, length(?2)) = ?2",
        ) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for root in roots {
            let root_text = root.to_string_lossy().trim_end_matches('/').to_owned();
            let below = format!("{root_text}/");
            let rows = statement.query_map(params![root_text, below], |row| {
                let folder: String = row.get(0)?;
                let name: String = row.get(1)?;
                Ok(Indexed {
                    path: Path::new(&folder).join(name),
                    mtime: row.get::<_, i64>(2)? as u64,
                    taken: row.get(3)?,
                    lat: row.get(4)?,
                    lon: row.get(5)?,
                    motion: row.get::<_, Option<i64>>(6)?.unwrap_or(0) > 0,
                })
            });
            if let Ok(rows) = rows {
                // Nested photo folders: each photo once.
                out.extend(rows.flatten().filter(|p| seen.insert(p.path.clone())));
            }
        }
        out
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

    /// Stores what a photo's sidecar says (tags, albums, named faces).
    pub fn put_sidecar(&self, folder: &Path, name: &str, fields: &crate::xmp::Fields, sidecar_mtime: Option<u64>) {
        let db = self.db.lock().unwrap();
        let tags = serde_json::to_string(&fields.tags).unwrap_or_else(|_| "[]".into());
        let albums = serde_json::to_string(&fields.albums).unwrap_or_else(|_| "[]".into());
        let faces: Vec<&crate::xmp::Region> =
            fields.regions.iter().filter(|r| r.kind == "Face" && !r.name.trim().is_empty()).collect();
        let regions = serde_json::to_string(&faces).unwrap_or_else(|_| "[]".into());
        let _ = db.execute(
            "INSERT INTO photos (folder, name, size, mtime, tags, albums, regions, sidecar_mtime)
             VALUES (?1, ?2, -1, -1, ?3, ?4, ?5, ?6)
             ON CONFLICT (folder, name) DO UPDATE SET tags = ?3, albums = ?4, regions = ?5, sidecar_mtime = ?6",
            params![folder.to_string_lossy(), name, tags, albums, regions, sidecar_mtime.map(|m| m as i64)],
        );
    }

    /// The named faces of the photos in `roots` and below (#28).
    pub fn regions_under(&self, roots: &[PathBuf]) -> Vec<(PathBuf, Vec<crate::xmp::Region>)> {
        let db = self.db.lock().unwrap();
        let Ok(mut statement) = db.prepare_cached(
            "SELECT folder, name, regions FROM photos WHERE regions != '[]'
             AND (folder = ?1 OR substr(folder, 1, length(?2)) = ?2)",
        ) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for root in roots {
            let root_text = root.to_string_lossy().trim_end_matches('/').to_owned();
            let rows = statement.query_map(params![root_text, format!("{root_text}/")], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
            });
            for (folder, name, regions) in rows.into_iter().flatten().flatten() {
                let path = Path::new(&folder).join(name);
                if seen.insert(path.clone()) {
                    out.push((path, serde_json::from_str(&regions).unwrap_or_default()));
                }
            }
        }
        out
    }

    /// The database, for the faces (#28, faces/store.rs).
    /// Size and modification time of an original when it was sorted in
    /// (#59) and stayed where it was.
    pub fn intake_done(&self, path: &Path) -> Option<(u64, u64)> {
        let db = self.db();
        db.query_row(
            "SELECT size, mtime FROM intake_done WHERE path = ?1",
            [path.to_string_lossy()],
            |row| Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64)),
        )
        .ok()
    }

    pub fn put_intake_done(&self, path: &Path, (size, mtime): (u64, u64)) {
        let db = self.db();
        let _ = db.execute(
            "INSERT INTO intake_done (path, size, mtime) VALUES (?1, ?2, ?3)
             ON CONFLICT (path) DO UPDATE SET size = ?2, mtime = ?3",
            rusqlite::params![path.to_string_lossy(), size as i64, mtime as i64],
        );
    }

    pub(crate) fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap()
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
    /// Date and place the index knows for these photos, and whether each is a Motion Photo.
    pub fn known_of(&self, paths: &[PathBuf]) -> std::collections::HashMap<PathBuf, (Meta, bool)> {
        let db = self.db.lock().unwrap();
        let Ok(mut statement) =
            db.prepare_cached("SELECT taken, lat, lon, motion FROM photos WHERE folder = ?1 AND name = ?2")
        else {
            return Default::default();
        };
        paths
            .iter()
            .filter_map(|path| {
                let folder = path.parent()?.to_string_lossy().into_owned();
                let name = path.file_name()?.to_str()?;
                let meta = statement
                    .query_row(params![folder, name], |row| {
                        let meta = Meta { taken: row.get(0)?, lat: row.get(1)?, lon: row.get(2)? };
                        Ok((meta, row.get::<_, Option<i64>>(3)?.unwrap_or(0) > 0))
                    })
                    .optional()
                    .ok()??;
                Some((path.clone(), meta))
            })
            .collect()
    }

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
    /// tags and albums of changed sidecars. `read_meta` reads a photo's date and place.
    pub fn refresh(
        &self,
        folder: &Path,
        read_meta: &(dyn Fn(&Path) -> Meta + Sync),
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
        let mut stale = Vec::new();
        for (name, kind, size, mtime) in &photos {
            if !known.get(name).is_some_and(|h| h.size == *size && h.mtime == *mtime) {
                stale.push((name, *kind, *size, *mtime));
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
                self.put_sidecar(folder, name, &fields, sidecar_mtime);
            }
        }
        // New or changed photos, a batch at a time: read side by side, then
        // written in one transaction (#87). One by one, a cold folder of
        // 50,000 photos took 12 s, half of it for single commits.
        for chunk in stale.chunks(BATCH) {
            let headers = read_parallel(chunk, |&(name, kind, size, mtime)| {
                let path = folder.join(name);
                let meta = if kind.is_video() { Meta::default() } else { read_meta(&path) };
                let motion = !kind.is_video() && crate::motion::embedded_video(&path).is_some();
                Header { size, mtime, taken: meta.taken, lat: meta.lat, lon: meta.lon, motion }
            });
            self.put_headers(folder, chunk.iter().map(|(name, ..)| name.as_str()).zip(&headers));
            emit(
                chunk
                    .iter()
                    .zip(headers)
                    .map(|((name, ..), h)| Taken {
                        name: (*name).clone(),
                        place: crate::places::place_at(h.lat, h.lon),
                        taken: h.taken,
                        motion: h.motion,
                        labels: Vec::new(),
                    })
                    .collect(),
            );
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
    if version > SCHEMA_VERSION {
        return Err(rusqlite::Error::InvalidQuery);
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
                lat REAL,
                lon REAL,
                regions TEXT NOT NULL DEFAULT '[]',
                motion INTEGER,
                PRIMARY KEY (folder, name)
            );",
        )?;
    }
    if version <= 1 {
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
            );",
        )?;
    }
    if (1..=2).contains(&version) {
        // Version 3: where photos were taken (#29). Known photos are read
        // once more for it; a cache, it only costs time.
        db.execute_batch(
            "ALTER TABLE photos ADD COLUMN lat REAL;
             ALTER TABLE photos ADD COLUMN lon REAL;
             UPDATE photos SET mtime = 0;",
        )?;
    }
    if (1..=3).contains(&version) {
        // Version 4: named faces from the sidecars (#28), read once more.
        db.execute_batch(
            "ALTER TABLE photos ADD COLUMN regions TEXT NOT NULL DEFAULT '[]';
             UPDATE photos SET sidecar_mtime = -1 WHERE sidecar_mtime IS NOT NULL;",
        )?;
    }
    // Faces found on the device (#28, faces/store.rs).
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS face_scans (
            folder TEXT NOT NULL,
            name TEXT NOT NULL,
            size INTEGER NOT NULL,
            mtime INTEGER NOT NULL,
            PRIMARY KEY (folder, name)
        );
        CREATE TABLE IF NOT EXISTS faces (
            folder TEXT NOT NULL,
            name TEXT NOT NULL,
            idx INTEGER NOT NULL,
            x REAL NOT NULL,
            y REAL NOT NULL,
            w REAL NOT NULL,
            h REAL NOT NULL,
            quality REAL NOT NULL,
            print BLOB NOT NULL,
            PRIMARY KEY (folder, name, idx)
        );
        CREATE TABLE IF NOT EXISTS labels (
            folder TEXT NOT NULL,
            name TEXT NOT NULL,
            size INTEGER NOT NULL,
            mtime INTEGER NOT NULL,
            ids TEXT NOT NULL,
            PRIMARY KEY (folder, name)
        );
        CREATE TABLE IF NOT EXISTS intake_done (
            path TEXT PRIMARY KEY,
            size INTEGER NOT NULL,
            mtime INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS face_rejects (
            folder TEXT NOT NULL,
            name TEXT NOT NULL,
            idx INTEGER NOT NULL,
            person TEXT NOT NULL,
            PRIMARY KEY (folder, name, idx, person)
        );",
    )?;
    if version == 4 {
        // Version 5: faces compared with the face model (#50); prints of
        // the old kind do not fit, so every photo is looked at once more.
        // Names stay in the sidecars.
        db.execute_batch("DELETE FROM faces; DELETE FROM face_scans; DELETE FROM face_rejects;")?;
    }
    if version == 5 {
        // Version 6: photos that came out without faces are looked at once
        // more; a model failure could leave whole years empty (#50).
        db.execute_batch(
            "DELETE FROM face_scans WHERE NOT EXISTS
             (SELECT 1 FROM faces f WHERE f.folder = face_scans.folder AND f.name = face_scans.name);",
        )?;
    }
    if (1..=7).contains(&version) {
        // Version 8: Motion Photos (#86). JPEGs are looked at once more for
        // the video inside; a cache, it only costs time.
        let has_motion: bool =
            db.query_row("SELECT count(*) FROM pragma_table_info('photos') WHERE name = 'motion'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has_motion {
            db.execute_batch("ALTER TABLE photos ADD COLUMN motion INTEGER;")?;
        }
        db.execute_batch("UPDATE photos SET mtime = 0 WHERE lower(name) LIKE '%.jpg' OR lower(name) LIKE '%.jpeg';")?;
    }
    // Version 7: originals sorted in and left where they were (#59,
    // intake_done above); version 8: Motion Photos; version 9: what is in
    // the photos (#84, labels above).
    db.execute_batch("PRAGMA user_version = 9;")
}

pub(crate) fn mtime_of(meta: &std::fs::Metadata) -> u64 {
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

/// `read` for each of `items`, on a few threads side by side; the order
/// stays. Reading a photo's header waits mostly on the disk and ImageIO,
/// so a few threads read a cold folder several times faster (#87). Half
/// the cores at most, so the index stays in the background.
fn read_parallel<T: Sync, R: Send>(items: &[T], read: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4);
    if threads == 1 || items.len() < 2 * threads {
        return items.iter().map(&read).collect();
    }
    let per = items.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let parts: Vec<_> = items.chunks(per).map(|part| scope.spawn(|| part.iter().map(&read).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

/// Starts the worker; call once in setup.
pub fn start(app: &AppHandle) -> tauri::Result<Arc<Index>> {
    let file = app.path().app_cache_dir()?.join("index.sqlite");
    let index = Arc::new(Index::open(&file));
    let worker = Arc::clone(&index);
    let handle = app.clone();
    std::thread::Builder::new().name("index".into()).spawn(move || {
        let backend = crate::thumbs::backend::system();
        let read = |path: &Path| {
            backend
                .info(path)
                .map(|i| Meta { taken: i.taken, lat: i.latitude, lon: i.longitude })
                .unwrap_or_default()
        };
        loop {
            let folder = worker.next();
            let name = folder.to_string_lossy().into_owned();
            let albums = worker.refresh(&folder, &read, |entries| {
                let _ = handle.emit_to("main", UPDATED_EVENT, Updated { folder: name.clone(), entries });
            });
            if albums {
                let _ = handle.emit_to("main", ALBUMS_EVENT, ());
            }
            // New photos may have faces (#28) and things to find (#84).
            crate::faces::kick(&handle);
            crate::labels::kick(&handle);
        }
    })?;
    Ok(index)
}

/// Queues the saved and recent folders, to know their albums and tags, and
/// the photo folders (#47) with every folder below, for the timeline (#31),
/// the map (#29) and the people (#28). Walking the folders happens on a
/// thread of its own.
pub fn read_known(app: &AppHandle) {
    let Some(index) = app.try_state::<Arc<Index>>() else { return };
    let index = Arc::clone(&index);
    let mut shallow = crate::saved::load(app);
    shallow.extend(crate::recent::load(app));
    let deep = crate::photo_folders::load(app);
    let _ = std::thread::Builder::new().name("index-walk".into()).spawn(move || {
        for path in &shallow {
            index.read_later(PathBuf::from(path));
        }
        for root in &deep {
            for dir in folders_below(Path::new(root)) {
                index.read_later(dir);
            }
        }
    });
}

/// Queues a photo folder that was just added, with every folder below it.
pub fn read_tree(app: &AppHandle, root: PathBuf) {
    let Some(index) = app.try_state::<Arc<Index>>() else { return };
    let index = Arc::clone(&index);
    let _ = std::thread::Builder::new().name("index-walk".into()).spawn(move || {
        for dir in folders_below(&root) {
            index.read_later(dir);
        }
    });
}

/// `root` and the folders below it as the folder tree shows them (no
/// hidden ones, packages or links), at most 20 levels deep.
pub fn folders_below(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        out.push(dir.clone());
        if depth >= 20 {
            continue;
        }
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        let mut subs: Vec<PathBuf> = read
            .flatten()
            .filter(|e| {
                let (Ok(t), Some(n)) = (e.file_type(), e.file_name().to_str().map(str::to_owned)) else { return false };
                crate::folder::is_listed_folder(&n, t)
            })
            .map(|e| e.path())
            .collect();
        subs.sort();
        stack.extend(subs.into_iter().rev().map(|d| (d, depth + 1)));
    }
    out
}

/// After Lichtkasten changed sidecars: store what they say now.
pub fn sidecars_changed<'a>(app: &AppHandle, folder: &Path, names: impl Iterator<Item = &'a str>) {
    let Some(index) = app.try_state::<Arc<Index>>() else { return };
    for name in names {
        // With subfolders (#14) a name can be `2023/IMG_1.jpg`.
        let (dir, file) = crate::folder::split_name(folder, name);
        let fields = crate::sidecar::fields_of(&dir, &file);
        let mtime = std::fs::metadata(crate::sidecar::own_path(&dir, &file)).ok().map(|m| mtime_of(&m));
        index.put_sidecar(&dir, &file, &fields, mtime);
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
    fn an_index_of_version_7_looks_at_its_jpegs_again_for_motion_photos() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE photos (folder TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL,
                mtime INTEGER NOT NULL, taken TEXT, tags TEXT NOT NULL DEFAULT '[]',
                albums TEXT NOT NULL DEFAULT '[]', sidecar_mtime INTEGER, lat REAL, lon REAL,
                regions TEXT NOT NULL DEFAULT '[]', PRIMARY KEY (folder, name));
             CREATE TABLE analysis (folder TEXT, name TEXT, size INTEGER, mtime INTEGER, version INTEGER,
                sharpness REAL, brightness REAL, dark REAL, bright REAL, faces REAL, aesthetics REAL,
                utility INTEGER, print BLOB, PRIMARY KEY (folder, name));
             INSERT INTO photos (folder, name, size, mtime) VALUES ('/a', 'PXL_1.MP.JPG', 1, 2), ('/a', 'b.heic', 1, 2);
             PRAGMA user_version = 7;",
        )
        .unwrap();
        migrate(&db).unwrap();
        let mtime = |n: &str| db.query_row("SELECT mtime FROM photos WHERE name = ?1", [n], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((mtime("PXL_1.MP.JPG"), mtime("b.heic")), (0, 2));
        let index = Index { db: Mutex::new(db), queue: Default::default(), wake: Default::default() };
        assert!(index.headers(Path::new("/a")).values().all(|h| !h.motion));
    }

    #[test]
    fn notices_motion_photos_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("PXL_1.MP.jpg"), crate::motion::tests::motion_photo(false)).unwrap();
        std::fs::write(dir.path().join("b.jpg"), b"plain").unwrap();
        let index = Index::in_memory();
        let mut sent = Vec::new();
        index.refresh(dir.path(), &|_: &Path| Meta::default(), |batch| sent.extend(batch));
        let motion: Vec<_> = sent.iter().filter(|t| t.motion).map(|t| t.name.as_str()).collect();
        assert_eq!(motion, ["PXL_1.MP.jpg"]);
        assert!(index.headers(dir.path())["PXL_1.MP.jpg"].motion);
    }

    #[test]
    fn an_index_of_version_4_forgets_its_faces() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        db.execute_batch(
            "INSERT INTO photos (folder, name, size, mtime) VALUES ('/a', '1.jpg', 1, 2);
             INSERT INTO face_scans VALUES ('/a', '1.jpg', 1, 2);
             INSERT INTO faces VALUES ('/a', '1.jpg', 0, 0.1, 0.1, 0.2, 0.2, 0.9, x'00');
             INSERT INTO face_rejects VALUES ('/a', '1.jpg', 0, 'Anna');
             PRAGMA user_version = 4;",
        )
        .unwrap();
        migrate(&db).unwrap();
        let count = |t: &str| db.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((count("photos"), count("faces"), count("face_scans"), count("face_rejects")), (1, 0, 0, 0));
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        // Version 7 brings the memory of what was sorted in (#59).
        assert_eq!(count("intake_done"), 0);
    }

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
        let (mtime, lat): (i64, Option<f64>) =
            db.query_row("SELECT mtime, lat FROM photos", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((mtime, lat), (0, None), "read again for the place");
        migrate(&db).unwrap();
    }

    #[test]
    fn knows_the_photos_below_photo_folders_with_their_place() {
        let root = tempfile::tempdir().unwrap();
        let sub = root.path().join("2024 07 Urlaub.Teil 1");
        std::fs::create_dir(&sub).unwrap();
        let hidden = root.path().join(".hidden");
        std::fs::create_dir(&hidden).unwrap();
        let package = root.path().join("Bilder.photoslibrary");
        std::fs::create_dir(&package).unwrap();
        photo(root.path(), "a.jpg");
        photo(&sub, "b.jpg");
        let other = tempfile::tempdir().unwrap();
        photo(other.path(), "c.jpg");

        let folders = folders_below(root.path());
        assert_eq!(folders, [root.path().to_path_buf(), sub.clone()], "no hidden folders and no packages");

        let index = Index::in_memory();
        let place = |_: &Path| Meta { taken: None, lat: Some(52.5), lon: Some(13.4) };
        for folder in folders.iter().chain([&other.path().to_path_buf()]) {
            index.refresh(folder, &place, |_| {});
        }
        let mut found = index.photos_under(&[root.path().to_path_buf(), sub.clone()]);
        found.sort_by(|a, b| a.path.cmp(&b.path));
        let paths: Vec<PathBuf> = found.iter().map(|p| p.path.clone()).collect();
        let mut want = vec![root.path().join("a.jpg"), sub.join("b.jpg")];
        want.sort();
        assert_eq!(paths, want, "each once, nothing from elsewhere");
        assert_eq!((found[0].lat, found[0].lon), (Some(52.5), Some(13.4)));
        let known = index.known_of(&paths);
        assert_eq!(known.len(), 2);
        assert!(known.values().all(|(m, motion)| m.taken.is_none() && m.lat == Some(52.5) && !motion));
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
        let reads = std::sync::atomic::AtomicUsize::new(0);
        let taken = |_: &Path| {
            reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Meta { taken: Some("2023-08-12T14:32:10".to_owned()), lat: Some(52.5), lon: Some(13.4) }
        };
        let mut sent = Vec::new();
        index.refresh(dir.path(), &taken, |batch| sent.extend(batch));
        assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 1, "videos are not opened");
        assert_eq!(sent.len(), 2);
        assert_eq!(index.headers(dir.path())["a.jpg"].taken.as_deref(), Some("2023-08-12T14:32:10"));

        let mut again = Vec::new();
        index.refresh(dir.path(), &taken, |batch| again.extend(batch));
        assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 1, "unchanged photos are not read again");
        assert!(again.is_empty());
    }

    #[test]
    fn reads_many_photos_side_by_side_in_order() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..450 {
            photo(dir.path(), &format!("IMG_{i:03}.jpg"));
        }
        let index = Index::in_memory();
        let taken = |path: &Path| {
            let n: u32 = path.file_stem().unwrap().to_str().unwrap()[4..].parse().unwrap();
            Meta { taken: Some(format!("2020-01-01T00:{:02}:{:02}", n / 60, n % 60)), lat: None, lon: None }
        };
        let mut sent = Vec::new();
        index.refresh(dir.path(), &taken, |batch| sent.extend(batch));
        assert_eq!(sent.len(), 450);
        let headers = index.headers(dir.path());
        for i in 0..450u32 {
            let name = format!("IMG_{i:03}.jpg");
            let expected = format!("2020-01-01T00:{:02}:{:02}", i / 60, i % 60);
            assert_eq!(headers[&name].taken.as_deref(), Some(expected.as_str()));
            assert_eq!(sent.iter().find(|t| t.name == name).unwrap().taken.as_deref(), Some(expected.as_str()));
        }
    }

    #[test]
    fn forgets_photos_that_are_gone() {
        let dir = tempfile::tempdir().unwrap();
        photo(dir.path(), "a.jpg");
        photo(dir.path(), "b.jpg");
        let index = Index::in_memory();
        index.refresh(dir.path(), &|_| Meta::default(), |_| {});
        std::fs::remove_file(dir.path().join("b.jpg")).unwrap();
        index.refresh(dir.path(), &|_| Meta::default(), |_| {});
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
        index.refresh(one.path(), &|_| Meta::default(), |_| {});
        index.refresh(two.path(), &|_| Meta::default(), |_| {});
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
        index.refresh(dir.path(), &|_| Meta { taken: Some("2020-01-01T00:00:00".into()), ..Meta::default() }, |_| {});
        assert_eq!(index.headers(dir.path()).len(), 1);
        drop(index);
        let again = Index::open(&file);
        assert_eq!(again.headers(dir.path()).len(), 1, "kept between runs");
    }
}
