use super::*;
use crate::chat::{Command, Event};
use crate::plugins::state::{Notice, PreSend};
use icebreak_app_plugins::*;
use icebreak_app_plugins::{Action, Effect};
use icebreak_app_state::chat::RoomIndex;
use icebreak_app_state::{Action as AppAction, Compose, Effect as AppEffect};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::HostReturn;
use icebreak_plugin_api::hook::Draft;
use icebreak_plugin_api::manifest::CommandOption;
use icebreak_plugin_api::manifest::{CommandDecl, OptionKind};
use serde_json::Value;
use std::sync::Arc;

/// `files.save` opens one dialog per plugin at a time, titled with the
/// plugin, and its answer names the file and never the folder.
#[test]
fn a_plugin_s_save_opens_one_named_dialog_at_a_time() {
    let mut app = connected();
    let plugin = icebreak_plugin_api::PluginId::parse("dev.local.saver").expect("an id");
    let effects = app.plugins_news(News::Notice(Notice::Call {
        plugin: plugin.clone(),
        call: 7,
        request: icebreak_app_state::plugins::state::AppCall::SaveFile {
            name: "notes.txt".into(),
            bytes: b"hi".to_vec(),
        },
    }));
    let [AppEffect::Plugin(Effect::SaveFile(ask))] = effects.as_slice() else {
        panic!("the window is asked to open the dialog");
    };
    assert_eq!(ask.call, 7);
    assert_eq!(ask.name, "notes.txt");
    assert_eq!(&ask.bytes[..], b"hi");
    assert!(
        !ask.plugin_name.is_empty(),
        "the dialog names whose file it is"
    );
    assert!(
        app.plugins_save_file(plugin.clone(), 8, "again.txt".into(), Vec::new())
            .is_empty(),
        "a second dialog while the first is open is refused"
    );
    app.plugins_action(Action::Saved {
        plugin: plugin.clone(),
        call: 7,
        saved: Ok(Some("notes.txt".into())),
    });
    assert_eq!(
        app.plugins_save_file(plugin, 9, "later.txt".into(), Vec::new())
            .len(),
        1,
        "once it closed, the plugin may ask again"
    );
}

/// An application whose one conversation is open and may take a message.
fn connected() -> Application {
    let mut app = new_application();
    app.apply(Event::Connected {
        user: "@alice:test".into(),
        trusted: true,
        storage: "test",
    });
    app.apply(Event::Sync(true));
    app.apply(Event::Rooms(RoomIndex {
        rooms: vec![preview_room("dm", "DM", true, 2)],
        servers: vec![],
    }));
    app.apply(Event::Timeline {
        room: "dm".into(),
        messages: vec![],
    });
    app
}

/// A call the application carries out, answered with what it did.
#[test]
fn a_plugin_sends_a_message_and_keeps_the_persons_draft() {
    let mut app = connected();
    app.state.drafts.insert("dm".into(), "mine".into());
    let plugin = icebreak_plugin_api::PluginId::parse("dev.local.sender").expect("an id");
    let (effects, answer) = app.plugins_call(
        &plugin,
        icebreak_app_state::plugins::state::AppCall::Send {
            room: "dm".into(),
            body: "from the plugin".into(),
            files: Vec::new(),
            made: Vec::new(),
            agent: false,
        },
    );
    assert_eq!(sent(&effects).as_deref(), Some("from the plugin"));
    assert!(
        matches!(answer, icebreak_plugin_api::call::HostReturn::Ok(_)),
        "the plugin is told it went"
    );
    assert_eq!(
        app.state.drafts.get("dm").map(String::as_str),
        Some("mine"),
        "what the person was writing is still there"
    );
}

/// A call the application carries out, answered with what it did.
#[test]
fn a_plugin_reads_and_writes_the_composer_and_opens_a_page() {
    let mut app = connected();
    app.state.drafts.insert("dm".into(), "hello".into());
    let plugin = icebreak_plugin_api::PluginId::parse("dev.local.sender").expect("an id");

    let (_, answer) = app.plugins_call(
        &plugin,
        icebreak_app_state::plugins::state::AppCall::GetDraft {
            room: "dm".into(),
            detail: false,
        },
    );
    assert_eq!(
        answer,
        icebreak_plugin_api::call::HostReturn::Ok(serde_json::Value::String("hello".into())),
        "the draft as the person left it"
    );

    app.plugins_call(
        &plugin,
        icebreak_app_state::plugins::state::AppCall::Insert {
            room: "dm".into(),
            text: " there".into(),
        },
    );
    assert_eq!(
        app.state.drafts.get("dm").map(String::as_str),
        Some("hello there")
    );

    app.plugins_call(
        &plugin,
        icebreak_app_state::plugins::state::AppCall::SetDraft {
            room: "dm".into(),
            body: "replaced".into(),
        },
    );
    assert_eq!(
        app.state.drafts.get("dm").map(String::as_str),
        Some("replaced")
    );

    let effects = app.plugins_news(News::Notice(Notice::Call {
        plugin: plugin.clone(),
        call: 2,
        request: icebreak_app_state::plugins::state::AppCall::Copy {
            text: "copied".into(),
        },
    }));
    assert!(
        matches!(effects.as_slice(), [AppEffect::CopyText(text)] if text == "copied"),
        "the clipboard is the application's to write"
    );
    let (effects, _) = app.plugins_call(
        &plugin,
        icebreak_app_state::plugins::state::AppCall::Open {
            url: "https://example.com/".into(),
        },
    );
    assert!(
        matches!(effects.as_slice(), [AppEffect::ConfirmOpen { url, .. }] if url.ends_with("example.com/")),
        "the person is asked before a plugin's link opens"
    );
}

