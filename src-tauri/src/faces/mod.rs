//! People (#28): faces found on the device, grouped by how alike they look.
//! Off until switched on (the setting `faces`). A worker of its own looks
//! at the photos of the photo folders (#47), one after another and with low
//! priority, and keeps what it finds in the index (store.rs). Names are
//! written into the sidecars as `mwg-rs:Regions`.
//!
//! macOS gives apps no face recognition like Apple Photos has. The general
//! feature print of each face's crop tells alike faces apart well enough
//! to suggest groups; names and "not this person" correct them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::index::Index;

pub mod align;
pub mod hidden;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod model;
pub mod people;
pub mod store;

/// Faces smaller than this share of the photo's height are left out.
pub const MIN_FACE: f64 = 0.04;
/// Faces caught worse than this are not grouped (blurred, turned away).
/// With SFace (#50) low marks still match well: on sheets of named people
/// (`named_sheets`), faces from 0.1 to 0.35 within SAME_PERSON were all the
/// right person, and most old photos score below 0.35.
pub const MIN_QUALITY: f32 = 0.1;
/// Faces whose SFace prints (#50) are closer than this count as the same
/// person. Chosen from contact sheets of 400 real photos: from 1.0 to 1.1
/// the groups were the same and clean, at 1.2 different children and a
/// drawn face mixed in. (SFace's own threshold, cosine 0.363, is 1.13.)
pub const SAME_PERSON: f32 = 1.05;
/// A group without a name shows from this many faces on.
pub const GROUP_MIN: usize = 3;

/// Sent while the worker looks: `{ done, total }`.
pub const PROGRESS_EVENT: &str = "faces://progress";
/// Sent when the people may have changed.
pub const CHANGED_EVENT: &str = "faces://changed";

/// The unit vector of the sum of `prints`: their middle.
pub fn unit_sum(prints: &[&[f32]]) -> Vec<f32> {
    let mut sum = vec![0.0f32; prints.first().map_or(0, |p| p.len())];
    for p in prints {
        sum.iter_mut().zip(p.iter()).for_each(|(s, v)| *s += v);
    }
    crate::cleanup::measure::unit(sum)
}

/// A face in a photo: where (0 to 1, from the top left), how well it is
/// caught (0 to 1) and its feature print (a unit vector).
#[derive(Clone, Debug, PartialEq)]
pub struct FoundFace {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub quality: f32,
    pub print: Vec<f32>,
}

/// Distance of two unit prints, from their dot product (quick: eight sums
/// side by side, which the compiler turns into vector instructions).
pub fn distance(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return f32::MAX;
    }
    let mut sums = [0.0f32; 8];
    let (a8, a_rest) = a.as_chunks::<8>();
    let (b8, b_rest) = b.as_chunks::<8>();
    for (x, y) in a8.iter().zip(b8) {
        for k in 0..8 {
            sums[k] += x[k] * y[k];
        }
    }
    let dot: f32 = sums.iter().sum::<f32>() + a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum::<f32>();
    (2.0 - 2.0 * dot).max(0.0).sqrt()
}

/// Groups of faces that look alike (indexes into `prints`): the best
/// caught first, each face to the nearest group whose middle is within
/// `threshold`, else a group of its own; then once more against the
/// settled middles.
pub fn groups(prints: &[&[f32]], qualities: &[f32], threshold: f32) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..prints.len()).collect();
    order.sort_by(|&a, &b| qualities[b].total_cmp(&qualities[a]));
    let mut middles: Vec<Vec<f32>> = Vec::new();
    let mut sums: Vec<Vec<f32>> = Vec::new();
    for &i in &order {
        let near = nearest(&middles, prints[i]).filter(|(_, d)| *d < threshold);
        match near {
            Some((g, _)) => {
                sums[g].iter_mut().zip(prints[i]).for_each(|(s, v)| *s += v);
                middles[g] = crate::cleanup::measure::unit(sums[g].clone());
            }
            None => {
                sums.push(prints[i].to_vec());
                middles.push(prints[i].to_vec());
            }
        }
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); middles.len()];
    for &i in &order {
        if let Some((g, d)) = nearest(&middles, prints[i])
            && d < threshold
        {
            out[g].push(i);
        }
    }
    out.retain(|g| !g.is_empty());
    out.sort_by_key(|g| std::cmp::Reverse(g.len()));
    out
}

