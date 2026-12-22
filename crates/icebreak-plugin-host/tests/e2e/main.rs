//! End-to-end runs of the helper, as the parent runs it: the real binary, the
//! real pipe and the real QuickJS runtime, driven by the frames in
//! [`icebreak_plugin_api::frame`] and [`icebreak_plugin_api::message`].
//!
//! Every test starts `icebreak-plugins run` itself, so a scenario that hangs is
//! that test's problem alone: each wait has a budget, and the child is killed
//! when the test ends, whether it passed or not.
//!
//! The modules are the script fixtures in `testing/plugins/`, which the
//! helper compiles to QuickJS bytecode at load.

use std::io::BufReader;

use std::path::{Path, PathBuf};

use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};

use std::sync::mpsc::{self, Receiver, RecvTimeoutError};

use std::thread;

use std::time::{Duration, Instant};

use icebreak_plugin_api::API_VERSION;

use icebreak_plugin_api::PluginId;

use icebreak_plugin_api::call::HostReturn;

use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network};

use icebreak_plugin_api::frame::{Frame, FrameKind, read_frame, write_frame};

use icebreak_plugin_api::hook::{Draft, HookKind, HookOutcome, HookRequest, HookSubject};

use icebreak_plugin_api::message::{Activation, Fault, FaultKind, FromHelper, ToHelper};

use serde_json::json;

use tempfile::TempDir;

mod a_ui_call_reaches_the;
mod helper;

use helper::*;

/// How long one scenario may take to say the next thing it must say.
///
/// The slowest step is a deadline being noticed, and the helper's own start
/// budget for that is seconds; compiling a module from source takes a couple
/// of milliseconds. This is generous beside both and still bounds a hung helper.
const BUDGET: Duration = Duration::from_secs(20);

/// The pages a plugin gets unless its scenario needs another number.
const PAGES: u32 = 256;

#[test]
fn the_handshake_is_answered_with_ready() {
    let mut helper = Helper::start("hello");
    helper.send(FrameKind::Hello, 1, &ToHelper::Hello { api: API_VERSION });
    match helper.wait_for(BUDGET, "Ready", |message| {
        matches!(message, FromHelper::Ready { .. })
    }) {
        FromHelper::Ready { api, version, .. } => {
            assert_eq!(api, API_VERSION, "the helper speaks the parent's API");
            assert!(!version.is_empty(), "the helper names its own version");
        }
        other => panic!("expected Ready, got {other:?}"),
    }
}

/// PLAN.md 14: a guest's standard output can't reach the pipe. The helper's
/// stdout is the frame stream, so a guest `print(...)` landing there would turn
/// every later frame into garbage; each frame still reads as a `FromHelper`,
/// which `wait_for` checks, and the helper goes on serving.
#[test]
fn a_guests_stdout_never_reaches_the_pipe() {
    let mut helper = Helper::start("stdout");
    let talker = plugin("stdout");
    let entry = fixtures().join("stdout.js");
    helper.activate_module(&talker, &entry, PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });
    for _ in 0..3 {
        helper.event(&talker, an_event());
        helper.wait_for(BUDGET, "EventDone", |message| {
            matches!(message, FromHelper::EventDone { .. })
        });
    }
    let echo = plugin("echo");
    helper.activate(&echo, "echo", PAGES);
    helper.wait_for(
        BUDGET,
        "Activated",
        |message| matches!(message, FromHelper::Activated { plugin, .. } if *plugin == echo),
    );
}

#[test]
fn a_plugin_activates_and_runs_an_event() {
    let mut helper = Helper::start("activate");
    let echo = plugin("echo");
    helper.activate(&echo, "echo", PAGES);
    match helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    }) {
        FromHelper::Activated {
            plugin,
            state,
            memory_pages,
        } => {
            assert_eq!(plugin, echo);
            assert_eq!(state, None, "nothing was handed on by a first activation");
            assert!(
                memory_pages > 0 && memory_pages <= PAGES,
                "an active plugin holds at most the pages it asked for, not {memory_pages}"
            );
        }
        other => panic!("expected Activated, got {other:?}"),
    }
    // An event answers nothing, and a well-behaved plugin answers nothing to
    // one: the instance has to survive it. A fault for the event would arrive
    // before the hook's answer, and waiting fails on a fault.
    for _ in 0..3 {
        helper.event(&echo, an_event());
        helper.wait_for(BUDGET, "EventDone", |message| {
            matches!(message, FromHelper::EventDone { .. })
        });
    }
    let id = helper.next_id();
    helper.send(
        FrameKind::Request,
        id,
        &ToHelper::Hook {
            blockers: vec![],
            chain: vec![echo.clone()],
            request: a_hook(),
        },
    );
    match helper.wait_for(BUDGET, "HookDone", |message| {
        matches!(message, FromHelper::HookDone { .. })
    }) {
        FromHelper::HookDone { failures, .. } => {
            assert!(
                failures.is_empty(),
                "the hook after the events ran: {failures:?}"
            );
        }
        other => panic!("expected HookDone, got {other:?}"),
    }
    assert!(
        !helper
            .seen
            .iter()
            .any(|message| matches!(message, FromHelper::Fault { .. })),
        "no fault on the way: {:?}",
        helper.seen
    );
}

