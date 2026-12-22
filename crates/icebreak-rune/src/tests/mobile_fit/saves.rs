//! What a phone's file handles, permissions and narrow pages change: saves to
//! a place with no path, the microphone asked for before it opens, and a
//! link's address shown before it opens, wherever the link was.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use icebreak_app_state::{Action, ProfileView};
use icebreak_model::chat::Profile;
use icebreak_protocol::{
    chat::{Event, MediaEvent},
    desktop::Heard,
};
use icebreak_rune_kit::{dialogs::Ask, pump::Inbound, ui::settings::Section};
use rune::{FileHandle, Key, KeyEvent, Mods, Runtime};

use super::{conversation, inside, past_the_sides, phone, press, reach, room, settle};
use crate::{
    desktop::{Around, WindowDesktop},
    tests::{permissions::Phone, preview, settings_catalog::tap},
    window::Window,
};

/// Frames until `done`, which waits on work off the window's thread.
fn until(runtime: &mut Runtime<Window>, done: impl Fn(&Window) -> bool) {
    for _ in 0..300 {
        runtime.frame(1.0 / 60.0);
        if done(&runtime.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("it never happened");
}

/// Asks where to save an attachment, and picks `chosen`.
fn save_to(runtime: &mut Runtime<Window>, chosen: &FileHandle) {
    runtime.state.ask(Ask::SaveAttachment {
        item: "$message".into(),
        index: 0,
        name: chosen.name().to_owned(),
    });
    settle(runtime);
    runtime
        .resolve_file_dialog_handles(Some(vec![chosen.clone()]))
        .expect("the save dialog shows");
    settle(runtime);
}

/// The backend's answer for the save it was given, through the pump.
fn saved(runtime: &mut Runtime<Window>, result: Result<(), &'static str>) {
    let held = runtime.state.saves_waiting().next().expect("a save waits");
    let name = held
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    let room = room(runtime);
    let send = runtime.state.pump.sender().expect("the window runs");
    send(Inbound::Events(vec![Event::Media(MediaEvent::Saved {
        room,
        name,
        result,
    })]));
}

#[test]
fn an_attachment_is_saved_to_a_place_with_no_path() {
    let mut runtime = phone();
    conversation(&mut runtime);
    let chosen = FileHandle::from_bytes("photo.png", Vec::new());
    assert!(chosen.path().is_none());
    save_to(&mut runtime, &chosen);
    let held = runtime.state.saves_waiting().next().unwrap().to_owned();
    std::fs::write(&held, b"the picture").expect("the backend writes there");
    saved(&mut runtime, Ok(()));
    until(&mut runtime, |w| {
        w.client.state().notice.as_deref() == Some("Saved photo.png.")
    });
    assert_eq!(chosen.read_bytes().unwrap(), b"the picture");
    assert!(!held.exists(), "the copy is gone");
    assert!(runtime.state.saves_waiting().next().is_none());
}

#[test]
fn a_save_that_failed_says_so_and_leaves_the_place_alone() {
    let mut runtime = phone();
    conversation(&mut runtime);
    let chosen = FileHandle::from_bytes("photo.png", b"as it was".to_vec());
    save_to(&mut runtime, &chosen);
    saved(&mut runtime, Err("The download failed."));
    until(&mut runtime, |w| {
        w.client.state().notice.as_deref() == Some("The download failed.")
    });
    assert_eq!(chosen.read_bytes().unwrap(), b"as it was");
}

#[test]
fn a_theme_is_exported_to_a_place_with_no_path() {
    let mut runtime = preview();
    runtime.state.open_settings();
    runtime.invalidate();
    tap(&mut runtime, "settings/nav/appearance");
    tap(&mut runtime, "settings/theme/new");
    tap(&mut runtime, "settings/theme-editor/export");
    let chosen = FileHandle::from_bytes("mine.icebreak-theme.toml", Vec::new());
    runtime
        .resolve_file_dialog_handles(Some(vec![chosen.clone()]))
        .expect("the save dialog shows");
    until(&mut runtime, |_| !chosen.read_bytes().unwrap().is_empty());
    let file = String::from_utf8(chosen.read_bytes().unwrap()).expect("a theme is text");
    assert!(file.contains("version = "), "{file}");
    let note = runtime.state.areas.themes.note.clone();
    assert_eq!(
        note,
        Some(("Exported to mine.icebreak-theme.toml.".to_owned(), false))
    );
}

/// A phone that hasn't allowed the microphone.
fn refusing(runtime: &mut Runtime<Window>) -> Phone {
    let phone = Phone::default();
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    phone
}

#[test]
fn a_voice_message_waits_for_the_microphone_prompt() {
    let mut runtime = preview();
    let device = refusing(&mut runtime);
    runtime.state.dispatch(Action::StartVoiceRecording);
    assert_eq!(device.asked.load(Ordering::Relaxed), 1);
    assert!(runtime.state.client.state().voice_recording.is_none());
}

#[test]
fn the_mic_test_waits_for_the_microphone_prompt() {
    let mut runtime = preview();
    let device = refusing(&mut runtime);
    runtime.state.open_settings();
    settle(&mut runtime);
    runtime.state.settings.section = Section::Voice;
    settle(&mut runtime);
    assert_eq!(
        device.asked.load(Ordering::Relaxed),
        0,
        "showing the page asks nothing"
    );
    assert!(runtime.state.areas.settings.gate.is_none());

    tap(&mut runtime, "settings/mic-test");
    assert_eq!(device.asked.load(Ordering::Relaxed), 1);
    assert!(!runtime.state.areas.settings.mic_test.testing);

    device.allowed.store(true, Ordering::Relaxed);
    runtime.state.heard(Heard::Microphone(true));
    assert!(runtime.state.areas.settings.mic_test.testing);
}

/// A link whose text shows another site than it goes to, with a long
/// address.
const MASKED: &str = "icebreak:leave-as/paypal.com/https://evil.example.org/a/very/long/path/that/goes/on/and/on/and/on/well/past/the/edge/of/any/phone?with=a&query=too";

#[test]
fn a_links_question_shows_over_a_panel_with_its_whole_address() {
    let mut runtime = phone();
    conversation(&mut runtime);
    // A profile takes the page, as a link in it would be tapped from.
    runtime.state.client.app.state.profile = Some(Arc::new(ProfileView {
        profile: Profile {
            id: "2".into(),
            name: "Bea".into(),
            handle: "bea".into(),
            ..Default::default()
        },
        large: false,
        ..Default::default()
    }));
    settle(&mut runtime);
    for close in ["leaving/cancel", "Escape"] {
        runtime.state.leaving = Some(MASKED.into());
        settle(&mut runtime);
        let card = super::rect(&runtime, "leaving").expect("the question shows");
        assert!(inside(card), "{card:?}");
        assert_eq!(past_the_sides(&runtime), Vec::<String>::new());
        let address = runtime
            .elements()
            .into_iter()
            .find(|element| {
                element
                    .text
                    .as_deref()
                    .is_some_and(|text| text.starts_with("https://evil.example.org"))
            })
            .expect("the address shows");
        let [width, height] = address.text_size.expect("the address is text");
        assert!(width <= address.rect[2] + 0.5, "cut off: {address:?}");
        assert!(height > 20.0, "wrapped over lines: {address:?}");
        reach(&mut runtime, "leaving/open").unwrap();
        if close == "Escape" {
            runtime.key(KeyEvent {
                key: Key::Escape,
                mods: Mods::default(),
            });
            settle(&mut runtime);
        } else {
            press(&mut runtime, close);
        }
        assert!(runtime.state.leaving.is_none(), "{close} closes it");
        assert!(runtime.state.client.state().profile.is_some());
    }
}

#[test]
fn a_dialog_stays_above_the_keyboard() {
    let mut runtime = phone();
    runtime.set_safe_area([47.0, 0.0, 34.0, 0.0]);
    runtime.set_keyboard_inset(336.0);
    runtime.state.client.app.state.join = Some(Default::default());
    settle(&mut runtime);
    let card = super::rect(&runtime, "server/join-modal").expect("the dialog shows");
    assert!(card[1] >= 47.0, "below the status bar: {card:?}");
    assert!(
        card[1] + card[3] <= 844.0 - 336.0,
        "above the keyboard: {card:?}"
    );
}