/// A file picked for `files.open` is copied into the holding folder up to
/// the cap, refused over it before anything is copied, and typed by its
/// first bytes or its name.
#[test]
fn a_picked_file_is_held_up_to_its_cap_and_typed() {
    let folder = tempfile::tempdir().expect("a folder");
    let picked = folder.path().join("shot.png");
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend(std::iter::repeat_n(7u8, 5000));
    std::fs::write(&picked, &bytes).expect("written");
    let hold = folder
        .path()
        .join("plugins-open")
        .join("dev.local.x")
        .join("1");
    let held = hold_opened(&picked, &hold, 64 << 20).expect("held");
    assert_eq!((held.name.as_str(), held.bytes), ("shot.png", 5008));
    assert_eq!(held.kind, "image/png");
    assert_eq!(std::fs::read(&hold).expect("the copy"), bytes);
    let refused = hold_opened(&picked, &folder.path().join("2"), 4096).unwrap_err();
    assert!(refused.contains("4 KB"), "{refused}");
    assert!(!folder.path().join("2").exists(), "nothing copied");
    assert_eq!(
        icebreak_plugin_api::call::FileOpened::type_of("notes.JSON", b"{}"),
        "application/json"
    );
    assert_eq!(size_text(64 << 20), "64 MB");
    assert_eq!(size_text(1536 * 1024), "1.5 MB");
}

/// A sign-in through a service's own server opens its page through the
/// leaving question and waits in a dialog of its own, which goes when it
/// ends.
#[test]
fn a_server_sign_in_waits_in_its_dialog_until_it_ends() {
    let mut app = connected();
    let plugin = icebreak_plugin_api::PluginId::parse("dev.local.review").expect("an id");
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SignIn {
        plugin: plugin.clone(),
        provider: "reviewdb".into(),
        url: "https://discord.com/oauth2/authorize?client_id=1".into(),
        paste: true,
    })));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, AppEffect::ConfirmOpen { .. })),
        "the page opens on the person's say"
    );
    let ask = app.state.plugin_sign_in.clone().expect("the dialog");
    assert_eq!(
        (ask.plugin.as_str(), ask.provider.as_str()),
        ("dev.local.review", "reviewdb")
    );
    app.apply(Event::Plugin(News::Notice(Notice::SignInEnded {
        plugin: icebreak_plugin_api::PluginId::parse("dev.local.other").expect("an id"),
    })));
    assert!(app.state.plugin_sign_in.is_some(), "another plugin's end");
    app.apply(Event::Plugin(News::Notice(Notice::SignInEnded { plugin })));
    assert!(app.state.plugin_sign_in.is_none());
}

/// What a plugin adds to the title, the switcher's order and a link's
/// offers are kept only while they are about what is on screen.
#[test]
fn the_title_the_switcher_and_a_links_offers_keep_to_what_is_on_screen() {
    let mut app = connected();
    let one = icebreak_plugin_api::PluginId::parse("dev.local.one").expect("an id");
    let two = icebreak_plugin_api::PluginId::parse("dev.local.two").expect("an id");
    let title = |plugin: &icebreak_plugin_api::PluginId, suffix: Option<&str>| {
        Event::Plugin(News::Notice(Notice::WindowTitle {
            plugin: plugin.clone(),
            suffix: suffix.map(str::to_owned),
        }))
    };
    app.apply(title(&one, Some("3 unread")));
    app.apply(title(&two, Some("mine")));
    assert_eq!(
        app.state
            .plugin_title
            .as_ref()
            .map(|shown| shown.suffix.as_str()),
        Some("3 unread"),
        "the first plugin keeps the title"
    );
    app.apply(title(&one, None));
    assert!(app.state.plugin_title.is_none());

    app.state.switcher = Some("ge".into());
    app.apply(Event::Plugin(News::Notice(Notice::SwitcherRanked {
        plugin: one.clone(),
        query: "old".into(),
        order: vec!["a".into()],
    })));
    assert!(app.state.plugin_switcher.is_none(), "about another search");
    app.apply(Event::Plugin(News::Notice(Notice::SwitcherRanked {
        plugin: one.clone(),
        query: "ge".into(),
        order: vec!["a".into()],
    })));
    assert_eq!(
        app.state
            .plugin_switcher
            .as_ref()
            .map(|ranked| ranked.order.clone()),
        Some(vec!["a".to_owned()])
    );

    app.apply(Event::Plugin(News::Notice(Notice::LinkOffer {
        id: 4,
        plugin: one.clone(),
        label: "Open in Spotify".into(),
        uri: "spotify:track:1".into(),
    })));
    assert!(app.state.plugin_link.is_none(), "no dialog is asking");
    app.state.plugin_link = Some(LinkAsk {
        url: "https://open.spotify.com/track/1".into(),
        ids: vec![4],
        offers: Vec::new(),
    });
    for id in [5, 4] {
        app.apply(Event::Plugin(News::Notice(Notice::LinkOffer {
            id,
            plugin: one.clone(),
            label: "Open in Spotify".into(),
            uri: "spotify:track:1".into(),
        })));
    }
    let offers = &app.state.plugin_link.as_ref().expect("asking").offers;
    assert_eq!(offers.len(), 1, "only the question this dialog asked");
    assert_eq!(offers[0].name, "dev.local.one");
    app.dispatch(AppAction::Plugin(Action::LinkClosed));
    assert!(app.state.plugin_link.is_none());
}

