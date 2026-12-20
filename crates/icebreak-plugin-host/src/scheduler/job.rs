use super::*;

/// A fault for a call that ran past its deadline. The instance is discarded
/// because the cancel stopped it at an arbitrary point.
pub(super) fn deadline_fault(what: &str) -> Fault {
    Fault {
        kind: FaultKind::Deadline,
        reason: format!("{what} ran past its deadline"),
    }
}

/// The earlier of two wakeups.
/// How often a plugin's processor time is told to the parent at most.
pub(super) const USAGE_EVERY: Duration = Duration::from_secs(1);

/// The processor time this thread has taken, which is the guest's while a
/// worker runs one call: the thread's own clock on Linux and Windows,
/// elsewhere the wall clock since the helper started.
pub(super) fn thread_cpu() -> Duration {
    #[cfg(target_os = "linux")]
    {
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `now` is a valid timespec this call writes, and the clock id
        // is one Linux defines; a failure leaves it zero, which charges nothing.
        let failed =
            unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut now) } != 0;
        if failed {
            return Duration::ZERO;
        }
        Duration::new(
            u64::try_from(now.tv_sec).unwrap_or(0),
            u32::try_from(now.tv_nsec).unwrap_or(0),
        )
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
        let mut times: [FILETIME; 4] = [FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        }; 4];
        let [creation, exit, kernel, user] = &mut times;
        // SAFETY: four FILETIMEs the call writes, for the pseudo-handle of
        // the calling thread; a failure leaves them zero, which charges
        // nothing.
        let failed = unsafe {
            GetThreadTimes(
                GetCurrentThread(),
                &raw mut *creation,
                &raw mut *exit,
                &raw mut *kernel,
                &raw mut *user,
            )
        } == 0;
        if failed {
            return Duration::ZERO;
        }
        let ticks = |time: &FILETIME| {
            (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
        };
        // Both in 100-nanosecond units.
        Duration::from_nanos((ticks(kernel) + ticks(user)).saturating_mul(100))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        static STARTED: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
        STARTED.elapsed()
    }
}

pub(super) fn earliest(current: Option<Instant>, candidate: Instant) -> Option<Instant> {
    Some(current.map_or(candidate, |current| current.min(candidate)))
}

/// Takes a lock, ignoring poisoning: one panicking worker must not stop the
/// rest from running plugins.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The work in a plugin's queue.
pub(super) enum Job {
    Load(LoadSpec),
    Unload,
    Evict,
    /// A lowered budget's eviction, dropped only if the instance is still one
    /// the budget may take when a worker reaches it.
    EvictIfIdle,
    Activate,
    Deactivate,
    Kick(Vec<String>),
    Event(Events),
    Hook(HookRequest, Vec<PluginId>),
    Command(CommandInvocation),
    Invoke {
        function: String,
        args_base64: String,
    },
    DecorateMember {
        member: String,
        request: serde_json::Value,
    },
    Input {
        input: icebreak_plugin_api::message::InputEvent,
    },
    Decorate {
        message: String,
        request: serde_json::Value,
    },
    Identity {
        person: String,
        server: Option<String>,
        request: serde_json::Value,
    },
    CodeBlock {
        block: String,
        text: String,
        request: serde_json::Value,
    },
    /// Answers to the guest's host calls, in the order the parent sent them.
    Return {
        results: Vec<CallResult>,
    },
}

impl Job {
    /// Whether the cap on a background lane may answer this job as "nothing"
    /// rather than run it. A hook may not: one that says a message mustn't go
    /// without it has to be asked, so it is never dropped to make room.
    pub(super) fn droppable(&self) -> bool {
        matches!(
            self,
            Job::Event(..)
                | Job::Decorate { .. }
                | Job::DecorateMember { .. }
                | Job::Identity { .. }
                | Job::CodeBlock { .. }
        )
    }
}

