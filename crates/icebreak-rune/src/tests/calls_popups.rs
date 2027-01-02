//! Headless tests for the call's dock, device menus and More Options.

use std::sync::Arc;

use icebreak_app_state::Action;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

/// The preview, in a Discord voice channel's call.
fn in_call() -> Runtime<Window> {
    let mut runtime = preview();
    let room = {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        let room = state
            .rooms
            .iter_mut()
            .find(|r| r.voice)
            .expect("preview has a voice channel");
        Arc::make_mut(room).network = icebreak_model::network::Network::Discord;
        room.id.clone()
    };
    runtime.state.dispatch(Action::Open(room));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "stage/join");
    runtime
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn the_input_menu_opens_lists_devices_and_closes_on_escape() {
    let mut runtime = in_call();
    press(&mut runtime, "account/mic-options");
    assert!(runtime.find("call/popup").is_some(), "the menu opens");
    assert!(runtime.find("call/input-level").is_some());
    press(&mut runtime, "call/device-list");
    assert!(runtime.find("call/device-side").is_some());
    escape(&mut runtime);
    assert!(
        runtime.find("call/popup").is_some(),
        "the choices close first"
    );
    escape(&mut runtime);
    assert!(runtime.find("call/popup").is_none(), "Escape closes it");
    press(&mut runtime, "account/headphones-options");
    assert!(runtime.find("call/output-volume").is_some());
    press(&mut runtime, "account/headphones-options");
    assert!(
        runtime.find("call/popup").is_none(),
        "a second click closes"
    );
}

#[test]
fn more_options_toggles_the_tiles_shown() {
    let mut runtime = in_call();
    press(&mut runtime, "stage/more");
    assert!(runtime.find("call/grid-view").is_some());
    press(&mut runtime, "call/own-camera");
    assert!(runtime.state.areas.calls.hide_own_camera);
    press(&mut runtime, "call/non-video");
    assert!(runtime.state.areas.calls.hide_non_video);
    escape(&mut runtime);
    assert!(runtime.find("call/popup").is_none());
}

#[test]
fn the_dock_toggles_noise_suppression_and_lists_people() {
    let mut runtime = in_call();
    let before = runtime.state.prefs.voice.noise_suppression;
    // The dock's button shows only in a Discord call; its toggle is the same.
    icebreak_rune_calls::call::popups::device::toggle_noise(&mut runtime.state);
    assert_ne!(runtime.state.prefs.voice.noise_suppression, before);
    icebreak_rune_calls::call::popups::device::toggle_noise(&mut runtime.state);
    assert_eq!(runtime.state.prefs.voice.noise_suppression, before);
    runtime.state.prefs.set_value("dock_people", &true);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("voice/dock").is_some());
}

#[test]
fn a_watched_stream_opens_its_stats_in_full_screen_too() {
    use icebreak_model::voice::{Link, LinkStats, WatchStats, Watching};
    let mut runtime = in_call();
    let voice = &mut runtime.state.client.app.state.voice;
    voice.phase = icebreak_model::voice::Phase::Connected;
    let mut person = voice.participants[0].clone();
    person.id = "friend".into();
    person.user = "friend".into();
    person.local = false;
    person.streaming = true;
    let (id, name) = (person.id.clone(), person.user.clone());
    voice.participants.push(person);
    voice.watching = vec![Watching {
        user: id.clone(),
        name,
        opening: false,
        undecodable: false,
        frames: None,
        viewers: vec![],
    }];
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("stage/stats").is_none(), "nothing measured");

    runtime.state.client.app.state.voice.link = Some(Link::new(|| LinkStats {
        watching: Some(WatchStats::default()),
        ..LinkStats::default()
    }));
    runtime.state.areas.calls.focus = Some(icebreak_rune_kit::ui::call::Focus::Stream(id));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    for full in [false, true] {
        if full {
            press(&mut runtime, "stage/full");
            assert!(runtime.find("voice/full").is_some());
        }
        press(&mut runtime, "stage/stats");
        assert!(runtime.find("call/link-rows").is_some(), "full: {full}");
        // Pressed where it's drawn, so nothing lies over it.
        press(&mut runtime, "call/link-connection");
        assert!(runtime.find("call/link-rows").is_none(), "full: {full}");
        escape(&mut runtime);
        assert!(runtime.find("call/popup").is_none());
    }
}

#[test]
fn alone_in_a_voice_channel_the_stage_says_nothing() {
    let mut runtime = in_call();
    let voice = &mut runtime.state.client.app.state.voice;
    voice.participants.truncate(1);
    assert_eq!(voice.participants.len(), 1);
    assert_eq!(
        icebreak_rune_calls::call::stage::description(&runtime.state),
        ""
    );
}
