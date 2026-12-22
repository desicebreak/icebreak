//! What the scheduler guarantees, driven by a fake backend.
//!
//! The real backend runs WebAssembly; this one records what it was asked to do
//! and can block, sleep or trap on cue, which is what makes ordering and
//! deadlines observable without a guest. Everything here goes through the same
//! public surface the helper uses: [`Message`] in, [`FromHelper`] frames out.

use std::io::{self, Write};

use std::path::PathBuf;

use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use std::thread;

use std::time::{Duration, Instant};

use icebreak_plugin_api::PluginId;

use icebreak_plugin_api::call::{CommandInvocation, CommandOutcome, HostReturn};

use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network};

use icebreak_plugin_api::frame::{Frame, FrameKind, read_frame};

use icebreak_plugin_api::guest::CallResult;

use icebreak_plugin_api::hook::{Draft, HookKind, HookOutcome, HookRequest, HookSubject};

use icebreak_plugin_api::message::{Fault, FaultKind, FromHelper, PluginStatus, ToHelper};

use icebreak_plugin_host::backend::{Backend, CancelToken, Events, LoadSpec, Wait, Waits};

use icebreak_plugin_host::host::apply_limits;

use icebreak_plugin_host::pipe::{Pipe, Signal};

use icebreak_plugin_host::scheduler::{BACKGROUND_CAP, Config, Message, Scheduler};

mod a_full_background_lane;
mod a_plugin_is_asked_how_a;
mod fake;
mod harness;
mod work_arriving_with_a;

use fake::*;
use harness::*;

/// How long a test waits for the scheduler before calling it stuck.
const PATIENCE: Duration = Duration::from_secs(5);

/// The budget these tests count against: 256 MiB, four instances at the
/// largest cap, whatever the helper's default is.
const BUDGET: u64 = 256 << 20;

#[test]
fn interactive_work_goes_before_background_work() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    let b = plugin("b");
    harness.load(&a, 256);
    harness.load(&b, 256);
    harness.live(&a, 101);
    harness.live(&b, 102);

    // Hold the only worker inside a call, so what is queued next is decided
    // with a full mailbox in front of it.
    harness.hold(true);
    harness.send(Message::Command {
        id: 1,
        plugin: a.clone(),
        command: command("blocker"),
    });
    harness.wait_log("command:com.example.a:blocker");

    harness.send(Message::Event {
        id: 2,
        plugin: b.clone(),
        events: Events::new(&[event("e1")], &[]),
    });
    harness.send(Message::Event {
        id: 3,
        plugin: b,
        events: Events::new(&[event("e2")], &[]),
    });
    harness.send(Message::Command {
        id: 4,
        plugin: a,
        command: command("cmd"),
    });
    harness.hold(false);

    harness.wait_replies(6);
    let order = harness.log();
    let command = order.iter().position(|call| call.ends_with(":cmd"));
    let event = order.iter().position(|call| call.ends_with(":e1"));
    assert!(
        command < event,
        "the command should run before the queued events: {order:?}"
    );
    harness.finish();
}

#[test]
fn one_plugins_work_keeps_its_order() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 101);

    harness.hold(true);
    harness.send(Message::Command {
        id: 1,
        plugin: a.clone(),
        command: command("blocker"),
    });
    harness.wait_log("command:com.example.a:blocker");
    for (id, label) in [(2, "e1"), (3, "e2"), (4, "e3")] {
        harness.send(Message::Event {
            id,
            plugin: a.clone(),
            events: Events::new(&[event(label)], &[]),
        });
    }
    harness.hold(false);

    harness.wait_replies(5);
    let order = harness.log();
    let first = order.iter().position(|call| call.ends_with(":e1"));
    let second = order.iter().position(|call| call.ends_with(":e2"));
    let third = order.iter().position(|call| call.ends_with(":e3"));
    assert!(first < second && second < third, "{order:?}");
    harness.finish();
}

