//! Sorting in (#59): photos and videos from a folder such as a memory card
//! are copied into a target of your choice, by date and with new names.
//! An exception to the rule that files stay where they are (CLAUDE.md,
//! docs/plaene/einsortieren.md): copies only, never into a library, and
//! originals go to the Trash only if the settings say so.
//!
//! One worker thread does the runs one after the other, started by hand
//! (File › Sort In Folder…) or by the watched folders (#60, watch.rs).

mod date;
mod memory;
mod plan;
mod run;
pub mod watch;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;

pub use plan::{Folders, Naming};
use run::{Reason, Rules, Summary};

const STORE: &str = "state.json";
const KEY: &str = "intake";
/// Every window: the settings changed.
pub const SETTINGS_EVENT: &str = "intake://settings";
/// To the main window: `{ source, done, total }`.
pub const PROGRESS_EVENT: &str = "intake://progress";
/// To the main window: a run ended, with its summary.
pub const DONE_EVENT: &str = "intake://done";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub photo_target: Option<String>,
    /// Videos in a folder of their own; without one they go with the photos.
    pub video_target: Option<String>,
    pub folders: Folders,
    pub naming: Naming,
    /// Off unless you switch it on: originals stay where they were.
    pub trash_originals: bool,
    /// Folders sorted in on their own (#60).
    pub watched: Vec<String>,
    pub watching: bool,
    /// Go on with the window closed (#119).
    pub background: bool,
    /// ⌘Q goes on in the background without asking (#125).
    pub quit_keeps: bool,
}

/// Saves the settings and lets everything that follows them know.
pub fn store(app: &AppHandle, settings: &Settings) {
    let was = load(app);
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(settings));
        let _ = store.save();
    }
    let _ = app.emit(SETTINGS_EVENT, settings);
    watch::refresh(app);
    crate::background::changed(app, &was, settings);
}

pub fn load(app: &AppHandle) -> Settings {
    app.store(STORE)
        .ok()
        .and_then(|store| store.get(KEY))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

/// Why a folder cannot be sorted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    NoTarget,
    TargetMissing,
    TargetReadOnly,
    /// The target lies in the folder to sort in: copies would come round again.
    TargetInSource,
    SourceMissing,
}

/// The paths as the disk names them (links resolved), to compare.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The rules for a run from `source`, or why there can be none.
/// The rules for a run from `source`: into the targets of the settings, or
/// with `to` (Sort In Folder To…, #69) photos and videos into that folder.
fn rules(settings: &Settings, source: &Path, to: Option<&Path>) -> Result<Rules, Problem> {
    if !source.is_dir() {
        return Err(Problem::SourceMissing);
    }
    let (photo, video) = match to {
        Some(to) => (to.to_path_buf(), to.to_path_buf()),
        None => {
            let photo = settings.photo_target.as_deref().filter(|s| !s.is_empty()).ok_or(Problem::NoTarget)?;
            let photo = PathBuf::from(photo);
            let video = settings.video_target.as_deref().filter(|s| !s.is_empty()).map_or_else(|| photo.clone(), PathBuf::from);
            (photo, video)
        }
    };
    let source = real(source);
    for target in [&photo, &video] {
        if !target.is_dir() {
            return Err(Problem::TargetMissing);
        }
        if !crate::folder::is_writable(target) {
            return Err(Problem::TargetReadOnly);
        }
        if real(target).starts_with(&source) {
            return Err(Problem::TargetInSource);
        }
    }
    Ok(Rules {
        photo_target: photo,
        video_target: video,
        folders: settings.folders,
        naming: settings.naming,
        trash_originals: settings.trash_originals,
        ignore_memory: false,
    })
}

/// Originals left alone as sorted in before (#88), with their stamp; for
/// as long as Lichtkasten runs, so a watched folder is not read again and
/// again. After a restart one run reads them once more.
type Skipped = Arc<Mutex<std::collections::HashMap<PathBuf, (u64, u64)>>>;