fn nearest(middles: &[Vec<f32>], print: &[f32]) -> Option<(usize, f32)> {
    middles.iter().enumerate().map(|(g, m)| (g, distance(m, print))).min_by(|a, b| a.1.total_cmp(&b.1))
}

// --- The worker ---------------------------------------------------------------

#[derive(Default)]
pub struct Faces {
    enabled: AtomicBool,
    /// Faces or names changed: recognised names may want writing (#54).
    names_due: AtomicBool,
    /// Something new to look at.
    kicked: Mutex<bool>,
    wake: Condvar,
    progress: Mutex<Progress>,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    /// The photos looked at and all of them, while it looks.
    pub done: usize,
    pub total: usize,
}

impl Faces {
    fn kick(&self) {
        *self.kicked.lock().unwrap() = true;
        self.wake.notify_one();
    }
}

/// Something may be new to look at: a folder was read or saved.
pub fn kick(app: &AppHandle) {
    if let Some(faces) = app.try_state::<Arc<Faces>>()
        && faces.enabled.load(Ordering::Relaxed)
    {
        faces.kick();
    }
}

/// Names changed: recognised ones are written into the sidecars soon (#54).
pub fn names_changed(app: &AppHandle) {
    if let Some(faces) = app.try_state::<Arc<Faces>>()
        && faces.enabled.load(Ordering::Relaxed)
    {
        faces.names_due.store(true, Ordering::Relaxed);
        faces.kick();
    }
}