#[test]
fn two_plugins_interleave_on_both_workers() {
    let harness = Harness::new(config(2));
    let a = plugin("a");
    let b = plugin("b");
    harness.load(&a, 256);
    harness.load(&b, 256);
    harness.live(&a, 101);
    harness.live(&b, 102);

    // One blocker per plugin first, so each queue is already held by a worker
    // before the commands arrive. Without them the first worker can drain both
    // queues before the second one wakes, and whether it does is the machine's
    // load rather than the scheduler's behaviour.
    harness.hold(true);
    for (id, plugin) in [(9, &a), (19, &b)] {
        harness.send(Message::Command {
            id,
            plugin: plugin.clone(),
            command: command("blocker"),
        });
    }
    harness.wait_log("command:com.example.a:blocker");
    harness.wait_log("command:com.example.b:blocker");

    for round in 0..5 {
        harness.send(Message::Command {
            id: 10 + round,
            plugin: a.clone(),
            command: command(&format!("a{round}")),
        });
        harness.send(Message::Command {
            id: 20 + round,
            plugin: b.clone(),
            command: command(&format!("b{round}")),
        });
    }
    harness.hold(false);
    harness.wait_replies(14);

    let log = harness.log();
    let calls: Vec<&String> = log
        .iter()
        .filter(|call| call.starts_with("command:") && !call.ends_with(":blocker"))
        .collect();
    assert_eq!(calls.len(), 10, "every command should run: {calls:?}");

    // Each plugin's own calls keep their order.
    let for_a: Vec<&str> = calls
        .iter()
        .filter(|call| call.starts_with("command:com.example.a"))
        .map(|call| call.rsplit(':').next().unwrap_or_default())
        .collect();
    assert_eq!(for_a, ["a0", "a1", "a2", "a3", "a4"]);

    // Two queues were in flight at once, which is what the second worker is
    // for: both blockers had entered and were still held when the commands
    // arrived, and they ran on different workers. Their commands need not
    // interleave on a busy machine, since one worker can drain a queue of
    // calls that each take microseconds before the other picks its queue up.
    let blocker_of_a = harness.threads_for("command:com.example.a:blocker");
    let blocker_of_b = harness.threads_for("command:com.example.b:blocker");
    assert_eq!(blocker_of_a.len(), 1, "one worker ran a's blocker");
    assert_eq!(blocker_of_b.len(), 1, "one worker ran b's blocker");
    assert_ne!(
        blocker_of_a[0], blocker_of_b[0],
        "both blockers were in flight at once: {blocker_of_a:?}"
    );
    let threads = harness.threads_for("command:");
    assert_eq!(
        threads.len(),
        2,
        "both workers should have run: {threads:?}"
    );
    harness.finish();
}

#[test]
fn a_call_that_runs_late_is_cancelled_and_faulted() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    // A typing hook has 25 ms for its chain; this call takes three times that.
    harness.sleep(Duration::from_millis(80));

    harness.send(Message::Hook {
        blockers: vec![],
        id: 7,
        chain: vec![a],
        request: HookRequest {
            hook: HookKind::TypingPreSend,
            subject: HookSubject::Draft(Draft {
                room: "room-1".into(),
                body: "hi".into(),
                reply_to: None,
                attachments: Vec::new(),
                reply_ping: None,
                ..Default::default()
            }),
        },
    });

    let reports = harness.wait_until(|reports| {
        reports
            .iter()
            .any(|report| matches!(report, FromHelper::HookDone { .. }))
    });
    assert!(
        reports.iter().any(|report| matches!(
            report,
            FromHelper::Fault {
                fault: Fault {
                    kind: FaultKind::Deadline,
                    ..
                },
                ..
            }
        )),
        "the deadline should be reported as a fault: {reports:?}"
    );
    harness.wait_log("cancel:com.example.a");
    assert!(
        reports.iter().any(|report| matches!(
            report,
            FromHelper::Status {
                status: PluginStatus::Faulted { .. },
                ..
            }
        )),
        "a late call discards the instance: {reports:?}"
    );
    harness.finish();
}

/// Limitless Screenshare on test12, Windows: Go live faulted it with
/// "ib_input: timeout". Its input waited on `voice.go_live`, Icebreak answered
/// late, and the wait woke on Windows' timer tick after the input's 250 ms
/// deadline; the watchdog cancelled a guest that had only waited.
///
/// Here the host call holds the input for 300 ms, past its deadline, as that
/// late wake did. The time is Icebreak's, so nothing is cancelled or faulted,
/// and the next event reaches the same instance.
#[test]
fn a_guest_held_past_its_deadline_by_a_host_call_is_not_faulted() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 101);
    harness.held_by_host(Duration::from_millis(300));

    harness.send(Message::Input {
        id: 0,
        plugin: a.clone(),
        input: icebreak_plugin_api::message::InputEvent::Widget {
            slot: "dialog".to_owned(),
            id: "golive".to_owned(),
            value: String::new(),
            subject: String::new(),
        },
    });
    harness.wait_log("invoke:com.example.a:ib_input");
    harness.held_by_host(Duration::ZERO);
    // Queued behind the input in the plugin's own mailbox, so its answer
    // comes once the input is done.
    harness.send(Message::Event {
        id: 2,
        plugin: a,
        events: Events::new(&[event("after")], &[]),
    });
    harness.wait_for_reply(2);
    let reports = harness.reports();
    assert!(
        !reports
            .iter()
            .any(|report| matches!(report, FromHelper::Fault { .. })),
        "a guest held by Icebreak is not faulted for it: {reports:?}"
    );
    assert!(
        !harness.saw_log("cancel:com.example.a"),
        "nor cancelled: {:?}",
        harness.log()
    );
    assert_eq!(
        harness
            .log()
            .iter()
            .filter(|call| call.starts_with("activate:"))
            .count(),
        1,
        "the event ran on the same instance: {:?}",
        harness.log()
    );
    harness.finish();
}

