use super::*;

/// A person's answer reaches the runtime, closes the question, and is what
/// the gate finds when the plugin asks again.
#[test]
fn answering_the_dialog_records_the_answer_and_closes_the_question() {
    let directory = tempfile::tempdir().expect("a data directory");
    let mut app = new_application();
    let (events, _received) = tokio::sync::mpsc::unbounded_channel();
    app.open_plugins(directory.path(), "0.3.0", events);
    let plugin = PluginId::parse("com.example.weather").expect("a plugin id");
    let host = "api.example.com";
    app.state.plugin_consent = Some(ConsentAsk {
        plugin: plugin.clone(),
        name: "Weather".to_owned(),
        host: host.to_owned(),
    });

    let effects = app.dispatch(AppAction::Plugin(Action::AnswerConsent {
        plugin: plugin.clone(),
        host: host.to_owned(),
        allow: true,
        remember: true,
    }));

    assert!(
        app.state.plugin_consent.is_none(),
        "the question has its answer"
    );
    assert!(
        matches!(
            effects.as_slice(),
            [AppEffect::Plugin(Effect::Consent(None))]
        ),
        "the dialog is taken away"
    );
    let hosts = icebreak_plugin_api::capability::HostPattern::parse(host).expect("a host");
    assert_eq!(
        app.state
            .plugins
            .as_ref()
            .expect("the plugin system is open")
            .grants()
            .ask(&plugin, &hosts),
        icebreak_plugins_store::grants::Ask::Allowed,
        "the answer is what the gate finds on the plugin's next request"
    );
}

/// §17.2's presence group: what a plugin sets is what the person's own
/// switches set.
#[test]
fn a_plugins_presence_goes_where_the_persons_own_switches_go() {
    let mut app = connected();
    app.state.discord_user = Some("1".into());

    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetStatus {
            status: "dnd".into(),
        },
    );
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Account(
            icebreak_protocol::chat::AccountCommand::SetStatus(status)
        ))] if status.as_wire() == "dnd"
    ));
    assert!(matches!(answer, HostReturn::Ok(_)));

    let (effects, _) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetCustomStatus {
            emoji: Some("🐛".into()),
            text: " debugging ".into(),
            clear_after: Some(600),
        },
    );
    let [
        AppEffect::Backend(Command::Account(
            icebreak_protocol::chat::AccountCommand::SetCustomStatus(Some(status)),
        )),
    ] = effects.as_slice()
    else {
        panic!("a custom status is one command");
    };
    assert_eq!(status.text, "debugging");
    assert_eq!(status.emoji.as_deref(), Some("🐛"));
    assert!(status.expires_at_ms.is_some(), "it clears when asked");

    // Nothing written and no emoji clears it, as the person's own field
    // does.
    let (effects, _) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetCustomStatus {
            emoji: None,
            text: "   ".into(),
            clear_after: None,
        },
    );
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Account(
            icebreak_protocol::chat::AccountCommand::SetCustomStatus(None)
        ))]
    ));

    // The game Discord sees this account play is the one activity Icebreak
    // has, so it is the one a plugin shows and clears.
    let (effects, _) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetActivity { enabled: true },
    );
    assert!(app.state.discord_show_game);
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Account(
            icebreak_protocol::chat::AccountCommand::ShowGame(true)
        ))]
    ));
    let (effects, _) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetActivity { enabled: false },
    );
    assert!(!app.state.discord_show_game);
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Account(
            icebreak_protocol::chat::AccountCommand::ShowGame(false)
        ))]
    ));

    // Without an account behind it, nothing is claimed.
    let mut unlinked = connected();
    let (_, answer) = unlinked.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetStatus {
            status: "idle".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}

/// §17.2's reading state group: the same commands the person's own menu
/// sends, and a place nobody can see is refused.
#[test]
fn a_plugin_marks_a_conversation_read_and_mutes_it() {
    let mut app = unread_and_a_discord_dm();
    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::MarkRead { room: "dm".into() },
    );
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Room(RoomCommand::MarkRead { room, .. }))] if room == "dm"
    ));
    assert!(matches!(answer, HostReturn::Ok(_)));

    let (effects, _) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetMute {
            room: "discord:@me:7".into(),
            muting: icebreak_plugin_api::call::Mute::Minutes(60),
        },
    );
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Room(icebreak_protocol::chat::RoomCommand::Mute {
            room,
            muting,
        }))] if room == "discord:@me:7"
            && *muting == icebreak_model::chat::Muting::Minutes(60)
    ));

    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::MarkRead {
            room: "nowhere".into(),
        },
    );
    assert!(effects.is_empty());
    assert!(
        matches!(answer, HostReturn::Error { .. }),
        "a place this account can't see is refused"
    );
}

