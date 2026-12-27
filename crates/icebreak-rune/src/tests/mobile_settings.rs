//! The settings screens in the compact layout: the list of sections, then
//! the open section, and Back from one to the other and out.

use icebreak_app_state::{ProfilePage, ServerSettings, SettingsPage};
use icebreak_protocol::chat::{ServerProfile, SettingsSection};
use rune::Runtime;

use super::{
    mobile_nav::{back, phone},
    press,
};
use crate::window::Window;

fn shows(runtime: &Runtime<Window>, key: &str) -> bool {
    runtime.find(key).is_some()
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn settings_is_a_list_of_sections_then_a_page_and_back_steps_out() {
    let mut runtime = phone();
    runtime.state.open_settings();
    settle(&mut runtime);
    assert!(shows(&runtime, "settings/nav"), "the sections list first");
    assert!(!shows(&runtime, "settings/body"));
    assert!(
        !shows(&runtime, "settings/nav/keybinds") && !shows(&runtime, "settings/nav/window"),
        "no keybinds or tray on a phone"
    );
    press(&mut runtime, "settings/nav/appearance");
    assert!(shows(&runtime, "settings/body"), "the section's page");
    assert!(!shows(&runtime, "settings/nav"));
    assert!(
        shows(&runtime, "mobile/back") && !shows(&runtime, "mobile/panel-bar"),
        "Back is beside the title, not in a bar over it"
    );
    back(&mut runtime);
    assert!(runtime.state.settings.open, "Back goes to the list first");
    assert!(shows(&runtime, "settings/nav"));
    back(&mut runtime);
    assert!(!runtime.state.settings.open);
}

#[test]
fn the_back_bar_closes_settings_from_the_list() {
    let mut runtime = phone();
    runtime.state.open_settings();
    settle(&mut runtime);
    press(&mut runtime, "mobile/back");
    assert!(!runtime.state.settings.open);
}

#[test]
fn settings_stays_a_card_on_the_desktop() {
    let mut runtime = super::preview();
    runtime.state.open_settings();
    settle(&mut runtime);
    assert!(shows(&runtime, "settings/nav") && shows(&runtime, "settings/body"));
    assert!(!shows(&runtime, "mobile/panel-bar"));
}

#[test]
fn server_settings_is_a_list_then_a_page() {
    let mut runtime = phone();
    let original = ServerProfile {
        name: "Rune Club".into(),
        description: String::new(),
        icon: None,
    };
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: "1400000000000000100".into(),
        section: SettingsSection::Profile,
        page: Some(SettingsPage::Profile(ProfilePage {
            name: original.name.clone(),
            description: original.description.clone(),
            icon: icebreak_app_state::PictureEdit::Keep,
            original,
        })),
        reading: None,
        saving: false,
        error: None,
        nudge: 0,
        ownership: None,
    });
    settle(&mut runtime);
    assert!(shows(&runtime, "server-settings/nav"));
    assert!(!shows(&runtime, "server-settings/body"));
    // The preview account may change nothing, so the list has no rows to
    // press; a row's press sets this.
    runtime.state.mobile.detail = true;
    settle(&mut runtime);
    assert!(shows(&runtime, "server-settings/body"));
    assert!(!shows(&runtime, "server-settings/nav"));
    back(&mut runtime);
    assert!(shows(&runtime, "server-settings/nav"));
    assert!(runtime.state.client.state().server_settings.is_some());
    back(&mut runtime);
    assert!(runtime.state.client.state().server_settings.is_none());
}

/// Where the row `key` is drawn.
fn top_of(runtime: &Runtime<Window>, key: &str) -> f32 {
    let elements = runtime.elements();
    let row = elements.iter().find(|e| e.key.as_deref() == Some(key));
    row.expect(key).rect[1]
}

#[test]
fn back_finds_the_list_of_sections_where_it_was_left() {
    let mut runtime = phone();
    runtime.state.open_settings();
    settle(&mut runtime);
    let start = top_of(&runtime, "settings/nav/about");
    runtime.wheel(195.0, 500.0, -300.0);
    settle(&mut runtime);
    let left = top_of(&runtime, "settings/nav/about");
    assert!(left < start - 100.0, "the list scrolled: {start} to {left}");
    press(&mut runtime, "settings/nav/about");
    back(&mut runtime);
    settle(&mut runtime);
    let found = top_of(&runtime, "settings/nav/about");
    assert!(
        (found - left).abs() < 1.0,
        "left at {left}, found at {found}"
    );
    // Settings opened anew starts at the top.
    back(&mut runtime);
    assert!(!runtime.state.settings.open);
    for _ in 0..60 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(!shows(&runtime, "settings/nav"));
    runtime.state.open_settings();
    settle(&mut runtime);
    let anew = top_of(&runtime, "settings/nav/about");
    assert!((anew - start).abs() < 1.0, "{anew}, not {start}");
}
