//! The profile editor: the card over the window, Settings' Profiles page
//! and the Display Name Style window.

use icebreak_app_state::ProfileEditor;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;
use icebreak_rune_settings::settings::Section;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(runtime);
}

fn open_card(runtime: &mut Runtime<Window>) {
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().user = Some("100".into());
    state.profile_editor = Some(ProfileEditor {
        profile: Some(Default::default()),
        premium: 2,
        ..Default::default()
    });
    settle(runtime);
}

#[test]
fn the_card_shows_its_parts_and_hides_the_styles() {
    let mut runtime = preview();
    open_card(&mut runtime);
    for key in [
        "profile-editor",
        "profile-editor/name",
        "profile-editor/pronouns",
        "profile-editor/bio",
        "profile-editor/status",
        "profile-editor/styles",
        "profile-editor/tile-style",
    ] {
        assert!(runtime.find(key).is_some(), "{key} shows");
    }
    // A pair of tiles shares the column's width.
    let elements = runtime.elements();
    let [avatar, decoration] = ["tile-avatar", "tile-decoration"].map(|tile| {
        let key = format!("profile-editor/{tile}");
        let tile = elements.iter().find(|e| e.key.as_deref() == Some(&key));
        tile.expect("a tile").rect
    });
    assert_eq!(avatar[2], decoration[2]);
    assert!(avatar[0] + avatar[2] < decoration[0]);
    press(&mut runtime, "profile-editor/hide-styles");
    assert!(runtime.find("profile-editor/styles").is_none());
    press(&mut runtime, "profile-editor/show-styles");
    assert!(runtime.find("profile-editor/styles").is_some());
    escape(&mut runtime);
    assert!(runtime.state.client.app.state.profile_editor.is_none());
    assert!(runtime.find("profile-editor").is_none());
}

#[test]
fn the_card_says_the_status_already_set() {
    let mut runtime = preview();
    runtime.state.client.app.state.discord_mut().custom_status =
        Some(icebreak_model::chat::CustomStatus {
            text: "gone fishing".into(),
            ..Default::default()
        });
    open_card(&mut runtime);
    let label = |runtime: &Runtime<Window>| {
        let elements = runtime.elements();
        let status = elements
            .iter()
            .find(|element| element.key.as_deref() == Some("profile-editor/status"));
        status.and_then(|status| status.label.as_deref().map(str::to_owned))
    };
    assert_eq!(label(&runtime).as_deref(), Some("Change custom status"));
}

#[test]
fn a_press_on_the_cards_own_ground_leaves_it_open() {
    let mut runtime = preview();
    open_card(&mut runtime);
    let [x, y, w, _] = runtime
        .elements()
        .iter()
        .find(|element| element.key.as_deref() == Some("profile-editor/scroll"))
        .expect("the card")
        .rect;
    let (x, y) = (x + w - 4.0, y + 130.0);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    settle(&mut runtime);
    assert!(runtime.state.client.app.state.profile_editor.is_some());
}

#[test]
fn a_change_asks_to_save_and_undo_puts_it_back() {
    let mut runtime = preview();
    open_card(&mut runtime);
    assert!(runtime.find("profile-editor/bar/save").is_none());
    runtime
        .state
        .client
        .app
        .state
        .profile_editor
        .as_mut()
        .unwrap()
        .name = "Ann".into();
    settle(&mut runtime);
    assert!(runtime.find("profile-editor/bar/save").is_some());
    press(&mut runtime, "profile-editor/bar/reset");
    let state = &runtime.state.client.app.state;
    assert_eq!(state.profile_editor.as_ref().unwrap().name, "");
}

