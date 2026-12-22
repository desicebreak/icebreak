//! Async functions settling with the heap at its limit.
//!
//! QuickJS calls `abort` where settling one fails with an error a `catch`
//! takes, and its assertions are on, so either would take the whole helper and
//! every plugin in it. Each case fills the heap, leaves a few objects' room and
//! settles functions there; the room is swept a step at a time, so that each
//! allocation on the way gets to be the one that fails.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use tempfile::TempDir;

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::message::{FaultKind, FromHelper};

use super::super::JsBackend;
use crate::backend::{Backend, LoadSpec};

const SCRIPT: &str = r#"
const settle = {
    returns: async () => 1,
    throws: async () => { throw 1; },
    error: async () => { throw new Error("x"); },
    awaits: async () => { await 1; await 2; return 3; },
    chain: async () => {
        const inner = async () => { await null; throw new Error("x"); };
        const middle = async () => await inner();
        return await middle();
    },
    finally: async () => { try { await Promise.reject(1); } finally { await 2; } },
    thenable: async () => ({ then(resolve) { resolve(1); } }),
    awaited: async () => await { then(_, reject) { reject(1); } },
    generator: async () => {
        async function* three() { yield 1; await 2; yield 3; }
        for await (const _ of three()) {}
    },
    all: async () => await Promise.all([1, Promise.resolve(2)]),
};

// Takes the heap to its limit, then lets `room` of the smallest objects go. The
// list is what holds them, so nothing is left once the call is over.
function fill(room) {
    let held = null;
    try { for (;;) held = { held }; } catch {}
    for (let left = room; left > 0 && held; left--) held = held.held;
    return held;
}

icebreak.register({
    exports: {
        // Settles in the call itself, and in the jobs the host drains after it.
        now(input) {
            const [shape, room] = input.split(" ");
            const held = fill(Number(room));
            try { settle[shape](); } catch {}
            return String(held !== null);
        },
        // Waiting before the heap fills, settled once it has: all of it is
        // left to the host's drain.
        later(input) {
            const [shape, room] = input.split(" ");
            let open;
            const gate = new Promise(resolve => { open = resolve; });
            for (let i = 0; i < 4; i++) (async () => { await gate; return settle[shape](); })();
            const held = fill(Number(room));
            open();
            return String(held !== null);
        },
        // Settles for as long as it is let, so that the cancel lands on any step.
        forever(input) {
            const [shape, room] = input.split(" ");
            const held = fill(Number(room));
            for (;;) {
                try { settle[shape](); } catch {}
                if (!held) break;
            }
        },
        ping: () => "pong",
    },
});
"#;

const SHAPES: [&str; 10] = [
    "returns",
    "throws",
    "error",
    "awaits",
    "chain",
    "finally",
    "thenable",
    "awaited",
    "generator",
    "all",
];

/// Small enough to fill at once, and more than an empty VM takes.
const PAGES: u32 = 16;

struct Rig {
    _dir: TempDir,
    backend: Arc<JsBackend>,
    _outbox: mpsc::Receiver<FromHelper>,
    filler: PluginId,
    neighbour: PluginId,
}

impl Rig {
    fn new() -> Rig {
        let dir = TempDir::new().unwrap();
        let entry = dir.path().join("filler.js");
        std::fs::write(&entry, SCRIPT).unwrap();
        let (outbox, inbox) = mpsc::channel();
        let backend = Arc::new(JsBackend::new(outbox));
        let [filler, neighbour] = ["filler", "neighbour"].map(|name| {
            let plugin = PluginId::parse(&format!("com.example.{name}")).unwrap();
            let spec = LoadSpec {
                plugin: plugin.clone(),
                entry: entry.clone(),
                memory_pages: PAGES,
                state: None,
                hooks: false,
            };
            backend.load(spec).expect("loads");
            backend.activate(&plugin).expect("activates");
            plugin
        });
        Rig {
            _dir: dir,
            backend,
            _outbox: inbox,
            filler,
            neighbour,
        }
    }

    /// The other plugin still answers, and this one gave back all it held.
    fn unharmed(&self, what: &str) {
        self.backend.evict(&self.filler);
        assert_eq!(
            self.backend.memory_bytes(&self.filler),
            Some(0),
            "{what}: the VM kept memory"
        );
        let answer = self.backend.invoke(&self.neighbour, "ping", b"");
        assert_eq!(answer.expect("the neighbour"), Some(b"pong".to_vec()));
    }

    fn sweep(&self, export: &str, rooms: impl Iterator<Item = u32> + Clone) {
        for shape in SHAPES {
            println!("{export} {shape}");
            for room in rooms.clone() {
                let input = format!("{shape} {room}");
                self.backend.activate(&self.filler).expect("activates");
                // How it ends is the plugin's business: an answer or a fault.
                let _ = self.backend.invoke(&self.filler, export, input.as_bytes());
                self.unharmed(&format!("{export} {input}"));
            }
        }
    }
}

#[test]
fn settling_with_a_full_heap_takes_nothing_else_down() {
    let rig = Rig::new();
    rig.sweep("now", 0..160);
    rig.sweep("later", 0..160);
}

/// The one failure QuickJS can't take: the interrupt landing on the call that
/// settles a function, with no room for the error it throws.
#[test]
fn a_cancel_while_settling_with_a_full_heap_takes_nothing_else_down() {
    let rig = Rig::new();
    for shape in SHAPES {
        println!("forever {shape}");
        for room in (1..96).step_by(3) {
            let input = format!("{shape} {room}");
            rig.backend.activate(&rig.filler).expect("activates");
            let cancel = rig.backend.cancel_handle(&rig.filler).unwrap();
            let done = Arc::new(AtomicBool::new(false));
            let watchdog = thread::spawn({
                let done = Arc::clone(&done);
                move || {
                    thread::sleep(Duration::from_millis(3));
                    // Again and again, as the watchdog fires: a call clears the
                    // flag as it starts.
                    while !done.load(Ordering::Relaxed) {
                        cancel();
                        thread::sleep(Duration::from_millis(1));
                    }
                }
            });
            let answer = rig.backend.invoke(&rig.filler, "forever", input.as_bytes());
            done.store(true, Ordering::Relaxed);
            watchdog.join().unwrap();
            let kind = answer.err().map(|fault| fault.kind);
            assert!(
                matches!(
                    kind,
                    None | Some(FaultKind::Deadline | FaultKind::OutOfMemory)
                ),
                "forever {input}: {kind:?}"
            );
            rig.unharmed(&format!("forever {input}"));
        }
    }
}
