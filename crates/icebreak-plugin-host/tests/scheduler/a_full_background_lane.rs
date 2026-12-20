use super::*;

/// A plugin that can't keep up doesn't grow its lane without end: past the cap
/// the oldest background job is answered as if the plugin said nothing.
#[test]
pub(super) fn a_full_background_lane_answers_its_oldest_job_as_nothing() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 1);

    harness.hold(true);
    harness.send(Message::Command {
        id: 1,
        plugin: a.clone(),
        command: command("blocker"),
    });
    harness.wait_log("command:com.example.a:blocker");
    let events = BACKGROUND_CAP as u64 + 1;
    for index in 0..events {
        harness.send(Message::Event {
            id: 10 + index,
            plugin: a.clone(),
            events: Events::new(&[event(&format!("e{index}"))], &[]),
        });
    }
    // The first event was pushed out, and answered, while the worker was held.
    harness.wait_for_reply(10);
    harness.hold(false);

    harness.wait_log(&format!("event:com.example.a:e{}", events - 1));
    let log = harness.log();
    assert!(
        !log.contains(&"event:com.example.a:e0".to_string()),
        "the oldest event was dropped, not run"
    );
    assert!(log.contains(&"event:com.example.a:e1".to_string()));
    harness.finish();
}

#[test]
pub(super) fn going_over_the_memory_budget_evicts_the_least_recently_used() {
    let harness = Harness::new(config(1));
    let plugins: Vec<PluginId> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| plugin(name))
        .collect();
    // Four instances of 1024 pages are 256 MiB, which is the helper's whole
    // budget: the fifth has to displace one of them.
    for (index, plugin) in plugins.iter().enumerate() {
        harness.load(plugin, 1024);
        harness.live(plugin, index as u64 + 1);
    }
    let e = plugin("e");
    harness.load(&e, 1024);
    harness.activate(&e, 5);

    harness.wait_until(|reports| {
        reports.iter().any(|report| {
            matches!(
                report,
                FromHelper::Activated { plugin, .. } if *plugin == e
            )
        })
    });
    let log = harness.log();
    assert!(
        log.contains(&"evict:com.example.a".to_string()),
        "the least recently used instance should go first: {log:?}"
    );
    assert!(
        !log.contains(&"evict:com.example.b".to_string()),
        "only the one instance was needed: {log:?}"
    );
    harness.finish();
}

/// A lower budget makes room by evicting the least recently used instances,
/// and exactly as many as the budget needs.
#[test]
pub(super) fn lowering_the_budget_evicts_the_least_recently_used_and_only_those() {
    let harness = Harness::new(config(1));
    let plugins: Vec<PluginId> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| plugin(name))
        .collect();
    // Four maximum-cap instances are 256 MiB, the whole starting budget; the
    // 128 MiB this is lowered to leaves room for two of them.
    for (index, name) in plugins.iter().enumerate() {
        harness.load(name, 1024);
        harness.live(name, index as u64 + 1);
    }

    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        128 << 20,
    );

    harness.wait_log("evict:com.example.a");
    harness.wait_log("evict:com.example.b");
    // c answers a command, which both settles the evictions and says the
    // newest two instances were left alone.
    harness.send(Message::Command {
        id: 5,
        plugin: plugins[2].clone(),
        command: command("still-here"),
    });
    harness.wait_log("command:com.example.c:still-here");
    let log = harness.log();
    assert!(!log.contains(&"evict:com.example.c".to_string()), "{log:?}");
    assert!(!log.contains(&"evict:com.example.d".to_string()), "{log:?}");
    harness.finish();
}

