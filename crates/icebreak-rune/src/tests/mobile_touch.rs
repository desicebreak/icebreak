//! A phone and a tablet under a finger: swiping between the pages, a tablet
//! turned between one page and the columns, holding, and the dialogs.

use icebreak_app_state::AddFriend;
use icebreak_rune_kit::ui::chrome::Shown;
use rune::{Haptic, ImpactStrength, Runtime, TouchPhase};

use super::keeps_place::{frames, long_with_a_video, rect};
use super::mobile_nav::phone;
use super::mobile_typing::on_discord;
use super::{press, settled};
use crate::window::Window;
use icebreak_rune_kit::window_mobile::Pane;

/// A phone's runtime, as a touch screen.
pub(super) fn touch_phone() -> Runtime<Window> {
    let mut runtime = phone();
    runtime.state.mobile.touch = true;
    runtime.invalidate();
    frames(&mut runtime, 4);
    runtime
}

/// A finger from `from` to `to` over `seconds`, then off, and the glide.
pub(super) fn swipe(
    runtime: &mut Runtime<Window>,
    from: (f32, f32),
    to: (f32, f32),
    seconds: f64,
    at: f64,
) {
    runtime.touch(1, TouchPhase::Started, from.0, from.1, at);
    for step in 1..=12_u8 {
        let part = f32::from(step) / 12.0;
        let now = at + seconds * f64::from(part);
        let x = from.0 + (to.0 - from.0) * part;
        let y = from.1 + (to.1 - from.1) * part;
        runtime.touch(1, TouchPhase::Moved, x, y, now);
        runtime.frame(1.0 / 60.0);
    }
    runtime.touch(1, TouchPhase::Ended, to.0, to.1, at + seconds + 0.01);
    frames(runtime, 40);
}

fn shows(runtime: &Runtime<Window>, key: &str) -> bool {
    runtime.find(key).is_some()
}

#[test]
fn a_finger_swipes_the_conversation_away_and_back() {
    let mut runtime = touch_phone();
    press(&mut runtime, "row");
    settled(&mut runtime, "conversation");
    let mobile = &runtime.state.mobile;
    assert_eq!(mobile.pane, Pane::Conversation);

    swipe(&mut runtime, (60.0, 400.0), (130.0, 400.0), 0.6, 1.0);
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation, "too short");
    assert!(!runtime.state.mobile.swipe.moving());
    assert!(!shows(&runtime, "rail/list"), "Home is let go");

    swipe(&mut runtime, (60.0, 400.0), (300.0, 405.0), 0.6, 3.0);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
    assert!(shows(&runtime, "rail/list"));
    assert!(!shows(&runtime, "composer"), "the conversation is let go");
    let room = runtime.state.client.state().selected.clone();

    swipe(&mut runtime, (320.0, 500.0), (60.0, 500.0), 0.6, 5.0);
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
    assert!(shows(&runtime, "composer"));
    assert!(!shows(&runtime, "rail/list"));
    assert_eq!(runtime.state.client.state().selected, room);
}

#[test]
fn both_pages_show_under_a_finger_and_only_then() {
    let mut runtime = touch_phone();
    press(&mut runtime, "row");
    settled(&mut runtime, "conversation");
    runtime.touch(1, TouchPhase::Started, 60.0, 400.0, 1.0);
    for step in 1..=6_u8 {
        let x = 60.0 + 20.0 * f32::from(step);
        runtime.touch(1, TouchPhase::Moved, x, 400.0, 1.0 + f64::from(step) / 30.0);
        runtime.frame(1.0 / 60.0);
    }
    frames(&mut runtime, 20);
    assert!(shows(&runtime, "rail/list"), "Home shows from under");
    let [x, _, width, _] = rect(&runtime, "mobile/over").expect("the conversation");
    assert!(x > 60.0, "the page follows the finger: {x}");
    assert_eq!(width, 390.0);
}

#[test]
fn a_panel_is_not_swiped_and_the_inbox_opens_over_home() {
    let mut runtime = touch_phone();
    press(&mut runtime, "rail/inbox");
    settled(&mut runtime, "inbox/panel");
    assert!(!shows(&runtime, "rail/list"), "the inbox takes the page");
    swipe(&mut runtime, (320.0, 500.0), (60.0, 500.0), 0.4, 1.0);
    assert!(runtime.state.inbox_ui.open);
    press(&mut runtime, "mobile/back");
    assert!(shows(&runtime, "rail/list"), "and gives it back");
}