#[test]
fn only_the_current_activity_request_can_change_the_display() {
    use icebreak_app_state::plugins::state::AppCall;
    let plugin = PluginId::parse("dev.local.activity").unwrap();
    let mut app = connected();
    let set = |name: &str| AppCall::SetPluginActivity {
        activity: Some(Box::new(icebreak_plugin_api::account::ActivitySet {
            name: name.into(),
            ..Default::default()
        })),
    };
    let success = || HostReturn::Ok(Value::Bool(true));
    assert!(app.plugins_ask(&plugin, 1, set("Offline")).is_empty());
    assert!(app.pending_activity.is_none());
    app.state.discord_user = Some("1".into());
    app.plugins_ask(&plugin, 2, set("Earlier"));
    app.plugins_ask(&plugin, 3, set("Current"));
    app.plugins_answered("dev.local.other", 3, success());
    assert!(app.state.plugin_activity.is_none());
    app.plugins_answered(plugin.as_str(), 3, success());
    app.plugins_answered(plugin.as_str(), 2, success());
    app.plugins_ask(&plugin, 4, set("Rejected"));
    app.plugins_answered(
        plugin.as_str(),
        4,
        HostReturn::Error {
            message: "failed".into(),
        },
    );
    assert_eq!(app.state.plugin_activity.as_ref().unwrap().name, "Current");
    app.plugins_ask(&plugin, 5, AppCall::SetPluginActivity { activity: None });
    assert!(app.state.plugin_activity.is_some());
    app.plugins_answered(plugin.as_str(), 5, success());
    assert!(app.state.plugin_activity.is_none());
    app.plugins_ask(&plugin, 6, set("Pending"));
    assert!(app.plugins_activity_gone(&plugin).is_some());
    app.plugins_answered(plugin.as_str(), 6, success());
    assert!(app.state.plugin_activity.is_none());
    assert!(app.plugins_activity_gone(&plugin).is_none());
}

/// The account's calls that Discord or Spotify answer go to the account's
/// session as one ask each, and are answered later; without an account
/// they are answered now, with why.
#[test]
fn an_account_call_is_asked_of_discord_and_answered_later() {
    use icebreak_app_state::chat::{DiscordCommand, PluginAsk};
    use icebreak_app_state::plugins::state::AppCall;
    let plugin = icebreak_plugin_api::PluginId::parse("dev.local.spotify").expect("an id");
    let mut app = connected();
    let effects = app.plugins_ask(
        &plugin,
        4,
        AppCall::Spotify(icebreak_plugin_api::account::SpotifyAction::Next),
    );
    assert!(
        effects.is_empty(),
        "no Discord account, nothing asked: {}",
        effects.len()
    );
    app.state.discord_user = Some("1".into());
    let effects = app.plugins_news(News::Notice(Notice::Call {
        plugin: plugin.clone(),
        call: 3,
        request: AppCall::Sessions,
    }));
    let [AppEffect::Backend(Command::Discord(DiscordCommand::ForPlugin { command, .. }))] =
        effects.as_slice()
    else {
        panic!("one request attributed to the plugin");
    };
    assert!(matches!(
        command.as_ref(),
        Command::Discord(DiscordCommand::PluginAsk { call: 3, ask, .. })
            if matches!(ask.as_ref(), PluginAsk::Sessions)
    ));
    let activity = icebreak_plugin_api::account::ActivitySet {
        name: "Pomodoro".into(),
        ..Default::default()
    };
    let effects = app.plugins_ask(
        &plugin,
        5,
        AppCall::SetPluginActivity {
            activity: Some(Box::new(activity)),
        },
    );
    let [
        AppEffect::Backend(Command::Discord(DiscordCommand::PluginAsk {
            plugin: asked,
            call: 5,
            ask,
        })),
    ] = effects.as_slice()
    else {
        panic!("one ask of the session");
    };
    assert!(matches!(**ask, PluginAsk::Activity(Some(_))));
    assert_eq!(asked, plugin.as_str());
    assert!(app.state.plugin_activity.is_none());
    app.plugins_answered(plugin.as_str(), 5, HostReturn::Ok(Value::Bool(true)));
    app.plugins_answered(
        plugin.as_str(),
        9,
        HostReturn::Error {
            message: "search failed".into(),
        },
    );
    assert_eq!(
        app.state
            .plugin_activity
            .as_ref()
            .map(|shown| shown.name.as_str()),
        Some("Pomodoro"),
        "the window can say which plugin shows it"
    );
    // A plugin that stops takes its activity with it.
    let gone = app.plugins_activity_gone(&plugin);
    assert!(matches!(
        gone,
        Some(AppEffect::Backend(Command::Discord(
            DiscordCommand::PluginAsk { ask, .. }
        ))) if matches!(*ask, PluginAsk::Activity(None))
    ));
    assert!(app.state.plugin_activity.is_none());
    // Only the custom status: the status goes the person's way and the
    // profile isn't touched.
    let effects = app.plugins_ask(
        &plugin,
        6,
        AppCall::SetProfile(icebreak_plugin_api::account::ProfileSet {
            custom_status: Some(icebreak_plugin_api::account::CustomStatusSet {
                text: "focusing".into(),
                emoji: None,
            }),
            ..Default::default()
        }),
    );
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            AppEffect::Backend(Command::Discord(DiscordCommand::SetCustomStatus(Some(_))))
        )),
        "the status is set"
    );
    assert!(!effects.iter().any(|effect| matches!(
        effect,
        AppEffect::Backend(Command::Discord(DiscordCommand::PluginAsk { .. }))
    )));
}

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

