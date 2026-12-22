use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use serde_json::json;
use tempfile::TempDir;

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::{CommandInvocation, CommandOutcome, HostReturn, method};
use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network};
use icebreak_plugin_api::guest::CallResult;
use icebreak_plugin_api::hook::{Draft, HookKind, HookOutcome, HookRequest, HookSubject};
use icebreak_plugin_api::message::{FaultKind, FromHelper, LogLevel};

use crate::backend::{Backend, Events, LoadSpec, answers};

use super::JsBackend;

mod heap_full;
mod hostile;

fn write_script(dir: &TempDir, name: &str, source: &str) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, source).expect("write a script");
    path
}

fn spec(plugin: &str, path: std::path::PathBuf, memory_pages: u32) -> LoadSpec {
    LoadSpec {
        plugin: PluginId::parse(plugin).expect("valid plugin id"),
        entry: path,
        memory_pages,
        state: None,
        hooks: false,
    }
}

fn sample_draft(body: &str) -> Draft {
    Draft {
        room: "room-1".into(),
        body: body.into(),
        reply_to: None,
        attachments: Vec::new(),
        reply_ping: None,
        stickers: None,
        locked_emoji: Vec::new(),
        locked_stickers: Vec::new(),
        embed_links: None,
        attach_files: None,
    }
}

#[test]
fn lifecycle_exports_and_handoff_round_trip() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "handoff.js",
        r#"
let seen = "none";
icebreak.register({
    activate({ state }) { seen = state ?? seen; },
    deactivate: () => ({ state: seen + "+1" }),
    decorate() {},
    exports: { read_seen: () => seen },
});
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = JsBackend::new(tx);
    let load_spec = spec("com.example.handoff", path, 64);
    let id = load_spec.plugin.clone();

    backend.load(load_spec).expect("load succeeds");
    assert!(backend.has_export(&id, "ib_decorate"));
    assert!(!backend.has_export(&id, "ib_input"));
    assert!(backend.memory_pages(&id).is_none());

    assert_eq!(backend.activate(&id).expect("first activate"), None);
    assert_eq!(backend.memory_pages(&id), Some(64));
    assert!(backend.memory_bytes(&id).unwrap_or(0) > 0);
    assert_eq!(
        backend.invoke(&id, "read_seen", b"").expect("invoke"),
        Some(b"none".to_vec())
    );

    let handoff = backend.deactivate(&id).expect("deactivate");
    assert_eq!(handoff.as_deref(), Some("none+1"));
    assert!(backend.memory_pages(&id).is_none());
    assert_eq!(backend.memory_bytes(&id), Some(0));

    assert_eq!(
        backend.activate(&id).expect("second activate").as_deref(),
        Some("none+1")
    );
    assert_eq!(
        backend
            .invoke(&id, "read_seen", b"")
            .expect("invoke after handoff"),
        Some(b"none+1".to_vec())
    );

    backend.unload(&id);
    assert!(!backend.has_export(&id, "ib_decorate"));
}

#[test]
fn hooks_commands_and_invoke_work() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "hooks.js",
        r#"
icebreak.register({
    hook({ hook, subject }) {
        if (hook !== "message_pre_send") return;
        const { draft } = subject;
        if (draft.body === "forbidden") return { block: { reason: "nope" } };
        if (draft.body === "hello") return { changed: { draft: { ...draft, body: "HELLO!" } } };
    },
    command: ({ name }) => ({ notice: { text: "ran " + name } }),
    exports: { echo: text => "echo:" + text },
});
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = JsBackend::new(tx);
    let load_spec = spec("com.example.hooks", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();

    let unchanged = backend
        .hook(
            &id,
            &HookRequest {
                hook: HookKind::MessagePreSend,
                subject: HookSubject::Draft(sample_draft("pass")),
            },
        )
        .unwrap();
    assert_eq!(unchanged, HookOutcome::Unchanged);

    let changed = backend
        .hook(
            &id,
            &HookRequest {
                hook: HookKind::MessagePreSend,
                subject: HookSubject::Draft(sample_draft("hello")),
            },
        )
        .unwrap();
    assert_eq!(
        changed,
        HookOutcome::Changed(HookSubject::Draft(sample_draft("HELLO!")))
    );

    let blocked = backend
        .hook(
            &id,
            &HookRequest {
                hook: HookKind::MessagePreSend,
                subject: HookSubject::Draft(sample_draft("forbidden")),
            },
        )
        .unwrap();
    assert_eq!(
        blocked,
        HookOutcome::Block {
            reason: "nope".into()
        }
    );

    let cmd_out = backend
        .command(
            &id,
            &CommandInvocation {
                name: "ping".into(),
                options: serde_json::Map::new(),
                room: Some("room-1".into()),
            },
        )
        .unwrap();
    assert_eq!(
        cmd_out,
        CommandOutcome::Notice {
            text: "ran ping".into()
        }
    );

    assert_eq!(
        backend.invoke(&id, "echo", b"abc\x00def").unwrap(),
        Some(b"echo:abc\x00def".to_vec())
    );
}

