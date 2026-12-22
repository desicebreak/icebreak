use super::*;

/// A shorter idle timeout applies to instances that have already run out the
/// old one: `set_limits` wakes the watchdog rather than leaving it to the
/// deadline it was given.
#[test]
pub(super) fn shortening_the_idle_timeout_evicts_an_already_expired_instance() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);
    // Past the millisecond about to be set, and nowhere near the five minutes
    // the watchdog is sleeping on.
    thread::sleep(Duration::from_millis(50));
    harness
        .scheduler
        .set_limits(Duration::from_millis(1), BUDGET);

    // PATIENCE is five seconds, far inside the five-minute deadline the
    // watchdog would otherwise wait out: this waits on the wake.
    harness.wait_log("evict:com.example.a");
    harness.finish();
}

/// Raising the budget makes room; it takes nothing away.
#[test]
pub(super) fn raising_the_budget_evicts_nothing() {
    let harness = Harness::new(config(1));
    let plugins: Vec<PluginId> = ["a", "b", "c"].iter().map(|name| plugin(name)).collect();
    for (index, name) in plugins.iter().enumerate() {
        harness.load(name, 1024);
        harness.live(name, index as u64 + 1);
    }
    // 192 MiB of caps against 1024 MiB: nothing has to go, and nothing does.
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        1024 << 20,
    );
    for (id, name) in [(10u64, &plugins[0]), (11, &plugins[1]), (12, &plugins[2])] {
        harness.send(Message::Command {
            id,
            plugin: name.clone(),
            command: command("still-here"),
        });
    }
    harness.wait_log("command:com.example.c:still-here");
    assert!(!harness.saw_log("evict:"), "{:?}", harness.log());
    harness.finish();
}

/// The dispatch arm for `ToHelper::Limits` snaps whatever the frame carries,
/// so a zero or a number past every step is a rounding question rather than a
/// budget that empties the helper.
#[test]
pub(super) fn dispatch_snaps_off_step_limits_rather_than_emptying_the_helper() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    let b = plugin("b");
    // Two maximum-cap instances: 128 MiB against the 256 MiB the helper starts
    // with, and exactly what the smallest snapped budget allows.
    harness.load(&a, 1024);
    harness.load(&b, 1024);
    harness.live(&a, 1);
    harness.live(&b, 2);

    for wire in [
        r#"{"t":"limits","memory_mib":0,"idle_minutes":0}"#,
        r#"{"t":"limits","memory_mib":300,"idle_minutes":3}"#,
        r#"{"t":"limits","memory_mib":4294967295,"idle_minutes":4294967295}"#,
    ] {
        let request: ToHelper = serde_json::from_str(wire).expect("a limits frame decodes");
        let ToHelper::Limits {
            memory_mib,
            idle_minutes,
        } = request
        else {
            panic!("`{wire}` decodes to a limits frame");
        };
        // The arm of `host::dispatch`, run as the pipe loop runs it.
        apply_limits(&harness.scheduler, memory_mib, idle_minutes);
    }

    // A budget of zero bytes would evict both; the snapped budgets are 128,
    // 256 and 1024 MiB, and both instances fit even the smallest.
    for (id, name) in [(3u64, &a), (4, &b)] {
        harness.send(Message::Command {
            id,
            plugin: name.clone(),
            command: command("still-here"),
        });
    }
    harness.wait_log("command:com.example.b:still-here");
    assert!(!harness.saw_log("evict:"), "{:?}", harness.log());
    harness.finish();
}

// What a test drives, and what it watches.

/// A worker count, or the machine's own shape when zero.
pub(super) fn config(workers: usize) -> Config {
    Config {
        workers,
        idle_after: Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        budget_bytes: BUDGET,
    }
}

pub(super) fn plugin(name: &str) -> PluginId {
    PluginId::parse(&format!("com.example.{name}")).expect("a valid id")
}

pub(super) fn command(name: &str) -> CommandInvocation {
    CommandInvocation {
        name: name.into(),
        options: serde_json::Map::new(),
        room: None,
    }
}

pub(super) fn event(label: &str) -> EventEnvelope {
    EventEnvelope {
        kind: EventKind::MessageCreate,
        network: Network::new("discord"),
        at: 0,
        room: None,
        author: None,
        own: false,
        payload: serde_json::json!({ "label": label }),
    }
}

/// The scheduler under test, with the frames it writes in hand.
pub(super) struct Harness {
    pub(super) pipe: Pipe,
    pub(super) scheduler: Scheduler<Fake>,
    pub(super) captured: Captured,
    pub(super) fake: Arc<FakeLog>,
}

