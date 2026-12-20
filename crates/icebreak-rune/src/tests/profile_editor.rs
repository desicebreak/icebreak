//! The profile editor: the card over the window, Settings' Profiles page
//! and the Display Name Style window.

use crate::view::settings::WindowSettings;
use icebreak_core::application::ProfileEditor;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::{view::settings::Section, window::Window};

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
    state.discord_user = Some("100".into());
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
    press(&mut runtime, "profile-editor/hide-styles");
    assert!(runtime.find("profile-editor/styles").is_none());
    press(&mut runtime, "profile-editor/show-styles");
    assert!(runtime.find("profile-editor/styles").is_some());
    escape(&mut runtime);
    assert!(runtime.state.client.app.state.profile_editor.is_none());
    assert!(runtime.find("profile-editor").is_none());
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
        state.account = Some("me".into());
        state.discord_user = Some("100".into());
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