#[test]
fn a_tablet_has_the_columns_and_keeps_its_place_as_it_turns() {
    let mut runtime = touch_phone();
    press(&mut runtime, "row");
    settled(&mut runtime, "conversation");
    long_with_a_video(&mut runtime, 0);
    runtime.set_viewport((800.0, 900.0), 1.0);
    frames(&mut runtime, 30);
    for key in ["rail/list", "sidebar", "composer", "rail/inbox"] {
        assert!(shows(&runtime, key), "no {key} on a tablet");
    }
    assert!(!shows(&runtime, "title-bar"), "no bar of the desktop's");
    runtime.state.composer = rune::TextEdit::new("half a thought");
    runtime.invalidate();
    let [x, y, w, h] = rect(&runtime, "timeline").expect("the conversation");
    runtime.wheel(x + w / 2.0, y + h / 2.0, 600.0);
    frames(&mut runtime, 30);
    // Where a message in view is under the top of the conversation.
    let under = |runtime: &Runtime<Window>| {
        let [_, top, ..] = rect(runtime, "timeline").expect("the conversation");
        let [_, at, ..] = rect(runtime, "more/older-20").expect("the message");
        at - top
    };
    let scrolled = under(&runtime);
    assert!((0.0..h).contains(&scrolled), "in view: {scrolled}");

    // Split screen narrows it to one page, then the whole screen again.
    for width in [390.0, 800.0] {
        runtime.set_viewport((width, 900.0), 1.0);
        frames(&mut runtime, 30);
        assert_eq!(shows(&runtime, "sidebar"), width > 700.0);
        assert!(shows(&runtime, "composer"), "the conversation stays");
        let now = under(&runtime);
        assert!(
            (now - scrolled).abs() < 1.0,
            "{width}: {now}, was {scrolled}"
        );
    }
    assert_eq!(runtime.state.composer.text, "half a thought");
}

#[test]
fn a_phone_on_its_side_keeps_one_page() {
    let mut runtime = touch_phone();
    runtime.set_viewport((914.0, 411.0), 1.0);
    frames(&mut runtime, 10);
    assert!(runtime.state.compact());
    runtime.state.mobile.touch = false;
    runtime.invalidate();
    frames(&mut runtime, 4);
    assert!(!runtime.state.compact(), "a desktop window that low isn't");
}

/// Holds a finger on `key` past a long press and lets go `by` away.
fn hold(runtime: &mut Runtime<Window>, key: &str, by: (f32, f32)) {
    let (x, y) = settled(runtime, key);
    runtime.touch(1, TouchPhase::Started, x, y, 1.0);
    frames(runtime, 60);
    runtime.touch(1, TouchPhase::Moved, x + by.0 / 2.0, y + by.1 / 2.0, 2.0);
    runtime.frame(1.0 / 60.0);
    runtime.touch(1, TouchPhase::Moved, x + by.0, y + by.1, 2.1);
    runtime.frame(1.0 / 60.0);
    runtime.touch(1, TouchPhase::Ended, x + by.0, y + by.1, 2.2);
    frames(runtime, 10);
}

#[test]
fn a_held_server_or_channel_that_may_move_still_has_its_menu() {
    for key in ["rail/discord:10", "discord:10:11"] {
        let mut runtime = touch_phone();
        super::arrange::add_server(&mut runtime);
        // The preview has no menus: they are a signed in account's.
        let state = &mut runtime.state.client.app.state;
        state.primary_mut().signed_in = Some("@alice:example.org".into());
        state.preview = false;
        runtime.invalidate();
        hold(&mut runtime, key, (0.0, 0.0));
        assert!(shows(&runtime, "menu/sheet"), "no menu for {key}");
    }
}

#[test]
fn a_held_channel_dragged_away_moves_and_opens_no_menu() {
    let mut runtime = touch_phone();
    super::arrange::add_server(&mut runtime);
    let (_, from) = settled(&mut runtime, "discord:10:5");
    let (_, to) = settled(&mut runtime, "discord:10:21");
    hold(&mut runtime, "discord:10:5", (0.0, to - from));
    assert!(!shows(&runtime, "menu/sheet"));
    assert!(runtime.state.client.state().move_sync.is_some(), "it moved");
}