/// A budget lowered below what the live caps need evicts only what may go: an
/// instance a guest is waiting on, or one holding a timer, stays even when
/// that leaves the helper over budget.
#[test]
pub(super) fn a_held_instance_survives_a_lower_budget_and_the_helper_stays_over() {
    let harness = Harness::new(config(1));
    let plugins: Vec<PluginId> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| plugin(name))
        .collect();
    for (index, name) in plugins.iter().enumerate() {
        harness.load(name, 1024);
        harness.live(name, index as u64 + 1);
    }
    // b waits on an answer, c on a timer, d on an answer of its own: only the
    // oldest instance is one the budget may take.
    harness.report(&plugins[1], Wait::Call(7));
    harness.report(&plugins[2], Wait::Timer(true));
    harness.report(&plugins[3], Wait::Call(8));

    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        128 << 20,
    );

    harness.wait_log("evict:com.example.a");
    let log = harness.log();
    for name in ["b", "c", "d"] {
        assert!(
            !log.contains(&format!("evict:com.example.{name}")),
            "an instance that is held is not evicted: {log:?}"
        );
    }
    // 192 MiB of held caps remain against a 128 MiB budget: the helper stays
    // over rather than dropping an instance a guest is waiting on.
    assert_eq!(harness.scheduler.waiting(&plugins[1]), 1, "the hold stands");
    assert_eq!(harness.scheduler.waiting(&plugins[3]), 1, "the hold stands");
    harness.finish();
}

/// A lower budget chooses its victims before any worker can carry the
/// evictions out, and the world moves in between: a guest can leave an
/// instance waiting, the parent can queue it work. The victims are checked
/// again where the drop happens, so what arrived after the choice keeps its
/// instance; the one nothing arrived for is still dropped.
#[test]
pub(super) fn a_lower_budget_rechecks_its_victims_before_dropping_them() {
    let harness = Harness::new(config(1));
    let plugins: Vec<PluginId> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| plugin(name))
        .collect();
    // Four maximum-cap instances are 256 MiB, the whole starting budget.
    for (index, name) in plugins.iter().enumerate() {
        harness.load(name, 1024);
        harness.live(name, index as u64 + 1);
    }

    // The only worker is held inside d's call, so nothing a lower budget
    // queues can run until the test says so. d is busy, which is also what
    // keeps it off the victims: a, b and c are the least recently used.
    harness.hold(true);
    harness.send(Message::Command {
        id: 5,
        plugin: plugins[3].clone(),
        command: command("blocker"),
    });
    harness.wait_log("command:com.example.d:blocker");

    // 64 MiB against 256 MiB of caps: room for one instance, so the budget
    // takes the three oldest.
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        64 << 20,
    );

    // The victims are chosen and queued, and now the world moves: a is left
    // waiting by a guest, and b is given work of its own.
    harness.report(&plugins[0], Wait::Call(7));
    harness.send(Message::Command {
        id: 6,
        plugin: plugins[1].clone(),
        command: command("arrived-later"),
    });
    harness.hold(false);

    // b's work runs — it was queued behind b's eviction and must outlive it —
    // and only the one victim nothing arrived for is dropped.
    harness.wait_for_reply(6);
    harness.wait_log("evict:com.example.c");
    let log = harness.log();
    let evicted: Vec<&str> = log
        .iter()
        .filter(|call| call.starts_with("evict:"))
        .map(|call| call.as_str())
        .collect();
    assert_eq!(
        evicted,
        ["evict:com.example.c"],
        "a hold or work arriving after the victims were chosen keeps the instance: {log:?}"
    );
    assert_eq!(
        harness.scheduler.waiting(&plugins[0]),
        1,
        "the hold a guest left stands"
    );
    harness.finish();
}

