//! Which thumbnail gets made next. The grid tells us what it shows
//! (`set_visible`); those come first, in the grid's order, then the newest
//! request. What scrolled away is dropped, so fast scrolling through
//! 50,000 photos never leaves the workers busy with ones nobody sees.
//!
//! Generic over the responder `R` so the order can be tested without a
//! WebView.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};

use super::cache::Slot;
use crate::edit::Recipe;
use crate::folder::Kind;

pub struct Job<R> {
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u32,
    pub slot: Slot,
    /// The edit recipe to apply (#20), read when the request came in.
    pub recipe: Option<Recipe>,
    /// Everyone waiting for this thumbnail; equal requests share one job.
    pub waiters: Vec<R>,
    /// The visible-list generation the job was asked for in.
    generation: u64,
}

struct State<R> {
    pending: Vec<Job<R>>,
    /// Path → position in the grid's latest visible list.
    visible: HashMap<PathBuf, usize>,
    generation: u64,
}

pub struct Queue<R> {
    state: Mutex<State<R>>,
    ready: Condvar,
}

impl<R> Queue<R> {
    pub fn new() -> Self {
        Queue {
            state: Mutex::new(State { pending: Vec::new(), visible: HashMap::new(), generation: 0 }),
            ready: Condvar::new(),
        }
    }

    pub fn push(&self, path: PathBuf, kind: Kind, size: u32, slot: Slot, recipe: Option<Recipe>, waiter: R) {
        let mut state = self.state.lock().expect("queue lock");
        let generation = state.generation;
        if let Some(job) = state.pending.iter_mut().find(|job| job.slot == slot) {
            job.waiters.push(waiter);
            job.generation = generation;
            return;
        }
        state.pending.push(Job { path, kind, size, slot, recipe, waiters: vec![waiter], generation });
        drop(state);
        self.ready.notify_one();
    }

    /// The grid's rendered photos, in reading order. Returns the waiters
    /// of jobs that scrolled away, for the caller to answer.
    ///
    /// A job asked for since the previous list is kept even when this list
    /// lacks it: the request and the list can cross on their way here, and
    /// a photo on screen must never lose its thumbnail.
    pub fn set_visible(&self, paths: Vec<PathBuf>) -> Vec<R> {
        let mut state = self.state.lock().expect("queue lock");
        state.visible = paths.into_iter().enumerate().map(|(i, path)| (path, i)).collect();
        let current = state.generation;
        let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut state.pending)
            .into_iter()
            .partition(|job| job.generation >= current || state.visible.contains_key(&job.path));
        state.pending = keep;
        state.generation += 1;
        gone.into_iter().flat_map(|job| job.waiters).collect()
    }

    /// The next job, waiting until there is one.
    pub fn next(&self) -> Job<R> {
        let mut state = self.state.lock().expect("queue lock");
        loop {
            if let Some(job) = take_best(&mut state) {
                return job;
            }
            state = self.ready.wait(state).expect("queue lock");
        }
    }

    #[cfg(test)]
    fn try_next(&self) -> Option<Job<R>> {
        take_best(&mut self.state.lock().unwrap())
    }
}

/// Visible first, in the grid's order; otherwise the newest request,
/// which is most likely where the grid is heading.
fn take_best<R>(state: &mut State<R>) -> Option<Job<R>> {
    let visible = &state.visible;
    let index = state
        .pending
        .iter()
        .enumerate()
        .filter_map(|(i, job)| visible.get(&job.path).map(|pos| (*pos, i)))
        .min()
        .map(|(_, i)| i)
        .or_else(|| state.pending.len().checked_sub(1))?;
    Some(state.pending.remove(index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(name: &str, size: u32) -> Slot {
        Slot { key: name.len() as u64 * 1000 + u64::from(size), file: PathBuf::from(format!("/cache/{name}-{size}")) }
    }

    fn push(queue: &Queue<u32>, name: &str, waiter: u32) {
        queue.push(PathBuf::from(name), Kind::Image, 320, slot(name, 320), None, waiter);
    }

    fn order(queue: &Queue<u32>) -> Vec<String> {
        std::iter::from_fn(|| queue.try_next()).map(|job| job.path.display().to_string()).collect()
    }

    #[test]
    fn visible_first_in_grid_order_then_newest() {
        let queue = Queue::new();
        for (i, name) in ["a", "bb", "ccc", "dddd"].iter().enumerate() {
            push(&queue, name, i as u32);
        }
        queue.set_visible(vec!["ccc".into(), "a".into()]);
        assert_eq!(order(&queue), ["ccc", "a", "dddd", "bb"]);
    }

    #[test]
    fn equal_requests_share_one_job() {
        let queue = Queue::new();
        push(&queue, "a", 1);
        push(&queue, "a", 2);
        let job = queue.try_next().unwrap();
        assert_eq!(job.waiters, [1, 2]);
        assert!(queue.try_next().is_none());
    }

    #[test]
    fn scrolled_away_jobs_are_dropped_after_one_more_list() {
        let queue = Queue::new();
        push(&queue, "a", 1);
        // Asked for after the last list: kept, the list may lag behind.
        assert!(queue.set_visible(vec!["bb".into()]).is_empty());
        // Still not visible a list later: dropped, waiters returned.
        assert_eq!(queue.set_visible(vec!["bb".into()]), [1]);
        assert!(queue.try_next().is_none());
    }

    #[test]
    fn visible_jobs_are_never_dropped() {
        let queue = Queue::new();
        push(&queue, "a", 1);
        queue.set_visible(vec!["a".into()]);
        assert!(queue.set_visible(vec!["a".into()]).is_empty());
        assert_eq!(order(&queue), ["a"]);
    }
}
