use super::*;

/// Work arriving as a lowered budget's victim is dropped takes the ordinary
/// path: a fresh activation of its own, and an activation of another plugin
/// that the dead cap must not refuse.
///
/// The drop is held at the instant the runtime is told, which is where the
/// fix shows. The instance is already logically gone by then, so c's
/// activation sees the 128 MiB of room the budget has and is admitted; a cap
/// counted after it is dead would refuse c and evict b for room that is
/// already there. a's own work, arriving with it, runs against a fresh
/// activation of its own rather than the dropped instance.
#[test]
pub(super) fn work_arriving_with_a_conditional_drop_takes_the_ordinary_path() {
    let harness = Harness::new(config(2));
    let a = plugin("a");
    let b = plugin("b");
    let c = plugin("c");
    // a's cap is 128 MiB; b's and c's are 64 MiB each.
    harness.load(&a, 2048);
    harness.load(&b, 1024);
    harness.load(&c, 1024);
    harness.live(&a, 1);
    harness.live(&b, 2);

    // Hold the drop of a where it happens: the world moves at the instant the
    // runtime is told to let the instance go.
    harness.hold_drop(&a);
    // 128 MiB against 192 MiB of caps: the one instance the budget may take
    // has to go, and it is a.
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        128 << 20,
    );
    harness.wait_log("evict:com.example.a");

    // c's activation arrives while a's drop is held. The dead cap must not
    // count against it: b's 64 MiB and c's 64 MiB are the whole budget.
    harness.activate(&c, 10);
    harness.wait_for_reply(10);
    // a's own work arrives after the decision that dropped its instance.
    harness.send(Message::Command {
        id: 11,
        plugin: a.clone(),
        command: command("later"),
    });
    harness.release_drop();
    harness.wait_for_reply(11);

    let reports = harness.reports();
    assert!(
        reports.iter().any(|report| matches!(
            report,
            FromHelper::Activated { plugin, .. } if *plugin == c
        )),
        "c's activation is admitted against the room the drop left: {reports:?}"
    );
    assert!(
        reports.iter().any(|report| matches!(
            report,
            FromHelper::CommandDone {
                plugin,
                outcome: CommandOutcome::None,
            } if *plugin == a
        )),
        "a's work runs to an answer of its own: {reports:?}"
    );
    let log = harness.log();
    assert_eq!(
        log.iter()
            .filter(|call| call.as_str() == "evict:com.example.a")
            .count(),
        1,
        "a's instance is dropped once: {log:?}"
    );
    assert_eq!(
        log.iter()
            .filter(|call| call.as_str() == "activate:com.example.a")
            .count(),
        2,
        "a's work runs against a fresh activation, not the dropped instance: {log:?}"
    );
    let fresh = log
        .iter()
        .rposition(|call| call.as_str() == "activate:com.example.a")
        .expect("a's fresh activation is in the log");
    let ran = log
        .iter()
        .position(|call| call.as_str() == "command:com.example.a:later")
        .expect("a's work ran");
    assert!(
        fresh < ran,
        "the fresh activation comes before its work: {log:?}"
    );
    harness.finish();
}

/// Two workers cannot both spend the same free memory: an admitted activation
/// reserves its cap before entering the backend, so the other activation is
/// refused instead of taking the combined live caps over the budget.
#[test]
pub(super) fn concurrent_activations_reserve_their_memory_before_entering_the_backend() {
    let harness = Harness::new(config(2));
    let resident = plugin("resident");
    let a = plugin("a");
    let b = plugin("b");
    for plugin in [&resident, &a, &b] {
        harness.load(plugin, 2048);
    }
    // The resident's 128 MiB may not be evicted, leaving room for exactly one
    // of the two 128 MiB activations under the 256 MiB budget these tests use.
    harness.live(&resident, 1);
    harness.report(&resident, Wait::Call(7));
    harness.hold(true);
    harness.activate(&a, 2);
    harness.activate(&b, 3);

    // One activation reaches the fake backend and stays there. The other must
    // answer with its refusal. If both reach the backend, the old unreserved
    // admission bug has just let them spend the same 128 MiB twice.
    let deadline = Instant::now() + PATIENCE;
    loop {
        let log = harness.log();
        let activations = log
            .iter()
            .filter(|call| {
                call.as_str() == "activate:com.example.a"
                    || call.as_str() == "activate:com.example.b"
            })
            .count();
        if activations == 2 {
            harness.hold(false);
            panic!("both activations entered the backend against one slot's room: {log:?}");
        }
        if activations == 1 && harness.reply_count() >= 2 {
            break;
        }
        if Instant::now() >= deadline {
            harness.hold(false);
            panic!(
                "one activation was not held while the other was refused: {:?} {:?}",
                log,
                harness.reports()
            );
        }
        thread::sleep(Duration::from_millis(2));
    }
    harness.hold(false);
    harness.wait_replies(3);

    let log = harness.log();
    assert!(
        !log.contains(&"evict:com.example.resident".to_string()),
        "{log:?}"
    );
    let mut refused: Vec<PluginId> = harness
        .reports()
        .into_iter()
        .filter_map(|report| match report {
            FromHelper::Fault { plugin, fault }
                if (plugin == a || plugin == b) && fault.reason.contains("256 MiB") =>
            {
                Some(plugin)
            }
            _ => None,
        })
        .collect();
    refused.sort();
    refused.dedup();
    assert_eq!(
        refused.len(),
        1,
        "exactly one activation is refused: {log:?}"
    );
    harness.finish();
}

