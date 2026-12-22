//! When plugins run, and in what order.
//!
//! Each plugin has a FIFO mailbox; a plugin is on at most one worker, so the
//! number of plugins never changes the number of threads. Two lanes: work the
//! person is waiting for (hooks, commands, clicks) goes before background work
//! (events, timers), and one worker never takes background work, so a slow
//! event handler can't delay a send.
//!
//! Nothing blocks a worker. HTTP, storage, timers and prompts are requests that
//! the parent answers later, and a guest that wants to wait returns instead.
//! Deadlines are the watchdog's: it holds each running call's deadline, fires
//! the cancel, and discards an instance that stopped at an arbitrary point.
//!
//! Calls for different plugins overlap inside the runtime: the backend keeps one
//! lock per plugin, so a background event handler can't hold the path an
//! interactive send needs. Whichever worker frees up still takes the person's
//! work first, which is what the lanes buy on top of that.

use std::collections::{HashMap, VecDeque};

use std::io;

use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use std::thread::{self, JoinHandle};

use std::time::{Duration, Instant};

use tracing::{debug, warn};

use icebreak_plugin_api::PluginId;

use icebreak_plugin_api::call::{CommandInvocation, CommandOutcome, HostReturn, base64};

use icebreak_plugin_api::guest::CallResult;

use icebreak_plugin_api::hook::{HookKind, HookOutcome, HookRequest, Lane};

use icebreak_plugin_api::limits;

use icebreak_plugin_api::message::{Fault, FaultKind, FromHelper, PluginStatus};

use crate::backend::{Backend, CancelToken, Events, HookRun, LoadSpec, Wait, Waits};

use crate::pipe::{Outbox, Waker};

mod activate;
mod clock;
mod code_block;
mod job;
mod next;
mod resume;
mod shared;
mod state;

pub(crate) use clock::ThreadClock;
use job::*;
use shared::*;
pub use state::*;

/// The most work one plugin's background lane holds.
///
/// Events, decorations, badges and colours queue there while the plugin is
/// busy, and a slow plugin on a busy server would otherwise grow its lane, and
/// the helper's memory, for as long as the server talks. Past this the oldest
/// droppable job is answered as if the plugin had said nothing, which is what
/// the row showed while it waited; a hook is never dropped, since one that says
/// a message mustn't go without it has to be asked.
pub const BACKGROUND_CAP: usize = 1024;

/// How long one batch of events may run. Events aren't on a person's path, so
/// this is looser than a hook's budget, but a batch that never returns holds
/// its mailbox and its instance's memory.
const EVENT_BUDGET: Duration = Duration::from_millis(250);

/// How long a command may run. A command was typed by a person who is waiting
/// for it, and the parent waits the same two seconds for the answer.
const COMMAND_BUDGET: Duration = Duration::from_secs(2);

/// How long one plugin's call into another may run. The caller is waiting for
/// the answer as certainly as a command's typist is, so it gets the same
/// budget; the parent holds the same one and answers the caller rather than
/// leaving it waiting for an instance that was discarded.
const INVOKE_BUDGET: Duration = Duration::from_secs(2);

/// The environment variable a test harness that starts the helper itself
/// sets to stretch every per-call budget above, by a whole factor from 1 to 10:
/// a test on a loaded machine (a compile beside it) otherwise trips a 250 ms
/// wall-clock budget that has nothing to do with what it tests. Icebreak never
/// passes it (the helper's environment is an allow-list), so a person's
/// helper keeps the budgets as written. Hook budgets are the request's own and
/// aren't stretched.
pub const SLACK_VARIABLE: &str = "ICEBREAK_PLUGINS_TEST_SLACK";

/// `budget` stretched by [`SLACK_VARIABLE`], read once.
fn slack(budget: Duration) -> Duration {
    static FACTOR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let factor = *FACTOR.get_or_init(|| {
        std::env::var(SLACK_VARIABLE)
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .map_or(1, |factor| factor.clamp(1, 10))
    });
    budget * factor
}

