//! What the share buttons open: Go Live's menu, and once something is shared,
//! that stream's settings.

use std::sync::{Arc, atomic::AtomicBool};

use icebreak_app_state::Action;
use icebreak_media::stream_worker::Source;
use icebreak_model::{
    frames::Frames,
    voice::{Phase, Resolution, SharePhase, Sharing, StreamAudio, StreamQuality},
};
use icebreak_rune_kit::{
    ui::{
        call::{Popup, Setting, Share},
        menu::Check,
    },
    window::Window,
};
use rune::Runtime;

use super::{press, preview};

fn pass(rt: &mut Runtime<Window>, seconds: f32) {
    rt.invalidate();
    for _ in 0..(seconds * 60.0).ceil() as usize {
        rt.frame(1.0 / 60.0);
    }
}

fn point(rt: &mut Runtime<Window>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.pointer_move(x, y);
    pass(rt, 0.3);
}

fn rect(rt: &Runtime<Window>, key: &str) -> [f32; 4] {
    rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

fn in_call() -> Runtime<Window> {
    let mut rt = preview();
    let rooms = &rt.state.client.state().rooms;
    let room = rooms.iter().find(|r| r.voice).expect("a voice room");
    let room = room.id.clone();
    rt.state.dispatch(Action::Open(room.clone()));
    let voice = &mut rt.state.client.app.state.voice;
    voice.phase = Phase::Connected;
    voice.room = Some(room);
    voice.can_share = true;
    let state = &mut rt.state.client.app.state;
    state.primary_mut().signed_in = Some("@alice:example.org".into());
    state.preview = false;
    pass(&mut rt, 0.1);
    rt
}

/// The menu as its listing leaves it, with `screens` screens and a camera.
fn listed(rt: &mut Runtime<Window>, screens: u64) {
    let titles = (1..=screens).map(|at| (format!("Screen {at}"), None));
    let share = Share {
        listing: None,
        pictures: None,
        screens: titles.collect(),
        windows: vec![],
        cameras: vec!["Webcam".into()],
        sources: (1..=screens)
            .map(Source::Display)
            .chain([Source::Camera("cam".into())])
            .collect(),
        dialog: false,
        pick: Some(0),
        quality: StreamQuality::default(),
        switching: false,
        preview_stop: Arc::new(AtomicBool::new(false)),
        audio: StreamAudio::All,
        audio_options: vec![
            (StreamAudio::Off, "No audio".into()),
            (StreamAudio::All, "All applications".into()),
        ],
        side: None,
        pending: Default::default(),
    };
    rt.state.areas.calls.share = Some(share);
    rt.state.areas.calls.popup = Some(Popup::Share);
    pass(rt, 0.3);
}

fn side(rt: &Runtime<Window>) -> Option<Setting> {
    rt.state.areas.calls.share.as_ref().and_then(|s| s.side)
}

fn share_screen(rt: &mut Runtime<Window>, source_size: (u32, u32)) {
    let voice = &mut rt.state.client.app.state.voice;
    voice.quality.fps = 60;
    voice.sharing = Some(Sharing {
        phase: SharePhase::Live,
        resolution: Resolution::P720,
        source_size: Some(source_size),
        source_title: Some("Screen 2".into()),
        gpu_encoding_fallback: false,
        frames: Arc::new(Frames::create(16, 16).unwrap()),
        viewers: vec![],
    });
    pass(rt, 0.1);
}

/// The open menu's rows, or its submenu `of`'s: their words and marks.
fn rows(rt: &Runtime<Window>, of: Option<usize>) -> Vec<(String, Check)> {
    let menu = rt.state.areas.menus.menu.as_ref().expect("a menu");
    let rows = of.map_or(&menu.rows, |at| &menu.rows[at].submenu);
    rows.iter()
        .map(|row| (row.label.to_string(), row.check))
        .collect()
}

#[test]
fn the_share_menu_shows_once_its_sources_are_listed() {
    let mut rt = in_call();
    listed(&mut rt, 2);
    let (_, still) = std::sync::mpsc::channel();
    let share = rt.state.areas.calls.share.as_mut().unwrap();
    share.listing = Some(still);
    pass(&mut rt, 0.1);
    assert!(rt.find("call/popup").is_none(), "nothing half listed");
    // A press meanwhile cancels it.
    press(&mut rt, "call/popup-backdrop");
    assert_eq!(rt.state.areas.calls.popup, None);
}

#[test]
fn the_share_menu_is_narrow_without_pictures_and_fits_the_window() {
    let mut rt = in_call();
    listed(&mut rt, 0);
    super::at_rest(&mut rt);
    assert_eq!(rect(&rt, "call/popup")[2], 240.0);
    listed(&mut rt, 12);
    super::at_rest(&mut rt);
    let menu = rect(&rt, "call/popup");
    assert_eq!(menu[2], 496.0);
    assert!(menu[1] >= 8.0, "inside the window: {menu:?}");
    let go = rect(&rt, "call/share-go");
    assert!(go[1] + go[3] <= menu[1] + menu[3], "{go:?} in {menu:?}");
}

#[test]
fn a_settings_choices_open_beside_its_row_and_close_with_the_pointer_elsewhere() {
    let mut rt = in_call();
    listed(&mut rt, 2);
    super::at_rest(&mut rt);
    let before = rect(&rt, "call/popup");
    point(&mut rt, "call/share-fps");
    assert_eq!(side(&rt), Some(Setting::FrameRate));
    let (row, list) = (rect(&rt, "call/share-fps"), rect(&rt, "call/share-side"));
    assert!(list[0] >= before[0] + before[2], "beside the menu");
    assert!(list[1] <= row[1] + 1.0, "level with its row, or higher");
    assert_eq!(rect(&rt, "call/popup"), before, "the menu stays put");
    point(&mut rt, "call/share-resolution");
    assert_eq!(side(&rt), Some(Setting::Resolution));
    // The audio's opens on a press, and pointing at it closes the other.
    point(&mut rt, "call/share-audio");
    assert_eq!(side(&rt), None);
    press(&mut rt, "call/share-audio");
    assert_eq!(side(&rt), Some(Setting::Audio));
    press(&mut rt, "call/share-audio/0");
    assert_eq!(side(&rt), None);
    let share = rt.state.areas.calls.share.as_ref().unwrap();
    assert_eq!(share.audio, StreamAudio::Off);
}

#[test]
fn while_sharing_the_button_opens_the_streams_settings() {
    let mut rt = in_call();
    share_screen(&mut rt, (1280, 720));
    press(&mut rt, "voice/share");
    pass(&mut rt, 0.3);
    let labels: Vec<String> = rows(&rt, None)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(
        labels,
        [
            "Stop Streaming",
            "Change Stream",
            "Stream Quality",
            "Share Stream Audio"
        ]
    );
    let (menu, button) = (rect(&rt, "menu/list"), rect(&rt, "voice/share"));
    assert!(menu[1] + menu[3] <= button[1], "above its button");
    let quality = rows(&rt, Some(2));
    let has = |label: &str, check| quality.contains(&(label.to_owned(), check));
    assert!(has("60 fps", Check::Radio(true)) && has("5 fps", Check::Radio(false)));
    assert!(has("720p", Check::Radio(true)) && has("Source", Check::Radio(false)));
    assert!(
        !quality.iter().any(|(label, _)| label == "1080p"),
        "no more than the source has"
    );
    // Its sound comes back as it was.
    rt.state.client.app.state.voice.stream_audio = StreamAudio::Window(42);
    pass(&mut rt, 0.1);
    assert_eq!(
        rt.state.areas.calls.last_stream_audio,
        Some(StreamAudio::Window(42))
    );
}

#[test]
fn a_limit_past_what_the_window_has_now_stays_marked() {
    let mut rt = in_call();
    share_screen(&mut rt, (640, 360));
    rt.state.client.app.state.voice.quality.fps = 24;
    press(&mut rt, "voice/share");
    let menu = rt.state.areas.menus.menu.as_ref().expect("a menu");
    let marked = |label: &str| {
        let row = menu.rows[2]
            .submenu
            .iter()
            .find(|row| row.label == label && matches!(row.check, Check::Radio(true)));
        row.unwrap_or_else(|| panic!("{label}")).disabled
    };
    assert!(marked("720p"), "it can't be chosen");
    assert!(
        !marked("Frame rate"),
        "the rate no preset has is in the field"
    );
    assert_eq!(rt.state.areas.calls.fps_typed.text, "24");
}

#[test]
fn a_frame_rate_is_typed_before_going_live_and_while_live() {
    let mut rt = in_call();
    listed(&mut rt, 2);
    let fps = |rt: &Runtime<Window>| rt.state.areas.calls.share.as_ref().unwrap().quality.fps;
    press(&mut rt, "call/share-fps");
    let (sixty, field) = (
        rect(&rt, "call/share-fps/60"),
        rect(&rt, "call/share-fps/typed"),
    );
    assert!(field[1] >= sixty[1] + sixty[3], "after 60 fps");
    press(&mut rt, "call/share-fps/typed");
    rt.ime(rune::Ime::Commit("48".into()));
    pass(&mut rt, 0.1);
    assert_eq!(fps(&rt), 48, "the stream's as it's typed");
    rt.ime(rune::Ime::Commit("0".into()));
    pass(&mut rt, 0.1);
    assert_eq!(fps(&rt), 480, "no rate is too high");
    rt.ime(rune::Ime::Commit("x".into()));
    pass(&mut rt, 0.1);
    assert_eq!(fps(&rt), 480, "480x is no rate");
    press(&mut rt, "call/share-fps/30");
    assert_eq!(fps(&rt), 30);
    assert_eq!(rt.state.areas.calls.fps_typed.text, "");

    let mut rt = in_call();
    share_screen(&mut rt, (1280, 720));
    press(&mut rt, "voice/share");
    pass(&mut rt, 0.3);
    press(&mut rt, "menu/row/2");
    pass(&mut rt, 0.3);
    press(&mut rt, "menu/fps");
    rt.ime(rune::Ime::Commit("90".into()));
    pass(&mut rt, 0.1);
    assert!(rt.state.areas.menus.menu.is_some(), "typing leaves it open");
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::default(),
    });
    pass(&mut rt, 0.1);
    assert!(rt.state.areas.menus.menu.is_none(), "Enter takes it");
}