/// The Trash, the index's memory of what was sorted in and the memories in
/// the target folders.
struct AppOutside {
    index: Option<Arc<crate::index::Index>>,
    memory: memory::Memory,
    skipped: Skipped,
}

impl run::Outside for AppOutside {
    fn trash(&self, path: &Path) -> Result<(), Reason> {
        use crate::trash::TrashError;
        crate::trash::move_to_trash(path).map(|_| ()).map_err(|e| match e {
            TrashError::NoTrash => Reason::NoTrash,
            TrashError::ReadOnly => Reason::SourceReadOnly,
            _ => Reason::Unreadable,
        })
    }

    fn done(&self, path: &Path, stamp: (u64, u64)) -> bool {
        self.index.as_ref().is_some_and(|index| index.intake_done(path) == Some(stamp))
    }

    fn mark_done(&self, path: &Path, stamp: (u64, u64)) {
        if let Some(index) = &self.index {
            index.put_intake_done(path, stamp);
        }
    }

    fn memory(&self) -> &memory::Memory {
        &self.memory
    }

    fn skipped(&self, path: &Path, stamp: (u64, u64)) -> bool {
        self.skipped.lock().expect("skipped lock").get(path) == Some(&stamp)
    }

    fn mark_skipped(&self, path: &Path, stamp: (u64, u64)) {
        self.skipped.lock().expect("skipped lock").insert(path.to_path_buf(), stamp);
    }
}

struct Job {
    source: PathBuf,
    auto: bool,
    /// A target chosen for this run (#69), else the settings'.
    to: Option<PathBuf>,
    /// "Sort In Anyway" (#88): only these files, what was sorted in
    /// before included; the result goes back through `reply`.
    force: Option<HashSet<PathBuf>>,
    reply: Option<mpsc::Sender<Done>>,
}

enum Task {
    Run(Job),
    /// Something to do once the runs before it are through.
    Then(Box<dyn FnOnce(&AppHandle) + Send>),
}

/// What tells two jobs apart in the queue: source, automatic, target.
type JobKey = (PathBuf, bool, Option<PathBuf>);

impl Job {
    fn key(&self) -> JobKey {
        (self.source.clone(), self.auto, self.to.clone())
    }
}

/// The worker's queue. A folder waiting already is not queued twice (an
/// automatic and a run by hand are told apart: the dialog waits for its own).
pub struct Intake {
    tx: Mutex<mpsc::Sender<Task>>,
    queued: Arc<Mutex<HashSet<JobKey>>>,
    skipped: Skipped,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    source: String,
    done: usize,
    total: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    source: String,
    auto: bool,
    problem: Option<Problem>,
    #[serde(flatten)]
    summary: Summary,
}

/// Starts the worker; call once in setup.
pub fn start(app: &AppHandle) -> Intake {
    let (tx, rx) = mpsc::channel::<Task>();
    let queued = Arc::new(Mutex::new(HashSet::new()));
    let skipped: Skipped = Arc::default();
    let handle = app.clone();
    let waiting = Arc::clone(&queued);
    let skipped_by_worker = Arc::clone(&skipped);
    std::thread::Builder::new()
        .name("intake".into())
        .spawn(move || {
            for task in rx {
                match task {
                    Task::Run(job) => {
                        waiting.lock().expect("intake lock").remove(&job.key());
                        let _working = crate::awake::Working::begin();
                        // This thread may live for weeks (#119): what macOS
                        // hands out during a run is released after it.
                        #[cfg(target_os = "macos")]
                        crate::thumbs::macos::pooled(|| work(&handle, &job, &skipped_by_worker));
                        #[cfg(not(target_os = "macos"))]
                        work(&handle, &job, &skipped_by_worker);
                    }
                    Task::Then(then) => then(&handle),
                }
            }
        })
        .expect("intake thread");
    Intake { tx: Mutex::new(tx), queued, skipped }
}

