//! Keybinds: recording push to talk's keys and a keybind's, the Keybinds
//! page, and the desktop's watcher hearing a toggle.

use crate::keybinds_heard::WindowKeybindsHeard;
use icebreak_rune_settings::keybinds::WindowKeybinds;
use std::sync::{Arc, Mutex};

use icebreak_protocol::{
    desktop::{Desktop, Toggled},
    keybinds::{Action, Status, Watched},
    runtime::BackgroundRuntime,
};
use rune::{Key as Logical, KeyEvent, Mods, PhysicalInput, PhysicalKeyCode as Code, Runtime};

use super::{press, preview};
use crate::{desktop::Around, window::Window};
use icebreak_rune_kit::prefs::Prefs;

/// A key going down or up as the window's host sends it: by where it
/// sits, with what it types, if anything.
fn key(runtime: &mut Runtime<Window>, code: Code, pressed: bool) {
    let input = PhysicalInput::Key {
        key: code,
        mods: Mods::default(),
        pressed,
        repeat: false,
        text: None,
        consumed_mods: Mods::default(),
    };
    let typed = match code {
        Code::KeyV => Some('v'),
        Code::KeyM => Some('m'),
        _ => None,
    };
    let logical = match code {
        Code::Escape => Some(Logical::Escape),
        _ => typed.map(|char| Logical::Text(char.to_string())),
    };
    match logical {
        Some(key) => {
            let event = KeyEvent {
                key,
                mods: Mods::default(),
            };
            runtime.physical_key_input(input, event, typed);
        }
        None => runtime.physical_input(input),
    }
    runtime.frame(1.0 / 60.0);
}

fn settings(runtime: &mut rune::Runtime<Window>, section: &str) {
    runtime.state.open_settings();
    runtime.invalidate();
    super::settings_catalog::tap(runtime, &format!("settings/nav/{section}"));
}

#[test]
fn push_to_talk_records_its_keys_once_all_are_up() {
    let mut runtime = preview();
    settings(&mut runtime, "voice");
    super::settings_catalog::tap(&mut runtime, "settings/input-mode/1");
    assert!(runtime.state.prefs.voice.push_to_talk());
    super::settings_catalog::tap(&mut runtime, "settings/keybind/talk/record");
    assert!(runtime.state.keybinds.recording.is_some());

    key(&mut runtime, Code::ControlLeft, true);
    key(&mut runtime, Code::KeyV, true);
    key(&mut runtime, Code::KeyV, false);
    assert!(
        runtime.state.keybinds.recording.is_some(),
        "Ctrl is still down"
    );
    key(&mut runtime, Code::ControlLeft, false);
    let window = &runtime.state;
    assert!(window.keybinds.recording.is_none());
    let name = window
        .prefs
        .voice
        .push_to_talk_key
        .as_ref()
        .map(|keys| keys.name());
    assert_eq!(name.as_deref(), Some("Ctrl + V"));

    let kept = Prefs::load(runtime.state.client.root());
    assert!(kept.voice.push_to_talk());
    assert_eq!(
        kept.voice.push_to_talk_key,
        runtime.state.prefs.voice.push_to_talk_key
    );
}

#[test]
fn escape_alone_stops_recording_without_keys() {
    let mut runtime = preview();
    settings(&mut runtime, "voice");
    super::settings_catalog::tap(&mut runtime, "settings/input-mode/1");
    super::settings_catalog::tap(&mut runtime, "settings/keybind/talk/record");
    key(&mut runtime, Code::Escape, true);
    assert!(runtime.state.keybinds.recording.is_none());
    assert!(
        runtime.state.settings.open,
        "the recording took Escape, not Settings"
    );
    assert!(runtime.state.prefs.voice.push_to_talk_key.is_none());
}

