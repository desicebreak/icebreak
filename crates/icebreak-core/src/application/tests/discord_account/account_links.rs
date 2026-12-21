use super::*;
use icebreak_protocol::{backend::Which, chat::DiscordAccount};

#[test]
fn links_discord_by_qr_code_and_unlinks_it() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_text::discord_link::Progress;
    // Signed in to Matrix, Icebreak links Discord from settings and connects it.
    let mut app = connected();
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::LinkDiscord))
            .as_slice(),
        [Effect::LinkDiscord]
    ));
    assert_eq!(app.state.discord().link, Some(DiscordLink::Starting));
    app.linking(Progress::Code("https://discord.com/ra/one".into()));
    assert_eq!(
        app.state.discord().link,
        Some(DiscordLink::Code("https://discord.com/ra/one".into()))
    );
    // An expired code makes way for a new one.
    assert!(matches!(
        app.linking(Progress::Expired).as_slice(),
        [Effect::LinkDiscord]
    ));
    assert_eq!(app.state.discord().link, Some(DiscordLink::Starting));
    // Without a code first, it's a failure, not a loop.
    assert!(app.linking(Progress::Expired).is_empty());
    assert!(matches!(
        app.state.discord().link,
        Some(DiscordLink::Failed(_))
    ));
    app.dispatch(Action::Settings(SettingsAction::LinkDiscord));
    app.linking(Progress::Scanned("alice".into()));
    assert_eq!(
        app.state.discord().link,
        Some(DiscordLink::Scanned("alice".into()))
    );
    // Discord wants a captcha: the browser opens its page, and the dialog
    // can open it again.
    let page = "http://127.0.0.1:9/captcha/1".to_owned();
    assert!(matches!(
        app.linking(Progress::Captcha(page.clone())).as_slice(),
        [Effect::OpenPage(opened)] if *opened == page
    ));
    assert_eq!(
        app.state.discord().link,
        Some(DiscordLink::Captcha(page.clone()))
    );
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::OpenDiscordCaptcha)).as_slice(),
        [Effect::OpenPage(opened)] if *opened == page
    ));
    assert!(matches!(
        app.linking(Progress::Linked).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Start))]
    ));
    assert_eq!(app.state.discord().link, None);
    assert!(app.state.discord().linked);
    assert!(
        app.dispatch(Action::Settings(SettingsAction::LinkDiscord))
            .is_empty(),
        "already linked"
    );

    // Unlinking forgets everything Discord showed.
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        friends: vec!["2".into()].into(),
        ..Default::default()
    }));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::UnlinkDiscord))
            .as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Unlink))]
    ));
    app.apply(Event::Account(Network::Discord, AccountEvent::Unlinked));
    assert!(!app.state.discord().linked);
    assert_eq!(app.state.discord().user, None);
    assert!(app.state.discord().friend_ids.is_empty());
    // Linked by QR code, its session ended: nothing to say.
    assert!(!app.state.discord().session_kept);

    // Stopping linking ignores what the stopped linking says next.
    app.dispatch(Action::Settings(SettingsAction::LinkDiscord));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::CancelDiscordLink))
            .as_slice(),
        [Effect::StopDiscordLink]
    ));
    assert!(app.linking(Progress::Linked).is_empty());
    assert!(!app.state.discord().linked);

    // Without a session, as in a build without Matrix, linking signs in.
    let mut app = new_application();
    app.dispatch(Action::Settings(SettingsAction::LinkDiscord));
    assert!(matches!(
        app.linking(Progress::Linked).as_slice(),
        [Effect::Start(Which::Saved)]
    ));
    assert!(app.state.busy);
}