/// A queued victim that another drop has already made unnecessary is not
/// evicted when its turn comes.
///
/// A lowered budget queues its victims as work, and the world moves before a
/// worker reaches them: here the parent's own `Evict` takes one instance away
/// first. At execution the caps are 192 MiB against a 192 MiB budget — not
/// over any more — so the victim that drop made unnecessary keeps its
/// instance.
#[test]
pub(super) fn a_queued_victim_another_drop_made_unnecessary_is_kept() {
    let harness = Harness::new(config(1));
    let plugins: Vec<PluginId> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| plugin(name))
        .collect();
    // Four maximum-cap instances are 256 MiB, the whole starting budget.
    for (index, name) in plugins.iter().enumerate() {
        harness.load(name, 1024);
        harness.live(name, index as u64 + 1);
    }

    // The only worker is held inside d's call: d is busy, which is what keeps
    // it off the victims, and nothing runs until the test says so.
    harness.hold(true);
    harness.send(Message::Command {
        id: 5,
        plugin: plugins[3].clone(),
        command: command("blocker"),
    });
    harness.wait_log("command:com.example.d:blocker");

    // The parent takes c now, queued ahead of anything the budget queues;
    // c has work of its own, so the budget's only victim is a.
    harness.send(Message::Evict {
        plugin: plugins[2].clone(),
    });
    // 192 MiB against 256 MiB of caps: one instance has to go, the oldest.
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        192 << 20,
    );
    // Behind the victim in d's own mailbox, so its reply says the victim's
    // job has run and whatever the worker did about a is done.
    harness.send(Message::Command {
        id: 6,
        plugin: plugins[3].clone(),
        command: command("marker"),
    });
    harness.hold(false);
    harness.wait_for_reply(6);

    // The proof that a kept its own instance arrives after its job ran.
    for (id, name) in [(7u64, &plugins[0]), (8, &plugins[1])] {
        harness.send(Message::Command {
            id,
            plugin: name.clone(),
            command: command("still-here"),
        });
    }
    harness.wait_for_reply(8);

    let log = harness.log();
    let evicted: Vec<&str> = log
        .iter()
        .filter(|call| call.starts_with("evict:"))
        .map(|call| call.as_str())
        .collect();
    assert_eq!(
        evicted,
        ["evict:com.example.c"],
        "the drop c's eviction made unnecessary is not carried out: {log:?}"
    );
    for name in ["a", "b", "d"] {
        let activate = format!("activate:com.example.{name}");
        assert_eq!(
            log.iter()
                .filter(|call| call.as_str() == activate.as_str())
                .count(),
            1,
            "{name} answered on its own instance, not a fresh one: {log:?}"
        );
    }
    harness.finish();
}

/// A queued victim a raised budget has made unnecessary is not evicted when
/// its turn comes.
///
/// The victims of a lower budget are queued before a worker can reach them,
/// and the person can raise the budget again in between. The check at
/// execution measures the caps against the budget that is in force then —
/// 256 MiB against 256 MiB, not over — so nothing is dropped at all.
#[test]
pub(super) fn a_queued_victim_a_raised_budget_made_unnecessary_is_kept() {
    let harness = Harness::new(config(1));
    let plugins: Vec<PluginId> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| plugin(name))
        .collect();
    // Four maximum-cap instances are 256 MiB, the whole starting budget.
    for (index, name) in plugins.iter().enumerate() {
        harness.load(name, 1024);
        harness.live(name, index as u64 + 1);
    }

    // The only worker is held inside d's call, so nothing a lower budget
    // queues can run until the test says so.
    harness.hold(true);
    harness.send(Message::Command {
        id: 5,
        plugin: plugins[3].clone(),
        command: command("blocker"),
    });
    harness.wait_log("command:com.example.d:blocker");

    // 64 MiB against 256 MiB of caps: the three oldest have to go.
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        64 << 20,
    );
    // The person changes their mind before a worker reaches one of them.
    harness.scheduler.set_limits(
        Duration::from_millis(icebreak_plugin_api::limits::IDLE_EVICTION_MS),
        256 << 20,
    );
    // Behind the victims in d's own mailbox, so its reply says their jobs
    // have run and whatever the worker did about them is done.
    harness.send(Message::Command {
        id: 6,
        plugin: plugins[3].clone(),
        command: command("marker"),
    });
    harness.hold(false);
    harness.wait_for_reply(6);

    for (id, name) in [(7u64, &plugins[0]), (8, &plugins[1]), (9, &plugins[2])] {
        harness.send(Message::Command {
            id,
            plugin: name.clone(),
            command: command("still-here"),
        });
    }
    harness.wait_for_reply(9);

    let log = harness.log();
    assert!(
        !log.iter().any(|call| call.starts_with("evict:")),
        "a raised budget leaves the queued victims alone: {log:?}"
    );
    for name in ["a", "b", "c"] {
        let activate = format!("activate:com.example.{name}");
        assert_eq!(
            log.iter()
                .filter(|call| call.as_str() == activate.as_str())
                .count(),
            1,
            "{name} answered on its own instance, not a fresh one: {log:?}"
        );
    }
    harness.finish();
}