/// Admission evicts a different slot without owning its task. The victim stays
/// busy until that drop finishes, so work queued meanwhile cannot activate a
/// fresh instance that the same in-flight drop could then take away.
#[test]
pub(super) fn admission_holds_a_victim_until_its_drop_finishes() {
    let harness = Harness::new(config(2));
    let victim = plugin("victim");
    let marker = plugin("marker");
    let incoming = plugin("incoming");
    harness.load(&victim, 1024);
    harness.load(&marker, 1024);
    harness.load(&incoming, 3072);
    harness.live(&victim, 1);
    harness.live(&marker, 2);

    // The incoming 192 MiB needs the LRU victim's 64 MiB. Hold that drop at the
    // backend, after admission has reserved it but before it can return.
    harness.hold_drop(&victim);
    harness.activate(&incoming, 3);
    harness.wait_log("evict:com.example.victim");

    // The other worker takes the marker only after skipping the busy victim.
    // Without that reservation it takes the earlier victim job first and a
    // second activation enters the backend while its first drop is still held.
    harness.send(Message::Command {
        id: 4,
        plugin: victim,
        command: command("after-drop"),
    });
    harness.send(Message::Command {
        id: 5,
        plugin: marker,
        command: command("free-worker"),
    });
    harness.wait_for_reply(5);
    let before_release = harness.log();
    let early_activations = before_release
        .iter()
        .filter(|call| call.as_str() == "activate:com.example.victim")
        .count();
    harness.release_drop();
    assert_eq!(
        early_activations, 1,
        "no fresh activation may enter before the old drop returns: {before_release:?}"
    );

    harness.wait_for_reply(3);
    harness.wait_for_reply(4);
    let log = harness.log();
    let evicted = log
        .iter()
        .position(|call| call == "evict:com.example.victim")
        .expect("the old instance was dropped");
    let activations: Vec<usize> = log
        .iter()
        .enumerate()
        .filter(|(_, call)| call.as_str() == "activate:com.example.victim")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        activations.len(),
        2,
        "the queued work reactivates once: {log:?}"
    );
    assert!(
        evicted < activations[1],
        "the fresh activation follows the completed drop: {log:?}"
    );
    harness.finish();
}

/// The watchdog commits an idle eviction and holds its slot before dropping the
/// backend instance. Work queued during that backend call waits, then activates
/// a fresh instance instead of calling into the one being dropped.
#[test]
pub(super) fn idle_eviction_holds_its_victim_until_the_drop_finishes() {
    let harness = Harness::new(Config {
        workers: 1,
        idle_after: Duration::from_millis(40),
        budget_bytes: BUDGET,
    });
    let victim = plugin("victim");
    let marker = plugin("marker");
    harness.load(&victim, 256);
    harness.load(&marker, 256);
    harness.hold_drop(&victim);
    harness.live(&victim, 1);
    harness.live(&marker, 2);
    // The timer keeps the marker out of the idle set while leaving its worker
    // free to answer the marker command below.
    harness.report(&marker, Wait::Timer(true));
    harness.wait_log("evict:com.example.victim");

    harness.send(Message::Command {
        id: 3,
        plugin: victim,
        command: command("after-drop"),
    });
    harness.send(Message::Command {
        id: 4,
        plugin: marker,
        command: command("free-worker"),
    });
    // Reaching the later marker proves the worker had the chance to claim the
    // earlier victim job. A correct busy reservation makes it skip that job.
    harness.wait_for_reply(4);
    let before_release = harness.log();
    let early_work = before_release.contains(&"command:com.example.victim:after-drop".to_string());
    harness.release_drop();
    assert!(
        !early_work,
        "work entered the victim while its idle drop was still held: {before_release:?}"
    );

    harness.wait_for_reply(3);
    let log = harness.log();
    let evicted = log
        .iter()
        .position(|call| call == "evict:com.example.victim")
        .expect("the idle instance was dropped");
    let activations: Vec<usize> = log
        .iter()
        .enumerate()
        .filter(|(_, call)| call.as_str() == "activate:com.example.victim")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        activations.len(),
        2,
        "the queued work reactivates once: {log:?}"
    );
    assert!(
        evicted < activations[1],
        "the fresh activation follows the completed idle drop: {log:?}"
    );
    harness.finish();
}

