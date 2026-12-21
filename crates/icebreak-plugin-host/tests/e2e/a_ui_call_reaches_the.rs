use super::*;

/// A method the helper once answered `unsupported` for, though the app has it:
/// the table of forwarded names left `ui.set_slot` out, so no guest could draw
/// anything in a slot however finished the parent's side was. A check on that
/// table alone would not prove the call travels, which is what this does.
#[test]
pub(super) fn a_ui_call_reaches_the_parent_rather_than_answering_unsupported() {
    let mut helper = Helper::start("ui-slot");
    let slots = plugin("slots");
    let folder = tempfile::tempdir().expect("a folder for the rewritten module");
    let module = asking_for(
        &folder,
        r#"{"method":"ui.set_slot","payload":{"slot":"banner","tree":{}}}"#,
    );
    helper.activate_module(&slots, &module, PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });

    helper.event(&slots, an_event());
    // The call is sent while the guest is still inside its event handler, and an
    // `unsupported` answer is one the guest takes and finishes with, so by the
    // time the event is done the call has either gone out or never will. It
    // does not follow that it arrives first: a call travels through the pipe's
    // relay thread and `EventDone` straight to the writer, so on a loaded
    // machine the relay can be scheduled after the writer has sent both. Once
    // the event is done, the test waits for the call itself.
    helper.wait_for(BUDGET, "EventDone", |message| {
        matches!(message, FromHelper::EventDone { .. })
    });
    let early = helper
        .seen
        .iter()
        .position(|message| matches!(message, FromHelper::Call { .. }));
    let forwarded = match early {
        Some(at) => helper.seen.remove(at),
        None => helper.wait_for(
            BUDGET,
            "the `ui.set_slot` call, which a helper that answers it `unsupported` never sends",
            |message| matches!(message, FromHelper::Call { .. }),
        ),
    };
    match forwarded {
        FromHelper::Call {
            plugin,
            call,
            request,
        } => {
            assert_eq!(plugin, slots);
            assert!(call > 0, "a host call has the id its answer names");
            assert_eq!(
                request.method, "ui.set_slot",
                "a name this build forwards reaches the parent"
            );
            assert_eq!(
                request.payload["slot"], "banner",
                "the request's own payload reaches the parent"
            );
        }
        other => panic!("expected the `ui.set_slot` call, got {other:?}"),
    }
}

/// The Showcase sample, through the real helper: its decoration carries a
/// line, marks and a card, and each of its commands sends the call it is for —
/// its own sound by asset name, the save dialog, the call's state and its
/// assets — to the parent, which is where each is checked and answered.
#[test]
pub(super) fn the_showcase_decorates_and_its_new_calls_reach_the_parent() {
    let mut helper = Helper::start("showcase");
    let showcase = plugin("showcase");
    let module = fixtures().join("showcase").join("plugin.luau");
    helper.activate_module(&showcase, &module, PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });

    let id = helper.next_id();
    helper.send(
        FrameKind::Request,
        id,
        &ToHelper::Decorate {
            plugin: showcase.clone(),
            request: icebreak_plugin_api::message::DecorateRequest {
                room: "room-1".into(),
                message: "message-1".into(),
                author: "person-1".into(),
                body: "the Showcase plugin".into(),
                own: false,
                pinned: false,
                stickers: Vec::new(),
                ..Default::default()
            },
        },
    );
    let decorated = helper.wait_for(BUDGET, "Decorated", |message| {
        matches!(message, FromHelper::Decorated { .. })
    });
    let FromHelper::Decorated {
        tree,
        annotation,
        marks,
        ..
    } = decorated
    else {
        unreachable!("waited for a decoration");
    };
    assert!(tree.is_some(), "a card");
    let annotation = icebreak_plugin_api::message::Annotation::check(
        annotation.as_ref().expect("a line under the text"),
    )
    .expect("a line Icebreak draws");
    assert_eq!(annotation.tone, "accent");
    let marks = icebreak_plugin_api::message::Mark::check_all(marks.as_ref().expect("marks"))
        .expect("marks Icebreak draws");
    assert_eq!(marks.len(), 2);

    for (command, method) in [
        ("showcase-play", "audio.play"),
        ("showcase-file", "files.save"),
        ("showcase-call", "voice.state"),
        ("showcase-list", "assets.list"),
    ] {
        let id = helper.next_id();
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Command {
                plugin: showcase.clone(),
                command: icebreak_plugin_api::call::CommandInvocation {
                    name: command.into(),
                    options: serde_json::Map::new(),
                    room: None,
                },
            },
        );
        let called = helper.wait_for(BUDGET, method, |message| {
            matches!(message, FromHelper::Call { .. })
        });
        let FromHelper::Call { request, .. } = called else {
            unreachable!("waited for a call");
        };
        assert_eq!(request.method, method, "/{command}");
        if method == "audio.play" {
            assert_eq!(request.payload["asset"], "beep", "by its asset's name");
        }
        // The call travels through the relay thread and the command's answer
        // straight to the writer, so either may come first.
        match helper
            .seen
            .iter()
            .position(|message| matches!(message, FromHelper::CommandDone { .. }))
        {
            Some(at) => {
                helper.seen.remove(at);
            }
            None => {
                helper.wait_for(BUDGET, "CommandDone", |message| {
                    matches!(message, FromHelper::CommandDone { .. })
                });
            }
        }
    }
}