/// One unit of work, with the reply frame it answers.
pub(super) struct Task {
    /// The parent's frame id, or `0` when nothing waits for an answer.
    pub(super) id: u64,
    pub(super) lane: Lane,
    /// The plugins it occupies: one for most work, the whole chain for a hook.
    pub(super) slots: Occupied,
    pub(super) job: Job,
}

impl Task {
    /// The plugin whose mailbox holds the task, and which a single-plugin task
    /// is about.
    pub(super) fn owner(&self) -> usize {
        self.slots.as_slice()[0]
    }
}

/// The plugins a task occupies, without an allocation for the usual case of
/// one: every event and command would otherwise need a vector.
pub(super) enum Occupied {
    One(usize),
    Chain(Vec<usize>),
}

impl Occupied {
    pub(super) fn as_slice(&self) -> &[usize] {
        match self {
            Occupied::One(slot) => std::slice::from_ref(slot),
            Occupied::Chain(slots) => slots,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.as_slice().len()
    }
}

/// One plugin's place in the scheduler.
pub(super) struct Slot {
    pub(super) id: Arc<PluginId>,
    /// Work the person is waiting for: hooks, commands, clicks, activation.
    pub(super) interactive: VecDeque<Arc<Task>>,
    /// Work nobody is waiting for: events, timer ticks, loading.
    pub(super) background: VecDeque<Arc<Task>>,
    /// Whether it is in the rotation already.
    pub(super) queued: bool,
    /// Whether a worker or an admission's in-progress eviction holds it, 0 or 1.
    pub(super) busy: bool,
    /// Whether an instance is up, or an activation in progress has reserved its cap.
    pub(super) live: bool,
    /// The module in the runtime, once the parent has loaded it.
    pub(super) loaded: Option<LoadSpec>,
    /// A module the parent loaded and hasn't activated yet.
    ///
    /// Loading and activating are two phases: the parent loads a plugin's whole
    /// dependency closure in parallel and then activates it, so between the
    /// two there is a slot with a module in the runtime and no instance. That
    /// is work in progress, not an idle helper: counting it as idle let the
    /// helper leave in the gap, and the activation that arrived a moment later
    /// reached a closed pipe.
    pub(super) pending: bool,
    /// The pages its manifest allows, which is what admission control sums: a
    /// ceiling, not what the instance touched.
    pub(super) memory_pages: u32,
    /// When a fault last counted against it.
    pub(super) strikes: VecDeque<Instant>,
    pub(super) status: PluginStatus,
    /// The last call it was given, for idle eviction.
    pub(super) last_call: Instant,
    /// The host calls the parent hasn't answered, by the id it will answer
    /// under.
    ///
    /// By id rather than counted: the parent answers every request a guest
    /// sends, including the posts nothing waits on, and an answer that arrived
    /// for one of those mustn't release a hold another call is still using.
    pub(super) waiting: Vec<u64>,
    /// Whether it holds a timer.
    pub(super) timer: bool,
    /// Whether its background lane is full and dropping work, so that is said
    /// once rather than for every job; cleared when the lane empties.
    pub(super) overflowing: bool,
    /// The processor time its code has taken, how many calls into it ran,
    /// and when the parent was last told.
    pub(super) cpu: Duration,
    pub(super) calls: u64,
    pub(super) cpu_told: Option<Instant>,
    /// Something moved since the parent was last told (a call inside the
    /// second since, an instance dropped), which the watchdog tells once that
    /// second is up: a plugin that stops being called still has its last
    /// second counted, and its memory going back to nothing is seen.
    pub(super) usage_untold: bool,
}

impl Slot {
    pub(super) fn new(id: PluginId) -> Self {
        Slot {
            id: Arc::new(id),
            interactive: VecDeque::new(),
            background: VecDeque::new(),
            queued: false,
            busy: false,
            live: false,
            loaded: None,
            pending: false,
            memory_pages: limits::DEFAULT_MEMORY_PAGES,
            strikes: VecDeque::new(),
            status: PluginStatus::Installed,
            last_call: Instant::now(),
            waiting: Vec::new(),
            timer: false,
            overflowing: false,
            cpu: Duration::ZERO,
            calls: 0,
            cpu_told: None,
            usage_untold: false,
        }
    }