/// What a plugin costs reaches the parent: its calls, its processor time and,
/// on Linux, the linear memory its instance holds, counted by the memories the
/// runtime makes for it.
#[test]
fn a_plugins_calls_and_memory_are_told_to_the_parent() {
    let mut helper = Helper::start("usage");
    let echo = plugin("echo");
    helper.activate(&echo, "echo", PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });
    for _ in 0..3 {
        helper.event(&echo, an_event());
        helper.wait_for(BUDGET, "EventDone", |message| {
            matches!(message, FromHelper::EventDone { .. })
        });
    }
    // The activation is told at once; the three events inside the same
    // second are told when it is up.
    match helper.wait_for(
        BUDGET,
        "Usage with every call",
        |message| matches!(message, FromHelper::Usage { calls, .. } if *calls >= 3),
    ) {
        FromHelper::Usage {
            plugin,
            memory_bytes,
            ..
        } => {
            assert_eq!(plugin, echo);
            if cfg!(target_os = "linux") {
                let bytes = memory_bytes.expect("Linux measures a plugin's memory");
                assert!(
                    bytes >= 65536 && bytes <= u64::from(PAGES) * 65536 * 2,
                    "an instance holds at least a page of its own, not {bytes}"
                );
            }
        }
        other => panic!("expected Usage, got {other:?}"),
    }
}

/// The repository's sample plugin answers every hook the parent can put it in
/// front of without trapping, including `typing`.
#[test]
fn the_sample_plugin_answers_every_kind_of_hook() {
    use icebreak_plugin_api::hook::{AttachmentPending, TypingPending};
    let mut helper = Helper::start("ping-hooks");
    let ping = plugin("ping");
    let entry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/ping/plugin.js");
    helper.activate_module(&ping, &entry, PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });
    let subjects = [
        (HookKind::MessagePreSend, a_hook().subject),
        (HookKind::MessagePreEdit, a_hook().subject),
        (
            HookKind::TypingPreSend,
            HookSubject::Typing(TypingPending {
                room: "room-1".into(),
            }),
        ),
        (
            HookKind::AttachmentPreUpload,
            HookSubject::Attachment(AttachmentPending {
                room: "room-1".into(),
                name: "cat.png".into(),
                bytes: 1024,
                content_type: Some("image/png".into()),
                upload: 0,
                hold: false,
            }),
        ),
        (
            HookKind::ActivityPrePublish,
            HookSubject::Activity(json!({ "name": "a game" })),
        ),
    ];
    for (hook, subject) in subjects {
        let id = helper.next_id();
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Hook {
                blockers: vec![],
                chain: vec![ping.clone()],
                request: HookRequest { hook, subject },
            },
        );
        match helper.wait_for(BUDGET, "HookDone", |message| {
            matches!(message, FromHelper::HookDone { .. })
        }) {
            FromHelper::HookDone { failures, .. } => {
                assert!(failures.is_empty(), "{hook:?}: {failures:?}");
            }
            other => panic!("expected HookDone, got {other:?}"),
        }
    }
}

/// A plugin reads one of its settings inside a hook and gets the value, not
/// `pending`: the guest's `icebreak.call` waits for the parent's answer within the
/// hook's own deadline. Before, every forwarded call answered `pending` and a
/// plugin kit's `settings::get` could never return.
#[test]
fn a_setting_read_inside_a_hook_is_answered_in_the_same_call() {
    let mut helper = Helper::start("settings-hook");
    let signer = plugin("signer");
    // The parent's copy of the plugin's settings goes before its module, as
    // the real parent sends it, so the read is answered in the helper and
    // never waits on a round trip that a loaded machine could make late.
    let mut settings = serde_json::Map::new();
    settings.insert("signature".to_owned(), json!("sent from my plugin"));
    let id = helper.next_id();
    helper.send(
        FrameKind::Request,
        id,
        &ToHelper::Kept {
            plugin: signer.clone(),
            settings,
            storage: None,
        },
    );
    helper.activate(&signer, "settings_hook", PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });
    let id = helper.next_id();
    helper.send(
        FrameKind::Request,
        id,
        &ToHelper::Hook {
            blockers: vec![],
            chain: vec![signer.clone()],
            request: a_hook(),
        },
    );
    match helper.wait_for(BUDGET, "HookDone", |message| {
        matches!(
            message,
            FromHelper::HookDone { .. } | FromHelper::Call { .. }
        )
    }) {
        FromHelper::HookDone {
            outcome, failures, ..
        } => {
            assert!(failures.is_empty(), "{failures:?}");
            let HookOutcome::Changed(HookSubject::Draft(draft)) = outcome else {
                panic!("the hook answered with its setting: {outcome:?}");
            };
            assert_eq!(draft.body, "sent from my plugin");
        }
        other => panic!("the read was answered in the helper, not sent on: {other:?}"),
    }
}

