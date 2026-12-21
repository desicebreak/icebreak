use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use tempfile::TempDir;

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::{CommandInvocation, CommandOutcome, HostReturn, method};
use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network};
use icebreak_plugin_api::guest::CallResult;
use icebreak_plugin_api::hook::{Draft, HookKind, HookOutcome, HookRequest, HookSubject};
use icebreak_plugin_api::message::{FaultKind, FromHelper, LogLevel};

use crate::backend::{Backend, Events, LoadSpec, answers};

use super::LuauBackend;

fn write_script(dir: &TempDir, name: &str, source: &str) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, source).expect("write test luau script");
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
        "handoff.luau",
        r#"
local seen = "none"
return {
    ib_activate = function(raw)
        local payload = ib_json_decode(raw)
        if payload.state ~= nil then
            seen = payload.state
        end
    end,
    ib_deactivate = function(_raw)
        return ib_json_encode({ state = seen .. "+1" })
    end,
    ib_decorate = function(_raw)
        return nil
    end,
    read_seen = function(_raw)
        return seen
    end,
}
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = LuauBackend::new(tx);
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
        "hooks.luau",
        r#"
return {
    ib_hook = function(raw)
        local req = ib_json_decode(raw)
        if req.hook == "message_pre_send" then
            local draft = req.subject.draft
            if draft.body == "forbidden" then
                return ib_json_encode({ block = { reason = "nope" } })
            elseif draft.body == "hello" then
                draft.body = "HELLO!"
                return ib_json_encode({ changed = { draft = draft } })
            end
        end
        return nil
    end,
    ib_command = function(raw)
        local cmd = ib_json_decode(raw)
        return ib_json_encode({ notice = { text = "ran " .. cmd.name } })
    end,
    echo_bytes = function(raw)
        return "echo:" .. raw
    end,
}
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = LuauBackend::new(tx);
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
        backend.invoke(&id, "echo_bytes", b"abc\x00def").unwrap(),
        Some(b"echo:abc\x00def".to_vec())
    );
}

#[test]
fn host_calls_posts_events_and_answers_flow_through_shared_channel() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "host_io.luau",
        r#"
local delivered = {}
return {
    ib_event = function(raw)
        local batch = ib_json_decode(raw)
        for _, ev in ipairs(batch.events or {}) do
            table.insert(delivered, ev.kind)
        end
        for _, res in ipairs(batch.results or {}) do
            table.insert(delivered, "ans:" .. tostring(res.call))
        end
        ib_post(ib_json_encode({
            method = "log",
            payload = { level = "info", target = "test", message = "handled" },
        }))
    end,
    call_sync = function(_raw)
        return ib_call(ib_json_encode({
            method = "app.version",
            payload = {},
        }))
    end,
    call_unknown = function(_raw)
        return ib_call(ib_json_encode({
            method = "no.such.method",
            payload = {},
        }))
    end,
    snapshot = function(_raw)
        return ib_json_encode(delivered)
    end,
}
"#,
    );

    let (tx, rx) = mpsc::channel();
    let backend = Arc::new(LuauBackend::new(tx));
    let load_spec = spec("com.example.hostio", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();

    // Unknown method returns unsupported without touching the parent outbox.
    let unknown = backend.invoke(&id, "call_unknown", b"").unwrap().unwrap();
    let unknown_ret: HostReturn = serde_json::from_slice(&unknown).unwrap();
    assert_eq!(unknown_ret, HostReturn::Unsupported);
    assert!(rx.try_recv().is_err());

    // Event batch + ib_post log.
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
fn print_routes_to_log_channel_and_never_stdout() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "noisy.luau",
        r#"
print("top-level-should-be-silent-on-probe")
return {
    speak = function(_raw)
        print("hello", 42)
        return "ok"
    end,
}
"#,
    );

    let (tx, rx) = mpsc::channel();
    let backend = LuauBackend::new(tx);
    let load_spec = spec("com.example.noisy", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    assert!(rx.try_recv().is_err(), "probe must not emit logs");

    assert_eq!(
        backend.invoke(&id, "speak", b"").unwrap(),
        Some(b"ok".to_vec())
    );
    // First log is top-level print during VM instantiation, second is speak().
    let mut messages = Vec::new();
    while let Ok(FromHelper::Log { plugin, record }) = rx.try_recv() {
        assert_eq!(plugin, id);
        assert_eq!(record.target, "print");
        messages.push(record.message);
    }
    assert_eq!(
        messages,
        vec!["top-level-should-be-silent-on-probe", "hello\t42"]
    );
}

#[test]
fn activate_refusal_reports_activate_failed() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "refuse.luau",
        r#"
