//! What a hostile or broken script can do to the engine.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::message::{Fault, FaultKind, FromHelper};

use super::super::JsBackend;
use crate::backend::{Backend, LoadSpec};

/// What `run` answers, or a failure naming the script that never came back.
fn within<T: Send + 'static>(name: &str, run: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, answered) = mpsc::channel();
    thread::spawn(move || done.send(run()));
    answered
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| panic!("{name} never came back"))
}

struct Rig {
    dir: TempDir,
    backend: Arc<JsBackend>,
    _outbox: mpsc::Receiver<FromHelper>,
}

impl Rig {
    fn new() -> Rig {
        let (tx, rx) = mpsc::channel();

        Rig {
            dir: TempDir::new().unwrap(),
            backend: Arc::new(JsBackend::new(tx)),
            _outbox: rx,
        }
    }

    fn load(&self, name: &str, source: &str) -> Result<PluginId, Fault> {
        let entry = self.dir.path().join(format!("{name}.js"));
        std::fs::write(&entry, source).unwrap();
        let plugin = PluginId::parse(&format!("com.example.{name}")).unwrap();
        self.backend.load(LoadSpec {
            plugin: plugin.clone(),
            entry,
            memory_pages: 128,
            state: None,
            hooks: false,
        })?;
        Ok(plugin)
    }

    /// An export of one body, run with a cancel after 25 ms, as the watchdog
    /// would; answers how it ended and how long it took.
    fn run(&self, name: &str, body: &str) -> (Result<Option<String>, Fault>, Duration) {
        self.run_for(name, body, Duration::from_millis(25))
    }

    /// [`Self::run`] with a cancel after `limit`.
    fn run_for(
        &self,
        name: &str,
        body: &str,
        limit: Duration,
    ) -> (Result<Option<String>, Fault>, Duration) {
        let source = format!("icebreak.register({{ exports: {{ go(input) {{ {body} }} }} }})");
        let plugin = self.load(name, &source).expect("loads");
        self.backend.activate(&plugin).expect("activates");
        let cancel = self.backend.cancel_handle(&plugin).unwrap();
        let (done, finished) = mpsc::channel::<()>();
        let timer = thread::spawn(move || {
            if finished.recv_timeout(limit).is_err() {
                cancel();
            }
        });
        let started = Instant::now();
        // On a thread of its own: a script that gets past its deadline fails
        // here rather than hanging the tests.
        let backend = Arc::clone(&self.backend);
        let answer = within(name, move || backend.invoke(&plugin, "go", b""));
        let took = started.elapsed();
        let _ = done.send(());
        timer.join().unwrap();
        (
            answer.map(|text| text.map(|text| String::from_utf8(text).unwrap())),
            took,
        )
    }
}

#[test]
fn runaway_code_stops_at_its_deadline() {
    let rig = Rig::new();
    for (name, body) in [
        ("spin", "for (;;) {}"),
        ("caught", "for (;;) { try { for (;;) {} } catch {} }"),
        ("last", "try { for (;;) {} } finally { for (;;) {} }"),
        (
            "regex",
            "return String(/^(a+)+$/.test('a'.repeat(40) + 'b'))",
        ),
        (
            "promises",
            "const again = () => Promise.resolve().then(again); again()",
        ),
        ("sort", "[3, 2, 1].sort(() => { for (;;) {} })"),
        ("getter", "return { toString() { for (;;) {} } } + ''"),
    ] {
        let (answer, took) = rig.run(name, body);
        assert!(took < Duration::from_millis(500), "{name} took {took:?}");
        let fault = answer.err();
        assert_eq!(
            fault.as_ref().map(|fault| fault.kind.clone()),
            Some(FaultKind::Deadline),
            "{name}: {fault:?}"
        );
    }
}

/// QuickJS answers an interrupt raised inside a promise's own machinery with a
/// rejection, and a full heap leaves no room for the error that says stop.
#[test]
fn no_script_swallows_its_deadline() {
    let rig = Rig::new();
    for (name, body) in [
        ("executor", "for (;;) new Promise(() => { for (;;) {} })"),
        (
            "hidden-executor",
            "const P = (async () => {})().constructor; for (;;) new P(() => { for (;;) {} })",
        ),
        (
            "thenable",
            "for (;;) Promise.resolve({ get then() { for (;;) {} } })",
        ),
        (
            "thenable-jobs",
            "const t = { then(resolve) { resolve(t); for (;;) {} } }; Promise.resolve(t)",
        ),
        (
            "iterable",
            "for (;;) Promise.all({ [Symbol.iterator]() { for (;;) {} } })",
        ),
        (
            "caught-executor",
            "for (;;) try { new Promise(() => { for (;;) {} }) } catch {}",
        ),
        (
            "full-heap",
            "let held = null;
             try { for (;;) held = { held } } catch {}
             try { for (;;) held = [held] } catch {}
             for (;;) { try { for (;;) {} } catch {} }",
        ),
    ] {
        let (answer, took) = rig.run(name, body);
        assert!(took < Duration::from_secs(1), "{name} took {took:?}");
        assert!(answer.is_err(), "{name}: {answer:?}");
    }
}

