//! Memory given back while the machine is short of it.
//!
//! The system says when it is: a pressure stall trigger on Linux, the
//! low-memory notification and the video memory budget on Windows
//! ([`watch`]), and the warnings the window receives ([`warn`]). Nothing here
//! wakes while there's enough, but once after many pictures were decoded, to
//! give back what that left ([`used`]), and once nobody has used the app for a
//! while ([`in_use`]). While short, one thread gives the allocator's
//! free pages back once and then looks now and then whether it can stop. What
//! else is given back is up to whoever asks to be told ([`on_short`]). See
//! docs/memory.md.

mod heap;
mod leftovers;
mod mapped;
mod policy;
mod rest;
mod rows;
mod watch;

use std::{
    sync::{Arc, Mutex, MutexGuard, Once, PoisonError},
    time::{Duration, Instant},
};

pub use leftovers::used;
use policy::{Look, Policy};
pub use rest::{give_back, in_use};
pub use rows::{Words, rows};

/// How long those told have to let go before the heap is given back.
const HEAP_AFTER: Duration = Duration::from_secs(2);

/// What said memory is short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Tasks stalled for memory (Linux).
    Stalls,
    /// The low-memory resource notification (Windows).
    LowMemory,
    /// The video memory budget fell under what's held (Windows).
    VideoMemory,
    /// A warning the window received.
    System,
    /// Forced, by a test or a measurement.
    Test,
}

/// What was let go of the last time memory ran short.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub pictures: u64,
    pub picture_bytes: u64,
    pub preview_bytes: u64,
    /// How much the process's own memory fell as its free pages went.
    pub heap_bytes: u64,
}

/// How this process stands, for diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// While short, what said so and for how long it has been.
    pub short: Option<(Source, Duration)>,
    /// How many times it has been short since start.
    pub times: u32,
    pub given: Given,
}

