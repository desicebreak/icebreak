//! Headless tests for account popover, Quick Switcher (Ctrl+K), Settings modal,
//! and layout.toml preference persistence.

use icebreak_rune_settings::keybinds::WindowKeybinds;
use icebreak_themes::theme::BUILT_IN;
use rune::{Key, KeyEvent, Mods};

use super::{press, preview, signed_out_in};
use icebreak_rune_kit::look::Look;

fn key(runtime: &mut rune::Runtime<crate::window::Window>, key: Key, mods: Mods) {
    runtime.key(KeyEvent { key, mods });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn quick_switcher_opens_with_ctrl_k_navigates_and_closes() {
    let mut runtime = preview();
    let initial = runtime
        .state
        .client
        .state()
        .selected
        .clone()
        .expect("open room");

    key(
        &mut runtime,
        Key::Text("k".into()),
        Mods {
            cmd: true,
            ctrl: true,
            ..Default::default()
        },
    );
    assert!(runtime.state.client.state().switcher.is_some());
    assert!(runtime.find("switcher").is_some(), "switcher opens");

    key(&mut runtime, Key::Down, Mods::default());
    assert!(
        runtime.state.switcher.chosen <= runtime.state.client.state().switcher_places().len(),
        "selection stays in bounds"
    );

    key(&mut runtime, Key::Escape, Mods::default());
    assert!(runtime.state.client.state().switcher.is_none());
    assert!(runtime.find("switcher").is_none());

    // Open again via Ctrl+K, search for another room, and jump with Enter.
    key(
        &mut runtime,
        Key::Text("k".into()),
        Mods {
            cmd: true,
            ctrl: true,
            ..Default::default()
        },
    );
    let (other_id, other_name) = runtime
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| r.id != initial && !r.voice)
        .map(|r| (r.id.clone(), r.name.clone()))
        .expect("another preview room");
    press(&mut runtime, "switcher/input");
    runtime.paste(&other_name);
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.find(&format!("switcher/item/{other_id}")).is_some(),
        "filtered room shows in switcher"
    );
    key(&mut runtime, Key::Enter, Mods::default());
    assert!(runtime.state.client.state().switcher.is_none());
    assert_eq!(
        runtime.state.client.state().selected.as_deref(),
        Some(other_id.as_str())
    );
}

#[test]
fn account_popover_opens_and_closes_on_escape() {
    let mut runtime = preview();
    press(&mut runtime, "account/card");
    assert!(runtime.state.account_ui.open);
    assert!(runtime.find("account/popover").is_some());
    press(&mut runtime, "account/status-row");
    assert!(runtime.find("account/status/online").is_some());
    assert!(runtime.find("account/status/dnd").is_some());

    key(&mut runtime, Key::Escape, Mods::default());
    assert!(!runtime.state.account_ui.open);
    assert!(runtime.find("account/popover").is_none());
}