/// The Controls sample, through the real helper: it draws its buttons when it
/// starts, a keybind or a button becomes the Spotify call it names, Share
/// sends its own asset in the conversation the button was under, and
/// `spotify_state` turns Pause into Play.
#[test]
pub(super) fn the_controls_sample_turns_keys_and_buttons_into_its_calls() {
    let mut helper = Helper::start("controls");
    let controls = plugin("controls");
    let module = fixtures().join("controls").join("plugin.luau");
    helper.activate_module(&controls, &module, PAGES);
    let mut drawn = Vec::new();
    for _ in 0..2 {
        let FromHelper::Call { request, .. } = helper.wait_for(BUDGET, "ui.set_slot", |message| {
            matches!(message, FromHelper::Call { .. })
        }) else {
            unreachable!("waited for a call");
        };
        assert_eq!(request.method, "ui.set_slot");
        drawn.push(
            request.payload["slot"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        );
    }
    drawn.sort();
    assert_eq!(drawn, ["composer", "voice.panel"]);

    let mut ask = |input: icebreak_plugin_api::message::InputEvent| {
        let id = helper.next_id();
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Input {
                plugin: controls.clone(),
                input,
            },
        );
        let FromHelper::Call { request, .. } = helper.wait_for(BUDGET, "a call", |message| {
            matches!(message, FromHelper::Call { .. })
        }) else {
            unreachable!("waited for a call");
        };
        request
    };
    let keybind = |action: &str| icebreak_plugin_api::message::InputEvent::Keybind {
        action: action.into(),
    };
    assert_eq!(ask(keybind("next")).method, "spotify.next");
    assert_eq!(ask(keybind("back")).method, "spotify.previous");
    assert_eq!(ask(keybind("toggle")).method, "spotify.pause");
    // Paused, the middle button reads Play.
    let FromHelper::Call { request, .. } = helper.wait_for(BUDGET, "the panel again", |message| {
        matches!(message, FromHelper::Call { .. })
    }) else {
        unreachable!("waited for a call");
    };
    assert_eq!(request.method, "ui.set_slot");
    assert!(
        request.payload.to_string().contains("\"Play\""),
        "{}",
        request.payload
    );
    let mut ask = |input: icebreak_plugin_api::message::InputEvent| {
        let id = helper.next_id();
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Input {
                plugin: controls.clone(),
                input,
            },
        );
        let FromHelper::Call { request, .. } = helper.wait_for(BUDGET, "a call", |message| {
            matches!(message, FromHelper::Call { .. })
        }) else {
            unreachable!("waited for a call");
        };
        request
    };
    let shared = ask(icebreak_plugin_api::message::InputEvent::Widget {
        slot: "composer".into(),
        id: "share".into(),
        value: String::new(),
        subject: "room-7".into(),
    });
    assert_eq!(shared.method, "messages.attach");
    assert_eq!(shared.payload["room"], "room-7");
    assert_eq!(shared.payload["attachments"][0]["asset"], "logo");

    // Spotify says it plays again: the middle button reads Pause.
    helper.event(
        &controls,
        EventEnvelope {
            kind: icebreak_plugin_api::event::EventKind::SpotifyState,
            network: icebreak_plugin_api::event::Network::new("discord"),
            at: 0,
            room: None,
            author: None,
            own: true,
            payload: serde_json::json!({ "playing": true, "track": "Song" }),
        },
    );
    let FromHelper::Call { request, .. } = helper.wait_for(BUDGET, "the panel again", |message| {
        matches!(message, FromHelper::Call { .. })
    }) else {
        unreachable!("waited for a call");
    };
    assert!(
        request.payload.to_string().contains("\"Pause\""),
        "{}",
        request.payload
    );
}

#[test]
pub(super) fn a_hook_that_answers_nonsense_fails_open() {
    let mut helper = Helper::start("bad-answer");
    let bad = plugin("bad-answer");
    helper.activate(&bad, "bad_answer", PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });
    let id = helper.next_id();
    helper.send(
        FrameKind::Request,
        id,
        &ToHelper::Hook {
            blockers: vec![],
            chain: vec![bad.clone()],
            request: a_hook(),
        },
    );
    // The answer that isn't a HookOutcome is a fault against the plugin, and
    // the chain answers as if it had said nothing.
    let fault = helper.wait_for_fault(BUDGET, FaultKind::BadAnswer);
    assert_eq!(fault.kind, FaultKind::BadAnswer);
    match helper.wait_for(BUDGET, "HookDone", |message| {
        matches!(message, FromHelper::HookDone { .. })
    }) {
        FromHelper::HookDone {
            outcome,
            failures,
            by,
        } => {
            assert_eq!(
                outcome,
                HookOutcome::Unchanged,
                "a hook that fails leaves the draft as it was"
            );
            assert!(by.is_none(), "a chain nobody answered into has no answerer");
            assert_eq!(failures.len(), 1, "the failure is reported, not hidden");
            assert_eq!(failures[0].0, bad);
            assert_eq!(failures[0].1.kind, FaultKind::BadAnswer);
        }
        other => panic!("expected HookDone, got {other:?}"),
    }
}