type Listener = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct State {
    policy: Policy,
    listeners: Vec<Listener>,
    enough: Vec<Listener>,
    quiet: Vec<Listener>,
    given: Given,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(Mutex::default);
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts listening to the system, once a process.
pub fn watch() {
    static STARTED: Once = Once::new();
    STARTED.call_once(watch::start);
}

/// Calls `tell`, on a thread of this crate's or of whoever warned, each time
/// memory turns short. It must not wait for anything.
pub fn on_short(tell: impl Fn() + Send + Sync + 'static) {
    state().listeners.push(Arc::new(tell));
}

/// Calls `tell`, on a thread of this crate's, each time memory is no longer
/// short. It must not wait for anything.
pub fn on_enough(tell: impl Fn() + Send + Sync + 'static) {
    state().enough.push(Arc::new(tell));
}

/// Calls `tell`, on a thread of this crate's, once many pictures were decoded,
/// no more are and nobody is using the app ([`used`]), before the free heap goes back. It must not
/// wait for anything.
pub fn on_quiet(tell: impl Fn() + Send + Sync + 'static) {
    state().quiet.push(Arc::new(tell));
}

/// Memory is short, says `source`.
pub fn warn(source: Source) {
    if !watch::heard(source) || !policy::believed(source, free_percent()) {
        return;
    }
    let listeners = {
        let mut state = state();
        if !state.policy.warned(source, Instant::now()) {
            return;
        }
        state.given = Given::default();
        state.listeners.clone()
    };
    // Its own thread: whoever warned may be the window's.
    let settle = move || {
        let free_then = free_percent();
        for tell in &listeners {
            tell();
        }
        settle(source, free_then);
    };
    if let Err(error) = std::thread::Builder::new()
        .name("icebreak-memory".to_owned())
        .spawn(settle)
    {
        tracing::warn!(%error, "memory stays marked short");
    }
}

/// Gives the heap back, then waits until memory is no longer short.
fn settle(source: Source, free_then: Option<u64>) {
    std::thread::sleep(HEAP_AFTER);
    gave(Given {
        heap_bytes: heap::release(),
        ..Given::default()
    });
    let given = status().given;
    tracing::info!(
        ?source,
        free_percent = free_then,
        pictures = given.pictures,
        picture_bytes = given.picture_bytes,
        preview_bytes = given.preview_bytes,
        heap_bytes = given.heap_bytes,
        "memory is short; gave some back"
    );
    loop {
        let free = free_percent();
        let look = state().policy.look(free, Instant::now());
        match look {
            Look::Wait(wait) => std::thread::sleep(wait),
            Look::Left(after) => {
                tracing::debug!(
                    after_s = after.as_secs(),
                    free_percent = free,
                    "memory is no longer short"
                );
                let enough = state().enough.clone();
                for tell in &enough {
                    tell();
                }
                return;
            }
        }
    }
}

/// Gives the allocator's free pages back, later and on a thread of its own,
/// without memory being short: for one that won't need them for a while, as
/// a phone app that was just hidden.
pub fn release_heap() {
    let release = || {
        std::thread::sleep(HEAP_AFTER);
        tracing::info!(heap_bytes = heap::release(), "gave the free heap back");
    };
    if let Err(error) = std::thread::Builder::new()
        .name("icebreak-memory".to_owned())
        .spawn(release)
    {
        tracing::warn!(%error, "the free heap stays");
    }
}

/// Counts what was let go since memory turned short; nothing while it isn't.
pub fn gave(more: Given) {
    let mut state = state();
    if state.policy.short().is_none() {
        return;
    }
    state.given.pictures += more.pictures;
    state.given.picture_bytes += more.picture_bytes;
    state.given.preview_bytes += more.preview_bytes;
    state.given.heap_bytes += more.heap_bytes;
}

pub fn status() -> Status {
    let state = state();
    Status {
        short: state
            .policy
            .short()
            .map(|episode| (episode.source, episode.since.elapsed())),
        times: state.policy.times(),
        given: state.given,
    }
}

/// The share of memory available, where the system says.
fn free_percent() -> Option<u64> {
    let system = system_free_percent();
    // A limit on the app alone can run out first.
    #[cfg(target_os = "linux")]
    if let Some(own) = watch::own_free_percent() {
        return Some(system.map_or(own, |system| system.min(own)));
    }
    system
}

fn system_free_percent() -> Option<u64> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Some(percent) = proc_meminfo_free_percent() {
        return Some(percent);
    }
    sysinfo_free_percent()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn proc_meminfo_free_percent() -> Option<u64> {
    use std::io::Read;
    let mut file = std::fs::File::open("/proc/meminfo").ok()?;
    let mut buf = [0u8; 512];
    let n = file.read(&mut buf).ok()?;
    if let Ok(head) = std::str::from_utf8(&buf[..n])
        && let Some(percent) = parse_meminfo_free_percent(head)
    {
        return Some(percent);
    }
    if n < buf.len() {
        return None;
    }
    let all = std::fs::read_to_string("/proc/meminfo").ok()?;
    parse_meminfo_free_percent(&all)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn parse_meminfo_free_percent(contents: &str) -> Option<u64> {
    let mut total = None;
    let mut available = None;
    for line in contents.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = rest.split_whitespace().next()?.parse::<u64>().ok();
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            available = rest.split_whitespace().next()?.parse::<u64>().ok();
        }
        if let (Some(avail), Some(tot)) = (available, total) {
            return avail.checked_mul(100)?.checked_div(tot);
        }
    }
    None
}

fn sysinfo_free_percent() -> Option<u64> {
    static SYSTEM: std::sync::LazyLock<Mutex<Option<sysinfo::System>>> =
        std::sync::LazyLock::new(|| Mutex::new(sysinfo::System::new().ok()));
    let mut guard = SYSTEM.lock().unwrap_or_else(PoisonError::into_inner);
    let system = match guard.as_mut() {
        Some(sys) => sys,
        None => guard.insert(sysinfo::System::new().ok()?),
    };
    system.refresh_memory();
    system
        .available_memory()
        .checked_mul(100)?
        .checked_div(system.total_memory())
}