#[test]
fn host_calls_posts_events_and_answers_flow_through_shared_channel() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "host_io.js",
        r#"
const delivered = [];
icebreak.register({
    event({ events, results }) {
        for (const { kind } of events) delivered.push(kind);
        for (const { call } of results) delivered.push("ans:" + call);
        icebreak.post("log", { level: "info", target: "test", message: "handled" });
    },
    exports: {
        call_sync: () => icebreak.call("app.version"),
        call_unknown: () => JSON.stringify(icebreak.call("no.such.method", {})),
        snapshot: () => delivered,
    },
});
"#,
    );

    let (tx, rx) = mpsc::channel();
    let backend = Arc::new(JsBackend::new(tx));
    let load_spec = spec("com.example.hostio", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();

    // Unknown method returns unsupported without touching the parent outbox.
    let unknown = backend.invoke(&id, "call_unknown", b"").unwrap().unwrap();
    let unknown_ret: HostReturn = serde_json::from_slice(&unknown).unwrap();
    assert_eq!(unknown_ret, HostReturn::Unsupported);
    assert!(rx.try_recv().is_err());

    // Event batch + a posted log line.
    let envelope = EventEnvelope {
        kind: EventKind::MessageCreate,
        network: Network::new("discord"),
        at: 1,
        room: Some("room-1".into()),
        author: None,
        own: false,
        payload: json!({ "body": "hi" }),
    };
    backend.event(&id, &Events::new(&[envelope], &[])).unwrap();
    match rx.try_recv().expect("log record received") {
        FromHelper::Log { plugin, record } => {
            assert_eq!(plugin, id);
            assert_eq!(record.level, LogLevel::Info);
            assert_eq!(record.message, "handled");
        }
        other => panic!("expected Log, got {other:?}"),
    }

    // Synchronous host call answered via answers::deliver.
    let backend_thread = Arc::clone(&backend);
    let id_thread = id.clone();
    let handle = thread::spawn(move || backend_thread.invoke(&id_thread, "call_sync", b""));
    let call_id = match rx
        .recv_timeout(Duration::from_secs(2))
        .expect("host call sent")
    {
        FromHelper::Call {
            plugin,
            call,
            request,
        } => {
            assert_eq!(plugin, id);
            assert_eq!(request.method, method::APP_VERSION);
            assert!(answers::deliver(&plugin, call, HostReturn::Ok(json!("0.5.1"))).is_none());
            call
        }
        other => panic!("expected Call, got {other:?}"),
    };
    let sync_bytes = handle.join().unwrap().unwrap().unwrap();
    let sync_ret: HostReturn = serde_json::from_slice(&sync_bytes).unwrap();
    assert_eq!(sync_ret, HostReturn::Ok(json!("0.5.1")));

    // Async answer delivered into ib_event.
    backend
        .answer(
            &id,
            &[CallResult {
                call: call_id,
                answer: HostReturn::Ok(json!(true)),
            }],
        )
        .unwrap();
    let snapshot: Vec<String> =
        serde_json::from_slice(&backend.invoke(&id, "snapshot", b"").unwrap().unwrap()).unwrap();
    assert_eq!(snapshot, vec!["message_create", &format!("ans:{call_id}")]);
}

#[test]
fn the_console_goes_to_the_log_and_never_stdout() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "noisy.js",
        r#"