#[test]
fn a_keybind_is_added_given_an_action_and_keys_and_removed() {
    let mut runtime = preview();
    settings(&mut runtime, "keybinds");
    press(&mut runtime, "settings/keybind/add");
    let id = runtime.state.prefs.voice.keybinds[0].id;
    press(&mut runtime, &format!("settings/keybind/{id}/ToggleMute"));
    press(&mut runtime, &format!("settings/keybind/{id}/record"));
    key(&mut runtime, Code::KeyM, true);
    key(&mut runtime, Code::KeyM, false);
    let binding = &runtime.state.prefs.voice.keybinds[0];
    assert_eq!(binding.action, Action::ToggleMute);
    assert_eq!(
        binding.keys.as_ref().map(|keys| keys.name()).as_deref(),
        Some("M")
    );
    assert_eq!(runtime.state.prefs.voice.watched().len(), 1);

    runtime.invalidate();
    press(&mut runtime, &format!("settings/keybind/{id}/enabled"));
    assert!(!runtime.state.prefs.voice.keybinds[0].enabled);
    press(&mut runtime, &format!("settings/keybind/{id}/remove"));
    assert!(runtime.state.prefs.voice.keybinds.is_empty());
    assert!(
        Prefs::load(runtime.state.client.root())
            .voice
            .keybinds
            .is_empty()
    );
}

/// A desktop whose watcher is kept, to press its toggles.
#[derive(Clone, Default)]
struct Watcher(Arc<Mutex<Option<Watch>>>);

type Watch = (Vec<Watched>, Toggled);

impl Desktop for Watcher {
    fn watch_keybinds(
        &self,
        watched: Vec<Watched>,
        _: &BackgroundRuntime,
        toggled: Toggled,
        _: Box<dyn Fn(Status) + Send + Sync>,
    ) -> Option<Box<dyn std::any::Any>> {
        *self.0.lock().unwrap() = Some((watched, toggled));
        Some(Box::new(()))
    }
}

#[test]
fn a_toggle_the_desktop_hears_reaches_the_window() {
    let mut runtime = preview();
    let watcher = Watcher::default();
    runtime.state.around = Around::for_tests(Arc::new(watcher.clone()));
    let id = runtime.state.prefs.add_keybind();
    runtime.state.prefs.change_keybind(id, |binding| {
        binding.action = Action::ToggleVoiceMode;
        binding.keys = icebreak_protocol::keybinds::Shortcut::new(vec![
            icebreak_rune_settings::keybinds::recorded_key(Code::KeyT, None).unwrap(),
        ]);
    });
    runtime.state.watch_keybinds();
    let (watched, toggled) = watcher.0.lock().unwrap().take().expect("watched");
    assert_eq!(watched[0].action, Action::ToggleVoiceMode);
    assert!(!runtime.state.prefs.voice.push_to_talk());
    toggled(Action::ToggleVoiceMode);
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.state.prefs.voice.push_to_talk(),
        "the mode switched"
    );
}

/// A desktop that keeps the keys the window tells it of.
#[derive(Clone, Default)]
struct Keys(Arc<Mutex<Vec<Told>>>);

/// A key by its scan code, going down or up; none for the focus going.
type Told = (Option<u32>, bool);

impl Desktop for Keys {
    fn window_key(&self, scancode: Option<u32>, pressed: bool) {
        self.0.lock().unwrap().push((scancode, pressed));
    }
}

