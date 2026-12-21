//! Signing out of one network while another's account runs: only the
//! account that signed out goes, and the sign-in screen comes back once no
//! account is left.

use super::*;

/// Matrix signed in, as `connected` makes it, with a Discord account linked
/// beside it whose DM is open with a draft in it.
fn both() -> Application {
    let mut app = connected();
    app.dispatch(Action::Open("dm".into()));
    app.dispatch(Action::SetDraft("to Matrix".into()));
    app.apply(
        ViewBuilder::new(Network::Discord)
            .rooms([preview_room("discord:7", "Discord DM", true, 2)])
            .event(),
    );
    app.dispatch(Action::Open("discord:7".into()));
    app.dispatch(Action::SetDraft("to Discord".into()));
    assert!(app.state.discord().linked);
    app
}

fn room_ids(app: &Application) -> Vec<&str> {
    app.state
        .rooms
        .iter()
        .map(|room| room.id.as_str())
        .collect()
}

#[test]
fn signing_out_of_matrix_leaves_the_discord_account_running() {
    let mut app = both();
    app.dispatch(Action::Open("dm".into()));
    assert!(matches!(
        app.dispatch(Action::Logout).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Logout(
            Network::Matrix
        )))]
    ));
    app.apply(Event::Account(Network::Matrix, AccountEvent::LoggedOut));
    // No sign-in screen: the Discord account takes the window and its card.
    assert_eq!(app.state.reset_version, 0);
    assert!(!app.state.busy);
    assert_eq!(app.state.primary().network, Network::Discord);
    assert_eq!(app.state.primary().signed_in.as_deref(), Some("Discord"));
    assert_eq!(app.state.discord().status.as_deref(), Some("Online"));
    // Matrix's account, rooms and draft went; Discord's stay.
    let matrix = app.state.account_on(Network::Matrix);
    assert!(matrix.signed_in.is_none() && matrix.view.is_none());
    assert_eq!(room_ids(&app), ["discord:7"]);
    // The Matrix DM closed, and the window went back to Discord's.
    assert_eq!(app.state.selected.as_deref(), Some("discord:7"));
    assert!(!app.state.drafts.contains_key("dm"));
    assert!(app.state.drafts.contains_key("discord:7"));
    // Signing out again is Discord's, and with no account left the
    // sign-in screen comes back.
    assert!(matches!(
        app.dispatch(Action::Logout).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::Logout(
            Network::Discord
        )))]
    ));
    app.apply(Event::Account(Network::Discord, AccountEvent::LoggedOut));
    assert_eq!(app.state.reset_version, 1);
    assert!(app.state.primary().signed_in.is_none());
}

#[test]
fn signing_out_of_discord_leaves_the_matrix_account_running() {
    let mut app = both();
    app.apply(Event::Account(Network::Discord, AccountEvent::LoggedOut));
    assert_eq!(app.state.reset_version, 0);
    assert_eq!(app.state.primary().network, Network::Matrix);
    assert_eq!(
        app.state.primary().signed_in.as_deref(),
        Some("@alice:test")
    );
    assert!(!app.state.discord().linked);
    assert!(app.state.discord().view.is_none());
    assert!(room_ids(&app).iter().all(|id| !id.starts_with("discord:")));
    assert!(room_ids(&app).contains(&"dm"));
    // The Discord DM was open: it closed, its draft went, and the window
    // went back to the Matrix DM.
    assert_eq!(app.state.selected.as_deref(), Some("dm"));
    assert!(!app.state.drafts.contains_key("discord:7"));
    assert!(app.state.drafts.contains_key("dm"));
    // Matrix's session runs on: its syncing still shows.
    app.apply(Event::Account(Network::Matrix, AccountEvent::Sync(false)));
    assert!(!app.state.online);
    app.apply(Event::Account(Network::Matrix, AccountEvent::Sync(true)));
    assert!(app.state.online);
}

#[test]
fn a_network_beside_the_window_says_nothing_of_its_connection() {
    let mut app = both();
    app.apply(Event::Account(Network::Discord, AccountEvent::Sync(false)));
    assert!(app.state.online);
}
