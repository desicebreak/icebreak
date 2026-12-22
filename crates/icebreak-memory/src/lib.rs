//! Memory given back while the machine is short of it.
//!
//! The system says when it is: a pressure stall trigger on Linux, the
//! low-memory notification and the video memory budget on Windows
//! ([`watch`]), and the warnings the window receives ([`warn`]). Nothing here
//! wakes while there's enough. While short, one thread looks now and then
//! whether it can stop. What is given back is up to whoever asks to be told
//! ([`on_short`]). See docs/memory.md.

mod policy;
mod watch;

use std::{
    sync::{Arc, Mutex, MutexGuard, Once, PoisonError},
    time::{Duration, Instant},
};

use policy::{Look, Policy};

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

/// How this process stands, for diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// While short, what said so and for how long it has been.
    pub short: Option<(Source, Duration)>,
    /// How many times it has been short since start.
    pub times: u32,
}

type Listener = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct State {
    policy: Policy,
    listeners: Vec<Listener>,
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

/// Memory is short, says `source`.
pub fn warn(source: Source) {
    if !watch::heard(source) {
        return;
    }
    let listeners = {
        let mut state = state();
        if !state.policy.warned(source, Instant::now()) {
            return;
        }
        state.listeners.clone()
    };
    // Its own thread: whoever warned may be the window's.
    let settle = move || {
        tracing::info!(?source, free_percent = free_percent(), "memory is short");
        for tell in &listeners {
            tell();
        }
        settle();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("icebreak-memory".to_owned())
        .spawn(settle)
    {
        tracing::warn!(%error, "memory stays marked short");
    }
}

/// Waits until memory is no longer short.
fn settle() {
    loop {
        let free = free_percent();
        let look = state().policy.look(free, Instant::now());
        match look {
            Look::Wait(wait) => std::thread::sleep(wait),
            Look::Left(after) => {
                tracing::info!(
                    after_s = after.as_secs(),
                    free_percent = free,
                    "memory is no longer short"
                );
                return;
            }
        }
    }
}

pub fn status() -> Status {
    let state = state();
    Status {
        short: state
            .policy
            .short()
            .map(|episode| (episode.source, episode.since.elapsed())),
        times: state.policy.times(),
    }
}

/// The share of memory available, where the system says.
fn free_percent() -> Option<u64> {
    let mut system = sysinfo::System::new().ok()?;
    system.refresh_memory();
    (system.available_memory() * 100).checked_div(system.total_memory())
}