/// How long one plugin's `ib_decorate` may run. A row is on screen and its
/// decoration is a nicety: it gets the plan's 16 ms, and a plugin that misses
/// it leaves the row plain until it is asked again.
const DECORATE_BUDGET: Duration = Duration::from_millis(16);

/// How long a plugin's `ib_input` may run.
///
/// The person already clicked, so nothing waits on the answer; what this bounds
/// is how long one stuck instance blocks the lane it is in. A quarter of a
/// second is enough to send, draw or answer through a host call, and short
/// enough that a hung plugin is noticed while the person still remembers
/// clicking. Like every budget here it is the guest's own time: a host call
/// that holds it waiting for Icebreak's answer moves the deadline later
/// (`answers::Clock`), so a click that starts something slow, such as a share,
/// never faults the plugin for Icebreak's lateness.
const INPUT_BUDGET: Duration = Duration::from_millis(250);

/// How long one plugin's `ib_identity` may run. The answer is kept and used by
/// every surface that shows that person, so it is asked once and not per row;
/// it still runs in the background lane, and the person is drawn as Icebreak
/// already knows them until it comes.
const IDENTITY_BUDGET: Duration = Duration::from_millis(16);

/// How long one plugin's `ib_code_block` may run. A block is on screen and its
/// colours are a nicety, like a decoration's: it gets the plan's 16 ms, and a
/// block that misses it is drawn plain, which is what it looked like anyway.
const CODE_BLOCK_BUDGET: Duration = Duration::from_millis(16);

/// How long `ib_deactivate` may take. Its answer is a convenience handed to the
/// next activation, so it gets long enough to write that and no longer: an
/// instance going away must not hold the helper.
const DEACTIVATE_BUDGET: Duration = Duration::from_millis(100);

/// How long instantiating a module and its `ib_activate` may take, and how long
/// compiling one may take: both are slow on a cold cache and neither is a
/// plugin misbehaving.
const START_BUDGET: Duration = Duration::from_secs(2);

/// How often the watchdog fires a deadline that has already passed.
///
/// A cancel reaches a guest only while the runtime is holding the call it is
/// for: one aimed at a worker still on its way into the backend, or at a call
/// the runtime hasn't started, is dropped there. So a missed deadline is fired
/// again at this pace for as long as its call is out, which is well inside the
/// budgets a person waits on and far inside the 30 s backstop.
const RE_FIRE: Duration = Duration::from_millis(1);

/// The slowest the watchdog re-fires a deadline that is long past.
///
/// A call that ignores its cancel for good, such as a load still compiling
/// bytecode, would otherwise wake the watchdog a thousand times a second for
/// as long as it runs. The pace backs off with how late the call is: a quarter
/// of the lateness, from [`RE_FIRE`] up to this.
const RE_FIRE_MAX: Duration = Duration::from_millis(50);

/// How long loading a module may take: reading and compiling a large script on
/// a slow machine, which no cancel can stop, so this only decides when a load
/// that is still going counts as a fault.
const LOAD_BUDGET: Duration = Duration::from_secs(20);

/// Bytes in a page of guest memory, for the helper's own budget.
const PAGE_BYTES: u64 = 64 << 10;

/// How the scheduler is started.
#[derive(Clone, Debug)]
pub struct Config {
    /// Workers to start. Zero takes the machine's shape: two, or one on a
    /// machine with two cores or fewer, where a second would only compete for
    /// the same two.
    pub workers: usize,
    /// How long an instance may go without a call before it is evicted. Five
    /// minutes in a real helper; a test sets a few milliseconds, since it can't
    /// wait for the real one.
    pub idle_after: Duration,
    /// The helper's whole budget for plugin memory. [`limits::MAX_HELPER_BYTES`]
    /// in a real helper, and the person's choice after a
    /// [`Scheduler::set_limits`]; a test sets a smaller one where the real
    /// budget would need more instances than the test has.
    pub budget_bytes: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            workers: 0,
            idle_after: Duration::from_millis(limits::IDLE_EVICTION_MS),
            budget_bytes: limits::MAX_HELPER_BYTES,
        }
    }
}

