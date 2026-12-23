//! The compact (phone) layout at 390×844: Home, the Conversation page, a
//! panel over it, and Back through Escape's own path.

use icebreak_app_state::Navigation;
use icebreak_text::i18n::tr;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview, signed_out};
use crate::window::Window;
use icebreak_rune_kit::window_mobile::Pane;

/// The preview on a phone-sized window from the sign-in screen on.
pub(super) fn phone() -> Runtime<Window> {
    let mut runtime = signed_out();
    runtime.set_viewport((390.0, 844.0), 1.0);
    runtime.frame(1.0 / 60.0);
    // The sign-in screen's one column is taller than the window.
    runtime.wheel(195.0, 400.0, -4000.0);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    press(&mut runtime, "signin/preview");
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
    runtime
}

pub(super) fn back(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

fn shows(runtime: &Runtime<Window>, key: &str) -> bool {
    runtime.find(key).is_some()
}

/// The first channel in the list, as a person taps it.
fn open_first_room(runtime: &mut Runtime<Window>) {
    press(runtime, "row");
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn phone_pins_take_the_page_and_back_returns_to_chat() {
    let mut runtime = phone();
    open_first_room(&mut runtime);
    let room = runtime.state.client.state().selected.clone().unwrap();
    runtime.state.client.app.state.pins = Some(icebreak_app_state::Pins {
        room,
        messages: Some(Ok(Vec::new())),
    });
    runtime.invalidate();
    super::settled(&mut runtime, "pins");
    let bounds = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("pins"))
        .unwrap()
        .rect;
    assert_eq!(bounds, [0.0, 0.0, 390.0, 844.0]);
    assert!(!shows(&runtime, "composer"));
    press(&mut runtime, "mobile/back");
    assert!(shows(&runtime, "composer"));
}

#[test]
fn a_phone_starts_on_home_with_the_rail_and_the_channels() {
    let runtime = phone();
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
    assert!(shows(&runtime, "rail/list"), "the servers show");
    assert!(shows(&runtime, "sidebar"), "the channels show");
    assert!(!shows(&runtime, "composer"), "the conversation waits");
    assert!(!shows(&runtime, "mobile/back"));
}

#[test]
fn the_direct_messages_home_has_one_filter_field() {
    let mut runtime = phone();
    runtime.state.prefs.put("dm_search_switcher", &false);
    runtime.state.client.app.state.navigation = Navigation::DirectMessages;
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
    let named = |element: &rune::ElementInfo| {
        element.key.as_deref() == Some("sidebar/filter")
            || element.label.as_deref() == Some(tr("Find a conversation"))
    };
    let fields: Vec<_> = runtime
        .elements()
        .into_iter()
        .filter(named)
        .map(|element| (element.key, element.role, element.rect))
        .collect();
    assert_eq!(fields.len(), 1, "one find-a-conversation field: {fields:?}");
}

#[test]
fn home_fills_the_window_with_the_rail_and_the_channel_list() {
    let runtime = phone();
    let rect = |key: &str| {
        runtime
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .map(|e| e.rect)
            .unwrap_or_else(|| panic!("no element {key}"))
    };
    let [rx, _, rw, _] = rect("rail/list");
    let [sx, _, sw, _] = rect("sidebar");
    assert_eq!(rx, 0.0);
    assert!((rw + sw - 390.0).abs() < 1.0, "rail {rw} + list {sw}");
    assert!((sx - rw).abs() < 1.0);
}

#[test]
fn a_channel_opens_the_conversation_and_back_returns_home() {
    let mut runtime = phone();
    open_first_room(&mut runtime);
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
    assert!(runtime.state.client.state().selected.is_some());
    assert!(shows(&runtime, "composer"));
    assert!(shows(&runtime, "mobile/back"));
    assert!(!shows(&runtime, "sidebar"), "the lists are another page");
    assert!(!shows(&runtime, "rail/list"));
    back(&mut runtime);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
    assert!(shows(&runtime, "sidebar"));
    assert!(!shows(&runtime, "composer"));
    assert!(
        runtime.state.client.state().selected.is_some(),
        "the room stays selected, with its draft"
    );
}

#[test]
fn the_back_button_is_the_same_as_the_back_key() {
    let mut runtime = phone();
    open_first_room(&mut runtime);
    press(&mut runtime, "mobile/back");
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
}

#[test]
fn back_on_home_is_left_to_the_system() {
    let mut runtime = phone();
    assert!(!runtime.state.escape(), "nothing to close on Home");
    open_first_room(&mut runtime);
    assert!(runtime.state.escape());
    assert!(!runtime.state.escape());
}

#[test]
fn a_panel_is_a_page_and_back_closes_it_before_the_conversation() {
    let mut runtime = phone();
    open_first_room(&mut runtime);
    press(&mut runtime, "mobile/more");
    assert!(
        shows(&runtime, "mobile/sheet"),
        "the actions open in a sheet"
    );
    press(&mut runtime, "inbox/toggle");
    assert!(runtime.state.inbox_ui.open);
    assert!(shows(&runtime, "inbox/panel"));
    assert!(!shows(&runtime, "composer"), "the panel takes the page");
    assert!(!shows(&runtime, "mobile/sheet"), "and the sheet is gone");
    let [x, _, w, _] = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("inbox/panel"))
        .map(|e| e.rect)
        .expect("the panel");
    assert!(
        x.abs() < 1.0 && (w - 390.0).abs() < 1.0,
        "across the window"
    );
    back(&mut runtime);
    assert!(!runtime.state.inbox_ui.open);
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
    assert!(shows(&runtime, "composer"));
    assert!(!shows(&runtime, "mobile/sheet"), "the sheet doesn't return");
    back(&mut runtime);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
}

