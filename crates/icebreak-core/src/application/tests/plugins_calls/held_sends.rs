use super::*;

#[test]
fn drafts_are_read_without_the_empty_ones() {
    let mut app = connected();
    app.state
        .drafts
        .insert("dm".into(), "half a thought".into());
    app.state.drafts.insert("other".into(), "  ".into());
    let plugin = icebreak_plugin_api::PluginId::parse("dev.local.drafts").expect("an id");
    let (_, answer) =
        app.plugins_call(&plugin, icebreak_app_state::plugins::state::AppCall::Drafts);
    let HostReturn::Ok(drafts) = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(
        drafts,
        serde_json::json!([{ "room": "dm", "body": "half a thought" }])
    );
}

#[test]
fn a_send_with_no_interceptor_is_unchanged() {
    let mut app = connected();
    app.dispatch(AppAction::SetDraft("hello".into()));
    let effects = app.dispatch(AppAction::Send);
    assert_eq!(sent(&effects).as_deref(), Some("hello"));
    assert_eq!(app.state.sending.as_deref(), Some("dm"));
}

#[test]
fn a_held_send_goes_when_the_chain_answers() {
    let mut app = connected();
    app.dispatch(AppAction::SetDraft("hello".into()));
    assert!(app.plugins_send("dm").is_none(), "nothing intercepts here");
    let held = app.plugins_answer("dm", PreSend::Held { id: 1 });
    assert_eq!(held.map(|effects| effects.len()), Some(0));
    assert_eq!(app.state.draft(), "", "the composer empties at once");
    assert!(
        app.dispatch(AppAction::Send).is_empty(),
        "one send at a time"
    );
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendReady {
            id: 1,
            draft: draft("hello there"),
        },
    ))));
    assert_eq!(sent(&effects).as_deref(), Some("hello there"));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body: "hello there".into(),
        result: Ok(()),
    }));
    assert_eq!(app.state.draft(), "");
    assert!(app.state.sending.is_none());
}

#[test]
fn a_blocked_send_does_not_send_and_says_why() {
    let mut app = connected();
    app.dispatch(AppAction::SetDraft("hello".into()));
    app.plugins_answer("dm", PreSend::Held { id: 2 });
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendBlocked {
            id: 2,
            reason: "That word isn't allowed here.".into(),
        },
    ))));
    assert!(sent(&effects).is_none());
    assert_eq!(
        app.state.notice.as_deref(),
        Some("That word isn't allowed here.")
    );
    assert_eq!(app.state.draft(), "hello", "the text comes back");
    assert!(app.state.sending.is_none(), "the room may send again");
}

#[test]
fn a_send_the_person_typed_over_keeps_their_text() {
    let mut app = connected();
    app.dispatch(AppAction::SetDraft("hello".into()));
    app.plugins_answer("dm", PreSend::Held { id: 3 });
    app.dispatch(AppAction::SetDraft("what I said next".into()));
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendReady {
            id: 3,
            draft: draft("hello"),
        },
    ))));
    assert_eq!(sent(&effects).as_deref(), Some("hello"));
    assert_eq!(app.state.draft(), "what I said next");
}

#[test]
fn an_edit_chain_that_answers_at_once_saves_its_text() {
    let mut app = with_message(a_message("m1"));
    app.dispatch(AppAction::Edit("m1".into()));
    assert_eq!(
        app.state.edit().map(|edit| edit.text.as_str()),
        Some("something")
    );
    let answer = app.plugins_edit_answer(PreSend::Send(draft("something else")));
    assert!(answer.is_none(), "the edit goes on as its answer says");
    assert_eq!(
        app.state.edit().map(|edit| edit.text.as_str()),
        Some("something else"),
        "the chain's text is what the edit holds"
    );
    let effects = app.dispatch(AppAction::SaveEdit);
    assert_eq!(edited(&effects).as_deref(), Some("something else"));
}

#[test]
fn a_cancelled_edit_never_becomes_a_send_or_replaces_a_new_edit() {
    let mut app = with_message(a_message("m1"));
    app.dispatch(AppAction::Edit("m1".into()));
    app.plugins_edit_answer(PreSend::Held { id: 11 });
    app.dispatch(AppAction::CancelEdit);
    assert!(app.state.sending.is_none());
    let late = || {
        Event::Plugin(PluginEvent::News(News::Notice(Notice::SendReady {
            id: 11,
            draft: draft("cancelled"),
        })))
    };
    assert!(app.apply(late()).is_empty());
    app.dispatch(AppAction::Edit("m1".into()));
    app.plugins_edit_answer(PreSend::Held { id: 12 });
    assert!(app.apply(late()).is_empty());
    app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendBlocked {
            id: 11,
            reason: "stale".into(),
        },
    ))));
    assert!(app.state.sending.is_some());
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendReady {
            id: 12,
            draft: draft("new edit"),
        },
    ))));
    assert_eq!(edited(&effects).as_deref(), Some("new edit"));
}