    pub(super) fn has_work(&self) -> bool {
        !self.interactive.is_empty() || !self.background.is_empty()
    }

    /// The task the mailbox would run next: the interactive lane first, FIFO
    /// within a lane.
    pub(super) fn head(&self) -> Option<&Arc<Task>> {
        self.interactive.front().or_else(|| self.background.front())
    }

    pub(super) fn pop(&mut self) -> Option<Arc<Task>> {
        if self.interactive.is_empty() {
            let task = self.background.pop_front();
            if self.background.is_empty() {
                self.overflowing = false;
            }
            task
        } else {
            self.interactive.pop_front()
        }
    }

    /// Nothing is waiting on it, so its memory can go back.
    pub(super) fn unheld(&self) -> bool {
        self.waiting.is_empty() && !self.timer
    }
}

/// A call the watchdog holds a deadline for.
///
/// No slot is kept here: the worker that made the call is the one that knows
/// which instances it was for, and it is the one that discards them when the
/// call comes back late.
pub(super) struct Running {
    pub(super) serial: u64,
    /// When the call has to be done by, or `None` while it is still queued
    /// behind another call's hold on the backend.
    ///
    /// A call waiting for the backend hasn't started, and charging it for the
    /// wait would fault a plugin that never ran; so the entry is registered
    /// before the wait, for the workers to see, and the clock starts when the
    /// call does.
    pub(super) deadline: Option<Instant>,
    /// Set when the deadline passed, so the worker knows the call ran late.
    pub(super) fired: bool,
    /// Taken from the runtime when the call started, and fired by the
    /// watchdog when the deadline passes.
    pub(super) triggers: Triggers,
    /// How long the host calls the guest waited on held it, which moves the
    /// deadline later: a guest is charged for its own time, never Icebreak's.
    pub(super) clock: Arc<crate::backend::answers::Clock>,
}

/// What fires a call's deadline: one trigger for most work, one per plugin for
/// a chain, and nothing at all for a runtime that offers none.
#[derive(Default)]
pub(super) enum Triggers {
    #[default]
    None,
    One(CancelToken),
    Many(Vec<CancelToken>),
}

impl Triggers {
    pub(super) fn none() -> Self {
        Triggers::None
    }

    pub(super) fn push(&mut self, trigger: CancelToken) {
        match self {
            Triggers::None => *self = Triggers::One(trigger),
            Triggers::One(first) => {
                let first = Arc::clone(first);
                *self = Triggers::Many(vec![first, trigger]);
            }
            Triggers::Many(triggers) => triggers.push(trigger),
        }
    }

    pub(super) fn as_slice(&self) -> &[CancelToken] {
        match self {
            Triggers::None => &[],
            Triggers::One(trigger) => std::slice::from_ref(trigger),
            Triggers::Many(triggers) => triggers,
        }
    }
}

/// Everything the scheduler owns, behind one lock.
pub(super) struct State {
    pub(super) slots: Vec<Slot>,
    pub(super) index: HashMap<PluginId, usize>,
    /// Plugins with queued work, in the order they were given it: the rotation
    /// is what gives two busy plugins a turn each.
    pub(super) ready: VecDeque<usize>,
    pub(super) running: Vec<Running>,
    pub(super) serial: u64,
    pub(super) idle_after: Duration,
    /// The helper's whole budget for plugin memory, in bytes: what admission
    /// and eviction hold the live caps against.
    pub(super) budget_bytes: u64,
    pub(super) stopping: bool,
    /// Work a full background lane pushed out during one enqueue, answered as
    /// "nothing" once the lock is let go.
    pub(super) dropped: Vec<Arc<Task>>,
}