#[test]
fn the_name_style_window_applies_its_choice() {
    let mut runtime = preview();
    open_card(&mut runtime);
    press(&mut runtime, "profile-editor/tile-style");
    assert!(runtime.find("name-style").is_some());
    assert!(runtime.find("name-style/handle/1").is_none());
    press(&mut runtime, "name-style/effect/2");
    assert!(runtime.find("name-style/handle/1").is_some());
    press(&mut runtime, "name-style/font/12");
    press(&mut runtime, "name-style/apply");
    assert!(runtime.find("name-style").is_none());
    let core = runtime
        .state
        .client
        .app
        .state
        .profile_editor
        .as_ref()
        .unwrap();
    assert_eq!((core.name_font, core.name_effect), (Some(12), 2));
    // Escape closes the window before the card.
    press(&mut runtime, "profile-editor/tile-style");
    escape(&mut runtime);
    assert!(runtime.find("name-style").is_none());
    assert!(runtime.find("profile-editor").is_some());
}

#[test]
fn settings_profiles_opens_the_editor_and_switches_tabs() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.preview = false;
        state.primary_mut().signed_in = Some("me".into());
        state.discord_mut().user = Some("100".into());
    }
    runtime.state.open_settings_on(Section::Profiles);
    settle(&mut runtime);
    assert!(runtime.find("profiles/tab/main").is_some());
    assert!(
        runtime
            .state
            .client
            .app
            .state
            .profile_editor
            .as_ref()
            .is_some_and(|core| core.page)
    );
    press(&mut runtime, "profiles/tab/servers");
    assert!(runtime.find("profiles/server").is_some());
    assert!(runtime.state.client.app.state.profile_editor.is_none());
}

#[test]
fn on_a_phone_the_preview_is_over_the_form() {
    let mut runtime = super::mobile_nav::phone();
    {
        let state = &mut runtime.state.client.app.state;
        state.preview = false;
        state.primary_mut().signed_in = Some("me".into());
        state.discord_mut().user = Some("100".into());
    }
    runtime.state.open_settings_on(Section::Profiles);
    runtime.state.mobile.detail = true;
    settle(&mut runtime);
    let rect = |key: &str| {
        let elements = runtime.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("no {key}")).rect
    };
    let [_, y, wide, tall] = rect("profile-editor/preview");
    let name = rect("profile-editor/name");
    assert!(y + tall <= name[1], "it covers the form");
    assert_eq!(wide, name[2], "both are as wide as the page");
}

/// Without Nitro, what it sets is greyed with a line saying so, and
/// pressing it sends nothing anywhere: no offer, no page to buy it.
#[test]
fn without_nitro_locked_controls_say_so_and_offer_nothing() {
    let mut runtime = preview();
    open_card(&mut runtime);
    for premium in [0, 1] {
        let editor = runtime
            .state
            .client
            .app
            .state
            .profile_editor
            .as_mut()
            .unwrap();
        editor.premium = premium;
        editor.server = Some("discord:10".into());
        settle(&mut runtime);
        assert!(runtime.find("profile-editor/needs-nitro").is_some());
        assert!(runtime.find("profile-editor/nitro-button").is_none());
        press(&mut runtime, "profile-editor/avatar");
        assert!(runtime.find("profile-editor").is_some(), "still open");
        press(&mut runtime, "profile-editor/banner");
        assert!(runtime.state.client.take_open_urls().is_empty());
        assert!(runtime.find("profile-editor").is_some(), "still open");
    }
    let editor = runtime
        .state
        .client
        .app
        .state
        .profile_editor
        .as_mut()
        .unwrap();
    editor.server = None;
    settle(&mut runtime);
    assert!(runtime.find("profile-editor/style-nitro").is_some());
    assert!(runtime.find("profile-editor/banner-nitro").is_some());
    press(&mut runtime, "profile-editor/tile-style");
    assert!(runtime.find("name-style").is_none(), "locked");
}

#[test]
fn with_nitro_nothing_says_it_needs_it() {
    let mut runtime = preview();
    open_card(&mut runtime);
    for key in [
        "profile-editor/needs-nitro",
        "profile-editor/style-nitro",
        "profile-editor/banner-nitro",
    ] {
        assert!(runtime.find(key).is_none(), "{key}");
    }
}