/// A hook whose plugin never returns is cancelled at that plugin's own budget,
/// not at the chain's and not at an activation's: it is what a person typing
/// waits for, so it is the one deadline worth measuring.
///
/// The chain answers as if the plugin had said nothing, which is the fail-open
/// the contract promises, and the helper is still serving afterwards: a helper
/// that a hang took with it would be no better than a delay.
#[test]
pub(super) fn a_hung_hook_is_cancelled_and_the_chain_answers_without_it() {
    let mut helper = Helper::start("hung-hook");
    let hung = plugin("hung-hook");
    helper.activate(&hung, "spin_hook", PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });

    let started = Instant::now();
    let id = helper.next_id();
    helper.send(
        FrameKind::Request,
        id,
        &ToHelper::Hook {
            blockers: vec![],
            chain: vec![hung.clone()],
            request: a_hook(),
        },
    );
    // The instance is thrown away first, because it stopped wherever the cancel
    // found it, and then the chain answers without it.
    let fault = helper.wait_for(BUDGET, "the deadline fault", |message| {
        matches!(message, FromHelper::Fault { .. })
    });
    let FromHelper::Fault { fault, .. } = fault else {
        unreachable!("the predicate matched a fault")
    };
    assert_eq!(fault.kind, FaultKind::Deadline);
    match helper.wait_for(BUDGET, "HookDone", |message| {
        matches!(message, FromHelper::HookDone { .. })
    }) {
        FromHelper::HookDone {
            outcome, failures, ..
        } => {
            assert_eq!(
                outcome,
                HookOutcome::Unchanged,
                "a plugin that ran late has no opinion on the draft"
            );
            assert_eq!(failures.len(), 1, "and the failure is reported");
            assert_eq!(failures[0].0, hung);
            assert_eq!(failures[0].1.kind, FaultKind::Deadline);
        }
        other => panic!("expected HookDone, got {other:?}"),
    }
    let took = started.elapsed();
    assert!(
        took < Duration::from_millis(100),
        "a hung plugin costs its own 25 ms, not the chain's 100 and not an \
         activation's: this took {took:?}"
    );
    // Still serving: the process outlives the plugin that hung in it.
    helper.event(&hung, an_event());
    helper.wait_for(BUDGET, "EventDone", |message| {
        matches!(message, FromHelper::EventDone { .. })
    });
}

/// Limitless Screenshare on test12, Windows: every Go live faulted the plugin
/// with "ib_input: timeout". Its input handler calls `voice.go_live`, which
/// the guest waits for; Icebreak answered late (a person answering the screen
/// question, a busy window), so the wait ran to 3 ms before the input's 250 ms
/// deadline, and a Windows timer wakes a waiting thread on its 15.6 ms tick:
/// the guest was back in its own code after the deadline, the watchdog
/// cancelled it, and the plugin was faulted for the host's lateness.
///
/// The fixture does 10 ms of its own work once the wait gives up, which is the
/// same lateness on any system. The parent answers only after 600 ms. The time
/// the guest spends held by a host call isn't its own, so nothing faults, and
/// the instance takes the next input.
#[test]
pub(super) fn a_late_host_answer_never_faults_the_input_waiting_for_it() {
    // Unstretched: the 250 ms an input gets is what this is about.
    let mut helper = Helper::start_with_slack("late-input", 1);
    let late = plugin("late-input");
    helper.activate(&late, "late_input", PAGES);
    helper.wait_for(BUDGET, "Activated", |message| {
        matches!(message, FromHelper::Activated { .. })
    });
    let input = || icebreak_plugin_api::message::InputEvent::Widget {
        slot: "dialog".into(),
        id: "golive".into(),
        value: String::new(),
        subject: String::new(),
    };
    for _ in 0..2 {
        let id = helper.next_id();
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Input {
                plugin: late.clone(),
                input: input(),
            },
        );
        let (frame, message) = helper.wait_for_frame(BUDGET, "voice.go_live", |message| {
            matches!(message, FromHelper::Call { .. })
        });
        let FromHelper::Call { call, request, .. } = message else {
            unreachable!("waited for a call");
        };
        assert_eq!(request.method, "voice.go_live");
        // Icebreak answers well past the input's deadline. A fault in the
        // meantime fails the wait below.
        let answered = Instant::now() + Duration::from_millis(600);
        helper.quiet_until(answered);
        helper.send(
            FrameKind::Reply,
            frame,
            &ToHelper::Return {
                plugin: late.clone(),
                call,
                answer: HostReturn::Ok(json!(true)),
            },
        );
    }
    // The late answers reach the same instance in a batch, and it still runs.
    helper.event(&late, an_event());
    helper.wait_for(BUDGET, "EventDone", |message| {
        matches!(message, FromHelper::EventDone { .. })
    });
}
