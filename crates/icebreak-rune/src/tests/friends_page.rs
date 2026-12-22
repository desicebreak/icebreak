//! Headless tests for coming back to the DM home.

use icebreak_app_state::{Action, DmScreen, Navigation, OverlayAction};
use rune::Runtime;

use super::{press, preview};
use crate::window::Window;

/// The preview on Discord, with its server's id.
fn discord() -> (Runtime<Window>, Navigation) {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().user = Some("100".into());
    let server = state.navigation.clone();
    (runtime, server)
}

fn go(runtime: &mut Runtime<Window>, to: Navigation) {
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(to)));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

#[test]
fn the_dm_home_comes_back_as_it_was_left() {
    let (mut runtime, server) = discord();
    let home = Navigation::DirectMessages;

    // No conversation was left open there: the friends list.
    go(&mut runtime, home.clone());
    let state = runtime.state.client.state();
    assert_eq!(state.dm_screen, Some(DmScreen::Friends));
    assert!(state.selected.is_none());
    assert!(runtime.find("friends/header").is_some());

    // A conversation left open there comes back.
    runtime.state.dispatch(Action::Open("riley".into()));
    go(&mut runtime, server.clone());
    go(&mut runtime, home.clone());
    let state = runtime.state.client.state();
    assert_eq!(state.selected.as_deref(), Some("riley"));
    assert!(state.dm_screen.is_none());

    // Friends opened over it is what comes back after that.
    press(&mut runtime, "dm/friends");
    go(&mut runtime, server);
    go(&mut runtime, home);
    let state = runtime.state.client.state();
    assert_eq!(state.dm_screen, Some(DmScreen::Friends));
    assert!(state.selected.is_none());

    // So is one that has gone since it was left open.
    runtime.state.dispatch(Action::Open("sam".into()));
    go(&mut runtime, Navigation::Favorites);
    let state = &mut runtime.state.client.app.state;
    state.rooms.retain(|room| room.id != "sam");
    state.list_changes += 1;
    go(&mut runtime, Navigation::DirectMessages);
    let state = runtime.state.client.state();
    assert_eq!(state.dm_screen, Some(DmScreen::Friends));
}
