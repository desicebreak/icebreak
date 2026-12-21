//! Headless tests for video call tiles, camera preview, screen sharing,
//! watched remote streams, and audio/camera device lists in settings.

use icebreak_app_state::Action;
use icebreak_model::{
    picture::Feed,
    voice::{Device, Participant, Phase, Watching},
};

use super::{press, preview};
use icebreak_rune_settings::settings::Section;

#[test]
fn voice_stage_renders_video_tiles_watch_button_and_share_controls() {
    let mut rt = preview();
    let voice_room = rt
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| r.voice)
        .expect("a voice room")
        .id
        .clone();
    let room_name = rt
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| r.id == voice_room)
        .unwrap()
        .name
        .clone();

    rt.state.dispatch(Action::Open(voice_room.clone()));
    let voice = &mut rt.state.client.app.state.voice;
    voice.phase = Phase::Connected;
    voice.room = Some(voice_room);
    voice.name = room_name;
    voice.participants = vec![
        Participant {
            id: "u1".into(),
            user: "Alice".into(),
            person: "u1".into(),
            local: false,
            muted: false,
            deafened: false,
            server_muted: false,
            speaking_blocked: false,
            server_deafened: false,
            speaking: true,
            connected: true,
            problem: None,
            streaming: true,
            video: Some(Feed::new()),
            avatar: None,
        },
        Participant {
            id: "u2".into(),
            user: "Bob".into(),
            person: "u2".into(),
            local: false,
            muted: false,
            deafened: false,
            server_muted: false,
            speaking_blocked: false,
            server_deafened: false,
            speaking: false,
            connected: true,
            problem: None,
            streaming: true,
            video: None,
            avatar: None,
        },
    ];
    voice.watching = vec![Watching {
        user: "u1".into(),
        name: "Alice".into(),
        opening: false,
        undecodable: false,
        frames: None,
        viewers: vec![],
    }];
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    assert!(rt.find("voice/media").is_some());
    assert!(rt.find("voice/video/u1").is_some());
    assert!(rt.find("voice/watching/u1").is_some());
    assert!(rt.find("voice/stop-watch/u1").is_some());
    // u1 is already being watched, so Watch only appears on u2.
    assert!(rt.find("voice/watch/u1").is_none());
    assert!(rt.find("voice/watch/u2").is_some());
    assert!(rt.find("stage/more").is_some());
    assert!(rt.find("stage/leave").is_some());
}

#[test]
fn voice_settings_lists_cameras_preview_card_and_refresh_button() {
    let mut rt = preview();
    rt.state.client.app.state.voice.microphones = vec![Device {
        id: "mic-1".into(),
        name: "Desk Mic".into(),
    }];
    rt.state.client.app.state.voice.speakers = vec![Device {
        id: "spk-1".into(),
        name: "Studio Headphones".into(),
    }];
    rt.state.client.app.state.voice.cameras = vec![Device {
        id: "cam-1".into(),
        name: "HD Webcam".into(),
    }];
    rt.state.settings.open = true;
    rt.state.settings.section = Section::Voice;
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    assert!(rt.find("settings/mic/mic-1").is_some());
    assert!(rt.find("settings/speaker/spk-1").is_some());
    assert!(rt.find("settings/camera/cam-1").is_some());
    assert!(rt.find("settings/camera-preview").is_some());
    assert!(rt.find("settings/refresh-devices").is_some());
    press(&mut rt, "settings/camera/cam-1");
}

/// The stream worker makes this account's preview only while the window
/// shows it: in its tile, in a window with the focus.
#[test]
fn the_own_streams_preview_runs_only_while_it_shows() {
    use icebreak_model::{
        frames::{Frames, Writer},
        voice::{Resolution, SharePhase, Sharing},
    };
    let mut rt = preview();
    let room = rt
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| r.voice)
        .expect("a voice room")
        .id
        .clone();
    rt.state.dispatch(Action::Open(room.clone()));
    let frames = std::sync::Arc::new(Frames::create(64, 36).unwrap());
    let worker = Writer::open(&frames.path().unwrap()).unwrap();
    // As the worker starts it.
    frames.set_preview_paused(true);
    let voice = &mut rt.state.client.app.state.voice;
    voice.phase = Phase::Connected;
    voice.room = Some(room);
    voice.sharing = Some(Sharing {
        phase: SharePhase::Live,
        resolution: Resolution::default(),
        source_size: None,
        source_title: None,
        gpu_encoding_fallback: false,
        frames,
        viewers: vec![],
    });
    rt.state.around.focused = true;
    rt.invalidate();
    // Drawn, then told it's on screen, then the next pass reads both.
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("voice/sharing").is_some(), "the own tile shows");
    assert!(!worker.preview_paused(), "shown in a focused window");

    rt.state.around.focused = false;
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(worker.preview_paused(), "the window lost the focus");

    // In another conversation the corner shows it.
    let text = rt
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| !r.voice)
        .expect("a text room")
        .id
        .clone();
    rt.state.dispatch(Action::Open(text));
    rt.state.around.focused = true;
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("voice/sharing").is_none(), "the call is off screen");
    assert!(
        rt.find("voice/corner").is_some(),
        "the corner shows the stream"
    );
    assert!(!worker.preview_paused(), "shown in the corner");
}

/// A stream whose video nothing here decodes says so in its tile, where
/// its picture would be.
#[test]
fn a_stream_nothing_here_decodes_says_so() {
    let mut rt = preview();
    let room = rt
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| r.voice)
        .expect("a voice room")
        .id
        .clone();
    rt.state.dispatch(Action::Open(room.clone()));
    let voice = &mut rt.state.client.app.state.voice;
    voice.phase = Phase::Connected;
    voice.room = Some(room);
    voice.participants = vec![Participant {
        id: "u1".into(),
        user: "Alice".into(),
        person: "u1".into(),
        local: false,
        muted: false,
        deafened: false,
        server_muted: false,
        speaking_blocked: false,
        server_deafened: false,
        speaking: false,
        connected: true,
        problem: None,
        streaming: true,
        video: None,
        avatar: None,
    }];
    voice.watching = vec![Watching {
        user: "u1".into(),
        name: "Alice".into(),
        opening: false,
        undecodable: true,
        frames: Some(std::sync::Arc::new(
            icebreak_model::frames::Frames::create(64, 36).unwrap(),
        )),
        viewers: vec![],
    }];
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    let words = "This stream's video can't be decoded on this computer.";
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(words) && !e.exiting),
        "the tile says the video can't be decoded"
    );
}