/// Calls `then` on the worker once the runs queued so far are through.
pub fn when_idle(app: &AppHandle, then: impl FnOnce(&AppHandle) + Send + 'static) {
    let Some(intake) = app.try_state::<Intake>() else { return };
    let _ = intake.tx.lock().expect("intake lock").send(Task::Then(Box::new(then)));
}

/// Puts a folder in the queue.
pub fn enqueue(app: &AppHandle, source: PathBuf, auto: bool) {
    enqueue_job(app, Job { source, auto, to: None, force: None, reply: None });
}

fn enqueue_job(app: &AppHandle, job: Job) {
    let Some(intake) = app.try_state::<Intake>() else { return };
    // "Sort In Anyway" waits for its own result: never merged with another.
    if job.force.is_some() || intake.queued.lock().expect("intake lock").insert(job.key()) {
        let _ = intake.tx.lock().expect("intake lock").send(Task::Run(job));
    }
}

fn work(app: &AppHandle, job: &Job, skipped: &Skipped) {
    let source_text = job.source.to_string_lossy().into_owned();
    // `waiting`: with a problem, whether anything is there to sort in.
    let finish = |done: Done, waiting: bool| match &job.reply {
        Some(reply) => {
            let _ = reply.send(done);
        }
        None => {
            let outcome = crate::background::Outcome {
                source: done.source.clone(),
                problem: done.problem,
                waiting,
                copied: done.summary.copied,
                trashed: done.summary.trashed,
                kept: done.summary.kept.iter().map(|k| k.path.clone()).collect(),
                target: done.summary.targets.first().cloned(),
            };
            crate::background::finished(app, outcome);
            let _ = app.emit_to("main", DONE_EVENT, done);
        }
    };
    let outside = AppOutside {
        index: app.try_state::<Arc<crate::index::Index>>().map(|s| Arc::clone(&s)),
        memory: memory::Memory::default(),
        skipped: Arc::clone(skipped),
    };
    let mut rules = match rules(&load(app), &job.source, job.to.as_deref()) {
        Ok(rules) => rules,
        Err(problem) => {
            let waiting = anything_new(&job.source, &outside);
            let done = Done { source: source_text, auto: job.auto, problem: Some(problem), summary: Summary::default() };
            return finish(done, waiting);
        }
    };
    let mut groups = run::groups(&job.source);
    if let Some(force) = &job.force {
        groups.retain(|g| g.files.iter().any(|(p, _)| force.contains(p)));
        rules.ignore_memory = true;
    }
    // Automatic runs leave alone what is still being written.
    let mut again = job.auto && stable(&mut groups);
    let total = groups.len();
    let mut summary = Summary::default();
    for (i, group) in groups.iter().enumerate() {
        run::sort_group(group, &rules, &outside, &mut summary);
        let _ = app.emit_to("main", PROGRESS_EVENT, Progress { source: source_text.clone(), done: i + 1, total });
    }
    if job.auto {
        again |= summary.kept.iter().any(|k| k.reason == Reason::Busy);
        summary.kept.retain(|k| k.reason != Reason::Busy);
    }
    if again {
        watch::later(app, job.source.clone());
    }
    if let Some(index) = &outside.index {
        for dir in &summary.targets {
            index.read_later(PathBuf::from(dir));
        }
    }
    finish(Done { source: source_text, auto: job.auto, problem: None, summary }, false);
}

/// Whether `source` holds photos or videos that were not sorted in before.
fn anything_new(source: &Path, outside: &dyn run::Outside) -> bool {
    run::groups(source).iter().flat_map(|g| &g.files).any(|(path, _)| {
        run::stamp(path).is_some_and(|stamp| !outside.done(path, stamp) && !outside.skipped(path, stamp))
    })
}