/// §17.2's navigation group opens a room where a click in the sidebar
/// does, and refuses one nobody can see.
#[test]
fn a_plugin_opens_a_room() {
    let mut app = unread_and_a_discord_dm();
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::OpenRoom {
            room: "discord:@me:7".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:7"));

    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::OpenRoom {
            room: "nowhere".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}

/// `ui.open_profile` and `ui.open_role_settings` refuse a server the
/// account isn't in, and the profile opens for a person it can see.
#[test]
fn a_plugin_opens_a_profile_or_a_roles_settings_only_where_the_account_is() {
    use icebreak_app_state::plugins::state::AppCall;
    let mut app = unread_and_a_discord_dm();
    for call in [
        AppCall::OpenProfile {
            person: "7".into(),
            server: Some("404".into()),
        },
        AppCall::OpenRoleSettings {
            server: "404".into(),
            role: "1".into(),
        },
    ] {
        let (effects, answer) = app.plugins_call(&plugin(), call);
        assert!(effects.is_empty());
        assert!(
            matches!(answer, HostReturn::Error { .. }),
            "a server this account isn't in is refused"
        );
    }
    assert!(app.state.profile.is_none() && app.state.server_settings.is_none());
    let (_, answer) = app.plugins_call(
        &plugin(),
        AppCall::OpenProfile {
            person: "discord:7".into(),
            server: None,
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)));
}

/// `discord.moderate` is checked before Discord sees it: an action it
/// knows, what that action needs, and bare ids; whether the account may is
/// Discord's to say. `servers.arrange` needs servers to arrange.
#[test]
fn a_plugins_moderation_and_arrangement_are_checked() {
    use icebreak_plugin_api::call::Moderate;
    let ask = |action: &str| Moderate {
        server: "discord:10".into(),
        person: "discord:20".into(),
        action: action.into(),
        ..Default::default()
    };
    let kick = icebreak_app_plugins::account::moderation(ask("kick")).expect("a kick");
    assert_eq!((kick.server.as_str(), kick.person.as_str()), ("10", "20"));
    assert!(icebreak_app_plugins::account::moderation(ask("explode")).is_err());
    assert!(
        icebreak_app_plugins::account::moderation(ask("timeout")).is_err(),
        "no minutes"
    );
    let timeout = Moderate {
        minutes: Some(60),
        ..ask("timeout")
    };
    assert!(icebreak_app_plugins::account::moderation(timeout).is_ok());
    let too_long = Moderate {
        minutes: Some(Moderate::MAX_MINUTES + 1),
        ..ask("timeout")
    };
    assert!(icebreak_app_plugins::account::moderation(too_long).is_err());
    assert!(
        icebreak_app_plugins::account::moderation(ask("add_role")).is_err(),
        "no role"
    );
    let moved = Moderate {
        channel: Some("discord:10:30".into()),
        ..ask("move")
    };
    assert_eq!(
        icebreak_app_plugins::account::moderation(moved)
            .expect("a move")
            .channel
            .as_deref(),
        Some("30")
    );
    let app = connected();
    assert!(app.plugin_arrangement(Vec::new()).is_err(), "no servers");
    assert!(app.plugin_rail_entries().is_empty());
}

/// `discord.invite` asks the session for an invite by its code, read from
/// a link too, and refuses words with none; `ui.open_invite` opens it as
/// a click on its link does, once Discord is connected.
#[test]
fn a_plugin_looks_up_an_invite_and_opens_it() {
    use icebreak_app_state::plugins::state::AppCall;
    use icebreak_protocol::chat::{PluginAsk, PluginCommand, ServerCommand};
    let mut app = connected();
    app.state.discord_user = Some("1".into());
    let effects = app.plugins_ask(
        &plugin(),
        8,
        AppCall::Invite {
            code: "https://discord.gg/icebreak".into(),
        },
    );
    let [AppEffect::Backend(Command::Plugin(PluginCommand::Ask { call: 8, ask, .. }))] =
        effects.as_slice()
    else {
        panic!("one ask of the session");
    };
    assert!(matches!(&**ask, PluginAsk::Invite { code } if code == "icebreak"));
    let effects = app.plugins_ask(
        &plugin(),
        9,
        AppCall::Invite {
            code: "no invite here!".into(),
        },
    );
    assert!(effects.is_empty(), "refused at once");

    let (_, answer) = app.plugins_call(
        &plugin(),
        AppCall::OpenInvite {
            code: "icebreak".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }), "offline");
    app.state.discord_online = true;
    let (effects, answer) = app.plugins_call(
        &plugin(),
        AppCall::OpenInvite {
            code: "discord.gg/icebreak".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)), "{answer:?}");
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Server(ServerCommand::ResolveInvite { code, .. }))]
            if code == "icebreak"
    ));
    assert!(app.state.join.as_ref().is_some_and(|join| join.from_link));
}