#[test]
fn a_spinning_activation_is_cancelled() {
    let mut helper = Helper::start("spin");
    let spin = plugin("spin");
    helper.activate(&spin, "spin", PAGES);
    let fault = helper.wait_for_fault(BUDGET, FaultKind::Deadline);
    assert_eq!(fault.kind, FaultKind::Deadline);
}

#[test]
fn an_allocation_past_the_page_limit_is_an_out_of_memory_fault() {
    let mut helper = Helper::start("hog");
    let hog = plugin("hog");
    // 64 pages is 4 MiB, and the fixture grows past whatever it is given.
    helper.activate(&hog, "hog", 64);
    let fault = helper.wait_for_fault(BUDGET, FaultKind::OutOfMemory);
    assert_eq!(fault.kind, FaultKind::OutOfMemory);
}

#[test]
fn a_trap_is_a_trap_fault() {
    let mut helper = Helper::start("trap");
    let trapped = plugin("trap");
    helper.activate(&trapped, "trap", PAGES);
    let fault = helper.wait_for_fault(BUDGET, FaultKind::Trap);
    assert_eq!(fault.kind, FaultKind::Trap);
}

#[test]
fn a_plugin_that_refuses_to_activate_is_a_fault() {
    let mut helper = Helper::start("bad-activate");
    let bad = plugin("bad-activate");
    helper.activate(&bad, "bad_activate", PAGES);
    let fault = helper.wait_for_fault(BUDGET, FaultKind::ActivateFailed);
    assert_eq!(fault.kind, FaultKind::ActivateFailed);
}

#[test]
fn a_guest_call_reaches_the_parent_and_is_answered() {
    let mut helper = Helper::start("call");
    let slow = plugin("slow-host");
    // A plugin whose `ib_event` answers nothing, which is what the ABI says an
    // event call answers: `echo.js` copies its batch back, and the runtime
    // refuses that as an answer an event doesn't take, so it would fault while
    // this test waited for its `EventDone`.
    let other = plugin("other");
    helper.activate(&slow, "slow_host", PAGES);
    helper.activate(&other, "bad_answer", PAGES);
    for _ in [&slow, &other] {
        helper.wait_for(BUDGET, "Activated", |message| {
            matches!(message, FromHelper::Activated { .. })
        });
    }

    // The fixture's handler asks for a URL, which cannot be answered from
    // inside the helper, so the call travels to the parent.
    helper.event(&slow, an_event());
    let (id, message) = helper.wait_for_frame(BUDGET, "Call", |message| {
        matches!(message, FromHelper::Call { .. })
    });
    let call = match message {
        FromHelper::Call {
            plugin,
            call,
            request,
        } => {
            assert_eq!(plugin, slow);
            assert!(call > 0, "a host call has the id its answer names");
            assert_eq!(request.method, "http.fetch");
            assert_eq!(
                request.payload["url"], "https://api.example.com/version",
                "the fixture's own request reaches the parent"
            );
            call
        }
        other => panic!("expected Call, got {other:?}"),
    };

    // While that answer is missing, another plugin still runs, because nothing
    // is waiting on the parent.
    helper.event(&other, an_event());
    helper.wait_for(BUDGET, "EventDone", |message| {
        matches!(message, FromHelper::EventDone { .. })
    });

    // The answer reaches the guest as a later event, and the instance takes it
    // without faulting.
    helper.send(
        FrameKind::Reply,
        id,
        &ToHelper::Return {
            plugin: slow.clone(),
            // The id the guest was told to expect the answer under.
            call,
            answer: HostReturn::Pending {
                tag: "lookup".into(),
            },
        },
    );
    helper.event(&slow, an_event());
    helper.wait_for(BUDGET, "EventDone", |message| {
        matches!(message, FromHelper::EventDone { .. })
    });
}
