use super::*;
#[cfg(feature = "discord")]
use icebreak_protocol::chat::Notification;

#[test]
#[cfg(feature = "discord")]
fn the_add_friend_page_goes_when_the_friends_screen_does() {
    use icebreak_discord_api::service::{Snapshot, Status};
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        ..Default::default()
    }));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    app.dispatch(Action::Settings(SettingsAction::OpenAddFriend));
    assert!(app.state.add_friend.is_some());
    // The friends screen again leaves it, friend requests are another screen.
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    assert!(app.state.add_friend.is_some());
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Requests,
    )));
    assert!(app.state.add_friend.is_none());
}

#[test]
#[cfg(feature = "discord")]
fn adds_friends_by_username_and_sets_the_custom_status() {
    use icebreak_discord_api::service::{Snapshot, Status};
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        ..Default::default()
    }));

    app.dispatch(Action::Settings(SettingsAction::OpenAddFriend));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::AddFriend(" @Erin ".into()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::AddFriend { username }))] if username == "erin"
    ));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::AddFriend("erin".into())))
            .is_empty(),
        "one request at a time"
    );
    app.apply(Event::People(PeopleEvent::FriendAdded(Err(
        "Discord has nobody by that username.".into(),
    ))));
    let dialog = app.state.add_friend.as_ref().expect("still open");
    assert!(!dialog.sending);
    assert!(matches!(&dialog.outcome, Some(Err(_))));

    app.dispatch(Action::Settings(SettingsAction::OpenStatusEditor));
    assert_eq!(
        app.dispatch(Action::Settings(SettingsAction::SetCustomStatus {
            emoji: Some(":pog:".into()),
            text: "Hi".into(),
            clear_after: ClearAfter::Never,
        }))
        .len(),
        0
    );
    assert_eq!(
        app.state
            .status_editor
            .as_ref()
            .and_then(|editor| editor.error.as_deref()),
        Some("A custom emoji in a status needs Discord Nitro.")
    );
    let effects = app.dispatch(Action::Settings(SettingsAction::SetCustomStatus {
        emoji: Some("🔧".into()),
        text: " Fixing the bridge ".into(),
        clear_after: ClearAfter::Minutes(30),
    }));
    let [Effect::Backend(Command::Account(AccountCommand::SetCustomStatus(Some(status))))] =
        effects.as_slice()
    else {
        panic!("the status goes to Discord");
    };
    assert_eq!(status.text, "Fixing the bridge");
    assert_eq!(status.emoji.as_deref(), Some("🔧"));
    let left = status.expires_at_ms.unwrap() as i64 - chrono::Local::now().timestamp_millis();
    assert!((29 * 60_000..=30 * 60_000).contains(&left));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::CustomStatusSet(Ok(())),
    ));
    assert!(app.state.status_editor.is_none());

    // Nothing to say clears it.
    app.dispatch(Action::Settings(SettingsAction::OpenStatusEditor));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::SetCustomStatus {
            emoji: None,
            text: " ".into(),
            clear_after: ClearAfter::Today,
        }))
        .as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::SetCustomStatus(None)
        ))]
    ));
}

#[test]
#[cfg(feature = "discord")]
fn discord_dialogs_stop_waiting_when_the_backend_cant_answer() {
    use icebreak_discord_api::service::{Snapshot, Status};
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        ..Default::default()
    }));
    app.dispatch(Action::Settings(SettingsAction::OpenAddFriend));
    let effects = app.dispatch(Action::Settings(SettingsAction::AddFriend("erin".into())));
    let [Effect::Backend(command)] = effects.as_slice() else {
        panic!("the request goes to Discord");
    };
    app.backend_failed(command);
    let dialog = app.state.add_friend.as_ref().expect("still open");
    assert!(!dialog.sending);
    assert!(matches!(&dialog.outcome, Some(Err(_))));

    // The backend stopping ends the status editor's and a profile's waits.
    app.dispatch(Action::Settings(SettingsAction::OpenStatusEditor));
    app.dispatch(Action::Settings(SettingsAction::SetCustomStatus {
        emoji: None,
        text: "Hi".into(),
        clear_after: ClearAfter::Never,
    }));
    assert!(
        app.state
            .status_editor
            .as_ref()
            .is_some_and(|editor| editor.saving)
    );
    app.state.profile = Some(Arc::new(ProfileView {
        profile: Profile {
            id: "2".into(),
            ..Default::default()
        },
        large: false,
        loading: true,
        kept: false,
        note: None,
        ..Default::default()
    }));
    app.stopped();
    let editor = app.state.status_editor.as_ref().expect("still open");
    assert!(!editor.saving && editor.error.is_some());
    let profile = app.state.profile.as_ref().expect("still open");
    assert!(!profile.loading && profile.note.is_some());
}