/// Keeps the groups whose files stay unchanged for a moment; true if any
/// were left out.
fn stable(groups: &mut Vec<run::Group>) -> bool {
    let stamps = |g: &run::Group| g.files.iter().map(|(p, _)| run::stamp(p)).collect::<Vec<_>>();
    let before: Vec<_> = groups.iter().map(stamps).collect();
    if groups.is_empty() {
        return false;
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    let count = groups.len();
    let mut i = 0;
    groups.retain(|g| {
        let same = stamps(g) == before[i];
        i += 1;
        same
    });
    groups.len() < count
}

#[tauri::command]
pub fn intake_settings(app: AppHandle) -> Settings {
    load(&app)
}

#[tauri::command]
pub fn set_intake_settings(app: AppHandle, settings: Settings) {
    store(&app, &settings);
}

/// What "Move Originals to Trash" did.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trashed {
    trashed: usize,
    kept: Vec<run::Kept>,
}

/// Moves originals that were sorted in and stayed to the Trash, with their
/// sidecars. Only those unchanged since their copy was checked: anything
/// else stays, never deleted for good.
#[tauri::command]
pub async fn intake_trash_originals(app: AppHandle, paths: Vec<String>) -> Trashed {
    crate::blocking(move || {
        let index = app.try_state::<Arc<crate::index::Index>>().map(|s| Arc::clone(&s));
        let outside = AppOutside { index, memory: memory::Memory::default(), skipped: Arc::default() };
        let mut result = Trashed { trashed: 0, kept: Vec::new() };
        for path in paths {
            let file = PathBuf::from(&path);
            let checked = run::stamp(&file).is_some_and(|stamp| run::Outside::done(&outside, &file, stamp));
            if !checked {
                result.kept.push(run::Kept { path, reason: Reason::Unreadable });
                continue;
            }
            let (Some(dir), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str())) else { continue };
            let names: Vec<String> = std::fs::read_dir(dir)
                .map(|read| read.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
                .unwrap_or_default();
            match run::Outside::trash(&outside, &file) {
                Ok(()) => {
                    result.trashed += 1;
                    for sidecar in crate::trash::own_sidecars(&names, name) {
                        let _ = run::Outside::trash(&outside, &dir.join(sidecar));
                    }
                }
                Err(reason) => result.kept.push(run::Kept { path, reason }),
            }
        }
        result
    })
    .await
}

/// Whether `folder` can be sorted in with the settings as they are; for
/// adding a watched folder.
#[tauri::command]
pub fn intake_check(app: AppHandle, folder: String) -> Option<Problem> {
    rules(&load(&app), Path::new(&folder), None).err()
}

/// What a run from `folder` would do, for the dialog before it starts.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    photos: usize,
    videos: usize,
    photo_target: String,
    video_target: String,
    trash_originals: bool,
}

#[tauri::command]
pub async fn intake_preview(app: AppHandle, folder: String, to: Option<String>) -> Result<Preview, Problem> {
    crate::blocking(move || {
        let rules = rules(&load(&app), Path::new(&folder), to.as_deref().map(Path::new))?;
        let (mut photos, mut videos) = (0, 0);
        for group in run::groups(Path::new(&folder)) {
            for (_, kind) in &group.files {
                if kind.is_video() {
                    videos += 1;
                } else {
                    photos += 1;
                }
            }
        }
        Ok(Preview {
            photos,
            videos,
            photo_target: rules.photo_target.to_string_lossy().into_owned(),
            video_target: rules.video_target.to_string_lossy().into_owned(),
            trash_originals: rules.trash_originals,
        })
    })
    .await
}

/// Sorts `folder` in, in the background; the end comes as `intake://done`.
#[tauri::command]
pub fn intake_start(app: AppHandle, folder: String, to: Option<String>) {
    enqueue_job(&app, Job { source: PathBuf::from(folder), auto: false, to: to.map(PathBuf::from), force: None, reply: None });
}

