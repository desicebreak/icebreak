//! Pictures made off the window's thread: a diagram's layout and raster is
//! work with no bound of its own, so it runs on a thread of its own, one
//! at a time, with a deadline. A block asks ([`request`]) every time it is
//! built, and gets what's there: the picture, a wait, or a failure that stays
//! known so it isn't tried again. What finishes is kept by key, up to a
//! memory budget, the least recently shown going first.

use std::{
    collections::{HashMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use rune::{Pixels, Waker};

/// Pictures finished, all together, in bytes of pixels.
const BUDGET: usize = 8 * 1024 * 1024;
/// Waiting jobs; a block turned away asks again when one finishes.
const QUEUE: usize = 8;
/// How long a job may take.
pub const DEADLINE: Duration = Duration::from_millis(250);
/// The most failures remembered.
const FAILURES: usize = 512;
/// A job's thread needs room for the layout's recursion.
const STACK: usize = 16 * 1024 * 1024;

/// A picture, shared as Rune shares them: drawing it again costs a clone.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
}

impl Picture {
    pub fn rgba(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            pixels: Pixels::from_rgba(width, height, rgba),
        }
    }

    fn bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

#[derive(Clone)]
pub enum Status {
    /// Waiting or running, or turned away for now: draw the source.
    Pending,
    Ready(Arc<Picture>),
    Failed,
}

/// What makes a picture. It may run twice: a job that runs late the first
/// time, as one that starts cold does, gets a second go.
pub type Job = Arc<dyn Fn() -> Option<Picture> + Send + Sync>;

enum Entry {
    Waiting,
    Ready(Arc<Picture>, u64),
    Failed,
}

#[derive(Default)]
struct State {
    entries: HashMap<u64, Entry>,
    queue: VecDeque<(u64, Job, u8)>,
    manager: bool,
    bytes: usize,
    tick: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static WAKER: Mutex<Option<Waker>> = Mutex::new(None);
/// Counts finished jobs, for what shows them to build again.
static EPOCH: AtomicU64 = AtomicU64::new(0);
/// Threads still running a job, including ones that passed their deadline.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

fn state() -> MutexGuard<'static, Option<State>> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn set_waker(waker: Waker) {
    if let Ok(mut slot) = WAKER.lock() {
        *slot = Some(waker);
    }
}

/// The window's waker, for what wants to wake it.
pub fn waker() -> Option<Waker> {
    WAKER.lock().ok().and_then(|slot| slot.clone())
}

pub fn epoch() -> u64 {
    EPOCH.load(Ordering::Acquire)
}

/// The picture under `key`, if already known (ready, waiting, or failed),
/// without constructing a job closure or admitting the source.
pub fn lookup(key: u64) -> Option<Status> {
    let mut guard = state();
    let state = guard.as_mut()?;
    state.tick += 1;
    let tick = state.tick;
    match state.entries.get_mut(&key)? {
        Entry::Ready(picture, seen) => {
            *seen = tick;
            Some(Status::Ready(picture.clone()))
        }
        Entry::Failed => Some(Status::Failed),
        Entry::Waiting => Some(Status::Pending),
    }
}

/// The picture under `key`: made on a first ask, which queues `job`.
pub fn request(key: u64, job: impl Fn() -> Option<Picture> + Send + Sync + 'static) -> Status {
    let mut guard = state();
    let state = guard.get_or_insert_with(State::default);
    state.tick += 1;
    let tick = state.tick;
    match state.entries.get_mut(&key) {
        Some(Entry::Ready(picture, seen)) => {
            *seen = tick;
            return Status::Ready(picture.clone());
        }
        Some(Entry::Failed) => return Status::Failed,
        Some(Entry::Waiting) => return Status::Pending,
        None => {}
    }
    if state.queue.len() >= QUEUE {
        return Status::Pending;
    }
    state.entries.insert(key, Entry::Waiting);
    state.queue.push_back((key, Arc::new(job), 0));
    if !state.manager {
        state.manager = true;
        if std::thread::Builder::new()
            .name("code-jobs".into())
            .spawn(manage)
            .is_err()
        {
            state.manager = false;
            state.queue.clear();
            state.entries.insert(key, Entry::Failed);
            return Status::Failed;
        }
    }
    Status::Pending
}

/// Runs the queue, a job at a time, then ends.
fn manage() {
    loop {
        let next = {
            let mut guard = state();
            let state = guard.get_or_insert_with(State::default);
            match state.queue.pop_front() {
                Some(next) => next,
                None => {
                    state.manager = false;
                    return;
                }
            }
        };
        // A job past its deadline can't be stopped: nothing new starts until
        // it ends, so they never pile up.
        while RUNNING.load(Ordering::Acquire) > 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        let (key, job, tries) = next;
        match run(job.clone()) {
            Some(made) => finish(key, made),
            None if tries == 0 => {
                let mut guard = state();
                let state = guard.get_or_insert_with(State::default);
                state.queue.push_front((key, job, 1));
            }
            None => finish(key, None),
        }
    }
}

/// What the job made, or none past the deadline.
fn run(job: Job) -> Option<Option<Picture>> {
    let (sender, receiver) = mpsc::channel();
    RUNNING.fetch_add(1, Ordering::AcqRel);
    let spawned = std::thread::Builder::new()
        .name("code-job".into())
        .stack_size(STACK)
        .spawn(move || {
            let made = catch_unwind(AssertUnwindSafe(|| job())).ok().flatten();
            let _ = sender.send(made);
            RUNNING.fetch_sub(1, Ordering::AcqRel);
        });
    if spawned.is_err() {
        RUNNING.fetch_sub(1, Ordering::AcqRel);
        return Some(None);
    }
    receiver.recv_timeout(DEADLINE).ok()
}

fn finish(key: u64, made: Option<Picture>) {
    {
        let mut guard = state();
        let state = guard.get_or_insert_with(State::default);
        state.tick += 1;
        match made {
            Some(picture) => {
                let size = picture.bytes();
                state.make_room(size);
                state.bytes += size;
                state
                    .entries
                    .insert(key, Entry::Ready(Arc::new(picture), state.tick));
            }
            None => {
                state.forget_failures();
                state.entries.insert(key, Entry::Failed);
            }
        }
    }
    EPOCH.fetch_add(1, Ordering::AcqRel);
    if let Ok(waker) = WAKER.lock()
        && let Some(waker) = waker.as_ref()
    {
        waker();
    }
}

impl State {
    /// Drops the pictures least recently shown until `size` more fits.
    fn make_room(&mut self, size: usize) {
        while self.bytes + size > BUDGET {
            let Some(oldest) = self
                .entries
                .iter()
                .filter_map(|(key, entry)| match entry {
                    Entry::Ready(_, seen) => Some((*seen, *key)),
                    _ => None,
                })
                .min()
            else {
                break;
            };
            if let Some(Entry::Ready(gone, _)) = self.entries.remove(&oldest.1) {
                self.bytes -= gone.bytes();
            }
        }
    }

    fn forget_failures(&mut self) {
        let failed = self
            .entries
            .values()
            .filter(|entry| matches!(entry, Entry::Failed))
            .count();
        if failed >= FAILURES {
            self.entries
                .retain(|_, entry| !matches!(entry, Entry::Failed));
        }
    }
}

/// What the finished pictures hold, in bytes.
#[cfg(test)]
pub fn held() -> usize {
    state().as_ref().map_or(0, |state| state.bytes)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn wait(key: u64, job: impl Fn() -> Option<Picture> + Clone + Send + Sync + 'static) -> Status {
        let start = Instant::now();
        loop {
            let status = request(key, job.clone());
            if !matches!(status, Status::Pending) || start.elapsed() > Duration::from_secs(5) {
                return status;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn square(side: u32) -> Option<Picture> {
        Some(Picture::rgba(
            side,
            side,
            vec![0; (side * side * 4) as usize],
        ))
    }

    #[test]
    fn a_job_runs_once_and_its_picture_is_kept() {
        let before = epoch();
        let first = wait(0xA1, || square(4));
        assert!(matches!(first, Status::Ready(_)));
        assert!(epoch() > before);
        assert!(matches!(
            request(0xA1, || panic!("asked twice")),
            Status::Ready(_)
        ));
    }

    #[test]
    fn a_panic_or_a_none_is_a_failure_that_stays() {
        assert!(matches!(wait(0xA2, || panic!("boom")), Status::Failed));
        assert!(matches!(wait(0xA3, || None), Status::Failed));
        assert!(matches!(request(0xA3, || square(1)), Status::Failed));
    }

    #[test]
    fn a_job_always_past_its_deadline_fails_and_the_next_waits_for_it() {
        let slow = || {
            std::thread::sleep(DEADLINE + Duration::from_millis(150));
            square(2)
        };
        assert!(matches!(wait(0xA4, slow), Status::Failed));
        assert!(matches!(wait(0xA5, || square(2)), Status::Ready(_)));
    }

    #[test]
    fn a_job_late_only_the_first_time_gets_a_second_go() {
        let cold = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let job = move || {
            if cold.swap(false, Ordering::AcqRel) {
                std::thread::sleep(DEADLINE + Duration::from_millis(150));
            }
            square(3)
        };
        assert!(matches!(wait(0xA6, job), Status::Ready(_)));
    }

    #[test]
    fn the_pictures_kept_stay_within_the_budget() {
        for key in 0..40u64 {
            wait(0xB000 + key, || square(512));
        }
        assert!(held() <= BUDGET);
    }
}