fn sent(effects: &[AppEffect]) -> Option<String> {
    effects.iter().find_map(|effect| match effect {
        AppEffect::Backend(Command::Send { body, .. }) => Some(body.clone()),
        _ => None,
    })
}

/// A draft as a chain answers with it.
fn draft(body: &str) -> Draft {
    Draft {
        room: "dm".into(),
        body: body.into(),
        reply_to: None,
        attachments: Vec::new(),
        reply_ping: None,
        ..Default::default()
    }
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
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendReady {
        id: 1,
        draft: draft("hello there"),
    })));
    assert_eq!(sent(&effects).as_deref(), Some("hello there"));
    app.apply(Event::SendResult {
        room: "dm".into(),
        body: "hello there".into(),
        result: Ok(()),
    });
    assert_eq!(app.state.draft(), "");
    assert!(app.state.sending.is_none());
}

#[test]
fn a_blocked_send_does_not_send_and_says_why() {
    let mut app = connected();
    app.dispatch(AppAction::SetDraft("hello".into()));
    app.plugins_answer("dm", PreSend::Held { id: 2 });
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendBlocked {
        id: 2,
        reason: "That word isn't allowed here.".into(),
    })));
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
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendReady {
        id: 3,
        draft: draft("hello"),
    })));
    assert_eq!(sent(&effects).as_deref(), Some("hello"));
    assert_eq!(app.state.draft(), "what I said next");
}

/// The text of the edit an effect saves, if one does.
fn edited(effects: &[AppEffect]) -> Option<String> {
    effects.iter().find_map(|effect| match effect {
        AppEffect::Backend(Command::Edit { body, .. }) => Some(body.clone()),
        _ => None,
    })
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
        Event::Plugin(News::Notice(Notice::SendReady {
            id: 11,
            draft: draft("cancelled"),
        }))
    };
    assert!(app.apply(late()).is_empty());
    app.dispatch(AppAction::Edit("m1".into()));
    app.plugins_edit_answer(PreSend::Held { id: 12 });
    assert!(app.apply(late()).is_empty());
    app.apply(Event::Plugin(News::Notice(Notice::SendBlocked {
        id: 11,
        reason: "stale".into(),
    })));
    assert!(app.state.sending.is_some());
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendReady {
        id: 12,
        draft: draft("new edit"),
    })));
    assert_eq!(edited(&effects).as_deref(), Some("new edit"));
}

#[test]
fn a_held_send_keeps_its_original_destination_files_and_reply() {
    let mut app = with_message(a_message("m1"));
    app.plugins_answer("dm", PreSend::Held { id: 13 });
    app.dispatch(AppAction::Reply("m1".into()));
    app.state.staged.insert(
        "dm".into(),
        vec![icebreak_app_state::chat::Staged {
            path: "private.txt".into(),
            name: "private.txt".into(),
            size: 12,
            image: false,
            spoiler: false,
        }],
    );
    let ready = || {
        Event::Plugin(News::Notice(Notice::SendReady {
            id: 13,
            draft: Draft {
                room: "elsewhere".into(),
                ..draft("hello")
            },
        }))
    };
    let effects = app.apply(ready());
    assert!(effects.iter().any(|effect| matches!(effect,
        AppEffect::Backend(Command::Send { room, reply: None, files, .. })
            if room == "dm" && files.is_empty()
    )));
    assert!(app.apply(ready()).is_empty());
    app.apply(Event::SendResult {
        room: "dm".into(),
        body: "hello".into(),
        result: Ok(()),
    });
    assert!(app.state.compose.contains_key("dm"));
    assert_eq!(app.state.staged["dm"].len(), 1);
}

