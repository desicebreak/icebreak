use super::*;
use icebreak_protocol::{
    backend::{IN_FILE, QR, SignInAnswers, SignInProgress, Which},
    chat::DiscordAccount,
};

/// Discord's sign-in answered with these.
fn discord(answers: &[(&'static str, &str)]) -> SignInAnswers {
    SignInAnswers {
        network: Network::Discord,
        answers: answers
            .iter()
            .map(|(key, answer)| (*key, (*answer).to_owned()))
            .collect(),
    }
}

/// Discord's session says how its sign-in goes.
fn progress(app: &mut Application, progress: SignInProgress) -> Vec<Effect> {
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::SignIn(progress),
    ))
}

#[test]
fn adds_a_discord_account_by_qr_code_and_unlinks_it() {
    use icebreak_discord_api::service::{Snapshot, Status};
    // Signed in to Matrix, Icebreak adds Discord from settings: its session
    // links and connects it.
    let mut app = connected();
    assert!(
        app.dispatch(Action::AddAccount(Network::Discord))
            .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::SignInAnswer(discord(&[QR]))).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SignIn(answers)))]
            if answers.has(QR) && answers.network == Network::Discord
    ));
    assert_eq!(app.state.discord().sign_in, Some(SignInPhase::Starting));
    progress(
        &mut app,
        SignInProgress::Code("https://discord.com/ra/one".into()),
    );
    assert_eq!(
        app.state.discord().sign_in,
        Some(SignInPhase::Code("https://discord.com/ra/one".into()))
    );
    progress(&mut app, SignInProgress::Scanned("alice".into()));
    assert_eq!(
        app.state.discord().sign_in,
        Some(SignInPhase::Scanned("alice".into()))
    );
    // Discord wants a captcha: the browser opens its page.
    let page = "http://127.0.0.1:9/captcha/1".to_owned();
    assert!(matches!(
        progress(&mut app, SignInProgress::Captcha(page.clone())).as_slice(),
        [Effect::OpenPage(opened)] if *opened == page
    ));
    assert_eq!(
        app.state.discord().sign_in,
        Some(SignInPhase::Captcha(page))
    );
    // Linked, the session connects it; nothing more is asked of it.
    assert!(progress(&mut app, SignInProgress::Done).is_empty());
    assert_eq!(app.state.discord().sign_in, None);
    assert!(app.state.discord().linked);
    assert!(
        app.dispatch(Action::SignInAnswer(discord(&[QR])))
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
        app.dispatch(Action::RemoveAccount(Network::Discord, None))
            .as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Unlink))]
    ));
    app.apply(Event::Account(Network::Discord, AccountEvent::Unlinked));
    assert!(!app.state.discord().linked);
    assert_eq!(app.state.discord().user, None);
    assert!(app.state.discord().friend_ids.is_empty());
    // Linked by QR code, its session ended: nothing to say.
    assert!(!app.state.discord().session_kept);

    // Stopping the sign-in stops the session's, and ignores what it says
    // next.
    app.dispatch(Action::SignInAnswer(discord(&[QR])));
    assert!(matches!(
        app.dispatch(Action::CancelSignIn).as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::CancelSignIn(Network::Discord)
        ))]
    ));
    assert!(progress(&mut app, SignInProgress::Done).is_empty());
    assert!(!app.state.discord().linked);
}

#[test]
fn signing_in_with_no_account_starts_the_backend_for_it() {
    let mut app = new_application();
    let effects = app.dispatch(Action::SignInAnswer(discord(&[QR])));
    assert!(matches!(
        effects.first(),
        Some(Effect::Start(Which::SignIn(answers))) if answers.has(QR)
    ));
    assert!(app.state.busy);
    assert!(app.state.sign_in_backend);
    // The code shows in place of connecting.
    progress(
        &mut app,
        SignInProgress::Code("https://discord.com/ra/two".into()),
    );
    assert!(!app.state.busy);
    assert_eq!(app.state.notice, None);
    // Asked again, the running session answers.
    progress(&mut app, SignInProgress::Failed("no".into()));
    assert!(matches!(
        app.dispatch(Action::SignInAnswer(discord(&[QR])))
            .as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SignIn(_)))]
    ));
    // Stopping it stops the backend that ran only for it.
    assert!(matches!(
        app.dispatch(Action::CancelSignIn).as_slice(),
        [Effect::Stop]
    ));
    assert!(!app.state.sign_in_backend);
    assert_eq!(app.state.discord().sign_in, None);
    // Signed in, the backend keeps running with the account.
    app.dispatch(Action::SignInAnswer(discord(&[QR])));
    assert!(progress(&mut app, SignInProgress::Done).is_empty());
    assert!(!app.state.sign_in_backend);
    assert!(app.state.discord().linked);
}