/// Whether the setting is on, read from the settings store at launch.
fn setting_on(app: &AppHandle) -> bool {
    use tauri_plugin_store::StoreExt;
    app.store("settings.json").ok().and_then(|s| s.get("faces")).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Starts the worker; call once in setup, after the index.
pub fn start(app: &AppHandle) -> tauri::Result<Arc<Faces>> {
    if let Ok(dir) = app.path().resource_dir() {
        model::set_path(dir.join("models/sface.onnx"));
    }
    let faces = Arc::new(Faces::default());
    faces.enabled.store(setting_on(app), Ordering::Relaxed);
    *faces.kicked.lock().unwrap() = true;
    // Once at launch: names may have come from elsewhere meanwhile.
    faces.names_due.store(true, Ordering::Relaxed);
    let worker = Arc::clone(&faces);
    let handle = app.clone();
    std::thread::Builder::new().name("faces".into()).spawn(move || {
        lower_priority();
        loop {
            {
                let mut kicked = worker.kicked.lock().unwrap();
                while !(*kicked && worker.enabled.load(Ordering::Relaxed) && !crate::background::resting()) {
                    kicked = worker.wake.wait(kicked).unwrap();
                }
                *kicked = false;
            }
            look(&handle, &worker);
            if !crate::background::resting() && worker.names_due.swap(false, Ordering::Relaxed) && worker.enabled.load(Ordering::Relaxed) {
                write_recognised(&handle);
            }
        }
    })?;
    Ok(faces)
}

/// The worker yields to everything the person is doing.
fn lower_priority() {
    #[cfg(target_os = "macos")]
    // SAFETY: sets the quality of service of the calling thread only.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
}

/// One pass over everything not looked at yet.
fn look(app: &AppHandle, faces: &Faces) {
    let Some(index) = app.try_state::<Arc<Index>>() else { return };
    let roots: Vec<PathBuf> = crate::photo_folders::roots(app);
    let pending = store::pending(&index, &roots);
    if pending.is_empty() {
        return;
    }
    // Without the face model no print would be worth keeping (#50).
    if !model::ready() {
        return;
    }
    let total = pending.len();
    let mut last = std::time::Instant::now();
    let mut found_any = false;
    for (done, (path, size, mtime)) in pending.into_iter().enumerate() {
        // Switched off, or the window closed: the rest once one opens (#119).
        if !faces.enabled.load(Ordering::Relaxed) || crate::background::resting() {
            break;
        }
        *faces.progress.lock().unwrap() = Progress { done, total };
        if last.elapsed().as_millis() > 500 {
            last = std::time::Instant::now();
            let _ = app.emit_to("main", PROGRESS_EVENT, Progress { done, total });
            if found_any {
                let _ = app.emit_to("main", CHANGED_EVENT, ());
                found_any = false;
            }
        }
        // Not readable or the model failed: left for the next pass, not
        // stored as a photo without faces (#50).
        let Some(found) = detect(&path) else { continue };
        found_any |= !found.is_empty();
        if !found.is_empty() {
            faces.names_due.store(true, Ordering::Relaxed);
        }
        // Switched off meanwhile: nothing more goes into the cache.
        if faces.enabled.load(Ordering::Relaxed) {
            store::put(&index, &path, size, mtime, &found);
        }
    }
    *faces.progress.lock().unwrap() = Progress::default();
    store::prune(&index);
    let _ = app.emit_to("main", PROGRESS_EVENT, Progress::default());
    let _ = app.emit_to("main", CHANGED_EVENT, ());
}

/// Writes the names of recognised faces into their sidecars (#54), marked
/// as recognised: only where no region is yet, never over a name. A photo
/// in a folder that cannot be written is tried again next time.
fn write_recognised(app: &AppHandle) {
    let Some(index) = app.try_state::<Arc<Index>>() else { return };
    let roots: Vec<PathBuf> = crate::photo_folders::roots(app);
    let faces = store::faces_under(&index, &roots);
    let regions = index.regions_under(&roots);
    let list = people::recognised(&faces, &regions, &store::rejects(&index));
    let mut written: std::collections::HashMap<PathBuf, Vec<String>> = std::collections::HashMap::new();
    for (face, name) in list {
        let path = Path::new(&face.path);
        let (Some(dir), Some(file)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { continue };
        let (x, y, w, h) = people::centre(face.x, face.y, face.w, face.h);
        let change = crate::sidecar::Change::Face { x, y, w, h, name: Some(name), size: photo_size(path), recognised: true };
        if let Ok(true) = crate::sidecar::apply(dir, file, &change) {
            written.entry(dir.to_path_buf()).or_default().push(file.to_owned());
        }
    }
    // Into the index folder by folder, so the frontend hears it once each.
    for (dir, files) in &written {
        crate::index::sidecars_changed(app, dir, files.iter().map(String::as_str));
    }
    if !written.is_empty() {
        let _ = app.emit_to("main", CHANGED_EVENT, ());
    }
}

fn detect(path: &Path) -> Option<Vec<FoundFace>> {
    #[cfg(target_os = "macos")]
    return std::panic::catch_unwind(|| crate::thumbs::macos::pooled(|| macos::faces_in(path))).ok().flatten();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

// --- Commands -------------------------------------------------------------------

/// Switches finding faces on or off. Off stops the worker and takes every
/// face out of the cache; names in sidecars stay.
#[tauri::command]
pub async fn faces_enable(app: AppHandle, faces: State<'_, Arc<Faces>>, index: State<'_, Arc<Index>>, on: bool) -> Result<(), ()> {
    faces.enabled.store(on, Ordering::Relaxed);
    if on {
        faces.kick();
    } else {
        let index = Arc::clone(&index);
        crate::blocking(move || store::forget_all(&index)).await;
        *faces.progress.lock().unwrap() = Progress::default();
    }
    let _ = app.emit_to("main", CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub fn faces_status(faces: State<'_, Arc<Faces>>) -> Status {
    let p = *faces.progress.lock().unwrap();
    Status { enabled: faces.enabled.load(Ordering::Relaxed), done: p.done, total: p.total }
}

/// The people of the photo folders.
#[tauri::command]
pub async fn people_list(app: AppHandle, index: State<'_, Arc<Index>>) -> Result<Vec<people::Person>, ()> {
    let index = Arc::clone(&index);
    let roots: Vec<PathBuf> = crate::photo_folders::roots(&app);
    let hidden = hidden::load(&app);
    Ok(crate::blocking(move || {
        let faces = store::faces_under(&index, &roots);
        let regions = index.regions_under(&roots);
        people::people(&faces, &regions, &store::rejects(&index), &hidden)
    })
    .await)
}

/// Hides people from the overview (`hide`), or shows them again (#52),
/// by the ids people_list gave.
#[tauri::command]
pub async fn hide_people(app: AppHandle, index: State<'_, Arc<Index>>, ids: Vec<String>, hide: bool) -> Result<(), ()> {
    let index = Arc::clone(&index);
    let roots: Vec<PathBuf> = crate::photo_folders::roots(&app);
    crate::blocking(move || {
        let mut hidden = hidden::load(&app);
        let faces = store::faces_under(&index, &roots);
        let regions = index.regions_under(&roots);
        for person in people::people(&faces, &regions, &store::rejects(&index), &hidden.clone()) {
            if !ids.contains(&person.id) {
                continue;
            }
            if hide {
                hidden.hide(person.name.as_deref(), &person.middles);
            } else {
                hidden.show(person.name.as_deref(), &person.middles);
            }
        }
        hidden::save(&app, &hidden);
        let _ = app.emit_to("main", CHANGED_EVENT, ());
    })
    .await;
    Ok(())
}

/// Unnamed groups that may be `name` too (#49), nearest first.
#[tauri::command]
pub async fn person_suggestions(app: AppHandle, index: State<'_, Arc<Index>>, name: String) -> Result<Vec<people::Person>, ()> {
    let index = Arc::clone(&index);
    let roots: Vec<PathBuf> = crate::photo_folders::roots(&app);
    let hidden = hidden::load(&app);
    Ok(crate::blocking(move || {
        let faces = store::faces_under(&index, &roots);
        let regions = index.regions_under(&roots);
        people::suggestions(&faces, &regions, &store::rejects(&index), &hidden, &name)
    })
    .await)
}

/// "No" to a suggested group (#49): its faces are not suggested for this
/// person again. They carry no name, so no sidecar changes.
#[tauri::command]
pub async fn reject_faces(app: AppHandle, index: State<'_, Arc<Index>>, faces: Vec<FaceArea>, person: String) -> Result<(), ()> {
    let index = Arc::clone(&index);
    crate::blocking(move || {
        for face in &faces {
            if let Some(idx) = face.idx {
                store::reject(&index, Path::new(&face.path), idx, &person);
            }
        }
        let _ = app.emit_to("main", CHANGED_EVENT, ());
    })
    .await;
    Ok(())
}

/// Sent while faces_of_photos looks at photos not looked at yet (#51):
/// `{ done, total }`.
pub const LOOKING_EVENT: &str = "faces://looking";
/// At most this many photos at once for faces_of_photos (#51).
pub const CHOSEN_MAX: usize = 500;

/// The faces on the chosen photos in groups of alike ones (#51). Photos
/// not looked at yet are looked at now and go into the cache like the
/// worker's.
#[tauri::command]
pub async fn faces_of_photos(
    app: AppHandle,
    faces: State<'_, Arc<Faces>>,
    index: State<'_, Arc<Index>>,
    paths: Vec<String>,
) -> Result<Vec<people::PhotoGroup>, ()> {
    let index = Arc::clone(&index);
    let faces = Arc::clone(&faces);
    let roots: Vec<PathBuf> = crate::photo_folders::roots(&app);
    Ok(crate::blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().take(CHOSEN_MAX).map(PathBuf::from).collect();
        let todo: Vec<(&PathBuf, (i64, i64))> = if faces.enabled.load(Ordering::Relaxed) && model::ready() {
            paths
                .iter()
                .filter(|p| crate::folder::kind_of(&p.to_string_lossy()).is_some_and(|k| !k.is_video()))
                .filter_map(|p| store::needs_look(&index, p).map(|s| (p, s)))
                .collect()
        } else {
            Vec::new()
        };
        let total = todo.len();
        let mut found_any = false;
        for (done, (path, (size, mtime))) in todo.into_iter().enumerate() {
            let _ = app.emit_to("main", LOOKING_EVENT, Progress { done, total });
            if let Some(found) = detect(path) {
                found_any |= !found.is_empty();
                store::put(&index, path, size, mtime, &found);
            }
        }
        if found_any {
            let _ = app.emit_to("main", CHANGED_EVENT, ());
            names_changed(&app);
        }
        let found = store::faces_of(&index, &paths);
        let regions: Vec<(PathBuf, Vec<crate::xmp::Region>)> = paths
            .iter()
            .filter_map(|p| {
                let (dir, file) = (p.parent()?, p.file_name()?.to_str()?);
                Some((p.clone(), crate::sidecar::fields_of(dir, file).regions))
            })
            .collect();
        let everyone = store::faces_under(&index, &roots);
        let known = people::named_parts(&everyone, &index.regions_under(&roots));
        people::photo_groups(&found, &regions, &known)
    })
    .await)
}

/// A face to name, as people_list gave it.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceArea {
    pub path: String,
    pub idx: Option<i64>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// What became of naming one photo's face.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameResult {
    pub path: String,
    pub error: Option<crate::sidecar::SidecarError>,
}

/// Gives these faces a name (None takes it away), in each photo's sidecar.
#[tauri::command]
pub async fn name_faces(app: AppHandle, faces: Vec<FaceArea>, name: Option<String>) -> Vec<NameResult> {
    crate::blocking(move || {
        let mut results = Vec::new();
        for face in &faces {
            let path = Path::new(&face.path);
            let (Some(dir), Some(file)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { continue };
            let (x, y, w, h) = people::centre(face.x, face.y, face.w, face.h);
            let size = photo_size(path);
            let change = crate::sidecar::Change::Face { x, y, w, h, name: name.clone(), size, recognised: false };
            let error = crate::sidecar::apply(dir, file, &change).err();
            if error.is_none() {
                crate::index::sidecars_changed(&app, dir, std::iter::once(file));
            }
            results.push(NameResult { path: face.path.clone(), error });
        }
        let _ = app.emit_to("main", CHANGED_EVENT, ());
        names_changed(&app);
        results
    })
    .await
}

/// The size of a photo the right way up, for a new region list.
fn photo_size(path: &Path) -> Option<(u32, u32)> {
    let info = crate::thumbs::backend::system().info(path)?;
    Some((info.width?, info.height?))
}

/// "Not this person": the face leaves the person (its name in the sidecar
/// goes too) and is not suggested for them again.
#[tauri::command]
pub async fn reject_face(app: AppHandle, index: State<'_, Arc<Index>>, face: FaceArea, person: Option<String>) -> Result<(), ()> {
    let index = Arc::clone(&index);
    crate::blocking(move || {
        let path = PathBuf::from(&face.path);
        if let Some(name) = &person
            && let (Some(dir), Some(file)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
        {
            let (x, y, w, h) = people::centre(face.x, face.y, face.w, face.h);
            let change = crate::sidecar::Change::Face { x, y, w, h, name: None, size: None, recognised: false };
            // Only if the sidecar holds this very name there.
            let holds = crate::sidecar::fields_of(dir, file).regions.iter().any(|r| {
                &r.name == name && crate::sidecar::overlap((r.x, r.y, r.w, r.h), (x, y, w, h)) >= crate::sidecar::SAME_FACE
            });
            if holds && crate::sidecar::apply(dir, file, &change).is_ok() {
                crate::index::sidecars_changed(&app, dir, std::iter::once(file));
            }
        }
        if let Some(idx) = face.idx {
            store::reject(&index, &path, idx, person.as_deref().unwrap_or(""));
        }
        let _ = app.emit_to("main", CHANGED_EVENT, ());
    })
    .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alike_faces_end_up_together() {
        let a = [1.0, 0.0, 0.0];
        let a2 = crate::cleanup::measure::unit(vec![0.95, 0.1, 0.0]);
        let b = [0.0, 1.0, 0.0];
        let b2 = crate::cleanup::measure::unit(vec![0.05, 0.98, 0.0]);
        let c = [0.0, 0.0, 1.0];
        let prints: Vec<&[f32]> = vec![&a, &b, &a2, &c, &b2];
        let found = groups(&prints, &[0.9, 0.8, 0.5, 0.4, 0.3], 0.3);
        let mut found: Vec<Vec<usize>> = found.into_iter().map(|mut g| { g.sort(); g }).collect();
        found.sort();
        assert_eq!(found, [vec![0, 2], vec![1, 4], vec![3]]);
    }
}