#[test]
fn a_held_send_never_resolves_mentions_against_another_room() {
    let mut original = a_message("m1");
    original.sender = "@first:test".into();
    let mut app = with_message(original);
    app.state.drafts.insert("dm".into(), "hi @Bob".into());
    let expected = app.outgoing_body("dm", "hi @Bob", vec![]);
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
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendReady {
        id: 21,
        draft: draft("hi @Bob"),
    })));
    assert!(effects.iter().any(|effect| matches!(effect,
        AppEffect::Backend(Command::Send { room, body, .. }) if room == "dm" && body == &expected
    )));
}

#[test]
fn leaving_the_destination_while_a_send_is_held_restores_the_draft() {
    let mut app = connected();
    app.state.drafts.insert("dm".into(), "original".into());
    app.plugins_answer("dm", PreSend::Held { id: 22 });
    app.state.selected = Some("elsewhere".into());
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendReady {
        id: 22,
        draft: draft("changed"),
    })));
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
        app.apply(Event::Plugin(News::Notice(Notice::SendReady {
            id: 14,
            draft: draft("old version"),
        })))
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
        app.apply(Event::Plugin(News::Notice(Notice::SendReady {
            id: 15,
            draft: draft("filtered"),
        })));
        if success {
            app.dispatch(AppAction::SetDraft("filtered".into()));
        }
        app.apply(Event::SendResult {
            room: "dm".into(),
            body: "filtered".into(),
            result: if success { Ok(()) } else { Err("offline") },
        });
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
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendReady {
        id: 4,
        draft: draft("something else"),
    })));
    assert_eq!(edited(&effects).as_deref(), Some("something else"));
    assert!(app.state.sending.is_some(), "the network has it now");
    assert_eq!(app.state.draft(), "", "the room's own draft is untouched");
    app.apply(Event::EditResult {
        room: "dm".into(),
        item: "m1".into(),
        result: Ok(()),
    });
    assert!(app.state.edit().is_none(), "the saved edit closes");
    assert!(app.state.sending.is_none());
}

#[test]
fn a_blocked_edit_stays_open_and_says_why() {
    let mut app = with_message(a_message("m1"));
    app.dispatch(AppAction::Edit("m1".into()));
    app.plugins_edit_answer(PreSend::Held { id: 5 });
    let effects = app.apply(Event::Plugin(News::Notice(Notice::SendBlocked {
        id: 5,
        reason: "That word isn't allowed here.".into(),
    })));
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
        icebreak_app_state::plugins::grants::Ask::Allowed,
        "the answer is what the gate finds on the plugin's next request"
    );
}

/// A conversation whose timeline holds `message`, with a Discord account
/// linked behind it.
fn with_message(message: icebreak_app_state::chat::ChatMessage) -> Application {
    let mut app = connected();
    app.state.discord_user = Some("1".into());
    app.apply(Event::Timeline {
        room: "dm".into(),
        messages: vec![Arc::new(message)],
    });
    app
}

/// A message of the open conversation, as a timeline sends one.
fn a_message(item: &str) -> icebreak_app_state::chat::ChatMessage {
    icebreak_app_state::chat::ChatMessage {
        id: item.into(),
        item: item.into(),
        author: "Bob".into(),
        body: "something".into(),
        can_reply: true,
        can_edit: true,
        can_react: true,
        ..Default::default()
    }
}