/// A machine with every core taken runs a guest late, which isn't the guest
/// being slow: kept off the processor past its hook's 10 ms, it is neither
/// cancelled nor faulted.
#[test]
#[cfg(any(target_os = "linux", windows))]
fn a_guest_the_machine_kept_waiting_is_not_faulted() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);
    harness.starved(Duration::from_millis(60));
    harness.send(Message::Hook {
        blockers: vec![],
        id: 2,
        chain: vec![a],
        request: HookRequest {
            hook: HookKind::TypingPreSend,
            subject: HookSubject::Draft(Draft::default()),
        },
    });
    harness.wait_for_reply(2);
    assert!(
        !harness.saw_log("cancel:com.example.a"),
        "{:?}",
        harness.log()
    );
    let reports = harness.reports();
    assert!(
        !reports
            .iter()
            .any(|report| matches!(report, FromHelper::Fault { .. })),
        "{reports:?}"
    );
    harness.finish();
}

/// What a guest does after a host call answered is its own time again: one
/// held for a moment and then running three times its hook's 25 ms is still
/// cancelled and faulted.
#[test]
fn a_guest_late_after_a_host_call_answered_is_still_faulted() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.held_by_host(Duration::from_millis(10));
    harness.sleep(Duration::from_millis(80));

    harness.send(Message::Hook {
        blockers: vec![],
        id: 7,
        chain: vec![a],
        request: HookRequest {
            hook: HookKind::TypingPreSend,
            subject: HookSubject::Draft(Draft {
                room: "room-1".into(),
                body: "hi".into(),
                reply_to: None,
                attachments: Vec::new(),
                reply_ping: None,
                ..Default::default()
            }),
        },
    });
    let reports = harness.wait_until(|reports| {
        reports
            .iter()
            .any(|report| matches!(report, FromHelper::HookDone { .. }))
    });
    assert!(
        reports.iter().any(|report| matches!(
            report,
            FromHelper::Fault {
                fault: Fault {
                    kind: FaultKind::Deadline,
                    ..
                },
                ..
            }
        )),
        "the guest's own lateness is a fault: {reports:?}"
    );
    harness.wait_log("cancel:com.example.a");
    harness.finish();
}

/// One fire isn't enough to stop a guest.
///
/// The deadline is stamped before the worker has the backend, and the runtime
/// drops a cancel aimed at a call it isn't holding — one that arrives while the
/// guest is still being set up never reaches it. So the watchdog comes back for a
/// deadline that has passed until the call returns, which is what keeps a
/// spinning guest from holding its worker and its whole hook chain for the 30 s
/// backstop.
#[test]
fn a_deadline_is_fired_again_while_the_call_is_still_out() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);
    // Four times the 25 ms a typing hook has.
    harness.sleep(Duration::from_millis(100));

    harness.send(Message::Hook {
        blockers: vec![],
        id: 2,
        chain: vec![a],
        request: HookRequest {
            hook: HookKind::TypingPreSend,
            subject: HookSubject::Draft(Draft {
                room: "room-1".into(),
                body: "hi".into(),
                reply_to: None,
                attachments: Vec::new(),
                reply_ping: None,
                ..Default::default()
            }),
        },
    });
    harness.wait_until(|reports| {
        reports
            .iter()
            .any(|report| matches!(report, FromHelper::HookDone { .. }))
    });

    let cancels = harness
        .log()
        .iter()
        .filter(|call| call.as_str() == "cancel:com.example.a")
        .count();
    assert!(
        cancels > 1,
        "the deadline is fired until the call is over, not once: {cancels}"
    );
    harness.finish();
}