impl Harness {
    pub(super) fn new(config: Config) -> Self {
        let captured = Captured::default();
        // Nothing arrives from a parent in these tests; only what the helper
        // writes matters.
        let pipe = Pipe::new(io::empty(), captured.clone()).expect("the pipe starts");
        let fake = Arc::new(FakeLog::default());
        let scheduler = Scheduler::start(
            Fake {
                calls: Arc::clone(&fake),
            },
            pipe.outbox(),
            pipe.waker(),
            config,
        )
        .expect("the workers start");
        Harness {
            pipe,
            scheduler,
            captured,
            fake,
        }
    }

    pub(super) fn send(&self, message: Message) {
        self.scheduler.send(message);
    }

    pub(super) fn load(&self, plugin: &PluginId, memory_pages: u32) {
        self.load_with(plugin, memory_pages, false);
    }

    /// Loads a plugin, saying whether it sits in a hook chain.
    pub(super) fn load_with(&self, plugin: &PluginId, memory_pages: u32, hooks: bool) {
        self.send(Message::Load {
            spec: LoadSpec {
                plugin: plugin.clone(),
                entry: PathBuf::from("/dev/null"),
                memory_pages,
                state: None,
                hooks,
            },
        });
        self.wait_log(&format!("load:{plugin}"));
    }

    pub(super) fn activate(&self, plugin: &PluginId, id: u64) {
        self.send(Message::Activate {
            id,
            plugin: plugin.clone(),
            load: None,
        });
    }

    /// Activates a loaded plugin and waits until its instance is up.
    pub(super) fn live(&self, plugin: &PluginId, id: u64) {
        self.activate(plugin, id);
        self.wait_for_reply(id);
    }

    pub(super) fn hold(&self, holding: bool) {
        let mut h = lock(&self.fake.holding);
        *h = holding;
        if !holding {
            self.fake.released.notify_all();
        }
    }

    /// Holds the drop of `plugin` at the instant the runtime is told to let
    /// the instance go: the world can move while it is half gone, which is the
    /// moment a test needs to catch. Every other call runs.
    pub(super) fn hold_drop(&self, plugin: &PluginId) {
        *lock(&self.fake.holding_drop) = Some(format!("evict:{plugin}"));
    }

    pub(super) fn release_drop(&self) {
        *lock(&self.fake.holding_drop) = None;
        self.fake.dropped.notify_all();
    }

    pub(super) fn sleep(&self, duration: Duration) {
        *lock(&self.fake.sleep) = duration;
    }

    /// Has every call wait `duration` off the processor, as on a machine too
    /// busy to run it.
    pub(super) fn starved(&self, duration: Duration) {
        *lock(&self.fake.starved) = duration;
    }

    /// Has every call wait `duration` on a host call first.
    pub(super) fn held_by_host(&self, duration: Duration) {
        *lock(&self.fake.held) = duration;
    }

    /// What `plugin` answers every hook with.
    pub(super) fn hook_answer(&self, plugin: &PluginId, outcome: HookOutcome) {
        lock(&self.fake.hook_outcomes).push((plugin.clone(), outcome));
    }

    /// Reports what a guest left the plugin waiting on, through the sink the
    /// scheduler gave the backend: the same path a host call takes, from the
    /// thread running a guest to the account the watchdog and the eviction list
    /// read.
    pub(super) fn report(&self, plugin: &PluginId, wait: Wait) {
        let sink = lock(&self.fake.waits)
            .clone()
            .expect("the scheduler installs a wait sink when it starts");
        sink(plugin, wait);
    }

    pub(super) fn trap(&self, call: &str) {
        *lock(&self.fake.traps) = Some(call.to_owned());
    }

    /// Every frame written so far, in order.
    pub(super) fn frames(&self) -> Vec<Frame> {
        let bytes = lock(&self.captured.0).clone();
        let mut cursor = &bytes[..];
        let mut frames = Vec::new();
        while let Ok(Some(frame)) = read_frame(&mut cursor) {
            frames.push(frame);
        }
        frames
    }

    /// Every report written so far, decoded.
    pub(super) fn reports(&self) -> Vec<FromHelper> {
        self.frames()
            .into_iter()
            .map(|frame| serde_json::from_slice(&frame.payload).expect("a report decodes"))
            .collect()
    }

    /// Waits until `count` replies have been written: answers to requests, which
    /// is what a test synchronizes on.
    pub(super) fn wait_replies(&self, count: usize) {
        self.wait_until(|_reports| self.reply_count() >= count);
    }

    pub(super) fn reply_count(&self) -> usize {
        self.frames()
            .iter()
            .filter(|frame| frame.kind == FrameKind::Reply)
            .count()
    }

    pub(super) fn wait_for_reply(&self, id: u64) {
        self.wait_until(|_reports| self.frames().iter().any(|frame| frame.id == id));
    }

