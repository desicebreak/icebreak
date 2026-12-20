//! Exercise the real plugin helper through the parent, from activating an
//! installed module and sending it events to disabling it and stopping the process.

#![cfg(feature = "plugins")]

#[path = "../plugin_support/mod.rs"]
mod plugin_support;
use plugin_support::{fixture, helper};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use icebreak_core::plugins::bridge::HelperState;
use icebreak_core::plugins::installing;
use icebreak_core::plugins::page;
use icebreak_core::plugins::store::{Package, Store};
use icebreak_core::plugins::{self, PluginState};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network};
use icebreak_plugin_api::hook::HookKind;

/// How long the helper is given to start, load a plugin and answer, and how
/// long it is given to end: an unoptimized build compiles the module first.
const START: Duration = Duration::from_secs(30);
const END: Duration = Duration::from_secs(30);
/// What a cold machine may add to a hook's chain budget before the answer lands:
/// two threads, a pipe and the answer being assembled, on an unoptimized profile
/// with every core busy.
const ANSWER_SLACK: Duration = Duration::from_millis(150);
/// The same, for a chain that ran out of time: the cancel being noticed and the
/// message going out as it was written are two more steps than an answer is.
const CANCEL_SLACK: Duration = Duration::from_millis(400);

#[test]
fn a_message_reaches_an_installed_plugin_and_disabling_it_ends_the_helper() {
    let _environment = helper();

    let directory = tempfile::tempdir().expect("a temporary directory");
    let manifest = manifest();
    let module = module();
    let mut store = Store::open(directory.path()).expect("a store");
    let id = PluginId::parse("dev.local.echo").expect("a plugin id");
    install(&mut store, &manifest, &module);
    store.set_enabled(&id, true).expect("the plugin is on");

    let statuses = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&statuses);
    let wake: Arc<dyn Fn(plugins::state::Notice) + Send + Sync> =
        Arc::new(move |notice| recorded.lock().unwrap().push(notice));
    let mut state = PluginState::open(directory.path(), "0.3.0", wake).expect("the plugin system");

    assert!(
        !matches!(state.helper(), HelperState::Running { .. }),
        "no plugin has asked for anything yet"
    );

    assert!(
        state.subscribes(EventKind::MessageCreate),
        "the manifest subscribes, and `messages.read` is what lets it"
    );
    state.observe(envelope("hello"));

    let started = Instant::now();
    let running = || {
        matches!(state.helper(), HelperState::Running { .. })
            && state
                .statuses()
                .into_iter()
                .any(|(plugin, status)| plugin == id && is_active(&status))
    };
    while started.elapsed() < START && !running() {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        running(),
        "helper={:?} statuses={:?} off={:?}",
        state.helper(),
        state.statuses(),
        state.off()
    );

    state.set_enabled(&id, false).expect("the plugin is off");
    let disabled = Instant::now();
    while disabled.elapsed() < END && !matches!(state.helper(), HelperState::Stopped) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let processes = std::process::Command::new("pgrep")
        .args(["-fa", "icebreak-plugins"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    assert!(
        matches!(state.helper(), HelperState::Stopped),
        "helper={:?} statuses={:?} off={:?} processes={processes}",
        state.helper(),
        state.statuses(),
        state.off()
    );
    // And it says that what the plugin drew goes with it, which is the notice the
    // application takes every tree, decoration and badge away on.
    assert!(
        statuses
            .lock()
            .expect("the notices lock")
            .iter()
            .any(|notice| matches!(notice, plugins::state::Notice::SlotsGone(off) if *off == id)),
        "the runtime reports that its trees go with it"
    );
    state.shutdown();
}

/// A plugin that traps in `ib_activate` is **faulted**, not suspended: it stays
/// on and the runtime tries it again on its next trigger, and both halves of the
/// page say why — the row carries the runtime's own sentence and the line it
/// logged is the same sentence. Calling this "suspended" was wrong and told a
/// person their plugin was off when it was still on.
#[test]
fn a_plugin_that_traps_says_why_in_its_status_and_its_log() {
    let _environment = helper();

    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = Store::open(directory.path()).expect("a store");
    let mut store = store;
    install_named(&mut store, "dev.local.trap", "trap.luau");
    let id = PluginId::parse("dev.local.trap").expect("a plugin id");
    store.set_enabled(&id, true).expect("the plugin is on");

    let wake: Arc<dyn Fn(plugins::state::Notice) + Send + Sync> = Arc::new(|_| {});
    let mut state = PluginState::open(directory.path(), "0.3.0", wake).expect("the plugin system");
    state.set_enabled(&id, true).expect("it is woken");
    state.observe(envelope("hello"));

    let started = Instant::now();
    let suspended = || {
        state
            .page()
            .installed
            .first()
            .is_some_and(|plugin| matches!(plugin.status, page::Status::Suspended(_)))
    };
    while started.elapsed() < END && !suspended() {
        std::thread::sleep(Duration::from_millis(50));
    }
    let view = state.page();
    let plugin = view.installed.first().expect("it is listed");
    let status = plugin.status.text();
    assert!(
        matches!(plugin.status, page::Status::Faulted(_)),
        "it faults, and stays on to try again: {status}"
    );
    assert!(
        status.starts_with("Faulted: ") && status.len() > "Faulted: ".len(),
        "the status says what happened: {status}"
    );
    let logged = plugin.log.last().expect("the reason is in its log");
    assert!(logged.error, "as an error: {logged:?}");
    assert!(
        status.contains(logged.text.trim_start_matches("icebreak: ")),
        "the row and the log agree: {status} / {:?}",
        logged.text
    );
    state.shutdown();
}

/// A plugin that draws under messages is asked about the rows on screen, and
/// one that draws nothing leaves the row plain: `echo.luau` exports
/// `ib_decorate` and answers nothing, which is the "no decoration" answer.
#[test]
fn a_decorator_is_asked_and_drawing_nothing_leaves_the_row_plain() {
    let _environment = helper();

    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut store = Store::open(directory.path()).expect("a store");
    install_named(&mut store, "dev.local.decorator", "echo.luau");
    let id = PluginId::parse("dev.local.decorator").expect("a plugin id");
    store.set_enabled(&id, true).expect("the plugin is on");

    let notices = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&notices);
    let wake: Arc<dyn Fn(plugins::state::Notice) + Send + Sync> =
        Arc::new(move |notice| recorded.lock().unwrap().push(notice));
    let mut state = PluginState::open(directory.path(), "0.3.0", wake).expect("the plugin system");
    assert!(
        state.decorates(),
        "the manifest asks to draw under messages"
    );

    state.decorate(&[icebreak_plugin_api::message::DecorateRequest {
        room: "discord:1:2".to_owned(),
        message: "message-1".to_owned(),
        author: "person-1".to_owned(),
        body: "hi".to_owned(),
        own: false,
        pinned: false,
        stickers: Vec::new(),
        ..Default::default()
    }]);

    // The ask starts the instance, which is the proof the request reached the
    // helper and the export ran: a decoration that draws nothing is silence.
    let started = Instant::now();
    let active = || {
        state
            .statuses()
            .into_iter()
            .any(|(plugin, status)| plugin == id && is_active(&status))
    };
    while started.elapsed() < START && !active() {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        active(),
        "statuses={:?} off={:?}",
        state.statuses(),
        state.off()
    );
    std::thread::sleep(Duration::from_millis(200));
    let drawn = notices
        .lock()
        .unwrap()
        .iter()
        .any(|notice| matches!(notice, plugins::state::Notice::Slot(_)));
    assert!(!drawn, "a plugin that draws nothing shows nothing");
    state.shutdown();
}