#[test]
fn switches_between_linked_discord_accounts() {
    let mut app = connected();
    app.state.discord_mut().linked = true;
    linked_accounts(&mut app, &["1", "2"], "1");
    assert_eq!(app.state.discord().active, "1");

    assert!(
        app.dispatch(Action::Settings(SettingsAction::SwitchDiscordAccount(
            "1".into()
        )))
        .is_empty(),
        "already active"
    );
    assert!(
        app.dispatch(Action::Settings(SettingsAction::SwitchDiscordAccount(
            "9".into()
        )))
        .is_empty(),
        "not linked"
    );
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::SwitchDiscordAccount("2".into()))).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SwitchAccount(id)))] if id == "2"
    ));

    // What the account before showed goes, and linking stays on.
    app.state.discord_mut().name = Some("User 1".into());
    app.state.add_friend = Some(AddFriend::default());
    // Its open DM, with a draft, and the way back to where it was before.
    let dm = format!("{}dm:40", icebreak_discord_text::discord::PREFIX);
    app.state.selected = Some(dm.clone());
    app.state
        .drafts
        .insert(dm.clone(), "from the account before".into());
    app.state
        .drafts
        .insert("!matrix:example.org".into(), "kept".into());
    app.state
        .nav_back
        .push(HistoryPlace::Dm(DmScreen::Requests));
    app.apply(Event::Account(Network::Discord, AccountEvent::Switched));
    linked_accounts(&mut app, &["1", "2"], "2");
    assert_eq!(app.state.discord().name, None);
    assert!(app.state.add_friend.is_none());
    assert!(app.state.discord().linked);
    assert_eq!(app.state.discord().active, "2");
    // Home, as Discord's client goes, with nothing to send as the new account.
    assert_eq!(app.state.selected, None);
    assert_eq!(app.state.navigation, Navigation::DirectMessages);
    assert_eq!(app.state.dm_screen, Some(DmScreen::Friends));
    assert!(!app.state.can_go_back());
    assert_eq!(app.state.draft_in(&dm), "");
    assert_eq!(app.state.draft_in("!matrix:example.org"), "kept");
    app.state
        .drafts
        .insert(dm.clone(), "account two's draft".into());
    app.apply(Event::Account(Network::Discord, AccountEvent::Switched));
    linked_accounts(&mut app, &["1", "2"], "1");
    assert_eq!(app.state.draft_in(&dm), "from the account before");
    // Each account has its own.
    app.apply(Event::Account(Network::Discord, AccountEvent::Switched));
    linked_accounts(&mut app, &["1", "2"], "2");
    assert_eq!(app.state.draft_in(&dm), "account two's draft");
    // An account logged out of takes its drafts with it, and unlinking
    // takes the active one's.
    linked_accounts(&mut app, &["2"], "2");
    assert!(app.discord_composers.is_empty());
    app.apply(Event::Account(Network::Discord, AccountEvent::Unlinked));
    assert_eq!(app.state.draft_in(&dm), "");
    assert_eq!(app.state.draft_in("!matrix:example.org"), "kept");
}

#[test]
fn reconnects_the_linked_discord_account_without_a_matrix_session() {
    let mut app = new_application();
    app.state.discord_mut().linked = true;
    assert!(matches!(
        app.dispatch(Action::RetrySync).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Reconnect))]
    ));
    app.state.discord_mut().online = true;
    assert!(app.dispatch(Action::RetrySync).is_empty());
}

#[test]
fn reconnect_retries_discord_and_restarts_the_matrix_sync() {
    let mut app = new_application();
    app.state.discord_mut().linked = true;
    app.state.primary_mut().signed_in = Some("@me:example.org".into());
    assert!(matches!(
        app.dispatch(Action::RetrySync).as_slice(),
        [
            Effect::Backend(Command::Account(AccountCommand::Reconnect)),
            Effect::Backend(Command::Account(AccountCommand::RetrySync)),
        ]
    ));
    app.state.discord_mut().online = true;
    assert!(matches!(
        app.dispatch(Action::RetrySync).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::RetrySync))]
    ));
}

#[test]
fn a_login_linked_before_accounts_were_several_gets_its_name_from_the_connection() {
    use icebreak_discord_api::service::{Account, Snapshot, Status};
    let mut app = connected();
    app.state.discord_mut().linked = true;
    // As stored for a migrated login: the id, and nothing of the account.
    let stored = || {
        Event::Account(
            Network::Discord,
            AccountEvent::Accounts {
                accounts: vec![DiscordAccount {
                    id: "1400000000000000001".into(),
                    ..Default::default()
                }],
                active: "1400000000000000001".into(),
            },
        )
    };
    app.apply(stored());
    // Never blank: the id stands in for the name.
    assert_eq!(app.state.discord().saved[0].label(), "1400000000000000001");

    let account = |name: &str| Account {
        username: "derfayberr".into(),
        name: name.into(),
        avatar: "https://cdn.test/avatars/1/a.png".into(),
        decoration: None,
        nameplate: None,
        premium_type: 0,
        mfa_enabled: false,
        has_email: true,
        nsfw_allowed: false,
        nsfw_commands_in_dms: false,
    };
    let snapshot = |name: &str| {
        discord_event(Snapshot {
            status: Status::Online,
            user_id: Some("1400000000000000001".into()),
            account: Some(account(name)),
            ..Default::default()
        })
    };
    app.apply(snapshot("Fayber"));
    let row = &app.state.discord().saved[0];
    assert_eq!(row.label(), "derfayberr");
    assert_eq!(row.name, "Fayber");
    assert_eq!(
        row.avatar.as_deref(),
        Some("https://cdn.test/avatars/1/a.png")
    );

    // The stored list read again, before the profile was stored, keeps it.
    app.apply(stored());
    assert_eq!(app.state.discord().saved[0].name, "Fayber");
    // A change of name shows.
    app.apply(snapshot("Fabian"));
    assert_eq!(app.state.discord().saved[0].name, "Fabian");
}

#[test]
fn an_account_row_is_never_blank() {
    let row = |id: &str, username: &str, name: &str| DiscordAccount {
        id: id.into(),
        username: username.into(),
        name: name.into(),
        avatar: None,
    };
    assert_eq!(row("1", "bea", "Bea").label(), "bea");
    assert_eq!(row("1", "", "Bea").label(), "Bea");
    assert_eq!(row("14", "", "").label(), "14");
    assert_eq!(row("login-00ff", "", "").label(), "Account");
    assert_eq!(row("", "", "").label(), "Account");
}

