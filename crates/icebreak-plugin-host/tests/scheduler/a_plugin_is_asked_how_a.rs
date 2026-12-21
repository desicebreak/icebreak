use super::*;

#[test]
pub(super) fn a_plugin_is_asked_how_a_person_looks_through_its_own_export() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 101);

    harness.send(Message::Identity {
        id: 3,
        plugin: a,
        request: icebreak_plugin_api::identity::IdentityRequest {
            person: "person-1".into(),
            server: Some("server-1".into()),
            name: "Ada".into(),
            username: None,
            own: false,
        },
    });

    // The question reaches the plugin's own export, not a host call: only the
    // helper holds the instance, so `ib_identity` is the answer.
    harness.wait_log("invoke:com.example.a:ib_identity");
    let reports = harness.wait_until(|reports| {
        reports
            .iter()
            .any(|report| matches!(report, FromHelper::Identity { .. }))
    });
    assert!(
        reports.iter().any(|report| matches!(
            report,
            FromHelper::Identity { person, server, .. }
                if person == "person-1" && server.as_deref() == Some("server-1")
        )),
        "the pair the parent asked about comes back with the answer: {reports:?}"
    );
    harness.finish();
}

#[test]
pub(super) fn three_traps_in_a_window_suspend_a_plugin() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.trap("command:");

    for id in 1..=3 {
        harness.send(Message::Command {
            id,
            plugin: a.clone(),
            command: command("boom"),
        });
    }

    let reports = harness.wait_until(|reports| {
        reports.iter().any(|report| {
            matches!(
                report,
                FromHelper::Status {
                    status: PluginStatus::Suspended { .. },
                    ..
                }
            )
        })
    });
    let faults = reports
        .iter()
        .filter(|report| matches!(report, FromHelper::Fault { .. }))
        .count();
    assert_eq!(faults, 3, "each trap is a fault: {reports:?}");

    // Suspended for the session: a fourth command is answered, not run.
    harness.send(Message::Command {
        id: 4,
        plugin: a,
        command: command("again"),
    });
    let reports = harness.wait_until(|reports| {
        reports.iter().any(|report| {
            matches!(
                report,
                FromHelper::CommandDone {
                    outcome: CommandOutcome::Failed { .. },
                    ..
                }
            )
        })
    });
    assert!(reports.iter().any(|report| matches!(
        report,
        FromHelper::CommandDone {
            outcome: CommandOutcome::Failed { .. },
            ..
        }
    )));
    harness.finish();
}

/// A suspension lasts the session, and a person turning the plugin back on is
/// the one thing that ends it: an activation after a disable starts with a
/// clean account rather than with the strikes that stopped the plugin.
#[test]
pub(super) fn activating_a_suspended_plugin_lifts_the_suspension() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    let b = plugin("b");
    harness.load(&a, 256);
    harness.load(&b, 256);
    harness.live(&a, 1);
    // b is what keeps the helper alive across the disable, so the activation
    // reaches a helper that still has the suspended plugin in its slots.
    harness.live(&b, 2);
    harness.trap("command:com.example.a");

    for id in 1..=3 {
        harness.send(Message::Command {
            id,
            plugin: a.clone(),
            command: command("boom"),
        });
    }
    harness.wait_until(|reports| {
        reports.iter().any(|report| {
            matches!(
                report,
                FromHelper::Status {
                    plugin,
                    status: PluginStatus::Suspended { .. },
                } if *plugin == a
            )
        })
    });

    // Off and on again, as the page does it.
    harness.send(Message::Deactivate {
        id: 10,
        plugin: a.clone(),
    });
    harness.wait_for_reply(10);
    harness.trap("nothing:");
    harness.activate(&a, 11);
    harness.wait_until(|reports| {
        reports.iter().any(|report| {
            matches!(
                report,
                FromHelper::Activated { plugin, .. } if *plugin == a
            )
        })
    });

    // The strikes went with the suspension: one more fault faults the plugin
    // rather than suspending it again after a single failure.
    harness.trap("command:com.example.a");
    harness.send(Message::Command {
        id: 12,
        plugin: a.clone(),
        command: command("boom again"),
    });
    let reports = harness.wait_until(|reports| {
        let Some(resumed) = resumed_at(reports, &a) else {
            return false;
        };
        reports[resumed..]
            .iter()
            .any(|report| matches!(report, FromHelper::Fault { plugin, .. } if *plugin == a))
    });
    let resumed = resumed_at(&reports, &a).expect("the suspension was lifted");
    assert!(
        !reports[resumed..].iter().any(|report| matches!(
            report,
            FromHelper::Status {
                status: PluginStatus::Suspended { .. },
                ..
            }
        )),
        "one fault after the person turned it on is a fault, not a suspension: {reports:?}"
    );
    harness.finish();
}