/// Measure the parent in a fresh process for each store size. Preparing the
/// store here keeps allocation by the installer out of the samples.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "a measurement, run alone with --ignored --nocapture"]
fn measure_plugin_parent() {
    const DATA: &str = "ICEBREAK_TEST_PLUGIN_PARENT_DATA";
    if let Some(directory) = std::env::var_os(DATA) {
        let _environment = helper();
        let rss = || -> i64 {
            std::fs::read_to_string("/proc/self/status")
                .unwrap()
                .lines()
                .find_map(|line| line.strip_prefix("RssAnon:"))
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let threads = || std::fs::read_dir("/proc/self/task").unwrap().count();
        let ticks = || {
            // Fields 14 and 15 are user and system CPU time. The process
            // name in field 2 can contain spaces and parentheses.
            std::fs::read_to_string("/proc/self/stat")
                .unwrap()
                .rsplit_once(')')
                .unwrap()
                .1
                .split_whitespace()
                .skip(11)
                .take(2)
                .map(|field| field.parse::<u64>().unwrap())
                .sum::<u64>()
        };
        let baseline = rss();
        let before = threads();
        let start = Instant::now();
        let mut state =
            PluginState::open(Path::new(&directory), "0.5.1", Arc::new(|_| {})).unwrap();
        state.start();
        let elapsed = start.elapsed();
        let opened = rss();
        assert!(!matches!(state.helper(), HelperState::Running { .. }));
        let plugins = state.statuses();
        println!(
            "parent: {} enabled, open + start {:.0} us, RssAnon {:+} KiB, threads {} -> {}",
            plugins.len(),
            elapsed.as_secs_f64() * 1e6,
            opened - baseline,
            before,
            threads()
        );
        let idle = ticks();
        std::thread::sleep(Duration::from_secs(1));
        println!("parent: {} CPU ticks in one idle second", ticks() - idle);
        if let [(id, _)] = plugins.as_slice() {
            state.observe(envelope("hello"));
            let start = Instant::now();
            while !state.statuses().iter().any(|(_, status)| is_active(status)) {
                assert!(start.elapsed() < START);
                std::thread::sleep(Duration::from_millis(20));
            }
            state.set_enabled(id, false).unwrap();
            let start = Instant::now();
            while !matches!(state.helper(), HelperState::Stopped) {
                assert!(start.elapsed() < END);
                std::thread::sleep(Duration::from_millis(20));
            }
            std::thread::sleep(Duration::from_secs(1));
            println!(
                "parent: last disabled, helper stopped, RssAnon {:+} KiB from open, {} threads",
                rss() - opened,
                threads()
            );
        }
        state.shutdown();
        return;
    }
    for count in [0, 1, 10] {
        // Disabling the last plugin persists its state in the store.
        for _ in 0..3 {
            let directory = tempfile::tempdir().unwrap();
            let mut store = Store::open(directory.path()).unwrap();
            for index in 0..count {
                let id = format!("dev.local.echo{index}");
                install_named(&mut store, &id, "echo.luau");
                store
                    .set_enabled(&PluginId::parse(&id).unwrap(), true)
                    .unwrap();
            }
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "measure_plugin_parent",
                    "--ignored",
                    "--nocapture",
                ])
                .env(DATA, directory.path())
                .status()
                .unwrap();
            assert!(result.success());
        }
    }
}

