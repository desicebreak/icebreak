//! Headless tests for the title bar: Icebreak's own, Discord's under the
//! desktop's, and the Inbox moving between the bar and the header.

use icebreak_app_state::Action;
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;
use icebreak_rune_kit::titlebar;

/// The preview with the bar chosen: `own` frame or the desktop's, and
/// Discord's parts in it or not.
pub(super) fn with_bar(own: bool, discord: bool) -> Runtime<Window> {
    let mut runtime = preview();
    runtime.state.areas.titlebar.own = own;
    runtime.state.prefs.put("discord_bar", &discord);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime
}

/// The workspace fills the window under a bar `height` tall.
fn assert_page_under(runtime: &mut Runtime<Window>, height: f32) {
    let (_, bar) = settled(runtime, "title-bar");
    assert!((bar - height / 2.0).abs() < 1.0, "the bar is {height} tall");
    let (_, page) = settled(runtime, "workspace");
    let window = crate::SIZE.1;
    let middle = height + (window - height) / 2.0;
    assert!((page - middle).abs() < 1.0, "the page starts under the bar");
}

#[test]
fn the_desktops_frame_alone_has_no_bar() {
    let runtime = with_bar(false, false);
    assert!(runtime.find("title-bar").is_none());
    assert!(
        runtime.find("inbox/toggle").is_some(),
        "the header holds the Inbox"
    );
}

#[test]
fn discords_bar_holds_the_arrows_and_inbox() {
    for own in [true, false] {
        let mut runtime = with_bar(own, true);
        assert!(runtime.find("title-bar").is_some(), "own: {own}");
        assert_page_under(&mut runtime, titlebar::HEIGHT);
        for key in ["title-bar/back", "title-bar/forward", "title-bar/place"] {
            assert!(runtime.find(key).is_some(), "{key}");
        }
        assert!(runtime.find("title-bar/inbox").is_some());
        assert!(runtime.find("title-bar/help").is_none());
        assert!(
            runtime.find("help/open").is_none(),
            "the header has no external support shortcut"
        );
    }
}

#[test]
fn an_own_frame_without_discords_bar_is_slim_and_the_header_has_the_tools() {
    let mut runtime = with_bar(true, false);
    assert!(runtime.find("title-bar").is_some());
    assert!(runtime.find("title-bar/back").is_none());
    assert_page_under(&mut runtime, titlebar::SLIM);
    assert!(runtime.find("inbox/toggle").is_some());
    assert!(runtime.find("help/open").is_none());
}

#[test]
fn the_bars_inbox_opens_the_inbox_and_back_goes_back() {
    let mut runtime = with_bar(true, true);
    press(&mut runtime, "title-bar/inbox");
    assert!(runtime.state.inbox_ui.open, "the bar's Inbox opens it");
    press(&mut runtime, "title-bar/inbox");
    assert!(!runtime.state.inbox_ui.open);
    // Nothing to go back to at first: a press changes nothing.
    assert!(!runtime.state.client.state().can_go_back());
    press(&mut runtime, "title-bar/back");
    assert!(!runtime.state.client.state().can_go_forward());
    let rooms: Vec<String> = runtime
        .state
        .client
        .state()
        .rooms
        .iter()
        .map(|room| room.id.clone())
        .collect();
    let (first, second) = (rooms[0].clone(), rooms[1].clone());
    runtime.state.dispatch(Action::Open(first.clone()));
    runtime.state.dispatch(Action::Open(second.clone()));
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.client.state().can_go_back());
    press(&mut runtime, "title-bar/back");
    assert_eq!(runtime.state.client.state().selected, Some(first));
    press(&mut runtime, "title-bar/forward");
    assert_eq!(runtime.state.client.state().selected, Some(second));
}

#[test]
fn a_window_made_for_the_desktops_frame_has_no_bar_unless_discords_is_shown() {
    // Discord's switch follows at once: off, the bar goes and the header
    // takes the Inbox.
    let mut runtime = with_bar(false, true);
    assert!(runtime.find("title-bar").is_some());
    runtime.state.prefs.put("discord_bar", &false);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("title-bar").is_none());
    assert!(runtime.find("help/open").is_none());
}

#[test]
fn a_narrow_windows_page_starts_under_the_buttons_of_its_own_frame() {
    let mut runtime = super::mobile_nav::phone();
    let narrow = |runtime: &mut Runtime<Window>, own: bool| {
        runtime.state.areas.titlebar.own = own;
        runtime.state.prefs.put("discord_bar", &true);
        runtime.invalidate();
        runtime.frame(1.0 / 60.0);
    };
    narrow(&mut runtime, true);
    let (_, bar) = settled(&mut runtime, "title-bar");
    assert!((bar - titlebar::SLIM / 2.0).abs() < 1.0);
    // Back, the place and the Inbox are the page's own there.
    assert!(runtime.find("title-bar/place").is_none());
    narrow(&mut runtime, false);
    assert!(runtime.find("title-bar").is_none(), "the desktop's frame");
    // A window made wider has the whole bar at once.
    runtime.set_viewport(crate::SIZE, 1.0);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("title-bar/place").is_some());
}
