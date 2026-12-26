//! Signing in, trust, and what happens when the connection or the session goes.

use super::*;
use icebreak_model::voice::State;

#[test]
fn stopped_transport_unblocks_retry_and_failed_logout_keeps_session() {
    let mut app = connected();
    app.dispatch(Action::SetDraft("Retry me".into()));
    let first = send_command(app.dispatch(Action::Send));
    app.backend_failed(&first);
    assert!(app.state.sending.is_none());
    assert_eq!(app.state.draft(), "Retry me");
    let retry = send_command(app.dispatch(Action::Send));
    app.backend_failed(&retry);
    assert!(matches!(
        app.dispatch(Action::Logout).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Logout(
            Network::Matrix
        )))]
    ));
    app.backend_failed(&Command::Account(AccountCommand::Logout(Network::Matrix)));
    assert!(!app.state.busy);
    assert_eq!(
        app.state.primary().signed_in.as_deref(),
        Some("@alice:test")
    );
    app.dispatch(Action::Logout);
    app.apply(Event::Error(
        "Sign-out failed. Your session is kept.".into(),
    ));
    assert_eq!(
        app.state.primary().signed_in.as_deref(),
        Some("@alice:test")
    );
    app.dispatch(Action::Logout);
    app.apply(Event::Account(Network::Matrix, AccountEvent::LoggedOut));
    assert!(app.state.primary().signed_in.is_none());
    assert!(app.state.rooms.is_empty());
    assert!(app.state.draft().is_empty());
    assert_eq!(app.state.reset_version, 1);
}

#[test]
fn security_gates_are_shared_by_every_ui_adapter() {
    let mut app = connected();
    app.dispatch(Action::SetDraft("Hello".into()));
    app.state.primary_mut().trusted = false;
    assert!(app.dispatch(Action::Send).is_empty());
    assert!(
        app.dispatch(Action::RequestJoinVoice("lounge".into()))
            .is_empty()
    );
    app.state.primary_mut().trusted = true;
    app.state
        .rooms
        .iter_mut()
        .map(Arc::make_mut)
        .find(|room| room.id == "dm")
        .unwrap()
        .encrypted = false;
    assert!(app.dispatch(Action::Send).is_empty());
    app.state
        .rooms
        .iter_mut()
        .map(Arc::make_mut)
        .find(|room| room.id == "lounge")
        .unwrap()
        .encrypted = false;
    assert!(
        app.dispatch(Action::RequestJoinVoice("lounge".into()))
            .is_empty()
    );
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    app.dispatch(Action::SelectRoom("party-voice".into()));
    app.dispatch(Action::SetDraft("Never send text to voice".into()));
    assert!(app.dispatch(Action::Send).is_empty());
    assert!(matches!(
        app.dispatch(Action::RequestJoinVoice("party-voice".into()))
            .as_slice(),
        [Effect::Backend(Command::Voice(
            icebreak_model::voice::Command::Join(_)
        ))]
    ));
}

/// A form's answers start the backend, trimmed but for the password; one
/// left empty asks for it.
#[test]
fn signs_in_with_a_forms_answers() {
    // Only where the tests list Matrix (`ICEBREAK_TEST_NETWORKS`).
    if !icebreak_app_state::signs_in(Network::Matrix) {
        return;
    }
    let form = |homeserver: &str, username: &str, password: &str| {
        Action::SignInAnswer(icebreak_protocol::backend::SignInAnswers {
            network: Network::Matrix,
            answers: vec![
                ("homeserver", homeserver.into()),
                ("username", username.into()),
                ("password", password.into()),
            ],
        })
    };
    let mut app = new_application();
    assert!(app.dispatch(form("", "alice", "secret")).is_empty());
    assert!(!app.state.busy);
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Fill in every field to sign in.")
    );
    let effects = app.dispatch(form(
        " https://example.org ",
        " @alice:example.org ",
        " secret ",
    ));
    assert!(
        matches!(effects.as_slice(), [Effect::Start(icebreak_protocol::backend::Which::SignIn(answers))]
            if answers.network == Network::Matrix
                && answers.get("homeserver") == "https://example.org"
                && answers.get("username") == "@alice:example.org"
                && answers.get("password") == " secret ")
    );
    assert!(app.state.busy);
    assert_eq!(
        app.state.account_on(Network::Matrix).sign_in,
        Some(SignInPhase::Checking)
    );
}

#[test]
fn login_recovery_and_error_state_do_not_depend_on_widgets() {
    let mut app = new_application();
    let effects = app.dispatch(Action::SignInAnswer(
        icebreak_protocol::backend::SignInAnswers {
            network: Network::Discord,
            answers: vec![("token", "abc.def".into())],
        },
    ));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Start(icebreak_protocol::backend::Which::SignIn(_))]
    ));
    assert!(app.state.busy);
    assert!(app.dispatch(Action::Restore).is_empty());
    app.apply(Event::Error("Wrong credentials".into()));
    app.stopped();
    assert_eq!(app.state.notice.as_deref(), Some("Wrong credentials"));
    assert!(!app.state.busy);
    // The sign-in the backend ran for ended with it.
    assert_eq!(app.state.discord().sign_in, None);
    assert!(!app.state.sign_in_backend);
    app = connected();
    assert!(
        matches!(app.dispatch(Action::Recover(" key ".into())).as_slice(), [Effect::Backend(Command::Account(AccountCommand::Recover(key)))] if key == "key")
    );
    assert!(app.state.busy);
    app.backend_failed(&Command::Account(AccountCommand::Recover("key".into())));
    assert!(!app.state.busy);
    app.apply(Event::Voice(State {
        phase: Phase::Connected,
        room: Some("lounge".into()),
        ..Default::default()
    }));
    assert!(app.dispatch(Action::Recover("key".into())).is_empty());
    assert!(!app.state.busy);
    // Another network's call goes on as Matrix recovers.
    app.apply(Event::Voice(State {
        phase: Phase::Connected,
        room: Some("discord:1:2".into()),
        ..Default::default()
    }));
    assert!(!app.dispatch(Action::Recover("key".into())).is_empty());
}

#[test]
fn a_connection_that_stopped_is_told_once_and_stays_in_a_banner() {
    let mut app = connected();
    let failed = Command::Account(AccountCommand::RefreshTrust);
    app.backend_failed(&failed);
    let told = |app: &Application| {
        let notice = app.state.notice.as_ref().expect("a notice");
        assert!(notice.error);
        notice.seen
    };
    assert!(!told(&app), "a dialog says it");
    app.dispatch(Action::DismissNotice);
    assert!(told(&app), "then a banner");
    app.backend_failed(&failed);
    assert!(told(&app), "the next command that fails opens no dialog");
    // The preview has no connection to lose.
    let mut app = new_application();
    app.state.preview = true;
    app.backend_failed(&failed);
    assert_eq!(app.state.notice, None);
}