/// A plugin that only subscribes to messages, and hand it one.
///
/// `bad_answer.luau` is the fixture whose `ib_event` returns nothing, which is
/// what the ABI says an event call answers; `bad_answer` misbehaves in its
/// hook, which this test never runs.
fn manifest() -> String {
    r#"api = 1
id = "dev.local.echo"
name = "Echo"
version = "0.1.0"
description = "Answers every message with what it read."
license = "MIT"
entry = "plugin.luau"

[limits]
memory_pages = 64

[activation]
on = ["event:message_create"]

[permissions]
capabilities = ["messages.read"]
network = []
"#
    .to_owned()
}

fn module() -> Vec<u8> {
    let path = fixture("bad_answer.luau");
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn install(store: &mut Store, manifest: &str, module: &[u8]) {
    store
        .install(&Package {
            id: PluginId::parse("dev.local.echo").expect("a plugin id"),
            source: "https://example.org/ada/echo".to_owned(),
            path: String::new(),
            reference: "main".to_owned(),
            rev: "0".repeat(40),
            manifest: manifest.to_owned(),
            module: module.to_vec(),
            icon: None,
            assets: Vec::new(),
        })
        .expect("the plugin is written into the store");
}

fn envelope(body: &str) -> EventEnvelope {
    EventEnvelope {
        kind: EventKind::MessageCreate,
        network: Network::Discord,
        at: 0,
        room: Some("1".to_owned()),
        author: Some("2".to_owned()),
        own: false,
        payload: serde_json::json!({
            "message": { "id": "3", "content": body, "room": "1", "author": "2" },
        }),
    }
}

mod commands;
mod hooks;

use commands::*;
use hooks::*;