#[test]
fn keys_typed_in_the_composer_reach_the_keybinds_too() {
    let mut runtime = preview();
    let keys = Keys::default();
    runtime.state.around = Around::for_tests(Arc::new(keys.clone()));
    let id = runtime.state.prefs.add_keybind();
    runtime.state.prefs.change_keybind(id, |binding| {
        binding.action = Action::ToggleMute;
        binding.keys = icebreak_protocol::keybinds::Shortcut::new(vec![
            icebreak_rune_settings::keybinds::recorded_key(Code::KeyM, None).unwrap(),
        ]);
    });
    runtime.state.watch_keybinds();
    assert!(!runtime.state.keybinds.watched.is_empty());
    press(&mut runtime, "composer");

    key(&mut runtime, Code::ControlRight, true);
    key(&mut runtime, Code::ControlRight, false);
    key(&mut runtime, Code::KeyM, true);
    key(&mut runtime, Code::KeyM, false);
    runtime.state.keys_lost();
    let code = |code| recorded_key_code(code);
    assert_eq!(
        *keys.0.lock().unwrap(),
        [
            (code(Code::ControlRight), true),
            (code(Code::ControlRight), false),
            (code(Code::KeyM), true),
            (code(Code::KeyM), false),
            (None, false),
        ]
    );
    assert!(
        runtime.state.client.state().draft().contains('m'),
        "the composer still typed the key"
    );
}

fn recorded_key_code(code: Code) -> Option<u32> {
    icebreak_rune_settings::keybinds::recorded_key(code, None).map(|key| key.scancode)
}

/// Ctrl and `code` going down as the window's host sends it.
fn chord(runtime: &mut Runtime<Window>, code: Code, text: char) {
    let mods = Mods {
        cmd: true,
        ctrl: true,
        ..Mods::default()
    };
    let input = PhysicalInput::Key {
        key: code,
        mods,
        pressed: true,
        repeat: false,
        text: None,
        consumed_mods: Mods::default(),
    };
    let event = KeyEvent {
        key: Logical::Command(text),
        mods,
    };
    runtime.physical_key_input(input, event, Some(text));
    runtime.frame(1.0 / 60.0);
}

#[test]
fn a_configured_keybind_on_a_chord_wins_over_the_built_in() {
    let mut runtime = preview();
    chord(&mut runtime, Code::KeyI, 'i');
    assert!(runtime.state.inbox_ui.open, "the built-in Ctrl+I");
    chord(&mut runtime, Code::KeyI, 'i');
    assert!(!runtime.state.inbox_ui.open);

    // Ctrl+I as a keybind of the person's, once the desktop runs it.
    let id = runtime.state.prefs.add_keybind();
    runtime.state.prefs.change_keybind(id, |binding| {
        binding.action = Action::ToggleVoiceMode;
        binding.keys = icebreak_protocol::keybinds::Shortcut::new(vec![
            icebreak_rune_settings::keybinds::recorded_key(Code::ControlLeft, None).unwrap(),
            icebreak_rune_settings::keybinds::recorded_key(Code::KeyI, None).unwrap(),
        ]);
    });
    runtime.state.around = Around::for_tests(Arc::new(Keys::default()));
    runtime.state.watch_keybinds();
    runtime.state.keybinds.status = Some(Status {
        reach: icebreak_protocol::keybinds::Reach::Everywhere,
        ..Status::default()
    });
    chord(&mut runtime, Code::KeyI, 'i');
    assert!(
        !runtime.state.inbox_ui.open,
        "the keybind owns the chord, so the Inbox stays shut"
    );
}

#[test]
fn a_keybind_the_desktop_has_not_allowed_yet_leaves_the_built_in_alone() {
    let mut runtime = preview();
    let id = runtime.state.prefs.add_keybind();
    runtime.state.prefs.change_keybind(id, |binding| {
        binding.action = Action::ToggleVoiceMode;
        binding.keys = icebreak_protocol::keybinds::Shortcut::new(vec![
            icebreak_rune_settings::keybinds::recorded_key(Code::ControlLeft, None).unwrap(),
            icebreak_rune_settings::keybinds::recorded_key(Code::KeyI, None).unwrap(),
        ]);
    });
    runtime.state.around = Around::for_tests(Arc::new(Keys::default()));
    runtime.state.watch_keybinds();
    // Still asking the desktop: nothing owns the chord yet.
    runtime.state.keybinds.status = Some(Status::default());
    chord(&mut runtime, Code::KeyI, 'i');
    assert!(runtime.state.inbox_ui.open);
}