#[test]
fn manages_linked_discord_accounts() {
    use icebreak_discord_text::discord_link::Progress;
    let mut app = connected();
    app.state.discord_mut().linked = true;
    assert!(
        app.dispatch(Action::Settings(SettingsAction::LinkDiscord))
            .is_empty(),
        "linked accounts are added from Manage Accounts"
    );
    app.dispatch(Action::Settings(SettingsAction::OpenManageAccounts));
    assert!(app.state.manage_accounts.is_none(), "none linked to manage");
    linked_accounts(&mut app, &["1", "2"], "1");
    app.dispatch(Action::Settings(SettingsAction::OpenManageAccounts));
    assert!(app.state.manage_accounts.is_some());
    assert!(app.state.dialog_open());

    // The "more" menu opens for one account, closes when opened again, and
    // closes with an empty id.
    app.dispatch(Action::Settings(SettingsAction::OpenAccountMenu(
        "2".into(),
    )));
    assert_eq!(
        app.state
            .manage_accounts
            .as_ref()
            .and_then(|d| d.menu.as_deref()),
        Some("2")
    );
    app.dispatch(Action::Settings(SettingsAction::OpenAccountMenu(
        "2".into(),
    )));
    assert!(app.state.manage_accounts.as_ref().unwrap().menu.is_none());

    // Logging the other account out asks only the backend.
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::LogOutDiscordAccount("2".into()))).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::RemoveAccount(id)))] if id == "2"
    ));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::LogOutDiscordAccount(
            "9".into()
        )))
        .is_empty(),
        "not linked"
    );

    // Adding an account links beside those linked, and the new one connects.
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::LinkDiscord))
            .as_slice(),
        [Effect::LinkDiscord]
    ));
    assert_eq!(app.state.discord().link, Some(DiscordLink::Starting));
    assert!(matches!(
        app.linking(Progress::Linked).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Start))]
    ));

    // Closing it stops linking under way.
    app.dispatch(Action::Settings(SettingsAction::LinkDiscord));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::CloseManageAccounts))
            .as_slice(),
        [Effect::StopDiscordLink]
    ));
    assert!(app.state.manage_accounts.is_none());

    // The active account logs out of settings without the others.
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::UnlinkDiscord)).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::RemoveAccount(id)))] if id == "1"
    ));

    // The last one leaving closes the dialog.
    linked_accounts(&mut app, &[], "");
    assert!(app.state.manage_accounts.is_none());
}

#[test]
fn links_discord_by_token() {
    use icebreak_discord_text::discord_link::Progress;
    let mut app = new_application();
    assert!(
        app.dispatch(Action::Settings(SettingsAction::LinkDiscordToken(
            "  ".into()
        )))
        .is_empty(),
        "nothing pasted"
    );
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::LinkDiscordToken("abc.def".into()))).as_slice(),
        [Effect::LinkDiscordToken(token)] if token == "abc.def"
    ));
    assert_eq!(app.state.discord().link, Some(DiscordLink::Checking));
    app.linking(Progress::Failed("Discord didn't accept that token.".into()));
    assert!(matches!(
        app.state.discord().link,
        Some(DiscordLink::Failed(_))
    ));
    // A file is offered only where linking said there's no keyring.
    assert!(
        app.dispatch(Action::Settings(SettingsAction::KeepDiscordLoginInFile(
            None
        )))
        .is_empty()
    );
    // Without a keyring to keep the login, the guide opens from beside the
    // offer, and taking it keeps the logins in a file, then links again:
    // with the token pasted, or by code without one.
    app.dispatch(Action::Settings(SettingsAction::LinkDiscordToken(
        "abc.def".into(),
    )));
    app.linking(Progress::NoKeyring);
    assert_eq!(app.state.discord().link, Some(DiscordLink::NoKeyring));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::OpenKeyringGuide)).as_slice(),
        [Effect::OpenPage(page)] if page == icebreak_app_state::KEYRING_GUIDE
    ));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::KeepDiscordLoginInFile(Some("abc.def".into())))).as_slice(),
        [Effect::KeepDiscordLoginInFile, Effect::LinkDiscordToken(token)] if token == "abc.def"
    ));
    assert_eq!(app.state.discord().link, Some(DiscordLink::Checking));
    app.linking(Progress::NoKeyring);
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::KeepDiscordLoginInFile(
            None
        )))
        .as_slice(),
        [Effect::KeepDiscordLoginInFile, Effect::LinkDiscord]
    ));
    assert_eq!(app.state.discord().link, Some(DiscordLink::Starting));
    app.linking(Progress::Failed("Discord didn't accept that token.".into()));
    // Pasted again, it signs in as linking by QR code does.
    app.dispatch(Action::Settings(SettingsAction::LinkDiscordToken(
        "abc.def".into(),
    )));
    assert!(matches!(
        app.linking(Progress::Linked).as_slice(),
        [Effect::Start(Which::Saved)]
    ));
    assert!(app.state.discord().linked);
}
