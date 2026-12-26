//! Headless tests for the frame Settings, Server Settings and Channel
//! Settings share, and Settings' list of a page's parts.

use icebreak_app_state::{ChannelSection, ChannelSettingsScreen, Overwrites, ServerSettings};
use icebreak_model::chat::ChannelKind;
use icebreak_protocol::chat::SettingsSection;
use icebreak_rune_kit::ui::settings::Card;
use icebreak_rune_settings::settings::Section;
use rune::Runtime;

use super::{press, preview};
use crate::window::Window;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..30 {
        runtime.frame(1.0 / 30.0);
    }
}

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|element| element.key.as_deref() == Some(key))
        .map(|element| element.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

fn appearance() -> Runtime<Window> {
    let mut runtime = preview();
    runtime.state.open_settings_on(Section::Appearance);
    settle(&mut runtime);
    runtime
}

#[test]
fn appearance_lists_its_parts_and_a_press_scrolls_one_to_the_top() {
    let mut runtime = appearance();
    runtime.set_viewport((1440.0, 900.0), 1.0);
    // A press on the page's row brings its parts into the list's view.
    press(&mut runtime, "settings/nav/appearance");
    settle(&mut runtime);
    let sheet = rect(&runtime, "settings");
    let last = rect(&runtime, "settings/part/people");
    assert!(
        last[1] + last[3] <= sheet[1] + sheet[3],
        "{last:?} {sheet:?}"
    );
    for part in ["theme", "font", "text", "menus", "sidebar", "people"] {
        assert!(
            runtime.find(&format!("settings/part/{part}")).is_some(),
            "{part} is listed"
        );
    }
    let top = rect(&runtime, "settings/body")[1];
    for (part, card) in [("font", Card::Font), ("menus", Card::Menus)] {
        press(&mut runtime, &format!("settings/part/{part}"));
        settle(&mut runtime);
        let at = rect(&runtime, &format!("settings/anchor/{part}"))[1];
        assert!((at - top - 16.0).abs() <= 1.0, "{part} is at {at}, {top}");
        assert_eq!(runtime.state.areas.settings.anchor, Some(card));
    }
}

#[test]
fn a_page_with_one_group_lists_no_parts() {
    let mut runtime = preview();
    runtime.state.open_settings_on(Section::Notifications);
    settle(&mut runtime);
    assert!(runtime.find("settings/parts").is_none());
    runtime.state.open_settings_on(Section::Appearance);
    settle(&mut runtime);
    assert!(runtime.find("settings/parts").is_some());
}

#[test]
fn server_and_channel_settings_fill_the_window_as_settings_does() {
    let mut runtime = appearance();
    let settings = rect(&runtime, "settings");
    runtime.state.settings.open = false;
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: "1400000000000000100".into(),
        section: SettingsSection::Profile,
        page: None,
        reading: None,
        saving: false,
        error: None,
        nudge: 0,
        ownership: None,
    });
    settle(&mut runtime);
    assert_eq!(rect(&runtime, "server-settings"), settings);
    runtime.state.client.app.state.server_settings = None;
    let room = runtime
        .state
        .client
        .state()
        .selected
        .clone()
        .expect("a room");
    runtime.state.client.app.state.channel_settings = Some(ChannelSettingsScreen {
        room,
        server: "1400000000000000100".into(),
        kind: ChannelKind::Text,
        section: ChannelSection::Overview,
        overview: None,
        region_override: false,
        region_picker: false,
        permissions: Overwrites::new(Vec::new(), "1400000000000000100".into()),
        saving: false,
        error: None,
        nudge: 0,
    });
    settle(&mut runtime);
    assert_eq!(rect(&runtime, "channel-settings"), settings);
}

/// Behind an open Settings nothing hears the pointer: a press on what it
/// covers does nothing, and no message under it shows its buttons.
#[test]
fn settings_keep_the_pointer_from_what_they_cover() {
    let mut runtime = preview();
    settle(&mut runtime);
    let covered = rect(&runtime, "rail/dms");
    let before = runtime.state.client.state().navigation.clone();
    runtime.state.open_settings_on(Section::Appearance);
    settle(&mut runtime);
    let (x, y) = (covered[0] + covered[2] / 2.0, covered[1] + covered[3] / 2.0);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    settle(&mut runtime);
    assert_eq!(runtime.state.client.state().navigation, before);
    assert!(
        runtime.state.settings.open,
        "a press beside it keeps it open"
    );
}