    pub(super) fn wait_until(&self, ready: impl Fn(&[FromHelper]) -> bool) -> Vec<FromHelper> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let reports = self.reports();
            if ready(&reports) {
                return reports;
            }
            assert!(
                Instant::now() < deadline,
                "the scheduler never reported it: {reports:?}"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// The calls the fake backend was given, in order.
    pub(super) fn log(&self) -> Vec<String> {
        lock(&self.fake.calls)
            .iter()
            .map(|entry| entry.call.clone())
            .collect()
    }

    /// The worker threads that made the calls named by `prefix`.
    pub(super) fn threads_for(&self, prefix: &str) -> Vec<String> {
        let mut threads: Vec<String> = lock(&self.fake.calls)
            .iter()
            .filter(|entry| entry.call.starts_with(prefix))
            .map(|entry| entry.thread.clone())
            .collect();
        threads.sort();
        threads.dedup();
        threads
    }

    /// Says the module writes none of the optional exports.
    pub(super) fn writes_no_optional_exports(&self) {
        *lock(&self.fake.no_optional_exports) = true;
    }

    /// Whether the backend was asked for `needle` at all.
    pub(super) fn saw_log(&self, needle: &str) -> bool {
        self.log().iter().any(|call| call.contains(needle))
    }

    pub(super) fn wait_log(&self, needle: &str) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if self.log().iter().any(|call| call.contains(needle)) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the backend was never asked for `{needle}`: {:?}",
                self.log()
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    pub(super) fn finish(self) {
        let Harness {
            pipe,
            mut scheduler,
            ..
        } = self;
        scheduler.shutdown();
        // The pipe stops writing once nothing holds a sender, so the scheduler
        // goes before it.
        drop(scheduler);
        pipe.finish(None);
    }
}

/// Collects what the pipe's writer produced, so a test can read frames.
#[derive(Clone, Default)]
pub(super) struct Captured(pub(super) Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        lock(&self.0).extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One call the fake was given, and the worker that made it.
pub(super) struct Entry {
    pub(super) thread: String,
    pub(super) call: String,
}

/// What the fake backend records, and what it is told to do.
#[derive(Default)]
pub(super) struct FakeLog {
    pub(super) calls: Mutex<Vec<Entry>>,
    /// While set, every call waits here, holding its worker.
    pub(super) holding: Mutex<bool>,
    pub(super) released: Condvar,
    /// The call prefix that traps.
    pub(super) traps: Mutex<Option<String>>,
    /// How long each call takes, to run past a deadline.
    pub(super) sleep: Mutex<Duration>,
    /// How long each call is held by a host call it waits on, before its own
    /// `sleep`: what a guest's `icebreak.call` does while Icebreak is slow to answer.
    pub(super) held: Mutex<Duration>,
    /// How long every call is kept off the processor.
    pub(super) starved: Mutex<Duration>,
    /// Where the runtime would report a guest's waits; the scheduler installs
    /// it, and a test writes through it the way a guest's host call does.
    pub(super) waits: Mutex<Option<Waits>>,
    /// While set, the drop it names is held where it happens, so a test can
    /// catch the world at the instant the runtime is told to let an instance
    /// go. Every other drop runs.
    pub(super) holding_drop: Mutex<Option<String>>,
    pub(super) dropped: Condvar,
    /// Set when the module writes none of the optional exports. Inverted
    /// because `#[derive(Default)]` is what makes this struct, and a test that
    /// says nothing should be the one where the exports are there.
    pub(super) no_optional_exports: Mutex<bool>,
    /// What a hook answers, by plugin; `Unchanged` for one not named.
    pub(super) hook_outcomes: Mutex<Vec<(PluginId, HookOutcome)>>,
}

impl FakeLog {
    pub(super) fn enter(&self, call: String) -> Result<(), Fault> {
        let thread = thread::current().name().unwrap_or("a worker").to_owned();
        lock(&self.calls).push(Entry {
            thread,
            call: call.clone(),
        });
        let held = *lock(&self.held);
        if !held.is_zero() {
            icebreak_plugin_host::backend::answers::holding(|| thread::sleep(held));
        }
        let sleep = *lock(&self.sleep);
        if !sleep.is_zero() {
            // Running, as a slow guest does: one asleep isn't charged.
            let started = Instant::now();
            while started.elapsed() < sleep {
                std::hint::spin_loop();
            }
        }
        thread::sleep(*lock(&self.starved));
        {
            let mut holding = lock(&self.holding);
            while *holding {
                holding = self
                    .released
                    .wait(holding)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        }
        let traps = lock(&self.traps).clone();
        match traps {
            Some(trap) if call.starts_with(&trap) => Err(Fault {
                kind: FaultKind::Trap,
                reason: format!("`{call}` trapped"),
            }),
            _ => Ok(()),
        }
    }

    pub(super) fn note(&self, call: String) {
        let thread = thread::current().name().unwrap_or("a worker").to_owned();
        lock(&self.calls).push(Entry { thread, call });
    }

    /// Holds the one drop `call` names until a test releases it.
    pub(super) fn hold_drop(&self, call: &str) {
        let mut holding = lock(&self.holding_drop);
        while holding.as_deref() == Some(call) {
            holding = self
                .dropped
                .wait(holding)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}