impl Config {
    /// The worker count this machine gets.
    fn worker_count(&self) -> usize {
        if self.workers > 0 {
            return self.workers;
        }
        match thread::available_parallelism() {
            Ok(cores) if cores.get() > 2 => 2,
            _ => 1,
        }
    }
}

/// What the parent asked for, once its frame is decoded.
#[derive(Clone, Debug)]
pub enum Message {
    /// Take a module and its limits, without activating it.
    Load { spec: LoadSpec },
    /// Drop a module and its instance, keeping nothing.
    Unload { plugin: PluginId },
    /// Load the module first when `load` is there, then instantiate and call
    /// `ib_activate`; answered with [`FromHelper::Activated`].
    ///
    /// The two jobs are queued back to back in the plugin's own mailbox, so its
    /// module is loaded and its instance started as one step of the phase, while
    /// other plugins' loads run on other workers meanwhile.
    Activate {
        id: u64,
        plugin: PluginId,
        load: Option<LoadSpec>,
    },
    /// Call `ib_deactivate`; answered with [`FromHelper::Deactivated`].
    Deactivate { id: u64, plugin: PluginId },
    /// Run the instance again with nothing new: a repeat timer's trigger.
    /// Nothing answers it, because the clock that sent it isn't waiting.
    Kick {
        plugin: PluginId,
        /// The timer that fired, by its tag.
        timer: Option<String>,
    },
    /// One batch of events; answered with [`FromHelper::EventDone`]. What
    /// other plugins published to this one's topics travels in it, because a
    /// subscriber handles both in one call.
    Event {
        id: u64,
        plugin: PluginId,
        events: Events,
    },
    /// One hook, for the whole chain at once; answered with
    /// [`FromHelper::HookDone`].
    Hook {
        id: u64,
        chain: Vec<PluginId>,
        /// Message interceptors the user has allowed to stop the chain.
        blockers: Vec<PluginId>,
        request: HookRequest,
    },
    /// A command someone typed; answered with [`FromHelper::CommandDone`].
    Command {
        id: u64,
        plugin: PluginId,
        command: CommandInvocation,
    },
    /// One export of one plugin, called for another: `plugin.call`, answered
    /// with [`FromHelper::Invoked`].
    Invoke {
        id: u64,
        plugin: PluginId,
        function: String,
        args_base64: String,
    },
    /// What a plugin draws under a message, answered with
    /// [`FromHelper::Decorated`]: `ib_decorate`'s export, with the row.
    Decorate {
        id: u64,
        plugin: PluginId,
        message: String,
        request: icebreak_plugin_api::message::DecorateRequest,
    },
    /// How a plugin says one person looks, answered with
    /// [`FromHelper::Identity`]: `ib_identity`'s export, with the pair.
    Identity {
        id: u64,
        plugin: PluginId,
        request: icebreak_plugin_api::identity::IdentityRequest,
    },
    /// What a plugin makes of one code block, answered with
    /// [`FromHelper::CodeBlock`]: `ib_code_block`'s export, with the block.
    CodeBlock {
        id: u64,
        plugin: PluginId,
        request: icebreak_plugin_api::code::CodeBlockRequest,
    },
    DecorateMember {
        id: u64,
        plugin: PluginId,
        member: String,
        request: icebreak_plugin_api::message::DecorateMemberRequest,
    },
    Input {
        id: u64,
        plugin: PluginId,
        input: icebreak_plugin_api::message::InputEvent,
    },
    /// The parent's answer to a guest's host call.
    Return {
        plugin: PluginId,
        call: u64,
        answer: HostReturn,
    },
    /// Evict now: the parent's idle clock ran out, or it wants the memory.
    Evict { plugin: PluginId },
}

/// The mailboxes, the lanes, the deadlines and the watchdog.
pub struct Scheduler<B: Backend + 'static> {
    shared: Arc<Shared<B>>,
    workers: Vec<JoinHandle<()>>,
    watchdog: Option<JoinHandle<()>>,
}