#[test]
fn switches_between_linked_discord_accounts() {
    let mut app = connected();
    app.state.discord_mut().linked = true;
    linked_accounts(&mut app, &["1", "2"], "1");
    assert_eq!(app.state.discord().active, "1");

    assert!(
        app.dispatch(Action::SwitchAccount(Network::Discord, "1".into()))
            .is_empty(),
        "already active"
    );
    assert!(
        app.dispatch(Action::SwitchAccount(Network::Discord, "9".into()))
            .is_empty(),
        "not linked"
    );
    assert!(matches!(
        app.dispatch(Action::SwitchAccount(Network::Discord, "2".into())).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SwitchAccount(Network::Discord, id)))] if id == "2"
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
    let mut app = connected();
    app.state.discord_mut().linked = true;
    assert!(
        app.dispatch(Action::SignInAnswer(discord(&[QR])))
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
        app.dispatch(Action::RemoveAccount(Network::Discord, Some("2".into()))).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::RemoveAccount(Network::Discord, id)))] if id == "2"
    ));
    assert!(
        app.dispatch(Action::RemoveAccount(Network::Discord, Some("9".into())))
            .is_empty(),
        "not linked"
    );

    // Adding an account links beside those linked, and the new one connects.
    assert!(matches!(
        app.dispatch(Action::SignInAnswer(discord(&[QR])))
            .as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SignIn(_)))]
    ));
    assert_eq!(app.state.discord().sign_in, Some(SignInPhase::Starting));
    assert!(progress(&mut app, SignInProgress::Done).is_empty());

    // Closing it stops the sign-in under way.
    app.dispatch(Action::SignInAnswer(discord(&[QR])));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::CloseManageAccounts))
            .as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::CancelSignIn(Network::Discord)
        ))]
    ));
    assert!(app.state.manage_accounts.is_none());

    // The active account logs out of settings without the others.
    assert!(matches!(
        app.dispatch(Action::RemoveAccount(Network::Discord, None)).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::RemoveAccount(Network::Discord, id)))] if id == "1"
    ));

    // The last one leaving closes the dialog.
    linked_accounts(&mut app, &[], "");
    assert!(app.state.manage_accounts.is_none());
}

#[test]
fn links_discord_by_token() {
    let mut app = connected();
    assert!(
        app.dispatch(Action::SignInAnswer(discord(&[("token", "  ")])))
            .is_empty(),
        "nothing pasted"
    );
    assert!(matches!(
        app.dispatch(Action::SignInAnswer(discord(&[("token", " abc.def ")]))).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SignIn(answers)))]
            if answers.get("token") == "abc.def"
    ));
    assert_eq!(app.state.discord().sign_in, Some(SignInPhase::Checking));
    progress(
        &mut app,
        SignInProgress::Failed("Discord didn't accept that token.".into()),
    );
    assert!(matches!(
        app.state.discord().sign_in,
        Some(SignInPhase::Failed(_))
    ));
    // Without a keyring to keep the login, the guide opens from beside the
    // offer, and taking it sends the answers again to keep the logins in a
    // file.
    app.dispatch(Action::SignInAnswer(discord(&[("token", "abc.def")])));
    progress(&mut app, SignInProgress::NoKeyring);
    assert_eq!(app.state.discord().sign_in, Some(SignInPhase::NoKeyring));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::OpenKeyringGuide)).as_slice(),
        [Effect::OpenPage(page)] if page == icebreak_app_state::KEYRING_GUIDE
    ));
    assert!(matches!(
        app.dispatch(Action::SignInAnswer(discord(&[("token", "abc.def"), IN_FILE]))).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SignIn(answers)))]
            if answers.has(IN_FILE) && answers.get("token") == "abc.def"
    ));
    assert_eq!(app.state.discord().sign_in, Some(SignInPhase::Checking));
    assert!(progress(&mut app, SignInProgress::Done).is_empty());
    assert!(app.state.discord().linked);
}

#[test]
fn signs_in_by_password_then_answers_what_discord_asks() {
    use icebreak_protocol::backend::{CODE, FACTOR, Factor, SignInChallenge};
    let mut app = connected();
    let password = &[("account", " alice@example.com "), ("password", " spaced ")];
    // A code answers only what was asked for.
    assert!(
        app.dispatch(Action::SignInAnswer(discord(&[(CODE, "123456")])))
            .is_empty()
    );
    let effects = app.dispatch(Action::SignInAnswer(discord(password)));
    let [Effect::Backend(Command::Account(AccountCommand::SignIn(sent)))] = effects.as_slice()
    else {
        panic!("the answers go to the session");
    };
    // The password goes as it was typed; the address is trimmed.
    assert_eq!(sent.get("account"), "alice@example.com");
    assert_eq!(sent.get("password"), " spaced ");
    assert_eq!(app.state.discord().sign_in, Some(SignInPhase::Checking));

    let asked = SignInChallenge {
        factor: Factor::Authenticator,
        others: vec![Factor::Backup],
        passkey: false,
        error: None,
    };
    progress(&mut app, SignInProgress::Challenge(asked.clone()));
    let challenge = Some(SignInPhase::Challenge(asked));
    assert_eq!(app.state.discord().sign_in, challenge);
    // Another password can't start over an unanswered challenge.
    assert!(
        app.dispatch(Action::SignInAnswer(discord(password)))
            .is_empty()
    );
    // Another way to confirm leaves the challenge up until the session asks.
    assert!(matches!(
        app.dispatch(Action::SignInAnswer(discord(&[(FACTOR, "backup")])))
            .as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::SignIn(_)))]
    ));
    assert_eq!(app.state.discord().sign_in, challenge);
    app.dispatch(Action::SignInAnswer(discord(&[(CODE, "abcd1234")])));
    assert_eq!(app.state.discord().sign_in, Some(SignInPhase::CheckingCode));
    assert!(
        app.dispatch(Action::SignInAnswer(discord(&[(CODE, "abcd1234")])))
            .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::CancelSignIn).as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::CancelSignIn(Network::Discord)
        ))]
    ));
    assert_eq!(app.state.discord().sign_in, None);
}