#[test]
fn the_sheet_closes_on_back_and_on_its_scrim() {
    let mut runtime = phone();
    open_first_room(&mut runtime);
    press(&mut runtime, "mobile/more");
    assert!(shows(&runtime, "mobile/sheet"));
    back(&mut runtime);
    assert!(!shows(&runtime, "mobile/sheet"));
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
    press(&mut runtime, "mobile/more");
    press(&mut runtime, "mobile/sheet/scrim");
    assert!(!shows(&runtime, "mobile/sheet"));
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
}

#[test]
fn a_wide_window_is_the_desktop_and_keeps_its_conversation_when_narrowed() {
    let mut runtime = preview();
    assert!(shows(&runtime, "rail/list"));
    assert!(shows(&runtime, "sidebar"));
    assert!(shows(&runtime, "composer"));
    assert!(!shows(&runtime, "mobile/back"));
    runtime.set_viewport((390.0, 844.0), 1.0);
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
    assert!(shows(&runtime, "composer"));
    assert!(!shows(&runtime, "sidebar"));
    back(&mut runtime);
    assert!(shows(&runtime, "sidebar"));
    runtime.set_viewport((1120.0, 760.0), 1.0);
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(shows(&runtime, "rail/list"));
    assert!(shows(&runtime, "sidebar"));
    assert!(shows(&runtime, "composer"));
}

#[test]
fn the_breakpoint_is_decided_in_one_place() {
    use icebreak_rune_kit::window_mobile::{BREAKPOINT, is_compact};
    assert!(is_compact(BREAKPOINT - 1.0, 800.0, false));
    assert!(!is_compact(BREAKPOINT, 800.0, false));
}

#[test]
fn phone_friends_actions_fit_and_back_returns_to_direct_messages() {
    let mut rt = phone();
    rt.state.client.app.state.discord_mut().user = Some("100".into());
    rt.state.client.app.state.navigation = Navigation::DirectMessages;
    rt.invalidate();
    press(&mut rt, "dm/friends");
    super::settled(&mut rt, "friends/header");
    for key in [
        "mobile/back",
        "friends/tab-online",
        "friends/tab-all",
        "friends/add-open",
        "friends/tab-blocked",
        "friends/tab-pending",
    ] {
        let [x, _, width, _] = rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect;
        assert!(x >= 0. && x + width <= 390., "{key} outside the window");
    }
    press(&mut rt, "mobile/back");
    assert!(shows(&rt, "dm/friends"));
}

#[test]
fn the_default_dm_switcher_fits_the_phone_and_closes_back_to_home() {
    let mut rt = phone();
    rt.state.client.app.state.navigation = Navigation::DirectMessages;
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    press(&mut rt, "sidebar/switcher");
    for key in ["switcher", "switcher/input", "switcher/close"] {
        let [x, y, width, height] = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .expect("switcher control")
            .rect;
        assert!(
            x >= 0. && y >= 0. && x + width <= 390. && y + height <= 844.,
            "{key} fits"
        );
    }
    press(&mut rt, "switcher/close");
    assert!(shows(&rt, "sidebar/switcher"));
    assert!(!shows(&rt, "switcher"));
}