impl<B: Backend + 'static> Scheduler<B> {
    /// Starts the workers and the watchdog around a backend.
    pub fn start(backend: B, outbox: Outbox, waker: Waker, config: Config) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new(config.idle_after, config.budget_bytes)),
            work: Condvar::new(),
            watch: Condvar::new(),
            backend,
            outbox,
            waker,
        });

        // The runtime is the only thing that sees a guest's host call or its
        // timers, so it is where both are reported from; the account is the
        // scheduler's, and a weak handle to it is what the runtime holds. A
        // shared one would be a cycle: the account owns the runtime.
        let waits: Waits = {
            let account = Arc::downgrade(&shared);
            Arc::new(move |plugin: &PluginId, wait: Wait| {
                if let Some(account) = account.upgrade() {
                    account.waits(plugin, wait);
                }
            })
        };
        shared.backend.set_wait_sink(waits);

        let count = config.worker_count();
        let mut workers = Vec::with_capacity(count);
        for index in 0..count {
            // The first worker takes both lanes; the rest take interactive work
            // only, so a slow event handler can never delay a send. On a
            // machine with one worker, that worker has to take both or
            // background work would never run.
            let background = index == 0 || count == 1;
            let shared = Arc::clone(&shared);
            workers.push(
                thread::Builder::new()
                    .name(format!("plugin-worker-{index}"))
                    .spawn(move || work(shared, background))?,
            );
        }
        let watchdog = {
            let shared = Arc::clone(&shared);
            thread::Builder::new()
                .name("plugin-watchdog".into())
                .spawn(move || watch(shared))?
        };
        Ok(Scheduler {
            shared,
            workers,
            watchdog: Some(watchdog),
        })
    }

    /// Queues what the parent asked for, in the lane it belongs to.
    pub fn send(&self, message: Message) {
        self.shared.enqueue(message);
    }

    /// The host calls the parent hasn't answered for a plugin yet.
    ///
    /// This is what keeps the instance off the eviction list, and it is the only
    /// way to see it: a hold that was never recorded writes no frame, so it
    /// shows only as an instance evicted while a guest was waiting to be
    /// resumed.
    pub fn waiting(&self, plugin: &PluginId) -> usize {
        let state = lock(&self.shared.state);
        state
            .index
            .get(plugin)
            .map_or(0, |&slot| state.slots[slot].waiting.len())
    }

    /// Takes new limits: how long an instance may sit without a call, and the
    /// helper's whole memory budget, both at once.
    ///
    /// A budget the live caps no longer fit evicts the least recently used
    /// instances that may go, and only those: a busy instance, one a guest is
    /// waiting on, one holding a timer or with work in its mailbox stays, and
    /// the helper remains over budget rather than dropping it. The victims are
    /// queued as conditional work for a worker — this runs on the pipe loop,
    /// which must never touch the runtime — and each one is checked again
    /// where it is dropped: a hold or work that arrived after the victim was
    /// chosen keeps the instance, and so does a drop or a raised budget that
    /// has already made the eviction unnecessary, because the choice was made
    /// under this lock and carried out later. The parent's own `Evict` is a
    /// different thing and stays unconditional: it is the parent saying the
    /// instance goes now.
    /// The watchdog is woken too, so a shorter idle is measured now rather than
    /// when the old deadline would have come round.
    pub fn set_limits(&self, idle_after: Duration, budget_bytes: u64) {
        let victims = {
            let mut state = lock(&self.shared.state);
            state.idle_after = idle_after;
            state.budget_bytes = budget_bytes;
            state.over_budget()
        };
        self.shared.watch.notify_all();
        for plugin in victims {
            self.shared.queue_evict_for_limits(&plugin);
        }
    }

    /// Stops the watchdog and the workers, dropping work that hasn't started.
    pub fn shutdown(&mut self) {
        {
            let mut state = lock(&self.shared.state);
            state.stopping = true;
        }
        self.shared.work.notify_all();
        self.shared.watch.notify_all();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        if let Some(watchdog) = self.watchdog.take() {
            let _ = watchdog.join();
        }
    }
}