/// Where a plugin's `enabled` status was last reported, which is the one that
/// says a suspension was lifted: eviction reports the same status, and every one
/// of those comes before it.
pub(super) fn resumed_at(reports: &[FromHelper], plugin: &PluginId) -> Option<usize> {
    reports.iter().rposition(|report| {
        matches!(
            report,
            FromHelper::Status {
                plugin: reported,
                status: PluginStatus::Enabled,
            } if reported == plugin
        )
    })
}

/// Usage is told at most once a second, and the calls inside that second are
/// told when it is up, rather than waiting for a call that may never come.
#[test]
pub(super) fn the_calls_after_the_last_report_are_told_within_a_second() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 101);
    for id in 2..5 {
        harness.send(Message::Event {
            id,
            plugin: a.clone(),
            events: Events::new(&[event("e")], &[]),
        });
    }
    harness.wait_replies(4);
    let reports = harness.wait_until(|reports| {
        reports
            .iter()
            .any(|report| matches!(report, FromHelper::Usage { calls, .. } if *calls >= 3))
    });
    let told = reports
        .iter()
        .filter(|report| matches!(report, FromHelper::Usage { .. }))
        .count();
    assert!(told <= 3, "told at most once a second, not {told} times");
    harness.finish();
}

#[test]
pub(super) fn idle_eviction_leaves_an_instance_holding_a_timer() {
    let harness = Harness::new(Config {
        workers: 1,
        idle_after: Duration::from_millis(40),
        budget_bytes: BUDGET,
    });
    let a = plugin("a");
    let b = plugin("b");
    harness.load(&a, 256);
    harness.load(&b, 256);
    harness.live(&a, 1);
    harness.live(&b, 2);
    harness.report(&b, Wait::Timer(true));

    let reports = harness.wait_until(|reports| {
        reports.iter().any(|report| {
            matches!(
                report,
                FromHelper::Status {
                    plugin,
                    status: PluginStatus::Enabled,
                } if *plugin == a
            )
        })
    });
    assert!(
        !reports.iter().any(|report| matches!(
            report,
            FromHelper::Status {
                plugin,
                status: PluginStatus::Enabled,
            } if *plugin == b
        )),
        "a plugin holding a timer is not idle: {reports:?}"
    );
    let log = harness.log();
    assert!(log.contains(&"evict:com.example.a".to_string()), "{log:?}");
    assert!(!log.contains(&"evict:com.example.b".to_string()), "{log:?}");
    harness.finish();
}

/// A plugin in a hook chain keeps its instance however long it sits: the next
/// hook has tens of milliseconds, which a fresh instance would spend before
/// the guest ran. The plugin beside it, in no chain, goes as idle ones do.
#[test]
pub(super) fn idle_eviction_leaves_a_plugin_in_a_hook_chain() {
    let harness = Harness::new(Config {
        workers: 1,
        idle_after: Duration::from_millis(40),
        budget_bytes: BUDGET,
    });
    let a = plugin("a");
    let b = plugin("b");
    harness.load(&a, 256);
    harness.load_with(&b, 256, true);
    harness.live(&a, 1);
    harness.live(&b, 2);
    harness.wait_log("evict:com.example.a");
    std::thread::sleep(Duration::from_millis(200));
    let log = harness.log();
    assert!(!log.contains(&"evict:com.example.b".to_string()), "{log:?}");
    harness.finish();
}