console.log("while loading");
icebreak.register({
    exports: { speak() { console.warn("hello", 42, { a: 1 }); return "ok"; } },
});
"#,
    );

    let (tx, rx) = mpsc::channel();
    let backend = JsBackend::new(tx);
    let load_spec = spec("com.example.noisy", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    assert!(rx.try_recv().is_err(), "probe must not emit logs");

    assert_eq!(
        backend.invoke(&id, "speak", b"").unwrap(),
        Some(b"ok".to_vec())
    );
    // The first from the top level, as the VM is made; the second from speak().
    let mut messages = Vec::new();
    while let Ok(FromHelper::Log { plugin, record }) = rx.try_recv() {
        assert_eq!(plugin, id);
        assert_eq!(record.target, "console");
        messages.push(record.message);
    }
    assert_eq!(messages, vec!["while loading", "hello 42 {\"a\":1}"]);
}

#[test]
fn activate_refusal_reports_activate_failed() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "refuse.js",
        r#"
icebreak.register({ activate: () => ({ error: "missing config" }) });
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = JsBackend::new(tx);
    let load_spec = spec("com.example.refuse", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    let fault = backend.activate(&id).expect_err("refusal must fail");
    assert_eq!(fault.kind, FaultKind::ActivateFailed);
    assert!(fault.reason.contains("missing config"), "{fault:?}");
    assert!(backend.memory_pages(&id).is_none());
}

/// A post is answered to nobody, and the guest's own next read still sees it.
#[test]
fn a_posted_write_is_read_back_at_once() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "keeps.js",
        r#"
icebreak.register({
    exports: {
        write() {
            icebreak.post("storage.set", { key: "a", value: 1 });
            icebreak.post("storage.set", { key: "b", value: 2 });
            icebreak.post("storage.delete", { key: "a" });
            return ["a", "b"].map(key => icebreak.call("storage.get", { key }).ok);
        },
    },
});
"#,
    );
    let (tx, rx) = mpsc::channel();
    let backend = JsBackend::new(tx);
    let load_spec = spec("com.example.keeps", path, 64);
    let id = load_spec.plugin.clone();
    super::kept::keep(id.clone(), serde_json::Map::new(), Some(Default::default()));
    backend.load(load_spec).unwrap();
    assert_eq!(
        backend.invoke(&id, "write", b"").unwrap(),
        Some(b"[null,2]".to_vec())
    );
    assert_eq!(rx.try_iter().count(), 3, "and all three went to the parent");
    super::kept::forget(&id);
}

#[test]
fn what_is_not_a_plugin_is_refused_as_it_loads() {
    let dir = TempDir::new().unwrap();
    let (tx, _rx) = mpsc::channel();
    let backend = JsBackend::new(tx);
    for (name, source, why) in [
        ("syntax", "icebreak.register({ broken: ", "unexpected token"),
        (
            "silent",
            "const nothing = 1;",
            "never called icebreak.register",
        ),
        ("scalar", "icebreak.register(42);", "an object of handlers"),
        (
            "twice",
            "icebreak.register({}); icebreak.register({});",
            "registers once",
        ),
    ] {
        let path = write_script(&dir, &format!("{name}.js"), source);
        let fault = backend
            .load(spec(&format!("com.example.{name}"), path, 64))
            .expect_err(name);
        assert_eq!(fault.kind, FaultKind::BadModule, "{name}: {fault:?}");
        assert!(fault.reason.contains(why), "{name}: {fault:?}");
    }
}

#[test]
fn a_promise_is_not_an_answer() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "later.js",
        "icebreak.register({ async event() {}, activate: () => false });",
    );
    let (tx, _rx) = mpsc::channel();
    let backend = JsBackend::new(tx);
    let load_spec = spec("com.example.later", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    let fault = backend.activate(&id).unwrap_err();
    assert_eq!(fault.kind, FaultKind::ActivateFailed);

    let path = write_script(&dir, "async.js", "icebreak.register({ async event() {} });");
    let load_spec = spec("com.example.async", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    let fault = backend.event(&id, &Events::new(&[], &[])).unwrap_err();
    assert_eq!(fault.kind, FaultKind::Trap);
    assert!(fault.reason.contains("a promise"), "{fault:?}");
}
