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