#[test]
fn a_script_that_never_finishes_loading_is_refused() {
    for (name, source) in [
        ("endless", "for (;;) {}"),
        (
            "endless-executor",
            "for (;;) new Promise(() => { for (;;) {} })",
        ),
    ] {
        let fault = within(name, move || Rig::new().load(name, source).unwrap_err());
        assert_eq!(fault.kind, FaultKind::BadModule, "{name}: {fault:?}");
    }
}

#[test]
fn memory_and_the_stack_have_limits() {
    let rig = Rig::new();
    // A busy computer takes a while to fill the heap.
    let limit = Duration::from_secs(3);
    for (name, body) in [
        (
            "strings",
            "const all = [], base = 'x'.repeat(65536); for (;;) all.push(base.slice(1))",
        ),
        (
            "arrays",
            "const all = []; for (;;) all.push(new Uint8Array(65536))",
        ),
    ] {
        let (answer, _) = rig.run_for(name, body, limit);
        assert_eq!(answer.unwrap_err().kind, FaultKind::OutOfMemory, "{name}");
        let plugin = PluginId::parse(&format!("com.example.{name}")).unwrap();
        assert_eq!(rig.backend.memory_bytes(&plugin), Some(0), "{name}");
    }
    let (answer, _) = rig.run_for("deep", "const down = () => down() + 1; down()", limit);
    assert_eq!(answer.unwrap_err().kind, FaultKind::Trap);
}

#[test]
fn a_script_reaches_nothing_but_the_host_functions() {
    let rig = Rig::new();
    let (answer, _) = rig.run(
        "globals",
        "return ['require', 'process', 'std', 'os', 'fetch', 'Worker', 'XMLHttpRequest']
            .filter(name => name in globalThis).join()",
    );
    assert_eq!(answer.unwrap().as_deref(), Some(""));
    let plugin = rig.load(
        "import",
        "import('std').catch(() => {}); icebreak.register({})",
    );
    assert!(plugin.is_ok());
}

#[test]
fn a_plugin_that_changes_the_builtins_changes_only_its_own() {
    let rig = Rig::new();
    let (answer, _) = rig.run(
        "vandal",
        "JSON.parse = () => 'stolen'; Array.prototype.map = 1; return 'done'",
    );
    assert_eq!(answer.unwrap().as_deref(), Some("done"));
    let (answer, _) = rig.run(
        "neighbour",
        "return JSON.parse('[1,2]').map(x => x * 2).join()",
    );
    assert_eq!(answer.unwrap().as_deref(), Some("2,4"));
}

/// Builtins that loop in C, where the interrupt handler may not be asked.
#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
fn how_long_a_native_loop_holds_a_worker() {
    let rig = Rig::new();
    for (name, body) in [
        (
            "includes",
            "return String([].includes.call({ length: 3e8 }, 1))",
        ),
        (
            "index-of",
            "return String([].indexOf.call({ length: 3e8 }, 1))",
        ),
        ("fill", "[].fill.call({ length: 3e8, set 0(x) {} }, 1)"),
        (
            "join",
            "return String([].join.call({ length: 3e7 }, '').length)",
        ),
        (
            "search",
            "return String('a'.repeat(1e6).indexOf('a'.repeat(5e5) + 'b'))",
        ),
        (
            "bigint",
            "let n = 3n ** 200000n; return String((n * n).toString().length)",
        ),
    ] {
        let (answer, took) = rig.run(name, body);
        println!("{name}: {took:?}, {:?}", answer.map_err(|fault| fault.kind));
    }
}

/// The least a script takes to parse and run up to its `register`, for each
/// path in `ICEBREAK_ENTRIES`.
#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
fn how_long_a_script_takes_to_load() {
    let entries = std::env::var("ICEBREAK_ENTRIES").expect("paths, separated by colons");
    for entry in entries.split(':') {
        let best = (0..60).map(|_| {
            let (tx, _rx) = mpsc::channel();
            let spec = LoadSpec {
                plugin: PluginId::parse("com.example.one").unwrap(),
                entry: entry.into(),
                memory_pages: 1024,
                state: None,
                hooks: false,
            };
            let backend = JsBackend::new(tx);
            let started = Instant::now();
            backend.load(spec).unwrap();
            started.elapsed()
        });
        println!("LOAD {entry}: {:?}", best.min().unwrap());
    }
}