return {
    ib_activate = function(_raw)
        return { error = "missing config" }
    end,
}
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = LuauBackend::new(tx);
    let load_spec = spec("com.example.refuse", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    let fault = backend.activate(&id).expect_err("refusal must fail");
    assert_eq!(fault.kind, FaultKind::ActivateFailed);
    assert!(fault.reason.contains("missing config"), "{fault:?}");
    assert!(backend.memory_pages(&id).is_none());
}

#[test]
fn infinite_loop_is_preempted_by_cancel_handle() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "spin.luau",
        r#"
return {
    spin = function(_raw)
        while true do
        end
    end,
}
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = Arc::new(LuauBackend::new(tx));
    let load_spec = spec("com.example.spin", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    let cancel = backend.cancel_handle(&id).expect("cancel handle");

    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(25));
        cancel();
    });

    let started = Instant::now();
    let fault = backend
        .invoke(&id, "spin", b"")
        .expect_err("infinite loop must be cancelled");
    let elapsed = started.elapsed();
    canceller.join().unwrap();

    assert_eq!(fault.kind, FaultKind::Deadline, "got {fault:?}");
    assert!(
        elapsed < Duration::from_secs(2),
        "cancellation took too long: {elapsed:?}"
    );
    // Instance was discarded after deadline cancellation.
    assert!(backend.memory_pages(&id).is_none());
    assert_eq!(backend.memory_bytes(&id), Some(0));
}

#[test]
fn memory_limit_enforces_oom_and_gc_reclaims_spikes_in_place() {
    let dir = TempDir::new().unwrap();
    let path = write_script(
        &dir,
        "mem.luau",
        r#"
return {
    spike = function(_raw)
        local chunks = {}
        local base = string.rep("x", 16384)
        for i = 1, 64 do
            chunks[i] = base .. tostring(i)
        end
        return tostring(#chunks)
    end,
    oom = function(_raw)
        local chunks = {}
        local base = string.rep("y", 65536)
        for i = 1, 1024 do
            chunks[i] = base .. tostring(i)
        end
        return "unreachable"
    end,
}
"#,
    );

    let (tx, _rx) = mpsc::channel();
    let backend = LuauBackend::new(tx);
    // 64 pages = 4 MiB ceiling.
    let load_spec = spec("com.example.mem", path, 64);
    let id = load_spec.plugin.clone();
    backend.load(load_spec).unwrap();
    backend.activate(&id).unwrap();

    let baseline = backend.memory_bytes(&id).unwrap();
    // 1 MiB temporary spike succeeds and GC reclaims it in-place without eviction.
    assert_eq!(
        backend.invoke(&id, "spike", b"").unwrap(),
        Some(b"64".to_vec())
    );
    let after_gc = backend.collect_garbage(&id).expect("instance still active");
    assert!(
        after_gc < baseline + 256 * 1024,
        "expected GC to reclaim 1 MiB spike: baseline={baseline}, after_gc={after_gc}"
    );

    // 64 MiB allocation hits the 4 MiB cap cleanly and discards the instance.
    let fault = backend
        .invoke(&id, "oom", b"")
        .expect_err("allocation above cap must OOM");
    assert_eq!(fault.kind, FaultKind::OutOfMemory, "got {fault:?}");
    assert!(backend.memory_pages(&id).is_none());
}

#[test]
fn sandbox_and_module_load_validation_reject_bad_scripts() {
    let dir = TempDir::new().unwrap();
    let (tx, _rx) = mpsc::channel();
    let backend = LuauBackend::new(tx);

    // Syntax error rejected at load.
    let bad_syntax = write_script(&dir, "bad.luau", "return { broken = function( end }");
    let fault = backend
        .load(spec("com.example.syntax", bad_syntax, 64))
        .expect_err("syntax error rejected");
    assert_eq!(fault.kind, FaultKind::BadModule);

    // Non-table return rejected at load.
    let not_table = write_script(&dir, "scalar.luau", "return 42");
    let fault = backend
        .load(spec("com.example.scalar", not_table, 64))
        .expect_err("non-table module rejected");
    assert_eq!(fault.kind, FaultKind::BadModule);

    // Top-level infinite loop rejected at load.
    let hang_load = write_script(&dir, "hang.luau", "while true do end return {}");
    let fault = backend
        .load(spec("com.example.hang", hang_load, 64))
        .expect_err("top-level infinite loop rejected");
    assert_eq!(fault.kind, FaultKind::BadModule);

    // Sandbox prevents mutating read-only standard library tables (e.g. string).
    let mutate_stdlib = write_script(
        &dir,
        "sandbox.luau",
        r#"
return {
    mutate = function(_raw)
        string.evil = function() end
        return "escaped"
    end,
}
"#,
    );
    let s = spec("com.example.sandbox", mutate_stdlib, 64);
    let id = s.plugin.clone();
    backend.load(s).unwrap();
    let fault = backend
        .invoke(&id, "mutate", b"")
        .expect_err("sandbox must block stdlib mutation");
    assert_eq!(fault.kind, FaultKind::Trap);
}