#[test]
fn clears_a_status_today_at_midnight() {
    use chrono::{Datelike, Local, TimeZone, Timelike};
    let evening = Local.with_ymd_and_hms(2026, 10, 7, 21, 30, 0).unwrap();
    let at = ClearAfter::Today.at(evening).unwrap();
    let midnight = Local.timestamp_millis_opt(at as i64).unwrap();
    assert_eq!(
        (midnight.day(), midnight.hour(), midnight.minute()),
        (8, 0, 0)
    );
    assert_eq!(ClearAfter::Never.at(evening), None);
}

#[test]
#[cfg(feature = "discord")]
fn shares_the_game_as_the_account_settings_say() {
    use icebreak_discord_api::{
        own_activity::Playing,
        service::{Snapshot, Status},
    };
    let mut app = new_application();
    let snapshot = |show_game: bool, playing: Option<&str>| Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        show_game,
        playing: playing.map(|name| {
            Arc::new(Playing {
                name: name.into(),
                started_ms: Some(5),
            })
        }),
        ..Default::default()
    };
    app.apply(discord_event(snapshot(true, Some("Game"))));
    assert!(app.state.discord().show_game);
    assert_eq!(
        app.state.discord().playing,
        Some(icebreak_model::chat::Playing {
            name: "Game".into(),
            started_ms: Some(5)
        })
    );
    assert!(
        app.dispatch(Action::ShowGame(true)).is_empty(),
        "it's shared already"
    );
    assert!(matches!(
        app.dispatch(Action::ShowGame(false)).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::ShowGame(
            false
        )))]
    ));
    assert!(!app.state.discord().show_game, "the switch moves at once");
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ShowGameSet(Err("Discord said no.".into())),
    ));
    assert!(
        app.state.discord().show_game,
        "and back when Discord refuses"
    );
    assert!(app.state.notice.is_some());
    app.apply(discord_event(snapshot(false, None)));
    assert!(!app.state.discord().show_game);
    assert_eq!(app.state.discord().playing, None);
}

#[test]
#[cfg(feature = "discord")]
fn sets_the_status_and_holds_notifications_while_busy() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_model::chat::AccountPresence;
    let mut app = new_application();
    let snapshot = |presence: &str| Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        presence: presence.into(),
        ..Default::default()
    };
    app.apply(discord_event(snapshot("online")));
    assert!(
        app.dispatch(Action::SetStatus(AccountPresence::Online))
            .is_empty(),
        "it's already online"
    );
    assert!(matches!(
        app.dispatch(Action::SetStatus(AccountPresence::DoNotDisturb))
            .as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::SetStatus(AccountPresence::DoNotDisturb)
        ))]
    ));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::StatusSet(Ok(())),
    ));
    app.apply(discord_event(snapshot("dnd")));
    assert_eq!(
        app.state.discord().presence,
        Some(AccountPresence::DoNotDisturb)
    );
    let notify = |app: &mut Application| {
        app.apply(Event::Notify(Notification {
            room: "dm".into(),
            author: "Sam".into(),
            body: "Around?".into(),
            avatar: None,
            mention: false,
            ..Default::default()
        }))
    };
    assert!(
        notify(&mut app).is_empty(),
        "Do Not Disturb holds them back"
    );
    app.apply(discord_event(snapshot("idle")));
    assert_eq!(notify(&mut app).len(), 1);
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::StatusSet(Err("Discord said no.".into())),
    ));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Couldn't change your status: Discord said no.")
    );
}