/// The activation after a lower budget is refused with the budget the person
/// set, and such a refusal is the helper's limit rather than the plugin's
/// doing: it costs no strike, or three of them would suspend the plugin.
#[test]
pub(super) fn an_optional_filter_cannot_skip_a_required_filter() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    let b = plugin("b");
    for id in [&a, &b] {
        harness.load(id, 256);
        harness.hook_answer(
            id,
            HookOutcome::Block {
                reason: id.to_string(),
            },
        );
    }
    harness.send(Message::Hook {
        id: 21,
        chain: vec![a, b.clone()],
        blockers: vec![b.clone()],
        request: HookRequest {
            hook: HookKind::MessagePreSend,
            subject: HookSubject::Draft(Draft {
                room: "room-1".into(),
                body: "held".into(),
                reply_to: None,
                attachments: Vec::new(),
                reply_ping: None,
                ..Default::default()
            }),
        },
    });
    harness.wait_for_reply(21);
    assert!(harness.reports().iter().any(|report| matches!(report,
        FromHelper::HookDone { outcome: HookOutcome::Block { .. }, by: Some(id), .. } if id == &b
    )));
    harness.finish();
}

#[test]
pub(super) fn an_unavailable_interceptor_is_reported_in_the_hook_result() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    let b = plugin("b");
    let c = plugin("c");
    harness.load(&a, 1024);
    harness.load(&b, 1024);
    harness.live(&a, 1);
    harness.live(&b, 2);
    // Both are held, so a 128 MiB budget takes nothing from them and leaves no
    // room for a third maximum-cap instance.
    harness.report(&a, Wait::Call(7));
    harness.report(&b, Wait::Timer(true));
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        128 << 20,
    );
    harness.load_with(&c, 1024, true);
    harness.activate(&c, 10);

    harness.send(Message::Hook {
        blockers: vec![],
        id: 11,
        chain: vec![c.clone()],
        request: HookRequest {
            hook: HookKind::MessagePreSend,
            subject: HookSubject::Draft(Draft {
                room: "room-1".into(),
                body: "held".into(),
                reply_to: None,
                attachments: Vec::new(),
                reply_ping: None,
                ..Default::default()
            }),
        },
    });
    harness.wait_for_reply(11);
    let reports = harness.reports();
    assert!(
        reports.iter().any(|report| matches!(report,
            FromHelper::HookDone { failures, .. } if failures.iter().any(|(id, _)| id == &c)
        )),
        "{reports:?}"
    );
    harness.finish();
}

#[test]
pub(super) fn an_activation_refused_by_a_lower_budget_names_it_and_costs_no_strike() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    let b = plugin("b");
    let c = plugin("c");
    harness.load(&a, 1024);
    harness.load(&b, 1024);
    harness.live(&a, 1);
    harness.live(&b, 2);
    // Both are held, so a 128 MiB budget takes nothing from them and leaves no
    // room for a third maximum-cap instance.
    harness.report(&a, Wait::Call(7));
    harness.report(&b, Wait::Timer(true));
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        128 << 20,
    );
    harness.load(&c, 1024);

    for id in 10u64..13 {
        harness.activate(&c, id);
    }
    for id in 10u64..13 {
        harness.wait_for_reply(id);
    }
    let reports = harness.reports();
    let refusals: Vec<&Fault> = reports
        .iter()
        .filter_map(|report| match report {
            FromHelper::Fault { plugin, fault } if *plugin == c => Some(fault),
            _ => None,
        })
        .collect();
    assert!(
        refusals.len() >= 3,
        "every refused activation is a fault of its own: {reports:?}"
    );
    for fault in refusals {
        assert!(
            fault.reason.contains("128 MiB") && !fault.reason.contains("256 MiB"),
            "the refusal names the budget in force, not the default: {fault:?}"
        );
    }
    assert!(
        !reports.iter().any(|report| matches!(
            report,
            FromHelper::Status {
                status: PluginStatus::Suspended { .. },
                ..
            }
        )),
        "a refusal that is the helper's limit adds no strike: {reports:?}"
    );
    harness.finish();
}