/// A guest that made a host call and returned is not idle: the answer is the
/// only thing that resumes it, and evicting the instance would leave the answer
/// arriving for a call nobody has.
#[test]
pub(super) fn a_plugin_waiting_for_an_answer_is_not_idle() {
    let harness = Harness::new(Config {
        workers: 1,
        idle_after: Duration::from_millis(40),
        budget_bytes: BUDGET,
    });
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);

    // The guest asked the parent something — an HTTP fetch, a storage write —
    // and returned pending. The runtime reports the wait, and this is the
    // account that keeps the instance off the eviction list.
    harness.report(&a, Wait::Call(7));
    assert_eq!(
        harness.scheduler.waiting(&a),
        1,
        "a pending call is a hold, and it is the only record of it"
    );

    // Well past the idle timeout with nothing else to do: the instance stays,
    // because it has work in the world rather than work in its mailbox.
    thread::sleep(Duration::from_millis(150));
    let log = harness.log();
    assert!(!log.contains(&"evict:com.example.a".to_string()), "{log:?}");

    // The answer settles the call, and the instance is idle again from there.
    harness.send(Message::Return {
        plugin: a.clone(),
        call: 7,
        answer: HostReturn::Unsupported,
    });
    harness.wait_log("answer:com.example.a:7");
    assert_eq!(harness.scheduler.waiting(&a), 0, "the answer ends the wait");
    harness.wait_until(|reports| {
        reports.iter().any(|report| {
            matches!(
                report,
                FromHelper::Status {
                    plugin,
                    status: PluginStatus::Enabled,
                } if *plugin == a
            )
        })
    });
    harness.finish();
}

/// The parent answers every request, including the posts nothing waits on. An
/// answer to one of those must not take the hold off a call still in flight, so
/// the account keeps ids rather than a count.
#[test]
pub(super) fn an_answer_nothing_was_held_for_does_not_settle_a_pending_call() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);
    harness.report(&a, Wait::Call(7));

    harness.send(Message::Return {
        plugin: a.clone(),
        call: 99,
        answer: HostReturn::Unsupported,
    });
    harness.wait_log("answer:com.example.a:99");
    assert_eq!(
        harness.scheduler.waiting(&a),
        1,
        "a post's answer is not the answer a fetch is waiting for"
    );
    harness.finish();
}

#[test]
pub(super) fn deactivation_releases_the_old_instances_waits() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);
    harness.report(&a, Wait::Call(7));
    harness.send(Message::Deactivate {
        id: 2,
        plugin: a.clone(),
    });
    harness.wait_for_reply(2);
    assert_eq!(harness.scheduler.waiting(&a), 0);
    harness.live(&a, 3);
    harness.report(&a, Wait::Call(8));
    harness.send(Message::Return {
        plugin: a.clone(),
        call: 7,
        answer: HostReturn::Unsupported,
    });
    harness.wait_log("answer:com.example.a:7");
    assert_eq!(harness.scheduler.waiting(&a), 1);
    harness.finish();
}

/// Answers that arrive while the plugin is busy go to the guest together, in
/// one `ib_event`, rather than one guest call each.
#[test]
pub(super) fn answers_queued_while_the_plugin_is_busy_arrive_in_one_call() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);
    for call in [7, 8, 9] {
        harness.report(&a, Wait::Call(call));
    }

    harness.hold(true);
    harness.send(Message::Command {
        id: 2,
        plugin: a.clone(),
        command: command("blocker"),
    });
    harness.wait_log("command:com.example.a:blocker");
    for call in [7, 8, 9] {
        harness.send(Message::Return {
            plugin: a.clone(),
            call,
            answer: HostReturn::Unsupported,
        });
    }
    harness.hold(false);

    harness.wait_log("answer:com.example.a:7,8,9");
    let answers = harness
        .log()
        .iter()
        .filter(|call| call.starts_with("answer:"))
        .count();
    assert_eq!(
        answers,
        1,
        "three answers, one guest call: {:?}",
        harness.log()
    );
    assert_eq!(
        harness.scheduler.waiting(&a),
        0,
        "every answer settles its call"
    );
    harness.finish();
}