/// `voice_join` and `voice_leave` are who came into and left each call
/// the sidebar lists; `voice.join` refuses a room with no call to join,
/// and `voice.leave` outside a call says it left nothing.
#[test]
fn a_plugin_hears_who_moves_in_any_call_and_joins_one() {
    use icebreak_app_state::plugins::state::AppCall;
    use std::collections::HashMap;
    let people = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
            .collect()
    };
    let before = HashMap::from([
        ("v1".to_owned(), people(&[("1", "Ann"), ("2", "Bo")])),
        ("v2".to_owned(), people(&[("3", "Cy")])),
    ]);
    let now = HashMap::from([
        ("v1".to_owned(), people(&[("1", "Ann"), ("4", "Di")])),
        ("v3".to_owned(), people(&[("3", "Cy")])),
    ]);
    let mut moves = icebreak_app_plugins::events::voice_moves(&before, &now);
    moves.sort();
    assert_eq!(
        moves,
        vec![
            ("v1".to_owned(), "2".to_owned(), None),
            ("v1".to_owned(), "4".to_owned(), Some("Di".to_owned())),
            ("v2".to_owned(), "3".to_owned(), None),
            ("v3".to_owned(), "3".to_owned(), Some("Cy".to_owned())),
        ]
    );

    let mut app = unread_and_a_discord_dm();
    let (effects, answer) = app.plugins_call(
        &plugin(),
        AppCall::VoiceJoin {
            room: "dm".into(),
            video: false,
        },
    );
    assert!(effects.is_empty());
    assert!(matches!(answer, HostReturn::Error { .. }), "{answer:?}");
    let (_, answer) = app.plugins_call(&plugin(), AppCall::VoiceLeave);
    assert_eq!(answer, HostReturn::Ok(serde_json::Value::Bool(false)));
}

/// `ui.open_beside` shows a Discord DM or channel beside the open room,
/// where a thread opens, and it stays while other rooms show; it goes
/// when it opens in the conversation, swaps with the open one, closes, and
/// refuses the open room itself.
#[test]
fn a_plugin_shows_a_room_beside_the_conversation_and_it_stays() {
    use icebreak_app_state::plugins::state::AppCall;
    let mut app = unread_and_a_discord_dm();
    app.apply(Event::Account(AccountEvent::Rooms(
        icebreak_model::chat::RoomIndex {
            rooms: vec![
                icebreak_model::chat::ChatRoom {
                    network: icebreak_model::network::Network::Discord,
                    person: Some("7".into()),
                    ..preview_room("discord:@me:7", "Sam", true, 2)
                },
                icebreak_model::chat::ChatRoom {
                    network: icebreak_model::network::Network::Discord,
                    person: Some("8".into()),
                    ..preview_room("discord:@me:8", "Kai", true, 2)
                },
                icebreak_model::chat::ChatRoom {
                    network: icebreak_model::network::Network::Discord,
                    person: Some("9".into()),
                    ..preview_room("discord:@me:9", "Wren", true, 2)
                },
            ],
            servers: vec![],
        },
    )));
    let beside = |app: &mut Application, room: &str| {
        app.plugins_call(
            &plugin(),
            AppCall::OpenBeside {
                room: room.to_owned(),
            },
        )
        .1
    };
    assert!(
        matches!(beside(&mut app, "discord:@me:7"), HostReturn::Error { .. }),
        "nothing open to show it beside"
    );
    app.dispatch(AppAction::SelectRoom("discord:@me:8".into()));
    assert!(
        matches!(beside(&mut app, "discord:@me:8"), HostReturn::Error { .. }),
        "the open room itself"
    );
    assert!(matches!(
        beside(&mut app, "discord:@me:7"),
        HostReturn::Ok(_)
    ));
    let shown = |app: &Application| {
        app.state
            .aside
            .as_ref()
            .map(|aside| (aside.room.clone(), aside.split))
    };
    assert_eq!(shown(&app), Some(("discord:@me:7".into(), true)));
    app.dispatch(AppAction::SelectRoom("discord:@me:9".into()));
    assert_eq!(
        shown(&app),
        Some(("discord:@me:7".into(), true)),
        "it stays while another room shows"
    );
    let (_, answer) = app.plugins_call(&plugin(), AppCall::SwapBeside);
    assert!(matches!(answer, HostReturn::Ok(_)), "{answer:?}");
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:7"));
    assert_eq!(shown(&app), Some(("discord:@me:9".into(), true)));
    app.dispatch(AppAction::SelectRoom("discord:@me:9".into()));
    assert_eq!(shown(&app), None, "it opened in the conversation");
    assert!(matches!(
        beside(&mut app, "discord:@me:8"),
        HostReturn::Ok(_)
    ));
    let (_, answer) = app.plugins_call(&plugin(), AppCall::CloseBeside);
    assert_eq!(answer, HostReturn::Ok(serde_json::Value::Bool(true)));
    assert_eq!(shown(&app), None);
}