fn plugin() -> icebreak_plugin_api::PluginId {
    icebreak_plugin_api::PluginId::parse("dev.local.actions").expect("an id")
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
        [AppEffect::Backend(Command::Discord(
            icebreak_app_state::chat::DiscordCommand::SetStatus(status)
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
        AppEffect::Backend(Command::Discord(
            icebreak_app_state::chat::DiscordCommand::SetCustomStatus(Some(status)),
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
        [AppEffect::Backend(Command::Discord(
            icebreak_app_state::chat::DiscordCommand::SetCustomStatus(None)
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
        [AppEffect::Backend(Command::Discord(
            icebreak_app_state::chat::DiscordCommand::ShowGame(true)
        ))]
    ));
    let (effects, _) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::SetActivity { enabled: false },
    );
    assert!(!app.state.discord_show_game);
    assert!(matches!(
        effects.as_slice(),
        [AppEffect::Backend(Command::Discord(
            icebreak_app_state::chat::DiscordCommand::ShowGame(false)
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

/// A conversation with something unread, and a Discord DM beside it.
fn unread_and_a_discord_dm() -> Application {
    let mut app = new_application();
    app.state.discord_user = Some("1".into());
    app.apply(Event::Connected {
        user: "@alice:test".into(),
        trusted: true,
        storage: "test",
    });
    app.apply(Event::Sync(true));
    app.apply(Event::Rooms(icebreak_app_state::chat::RoomIndex {
        rooms: vec![
            icebreak_app_state::chat::ChatRoom {
                unread: 3,
                ..preview_room("dm", "DM", true, 2)
            },
            icebreak_app_state::chat::ChatRoom {
                id: "discord:@me:7".into(),
                network: icebreak_app_state::network::Network::Discord,
                person: Some("7".into()),
                ..preview_room("discord:@me:7", "Sam", true, 2)
            },
        ],
        servers: vec![],
    }));
    app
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
        [AppEffect::Backend(Command::MarkRead { room, .. })] if room == "dm"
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
        [AppEffect::Backend(Command::Discord(icebreak_app_state::chat::DiscordCommand::Mute {
            room,
            muting,
        }))] if room == "discord:@me:7"
            && *muting == icebreak_app_state::chat::Muting::Minutes(60)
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
    use icebreak_app_state::chat::{DiscordCommand, PluginAsk};
    use icebreak_app_state::plugins::state::AppCall;
    let mut app = connected();
    app.state.discord_user = Some("1".into());
    let effects = app.plugins_ask(
        &plugin(),
        8,
        AppCall::Invite {
            code: "https://discord.gg/icebreak".into(),
        },
    );
    let [AppEffect::Backend(Command::Discord(DiscordCommand::PluginAsk { call: 8, ask, .. }))] =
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
        [AppEffect::Backend(Command::Discord(DiscordCommand::ResolveInvite { code, .. }))]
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
    app.apply(Event::Rooms(icebreak_app_state::chat::RoomIndex {
        rooms: vec![
            icebreak_app_state::chat::ChatRoom {
                network: icebreak_app_state::network::Network::Discord,
                person: Some("7".into()),
                ..preview_room("discord:@me:7", "Sam", true, 2)
            },
            icebreak_app_state::chat::ChatRoom {
                network: icebreak_app_state::network::Network::Discord,
                person: Some("8".into()),
                ..preview_room("discord:@me:8", "Kai", true, 2)
            },
            icebreak_app_state::chat::ChatRoom {
                network: icebreak_app_state::network::Network::Discord,
                person: Some("9".into()),
                ..preview_room("discord:@me:9", "Wren", true, 2)
            },
        ],
        servers: vec![],
    }));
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

/// `ui.open_beside` shows a room beside the friends list too, where
/// nothing is selected, and it stays as the friends list opens, as the
/// owner's split view does.
#[test]
fn a_room_shows_beside_the_friends_list() {
    use icebreak_app_state::plugins::state::AppCall;
    let mut app = unread_and_a_discord_dm();
    app.apply(Event::Rooms(icebreak_app_state::chat::RoomIndex {
        rooms: vec![
            icebreak_app_state::chat::ChatRoom {
                network: icebreak_app_state::network::Network::Discord,
                person: Some("7".into()),
                ..preview_room("discord:@me:7", "Sam", true, 2)
            },
            icebreak_app_state::chat::ChatRoom {
                network: icebreak_app_state::network::Network::Discord,
                person: Some("8".into()),
                ..preview_room("discord:@me:8", "Kai", true, 2)
            },
        ],
        servers: vec![],
    }));
    app.dispatch(AppAction::SelectRoom("discord:@me:8".into()));
    let (_, answer) = app.plugins_call(
        &plugin(),
        AppCall::OpenBeside {
            room: "discord:@me:7".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)), "{answer:?}");
    app.dispatch(AppAction::Navigate(
        icebreak_app_state::Navigation::DirectMessages,
    ));
    app.dispatch(AppAction::OpenDmScreen(
        icebreak_app_state::DmScreen::Friends,
    ));
    assert_eq!(app.state.selected, None, "the friends list");
    assert!(
        app.state
            .aside
            .as_ref()
            .is_some_and(|aside| aside.split && aside.room == "discord:@me:7"),
        "it stays beside the friends list"
    );
    app.plugins_call(&plugin(), AppCall::CloseBeside);
    let (_, answer) = app.plugins_call(
        &plugin(),
        AppCall::OpenBeside {
            room: "discord:@me:8".into(),
        },
    );
    assert!(
        matches!(answer, HostReturn::Ok(_)),
        "opened beside the friends list: {answer:?}"
    );
}

/// A plugin's notification names its plugin and the room a click opens,
/// refuses a room nobody can see, and the click opens that room.
#[test]
fn a_click_on_a_plugins_notification_opens_its_room() {
    let mut app = unread_and_a_discord_dm();
    let click = |room: &str| {
        icebreak_app_state::plugins::ui::Click::asked(Some(room.into()), Some("r1".into()))
            .map(Box::new)
    };
    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Notify {
            text: "time to go".into(),
            click: click("discord:@me:7"),
            buttons: Vec::new(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)));
    let [AppEffect::Notify(alert)] = effects.as_slice() else {
        panic!("one notification, not {}", effects.len());
    };
    assert_eq!(alert.room, "discord:@me:7");
    assert!(alert.title.ends_with(" plugin"), "{}", alert.title);
    assert_eq!(
        alert.plugin,
        Some(icebreak_app_state::chat::PluginAlert {
            plugin: plugin().to_string(),
            click: true,
            id: "r1".into(),
            room: Some("discord:@me:7".into()),
            buttons: Vec::new(),
            own: false,
        })
    );

    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Notify {
            text: "time to go".into(),
            click: click("nowhere"),
            buttons: Vec::new(),
        },
    );
    assert!(effects.is_empty());
    assert!(matches!(answer, HostReturn::Error { .. }));

    assert_ne!(app.state.selected.as_deref(), Some("discord:@me:7"));
    app.dispatch(AppAction::PluginInput(
        icebreak_app_state::plugins::Input::Clicked {
            plugin: plugin().to_string(),
            notification: true,
            id: "r1".into(),
            room: Some("discord:@me:7".into()),
            message: None,
            toast: None,
        },
    ));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:7"));
}

/// §17.2's navigation group, which writes nothing itself: it leaves the
/// composer in the state a click on Reply or Edit leaves it in.
#[test]
fn a_plugin_starts_a_reply_and_an_edit() {
    let mut app = with_message(a_message("m1"));
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::StartReply {
            room: "dm".into(),
            message: "m1".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)));
    assert!(matches!(
        app.state.compose.get("dm"),
        Some(Compose::Reply { item, .. }) if item == "m1"
    ));

    app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::StartEdit {
            room: "dm".into(),
            message: "m1".into(),
        },
    );
    assert!(matches!(
        app.state.edit(),
        Some(edit) if edit.item == "m1"
    ));

    // A message the open conversation doesn't hold is refused rather than
    // guessed at.
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::StartReply {
            room: "dm".into(),
            message: "not-here".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}

/// §17.2's messages group: the reactions Icebreak holds for a message.
#[test]
fn a_plugin_reads_the_reactions_the_open_timeline_holds() {
    let mut message = a_message("m1");
    message.reactions = vec![icebreak_app_state::chat::Reaction {
        key: "👍".into(),
        count: 2,
        mine: true,
    }];
    let mut app = with_message(message);
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Reactors {
            room: "dm".into(),
            message: "m1".into(),
        },
    );
    assert_eq!(
        answer,
        HostReturn::Ok(serde_json::json!([
            { "emoji": "👍", "key": "👍", "count": 2, "me": true }
        ]))
    );

    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Reactors {
            room: "dm".into(),
            message: "elsewhere".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}

/// §17.2's servers group: Icebreak's own permissions decide, so a plugin
/// gets no further than the person would.
#[test]
fn a_plugin_changes_a_server_only_where_the_person_may() {
    let mut app = connected();
    app.apply(Event::Rooms(icebreak_app_state::chat::RoomIndex {
        rooms: vec![preview_room("dm", "DM", true, 2)],
        servers: vec![icebreak_app_state::chat::ChatServer {
            id: "discord:10".into(),
            name: "Friends".into(),
            discord: true,
            ..Default::default()
        }],
    }));
    for request in [
        icebreak_app_state::plugins::state::AppCall::PauseInvites {
            server: "discord:10".into(),
            invites: true,
            dms: false,
            hours: 1,
        },
        icebreak_app_state::plugins::state::AppCall::AddEmoji {
            server: "discord:10".into(),
            name: "bug".into(),
            image: b"\x89PNG\r\n\x1a\n".to_vec(),
        },
        icebreak_app_state::plugins::state::AppCall::AddSticker {
            server: "discord:10".into(),
            name: "bug".into(),
            tags: "🐛".into(),
            description: String::new(),
            image: b"\x89PNG\r\n\x1a\n".to_vec(),
        },
    ] {
        let (effects, answer) = app.plugins_call(&plugin(), request);
        assert!(effects.is_empty(), "nothing is asked of Discord");
        assert!(
            matches!(answer, HostReturn::Error { .. }),
            "no permission there, so no change"
        );
    }
}

/// One id per kind: a decorator is told who wrote a row by the person id
/// every other surface sends, beside the name the row shows, and the text
/// as Discord holds it.
#[test]
fn a_decorator_is_told_the_author_by_id() {
    let mut message = a_message("d:5");
    message.sender = "discord:2222".into();
    message.author = "Bob".into();
    message.body = "hi :pog:".into();
    message.emoji = vec![icebreak_app_state::chat::CustomEmoji {
        text: ":pog:".into(),
        id: "10".into(),
        animated: false,
        usable: true,
        picture: String::new(),
    }];
    let request = icebreak_app_plugins::events::decorate_request("discord:1:2", &message, None);
    assert_eq!(request.author, "2222", "never the name");
    assert_eq!(request.author_name, "Bob");
    assert_eq!(request.body, "hi :pog:");
    assert_eq!(request.body_raw, "hi <:pog:10>");
    assert_eq!(request.message, "d:5");
}

/// The account is named by its Discord id, as its messages name it, and
/// `account_ready` waits for that id rather than saying `Discord`.
#[test]
fn a_plugin_is_given_the_accounts_own_id() {
    let mut app = new_application();
    app.apply(Event::Connected {
        user: "Discord".into(),
        trusted: true,
        storage: "test",
    });
    assert_eq!(
        icebreak_app_plugins::events::plugin_account(&app.state),
        None
    );
    assert_eq!(
        app.plugin_account_waiting,
        Some(true),
        "account_ready waits for Discord to say whose account it is"
    );
    app.state.discord_user = Some("1111".into());
    assert_eq!(
        icebreak_app_plugins::events::plugin_account(&app.state).as_deref(),
        Some("1111")
    );
    let matrix = unread_and_a_discord_dm();
    assert_eq!(
        icebreak_app_plugins::events::plugin_account(&matrix.state).as_deref(),
        Some("1"),
        "the Discord account's id, when there is one"
    );
}

/// `messages.react` takes an emoji in every shape a plugin is handed one,
/// and adds or takes away only when asked to.
#[test]
fn a_reaction_takes_every_shape_and_adds_only_when_asked() {
    let mut message = a_message("m1");
    message.reactions = vec![icebreak_app_state::chat::Reaction {
        key: "👍".into(),
        count: 2,
        mine: true,
    }];
    message.emoji = vec![icebreak_app_state::chat::CustomEmoji {
        text: ":pog:".into(),
        id: "10".into(),
        animated: true,
        usable: true,
        picture: String::new(),
    }];
    let mut app = with_message(message);
    let react =
        |emoji: &str, add: Option<bool>| icebreak_app_state::plugins::state::AppCall::React {
            room: "dm".into(),
            message: "m1".into(),
            emoji: emoji.into(),
            add,
        };
    let sent = |effects: &[AppEffect]| match effects {
        [AppEffect::Backend(Command::React { key, .. })] => Some(key.clone()),
        _ => None,
    };
    for shape in ["pog:10", "<a:pog:10>", "a:pog:10", ":pog:"] {
        let (effects, answer) = app.plugins_call(&plugin(), react(shape, Some(true)));
        assert!(matches!(answer, HostReturn::Ok(_)), "{shape}");
        assert_eq!(sent(&effects).as_deref(), Some("pog:10"), "{shape}");
    }
    let (effects, answer) = app.plugins_call(&plugin(), react("👍", Some(true)));
    assert!(matches!(answer, HostReturn::Ok(_)));
    assert!(effects.is_empty(), "given already, so adding leaves it");
    let (effects, _) = app.plugins_call(&plugin(), react("👍", Some(false)));
    assert_eq!(sent(&effects).as_deref(), Some("👍"), "taken away");
    let (effects, _) = app.plugins_call(&plugin(), react("👍", None));
    assert_eq!(sent(&effects).as_deref(), Some("👍"), "a toggle as before");
    let (effects, answer) = app.plugins_call(&plugin(), react(":nope:", None));
    assert!(effects.is_empty());
    assert!(
        matches!(answer, HostReturn::Error { .. }),
        "no emoji of that name"
    );
}

/// A server by the bare guild `servers.list` hands out is the one its
/// calls reach, as `discord:<guild>` still is.
#[test]
fn a_server_is_reached_by_its_bare_id() {
    let mut app = connected();
    app.apply(Event::Rooms(icebreak_app_state::chat::RoomIndex {
        rooms: vec![preview_room("dm", "DM", true, 2)],
        servers: vec![icebreak_app_state::chat::ChatServer {
            id: "discord:10".into(),
            name: "Friends".into(),
            discord: true,
            ..Default::default()
        }],
    }));
    for place in ["10", "discord:10"] {
        let (_, answer) = app.plugins_call(
            &plugin(),
            icebreak_app_state::plugins::state::AppCall::MarkRead { room: place.into() },
        );
        assert!(matches!(answer, HostReturn::Ok(_)), "{place} is the server");
    }
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::MarkRead { room: "99".into() },
    );
    assert!(
        matches!(answer, HostReturn::Error { .. }),
        "a guild the account isn't in is refused"
    );
    assert_eq!(app.plugin_place("10"), "discord:10");
    assert_eq!(app.plugin_place("99"), "99", "a guild the account isn't in");
}

/// Audio: what isn't a sound, and words that aren't any, are refused here
/// rather than at the speakers.
#[test]
fn a_sound_that_isnt_one_is_refused_and_so_is_silence_spoken() {
    // The refusal is in the log too, with whose sound it was and why.
    #[derive(Clone, Default)]
    struct Logged(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Logged {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let logged = Logged::default();
    let writer = logged.clone();
    let logger = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _logging = tracing::subscriber::set_default(logger);

    let mut app = connected();
    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::PlaySound {
            sound: b"not a sound".to_vec(),
            volume: None,
        },
    );
    assert!(effects.is_empty());
    assert!(matches!(answer, HostReturn::Error { .. }));
    let log = String::from_utf8(logged.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("WARN"), "{log}");
    assert!(log.contains("a plugin's sound was refused"), "{log}");
    assert!(log.contains(plugin().as_str()), "{log}");

    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Speak {
            text: "   ".into(),
            voice: None,
            rate: None,
            volume: None,
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}