#[test]
fn a_held_send_keeps_its_original_destination_files_and_reply() {
    let mut app = with_message(a_message("m1"));
    app.plugins_answer("dm", PreSend::Held { id: 13 });
    app.dispatch(AppAction::Reply("m1".into()));
    app.state.staged.insert(
        "dm".into(),
        vec![icebreak_model::chat::Staged {
            path: "private.txt".into(),
            name: "private.txt".into(),
            size: 12,
            image: false,
            spoiler: false,
            description: String::new(),
        }],
    );
    let ready = || {
        Event::Plugin(PluginEvent::News(News::Notice(Notice::SendReady {
            id: 13,
            draft: Draft {
                room: "elsewhere".into(),
                ..draft("hello")
            },
        })))
    };
    let effects = app.apply(ready());
    assert!(effects.iter().any(|effect| matches!(effect,
        AppEffect::Backend(Command::Room(RoomCommand::Send { room, reply: None, files, .. }))
            if room == "dm" && files.is_empty()
    )));
    assert!(app.apply(ready()).is_empty());
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body: "hello".into(),
        result: Ok(()),
    }));
    assert!(app.state.compose.contains_key("dm"));
    assert_eq!(app.state.staged["dm"].len(), 1);
}

#[test]
fn a_held_send_never_resolves_mentions_against_another_room() {
    let mut original = a_message("m1");
    original.sender = "@first:test".into();
    let mut app = with_message(original);
    app.state.drafts.insert("dm".into(), "hi @Bob".into());
    let expected = app.outgoing_body("dm", "hi @Bob", vec![], &[]);
    assert!(expected.contains("@first:test"));
    app.state.aside = Some(icebreak_app_state::state::aside::Aside {
        room: "dm".into(),
        ready: true,
        split: true,
        messages: app.state.messages.clone(),
        ..Default::default()
    });
    app.state.selected = Some("elsewhere".into());
    app.plugins_answer("dm", PreSend::Held { id: 21 });
    let mut other = a_message("m2");
    other.sender = "@second:test".into();
    app.state.messages = Arc::new(vec![Arc::new(other)]);
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendReady {
            id: 21,
            draft: draft("hi @Bob"),
        },
    ))));
    assert!(effects.iter().any(|effect| matches!(effect,
        AppEffect::Backend(Command::Room(RoomCommand::Send { room, body, .. })) if room == "dm" && body == &expected
    )));
}

#[test]
fn leaving_the_destination_while_a_send_is_held_restores_the_draft() {
    let mut app = connected();
    app.state.drafts.insert("dm".into(), "original".into());
    app.plugins_answer("dm", PreSend::Held { id: 22 });
    app.state.selected = Some("elsewhere".into());
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendReady {
            id: 22,
            draft: draft("changed"),
        },
    ))));
    assert!(effects.is_empty());
    assert_eq!(app.state.drafts["dm"], "original");
    assert!(app.state.sending.is_none());
}

#[test]
fn typing_again_cancels_the_held_version_of_an_edit() {
    let mut app = with_message(a_message("m1"));
    app.dispatch(AppAction::Edit("m1".into()));
    app.plugins_edit_answer(PreSend::Held { id: 14 });
    app.dispatch(AppAction::SetEditText("new version".into()));
    assert!(
        app.apply(Event::Plugin(PluginEvent::News(News::Notice(
            Notice::SendReady {
                id: 14,
                draft: draft("old version"),
            }
        ))))
        .is_empty()
    );
    assert_eq!(
        edited(&app.dispatch(AppAction::SaveEdit)).as_deref(),
        Some("new version")
    );
}

#[test]
fn a_failed_held_send_recovers_the_original_text_and_success_keeps_a_retyped_draft() {
    let mut app = connected();
    for success in [false, true] {
        app.dispatch(AppAction::SetDraft("original".into()));
        app.plugins_answer("dm", PreSend::Held { id: 15 });
        app.apply(Event::Plugin(PluginEvent::News(News::Notice(
            Notice::SendReady {
                id: 15,
                draft: draft("filtered"),
            },
        ))));
        if success {
            app.dispatch(AppAction::SetDraft("filtered".into()));
        }
        app.apply(Event::Room(RoomEvent::SendResult {
            room: "dm".into(),
            body: "filtered".into(),
            result: if success { Ok(()) } else { Err("offline") },
        }));
        assert_eq!(
            app.state.draft(),
            if success { "filtered" } else { "original" }
        );
    }
}