#[test]
fn going_idle_while_signed_out_tells_nobody() {
    let inactive = || Action::Inactive {
        since: Some(1),
        show_idle: true,
    };
    let mut app = new_application();
    assert!(app.dispatch(inactive()).is_empty());
    let mut app = connected();
    assert!(matches!(
        app.dispatch(inactive()).as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::Inactive { .. }
        ))]
    ));
}

#[test]
#[cfg(feature = "discord")]
fn says_a_pasted_tokens_session_stays_signed_in_until_linking_again() {
    let mut app = connected();
    app.state.discord_mut().linked = true;
    app.dispatch(Action::RemoveAccount(Network::Discord, None));
    app.apply(Event::Account(Network::Discord, AccountEvent::Unlinked));
    app.apply(Event::Account(Network::Discord, AccountEvent::SessionKept));
    assert!(app.state.discord().session_kept);
    app.dispatch(Action::SignInAnswer(
        icebreak_protocol::backend::SignInAnswers {
            network: Network::Discord,
            answers: vec![("token", "abc.def.ghi".into())],
        },
    ));
    assert!(!app.state.discord().session_kept);

    // Signing out of a build without Matrix: the screen it resets to says so.
    let mut app = connected();
    app.apply(Event::Account(Network::Matrix, AccountEvent::LoggedOut));
    app.apply(Event::Account(Network::Discord, AccountEvent::SessionKept));
    assert!(app.state.discord().session_kept);
    app.dispatch(Action::SignInAnswer(
        icebreak_protocol::backend::SignInAnswers {
            network: Network::Discord,
            answers: vec![(
                icebreak_protocol::backend::QR.0,
                icebreak_protocol::backend::QR.1.into(),
            )],
        },
    ));
    assert!(!app.state.discord().session_kept);
}

#[test]
#[cfg(feature = "discord")]
fn api_captcha_opens_browser_and_clears_notice_when_done() {
    let mut app = connected();
    let page = "http://127.0.0.1:9/captcha/42".to_owned();
    assert!(matches!(
        app.apply(Event::Account(Network::Discord, AccountEvent::Captcha(Some(page.clone())))).as_slice(),
        [Effect::OpenPage(opened)] if *opened == page
    ));
    assert!(app.state.notice.is_some());
    assert!(
        app.apply(Event::Account(
            Network::Discord,
            AccountEvent::Captcha(None)
        ))
        .is_empty()
    );
    assert_eq!(app.state.notice, None);

    // Don't clear an unrelated notice that replaced the captcha banner.
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::Captcha(Some(page)),
    ));
    app.state.notice = Some("Something else".into());
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::Captcha(None),
    ));
    assert_eq!(app.state.notice.as_deref(), Some("Something else"));
}

#[test]
#[cfg(feature = "discord")]
fn a_stopped_connection_says_why_until_it_reconnects() {
    use icebreak_discord_api::service::{Snapshot, Status};
    let mut app = connected();
    let refused = "Discord refused the saved login. Link your Discord account again.";
    app.apply(discord_event(Snapshot {
        status: Status::Stopped {
            reason: refused.into(),
            relink: true,
        },
        ..Default::default()
    }));
    assert!(!app.state.discord().online);
    assert_eq!(
        app.state.discord().stopped,
        Some(icebreak_app_state::DiscordStopped {
            reason: refused.into(),
            relink: true,
        })
    );
    // Reconnecting, or another account connecting, isn't stopped.
    app.apply(discord_event(Snapshot {
        status: Status::Offline("Can't reach Discord. Reconnecting...".into()),
        ..Default::default()
    }));
    assert_eq!(app.state.discord().stopped, None);
}