/// "Sort In Anyway" (#88): sorts in `paths` from `folder` although they
/// were sorted in before and deleted from the target since. Waits for the
/// worker and returns what happened.
#[tauri::command]
pub async fn intake_again(app: AppHandle, folder: String, paths: Vec<String>, to: Option<String>) -> Result<Done, ()> {
    let (tx, rx) = mpsc::channel();
    let force = paths.into_iter().map(PathBuf::from).collect();
    let job = Job { source: PathBuf::from(folder), auto: false, to: to.map(PathBuf::from), force: Some(force), reply: Some(tx) };
    if let Some(intake) = app.try_state::<Intake>() {
        // Read again next time: the user wants them back.
        let mut skipped = intake.skipped.lock().expect("skipped lock");
        for path in job.force.iter().flatten() {
            skipped.remove(path);
        }
    }
    enqueue_job(&app, job);
    crate::blocking(move || rx.recv().map_err(|_| ())).await
}

/// "Forget" in the settings (#88): the memories of the photo and video
/// targets go to the Trash, so what was deleted there may come back.
/// Returns how many files went.
#[tauri::command]
pub async fn intake_forget(app: AppHandle) -> usize {
    crate::blocking(move || {
        let settings = load(&app);
        let mut roots: Vec<PathBuf> = [settings.photo_target, settings.video_target]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        roots.dedup();
        let mut count = 0;
        for root in roots {
            for file in memory::files(&root) {
                if crate::trash::move_to_trash(&file).is_ok() {
                    count += 1;
                }
            }
        }
        if let Some(intake) = app.try_state::<Intake>() {
            intake.skipped.lock().expect("skipped lock").clear();
        }
        count
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_targets() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        assert_eq!(rules(&settings, source.path(), None).unwrap_err(), Problem::NoTarget);
        settings.photo_target = Some(target.path().join("gone").to_string_lossy().into_owned());
        assert_eq!(rules(&settings, source.path(), None).unwrap_err(), Problem::TargetMissing);
        settings.photo_target = Some(source.path().to_string_lossy().into_owned());
        assert_eq!(rules(&settings, source.path(), None).unwrap_err(), Problem::TargetInSource);
        let inner = source.path().join("sorted");
        std::fs::create_dir(&inner).unwrap();
        settings.photo_target = Some(inner.to_string_lossy().into_owned());
        assert_eq!(rules(&settings, source.path(), None).unwrap_err(), Problem::TargetInSource);
        settings.photo_target = Some(target.path().to_string_lossy().into_owned());
        let rules = rules(&settings, source.path(), None).unwrap();
        assert_eq!(rules.video_target, target.path());
        assert!(!rules.trash_originals, "originals stay unless you choose otherwise");
        // A source inside the target is fine: Pictures/Inbox into Pictures.
        let inbox = target.path().join("Inbox");
        std::fs::create_dir(&inbox).unwrap();
        assert!(super::rules(&settings, &inbox, None).is_ok());
    }

    #[test]
    fn a_chosen_target_takes_photos_and_videos() {
        let source = tempfile::tempdir().unwrap();
        let chosen = tempfile::tempdir().unwrap();
        let mut settings = Settings { trash_originals: true, ..Settings::default() };
        settings.video_target = Some("/somewhere/else".into());
        // No target in the settings needed.
        let rules = rules(&settings, source.path(), Some(chosen.path())).unwrap();
        assert_eq!(rules.photo_target, chosen.path());
        assert_eq!(rules.video_target, chosen.path());
        assert!(rules.trash_originals, "the settings still say what happens to originals");
        let inner = source.path().join("sorted");
        std::fs::create_dir(&inner).unwrap();
        assert_eq!(super::rules(&settings, source.path(), Some(&inner)).unwrap_err(), Problem::TargetInSource);
    }

    #[test]
    fn reads_settings_of_older_versions() {
        let settings: Settings = serde_json::from_str(r#"{"photoTarget":"/p"}"#).unwrap();
        assert_eq!(settings.folders, Folders::Ym);
        assert_eq!(settings.naming, Naming::Date);
        assert!(!settings.trash_originals);
        assert!(!settings.background);
        assert!(!settings.quit_keeps);
    }
}