#[test]
fn a_held_edit_goes_when_the_chain_answers() {
    let mut app = with_message(a_message("m1"));
    app.dispatch(AppAction::Edit("m1".into()));
    let held = app.plugins_edit_answer(PreSend::Held { id: 4 });
    assert_eq!(held.map(|effects| effects.len()), Some(0));
    assert_eq!(
        app.state.edit().map(|edit| edit.text.as_str()),
        Some("something"),
        "the edit stays as it was while the chain runs"
    );
    assert!(
        app.dispatch(AppAction::SaveEdit).is_empty(),
        "one save at a time"
    );
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendReady {
            id: 4,
            draft: draft("something else"),
        },
    ))));
    assert_eq!(edited(&effects).as_deref(), Some("something else"));
    assert!(app.state.sending.is_some(), "the network has it now");
    assert_eq!(app.state.draft(), "", "the room's own draft is untouched");
    app.apply(Event::Room(RoomEvent::EditResult {
        room: "dm".into(),
        item: "m1".into(),
        result: Ok(()),
    }));
    assert!(app.state.edit().is_none(), "the saved edit closes");
    assert!(app.state.sending.is_none());
}

#[test]
fn a_blocked_edit_stays_open_and_says_why() {
    let mut app = with_message(a_message("m1"));
    app.dispatch(AppAction::Edit("m1".into()));
    app.plugins_edit_answer(PreSend::Held { id: 5 });
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SendBlocked {
            id: 5,
            reason: "That word isn't allowed here.".into(),
        },
    ))));
    assert!(effects.is_empty());
    assert_eq!(
        app.state.notice.as_deref(),
        Some("That word isn't allowed here.")
    );
    assert_eq!(
        app.state.edit().map(|edit| edit.text.as_str()),
        Some("something"),
        "the edit is still there to change"
    );
    assert!(app.state.sending.is_none(), "the edit may be saved again");
}

#[test]
fn a_slash_command_parses_into_the_invocation_its_manifest_declares() {
    let commands = [(
        PluginId::parse("com.example.dice").unwrap(),
        CommandDecl {
            name: "roll".into(),
            description: Some("Rolls dice.".into()),
            options: vec![
                CommandOption {
                    name: "sides".into(),
                    kind: OptionKind::Integer,
                    required: true,
                    description: None,
                    choices: Vec::new(),
                },
                CommandOption {
                    name: "note".into(),
                    kind: OptionKind::String,
                    required: false,
                    description: None,
                    choices: Vec::new(),
                },
            ],
        },
    )];
    let (plugin, invocation) =
        parse_command("/roll sides=20 note=\"two words\"", &commands).unwrap();
    assert_eq!(plugin.as_str(), "com.example.dice");
    assert_eq!(invocation.name, "roll");
    assert_eq!(invocation.options["sides"], serde_json::json!(20));
    assert_eq!(invocation.options["note"], serde_json::json!("two words"));
    // Without options the required one is missing, so it isn't one.
    assert!(parse_command("/roll", &commands).is_none());
}

#[test]
fn a_slash_that_names_no_command_stays_text() {
    let commands = [(
        PluginId::parse("com.example.dice").unwrap(),
        CommandDecl {
            name: "roll".into(),
            description: None,
            options: vec![CommandOption {
                name: "sides".into(),
                kind: OptionKind::Integer,
                required: true,
                description: None,
                choices: Vec::new(),
            }],
        },
    )];
    // An unknown name, a value of the wrong type, and no slash at all.
    assert!(parse_command("/nothing", &commands).is_none());
    assert!(parse_command("/roll sides=many", &commands).is_none());
    assert!(parse_command("roll sides=20", &commands).is_none());
    // The composer leaves it alone: nothing claims it.
    let mut app = connected();
    app.dispatch(AppAction::SetDraft("/nothing".into()));
    assert!(app.plugins_typed_command("dm").is_none());
    assert_eq!(app.state.draft(), "/nothing");
}

#[test]
fn a_quoted_option_keeps_its_spaces_and_bare_ones_end_at_a_space() {
    assert_eq!(
        options_of(" a=1 b=\"two words\" c=3 ").unwrap(),
        [("a", "1"), ("b", "two words"), ("c", "3")]
    );
    assert_eq!(options_of("").unwrap(), Vec::new());
    assert!(options_of("bare").is_none());
}

/// iced runs `update` with the background runtime entered, and a session
/// that starts there (a first sign-in) opens the plugin system from
/// inside it: it opens, and closing it again doesn't panic either.
#[test]
fn the_plugin_system_opens_with_a_runtime_entered() {
    let directory = tempfile::tempdir().expect("a data directory");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("a runtime");
    let _entered = runtime.enter();
    let mut app = new_application();
    let (events, _received) = tokio::sync::mpsc::unbounded_channel();
    app.open_plugins(directory.path(), "0.3.0", events);
    assert!(
        app.state.plugins.is_some(),
        "the system opens inside an entered runtime"
    );
    app.state.plugins = None;
}
