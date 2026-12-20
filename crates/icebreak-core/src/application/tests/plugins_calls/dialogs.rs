use super::*;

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
    let effects = app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SignIn {
            plugin: plugin.clone(),
            provider: "reviewdb".into(),
            url: "https://discord.com/oauth2/authorize?client_id=1".into(),
            paste: true,
        },
    ))));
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
    app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SignInEnded {
            plugin: icebreak_plugin_api::PluginId::parse("dev.local.other").expect("an id"),
        },
    ))));
    assert!(app.state.plugin_sign_in.is_some(), "another plugin's end");
    app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SignInEnded { plugin },
    ))));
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
        Event::Plugin(PluginEvent::News(News::Notice(Notice::WindowTitle {
            plugin: plugin.clone(),
            suffix: suffix.map(str::to_owned),
        })))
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
    app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SwitcherRanked {
            plugin: one.clone(),
            query: "old".into(),
            order: vec!["a".into()],
        },
    ))));
    assert!(app.state.plugin_switcher.is_none(), "about another search");
    app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::SwitcherRanked {
            plugin: one.clone(),
            query: "ge".into(),
            order: vec!["a".into()],
        },
    ))));
    assert_eq!(
        app.state
            .plugin_switcher
            .as_ref()
            .map(|ranked| ranked.order.clone()),
        Some(vec!["a".to_owned()])
    );

    app.apply(Event::Plugin(PluginEvent::News(News::Notice(
        Notice::LinkOffer {
            id: 4,
            plugin: one.clone(),
            label: "Open in Spotify".into(),
            uri: "spotify:track:1".into(),
        },
    ))));
    assert!(app.state.plugin_link.is_none(), "no dialog is asking");
    app.state.plugin_link = Some(LinkAsk {
        url: "https://open.spotify.com/track/1".into(),
        ids: vec![4],
        offers: Vec::new(),
    });
    for id in [5, 4] {
        app.apply(Event::Plugin(PluginEvent::News(News::Notice(
            Notice::LinkOffer {
                id,
                plugin: one.clone(),
                label: "Open in Spotify".into(),
                uri: "spotify:track:1".into(),
            },
        ))));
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
    app.state.discord_mut().user = Some("1".into());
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
    use icebreak_app_state::plugins::state::AppCall;
    use icebreak_protocol::chat::{AccountCommand, PluginAsk, PluginCommand};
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
    app.state.discord_mut().user = Some("1".into());
    let effects = app.plugins_news(News::Notice(Notice::Call {
        plugin: plugin.clone(),
        call: 3,
        request: AppCall::Sessions,
    }));
    let [AppEffect::Backend(Command::Plugin(PluginCommand::OnBehalf { command, .. }))] =
        effects.as_slice()
    else {
        panic!("one request attributed to the plugin");
    };
    assert!(matches!(
        command.as_ref(),
        Command::Plugin(PluginCommand::Ask { call: 3, ask, .. })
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
        AppEffect::Backend(Command::Plugin(PluginCommand::Ask {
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
        Some(AppEffect::Backend(Command::Plugin(
            PluginCommand::Ask { ask, .. }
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
            AppEffect::Backend(Command::Account(AccountCommand::SetCustomStatus(Some(_))))
        )),
        "the status is set"
    );
    assert!(!effects.iter().any(|effect| matches!(
        effect,
        AppEffect::Backend(Command::Plugin(PluginCommand::Ask { .. }))
    )));
}