#[test]
fn a_phones_text_size_and_motion_are_followed_as_they_change() {
    let mut runtime = touch_phone();
    // A build knows it is on a touch screen before its settings are read.
    runtime.state.prefs.put("sync_reduced_motion", &true);
    let wide = runtime.state.mobile.layout().width;
    assert_eq!(wide, 390.0);
    assert!(!runtime.state.motion_reduced());
    runtime.set_system_text_scale(1.15);
    runtime.set_system_reduced_motion(true);
    frames(&mut runtime, 10);
    let zoomed = runtime.state.mobile.layout().width;
    assert!((zoomed - 390.0 / 1.15).abs() < 0.5, "{zoomed}");
    assert!(runtime.state.motion_reduced());
    runtime.set_system_text_scale(3.0);
    frames(&mut runtime, 10);
    let most = runtime.state.mobile.layout().width;
    assert!((most - 320.0).abs() < 0.5, "no narrower than 320: {most}");
}

#[test]
fn a_held_message_opens_its_menu_and_is_felt() {
    let mut runtime = touch_phone();
    press(&mut runtime, "row");
    settled(&mut runtime, "conversation");
    let messages = &runtime.state.client.state().messages;
    let item = messages.last().expect("a message").item.clone();
    runtime.take_haptics();
    hold(&mut runtime, &format!("author/{item}"), (0.0, 0.0));
    assert!(shows(&runtime, "message-menu"));
    assert_eq!(
        runtime.take_haptics(),
        [Haptic::Impact(ImpactStrength::Light)]
    );
}

/// Presses `close` and expects `card` gone.
fn closes_with(runtime: &mut Runtime<Window>, card: &str, close: &str) {
    runtime.invalidate();
    settled(runtime, card);
    press(runtime, close);
    frames(runtime, 30);
    assert!(!shows(runtime, card), "{close} leaves {card}");
}

#[test]
fn dialogs_that_closed_only_from_outside_have_a_button_for_a_finger() {
    let mut runtime = touch_phone();
    runtime.state.client.app.state.add_friend = Some(AddFriend {
        sending: false,
        outcome: None,
    });
    closes_with(&mut runtime, "friends/dialog", "friends/dialog-close");

    press(&mut runtime, "row");
    settled(&mut runtime, "conversation");
    runtime.state.composer_tools.apps_open = true;
    closes_with(&mut runtime, "composer/apps-panel", "composer/apps-close");

    runtime.state.areas.chrome.tag = Some(Shown {
        server: "77".into(),
        text: "CATS".into(),
    });
    closes_with(&mut runtime, "tag-card", "tag-card/close");
}

#[test]
fn a_tablet_held_upright_has_the_phones_composer_and_room_to_type() {
    let mut runtime = touch_phone();
    press(&mut runtime, "row");
    settled(&mut runtime, "conversation");
    on_discord(&mut runtime);
    for (size, desktops) in [
        ((800.0, 1200.0), false),
        ((1280.0, 800.0), true),
        ((800.0, 1200.0), false),
    ] {
        runtime.set_viewport(size, 1.0);
        frames(&mut runtime, 30);
        assert!(shows(&runtime, "composer/emoji-toggle"), "{size:?}");
        assert_eq!(shows(&runtime, "composer/gif"), desktops, "{size:?}");
    }
}

#[test]
fn what_a_finger_lands_on_loads_before_it_lifts_but_not_as_it_scrolls() {
    let ahead = |runtime: &Runtime<Window>| {
        let peek = &runtime.state.areas.server_admin.peek;
        peek.ahead.as_ref().map(|(place, _)| place.clone())
    };
    let mut runtime = touch_phone();
    let [x, y, width, height] = rect(&runtime, "row").expect("a conversation");
    let (x, y) = (x + width / 2.0, y + height / 2.0);

    runtime.touch(1, TouchPhase::Started, x, y, 1.0);
    runtime.frame(0.001);
    assert!(ahead(&runtime).is_some(), "it waits for a flick to show");
    // Sooner than a pointer's 60 ms, and before the finger lifts.
    for _ in 0..4 {
        runtime.frame(0.010);
    }
    assert_eq!(ahead(&runtime), None, "it was asked for");
    runtime.touch(1, TouchPhase::Cancelled, x, y, 1.05);

    // Too low for its rows, so the list scrolls.
    runtime.set_viewport((390.0, 320.0), 1.0);
    frames(&mut runtime, 4);
    let [x, y, width, height] = rect(&runtime, "row").expect("a conversation");
    let (x, y) = (x + width / 2.0, y + height / 2.0);
    runtime.touch(1, TouchPhase::Started, x, y, 2.0);
    runtime.frame(0.001);
    assert!(ahead(&runtime).is_some());
    runtime.touch(1, TouchPhase::Moved, x, y - 60.0, 2.01);
    runtime.frame(0.001);
    assert_eq!(ahead(&runtime), None, "the scroll took the press away");
    runtime.touch(1, TouchPhase::Ended, x, y - 60.0, 2.02);
}