#[test]
fn settings_persists_theme_and_toggles_preserving_unknown_layout_keys() {
    let runtime = preview();
    let root = runtime.state.client.root().to_path_buf();

    // Seed an unrelated Iced key in layout.toml before opening Settings.
    let layout_path = root.join(icebreak_core::layout_file::LAYOUT);
    std::fs::create_dir_all(&root).expect("temp dir");
    std::fs::write(&layout_path, "zoom = 1.25\n").expect("seed layout.toml");

    // Re-open window against the same data folder so Prefs loads the seeded file.
    let mut runtime = signed_out_in(root.clone());
    press(&mut runtime, "signin/preview");

    // Open Settings via Ctrl+,
    key(
        &mut runtime,
        Key::Text(",".into()),
        Mods {
            cmd: true,
            ctrl: true,
            ..Default::default()
        },
    );
    assert!(runtime.state.settings.open);
    assert!(runtime.find("settings").is_some());

    // Switch to Appearance and pick a different built-in theme + Compact mode.
    super::settings_catalog::tap(&mut runtime, "settings/nav/appearance");
    let target_theme = BUILT_IN
        .iter()
        .find(|b| b.id != "bonfire")
        .expect("second built-in theme")
        .id;
    super::settings_catalog::tap(&mut runtime, &format!("settings/theme/{target_theme}"));
    assert_eq!(runtime.state.prefs.theme.as_deref(), Some(target_theme));
    let expected = Look::from_id(Some(target_theme)).1;
    assert_eq!(runtime.state.look.chat, expected.chat);

    super::settings_catalog::tap(&mut runtime, "settings/nav/accessibility");
    super::settings_catalog::tap(&mut runtime, "settings/chat-display/1");
    assert!(runtime.state.prefs.message_display_compact);

    // Switch to Advanced and enable Developer Mode.
    super::settings_catalog::tap(&mut runtime, "settings/nav/advanced");
    super::settings_catalog::tap(&mut runtime, "settings/developer-mode");
    assert!(runtime.state.prefs.developer_mode);

    // The GPU draws by default; software rendering is kept for the next start.
    assert!(runtime.state.gpu && !runtime.state.prefs.software_rendering);
    press(&mut runtime, "settings/gpu-rendering");
    assert!(runtime.state.prefs.software_rendering);
    assert!(runtime.state.gpu, "this start keeps its renderer");

    // Verify layout.toml kept the unknown Iced key alongside our new values.
    let raw: toml::Table =
        toml::from_str(&std::fs::read_to_string(&layout_path).expect("read layout.toml"))
            .expect("valid toml");
    assert_eq!(raw.get("zoom").and_then(|v| v.as_float()), Some(1.25));
    assert_eq!(
        raw.get("theme").and_then(|v| v.as_str()),
        Some(target_theme)
    );
    assert_eq!(
        raw.get("message_display_compact").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        raw.get("developer_mode").and_then(|v| v.as_bool()),
        Some(true)
    );

    // A fresh Window picks up the saved theme and flags on startup.
    let reloaded = signed_out_in(root.clone());
    assert_eq!(reloaded.state.prefs.theme.as_deref(), Some(target_theme));
    assert!(reloaded.state.prefs.message_display_compact);
    assert!(reloaded.state.prefs.developer_mode);
    assert!(reloaded.state.prefs.software_rendering);

    // Close Settings on Escape.
    key(&mut runtime, Key::Escape, Mods::default());
    assert!(!runtime.state.settings.open);
    assert!(runtime.find("settings").is_none());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sounds_and_streamer_mode_settings_persist_and_preserve_unknown_keys() {
    let runtime = preview();
    let root = runtime.state.client.root().to_path_buf();
    let layout_path = root.join(icebreak_core::layout_file::LAYOUT);
    std::fs::create_dir_all(&root).expect("temp dir");
    std::fs::write(&layout_path, "[streamer_mode]\npeek = false\n").expect("seed layout");

    let mut runtime = signed_out_in(root.clone());
    press(&mut runtime, "signin/preview");
    runtime.state.open_settings();
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    // Sounds page: pick Felt, adjust master volume, enable per-sound adjustment.
    super::settings_catalog::tap(&mut runtime, "settings/nav/sounds");
    super::settings_catalog::tap(&mut runtime, "settings/sound-set/1");
    assert_eq!(
        runtime.state.prefs.sounds.sound_set,
        icebreak_audio::sounds::SoundSet::Felt
    );
    // The middle of its slider is 100%, and an arrow key takes 5% off.
    super::settings_catalog::tap(&mut runtime, "settings/sound-volume/slider");
    assert_eq!(runtime.state.prefs.sounds.sound_volume, Some(100));
    let mut key = |key| {
        runtime.key(rune::KeyEvent {
            key,
            mods: rune::Mods::default(),
        });
        runtime.frame(1.0 / 60.0);
        let slider = Some("settings/sound-volume/slider");
        let mut elements = runtime.elements().into_iter();
        elements.any(|e| e.focused && e.key.as_deref() == slider)
    };
    assert!((0..200).any(|_| key(rune::Key::Tab)), "Tab reaches it");
    key(rune::Key::Left);
    assert_eq!(runtime.state.prefs.sounds.sound_volume, Some(95));
    super::settings_catalog::tap(&mut runtime, "settings/custom-sound-set");
    assert!(runtime.state.prefs.sounds.custom_sound_set);
    super::settings_catalog::tap(&mut runtime, "settings/adjust-each-sound");
    assert!(runtime.state.prefs.sounds.adjust_each_sound);
    super::settings_catalog::tap(&mut runtime, "settings/sound/join/volume/down");
    assert_eq!(
        runtime
            .state
            .prefs
            .sounds
            .each_sound
            .get(&icebreak_audio::sounds::Sound::Join),
        Some(&90)
    );

    // Streamer Mode page: enable, silence sounds & notifications.
    super::settings_catalog::tap(&mut runtime, "settings/nav/streamer-mode");
    press(&mut runtime, "settings/streamer-on");
    press(&mut runtime, "settings/streamer-silence-sounds");
    press(&mut runtime, "settings/streamer-silence-notifications");
    assert!(runtime.state.prefs.streamer.on);
    assert!(runtime.find("settings/streamer-active").is_some());

    // ToggleStreamerMode keybind turns it back off.
    runtime
        .state
        .keybind_toggled_for_test(icebreak_protocol::keybinds::Action::ToggleStreamerMode);
    assert!(!runtime.state.prefs.streamer.on);

    // Unknown streamer_mode keys survive persistence.
    let raw: toml::Table =
        toml::from_str(&std::fs::read_to_string(&layout_path).expect("read layout.toml"))
            .expect("valid toml");
    assert_eq!(raw.get("sound_set").and_then(|v| v.as_str()), Some("felt"));
    assert_eq!(
        raw.get("sound_volume").and_then(|v| v.as_integer()),
        Some(95)
    );
    assert_eq!(
        raw.get("custom_sound_set").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        raw["streamer_mode"].get("peek").and_then(|v| v.as_bool()),
        Some(false)
    );
    assert_eq!(
        raw["streamer_mode"]
            .get("silence_notifications")
            .and_then(|v| v.as_bool()),
        Some(true)
    );

    let _ = std::fs::remove_dir_all(&root);
}
