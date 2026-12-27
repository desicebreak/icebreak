//! Headless tests for video call tiles, camera preview, screen sharing,
//! watched remote streams, and audio/camera device lists in settings.

use icebreak_app_state::Action;
use icebreak_model::{
    picture::Feed,
    voice::{Device, Participant, Phase, Watching},
};

use super::{press, preview};
use icebreak_rune_kit::ui::call_video::StreamPicture;
use icebreak_rune_settings::settings::Section;

#[test]
fn voice_stage_renders_video_tiles_watch_button_and_share_controls() {
    let rt = stage_watching_alice();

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
fn a_watched_stream_goes_full_screen_and_back() {
    let mut rt = stage_watching_alice();
    // Shown large, it offers full screen.
    press(&mut rt, "voice/watching/u1");
    press(&mut rt, "stage/full");
    assert!(
        rt.find("voice/full").is_some(),
        "the stage covers the window"
    );
    assert!(rt.find("voice/watching/u1").is_some());
    assert!(
        rt.find("voice/video/u1").is_none(),
        "only the large tile shows"
    );
    press(&mut rt, "stage/full");
    assert!(rt.find("voice/full").is_none());
    assert!(rt.find("voice/video/u1").is_some());
}

#[test]
fn full_screen_takes_the_desktops_and_escape_leaves_it() {
    let mut rt = stage_watching_alice();
    let escape = |rt: &mut rune::Runtime<icebreak_rune_kit::window::Window>| {
        rt.key(rune::KeyEvent {
            key: rune::Key::Escape,
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("voice/full").is_none(), "Escape leaves it");
        assert_eq!(rt.state.areas.calls.filled, None);
    };
    press(&mut rt, "voice/watching/u1");
    press(&mut rt, "stage/full");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.areas.calls.filled, Some(true));
    rt.set_full_screen(true);
    escape(&mut rt);
    // A window that was full screen before stays so after.
    rt.frame(1.0 / 60.0);
    press(&mut rt, "stage/full");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.areas.calls.filled, Some(false));
    escape(&mut rt);
}

#[test]
fn one_button_brings_a_watched_stream_closer_and_fits_it_again() {
    let mut rt = stage_watching_alice();
    rt.state.call_video.watching_frames.insert(
        "u1".into(),
        StreamPicture::Pixels(rune::Pixels::from_rgba(2, 2, vec![255; 16])),
    );
    press(&mut rt, "voice/watching/u1");
    press(&mut rt, "stage/zoom");
    assert_eq!(rt.state.areas.calls.zoom, 2.0);
    press(&mut rt, "stage/full");
    assert_eq!(rt.state.areas.calls.zoom, 2.0, "as close in full screen");
    press(&mut rt, "stage/zoom");
    assert_eq!(rt.state.areas.calls.zoom, 1.0);
}

/// A call's stage with Alice, filming and streaming, and Bob, streaming;
/// Alice's stream is watched.
fn stage_watching_alice() -> rune::Runtime<icebreak_rune_kit::window::Window> {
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
    rt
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

    assert!(
        rt.find("settings/mic/mic-1").is_none(),
        "a field each, closed"
    );
    // One list is open at a time, and choosing closes it.
    press(&mut rt, "settings/microphone/field");
    assert!(rt.find("settings/mic/mic-1").is_some());
    press(&mut rt, "settings/speakers/field");
    assert!(rt.find("settings/mic/mic-1").is_none());
    press(&mut rt, "settings/speaker/spk-1");
    assert!(rt.find("settings/speaker/spk-1").is_none());
    // The camera's is below the page's fold.
    assert!(rt.find("settings/camera/field").is_some());
    rt.state.areas.settings.device_open = Some("camera");
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("settings/camera-preview").is_some());
    assert!(rt.find("settings/refresh-devices").is_some());
    press(&mut rt, "settings/camera/cam-1");
}

fn rect(rt: &rune::Runtime<icebreak_rune_kit::window::Window>, key: &str) -> [f32; 4] {
    rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

/// Lets the tiles' moves finish.
fn settle(rt: &mut rune::Runtime<icebreak_rune_kit::window::Window>) {
    for _ in 0..60 {
        rt.frame(1.0 / 30.0);
    }
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

#[test]
fn the_members_pill_keeps_off_the_tiles() {
    let mut rt = stage_watching_alice();
    press(&mut rt, "voice/watching/u1");
    settle(&mut rt);
    let pill = rect(&rt, "voice/members-toggle");
    for key in ["voice/watching/u1", "voice/video/u1", "voice/video/u2"] {
        let tile = rect(&rt, key);
        assert!(
            !overlap(pill, tile),
            "Hide Members {pill:?} over {key} {tile:?}"
        );
    }
    // Hidden, the strip's tiles go and the pill sits under the large one.
    press(&mut rt, "voice/members-toggle");
    settle(&mut rt);
    let pill = rect(&rt, "voice/members-toggle");
    let large = rect(&rt, "voice/watching/u1");
    assert!(
        !overlap(pill, large),
        "Show Members {pill:?} over {large:?}"
    );
}

fn inside(inner: [f32; 4], outer: [f32; 4]) -> bool {
    inner[0] >= outer[0]
        && inner[1] >= outer[1]
        && inner[0] + inner[2] <= outer[0] + outer[2]
        && inner[1] + inner[3] <= outer[1] + outer[3]
}

/// A tile's buttons (Watch stream, the plus beside it while another
/// stream is watched, Stop watching, Pop Out) stay on the tile, on the grid
/// and in the strip, with Watch stream in words where those fit.
#[test]
fn a_tiles_buttons_stay_on_it() {
    let mut rt = stage_watching_alice();
    settle(&mut rt);
    let check = |rt: &rune::Runtime<icebreak_rune_kit::window::Window>, layout: &str| {
        let keyed: Vec<_> = rt
            .elements()
            .iter()
            .filter_map(|e| Some((e.key.as_deref()?.to_owned(), e.rect)))
            .collect();
        let tiles: Vec<_> = keyed
            .iter()
            .filter(|(key, _)| {
                ["voice/video/", "voice/watching/", "voice/tile/"]
                    .iter()
                    .any(|tile| key.starts_with(tile))
            })
            .collect();
        let alongside = rect(rt, "voice/watch-alongside/u2");
        let bob = rect(rt, "voice/video/u2");
        assert!(
            inside(alongside, bob),
            "{layout}: the plus {alongside:?} off Bob's tile {bob:?}"
        );
        let watch = rect(rt, "voice/watch/u2");
        assert!(watch[2] > 26.0, "{layout}: Watch stream {watch:?}");
        let buttons = keyed.iter().filter(|(key, _)| {
            ["voice/watch", "voice/stop-watch/", "stage/pop-out/"]
                .iter()
                .any(|button| key.starts_with(button))
                && !key.starts_with("voice/watching/")
        });
        for (key, at) in buttons {
            assert!(
                tiles.iter().any(|(_, tile)| inside(*at, *tile)),
                "{layout}: {key} {at:?} on no tile"
            );
        }
    };
    check(&rt, "grid");
    press(&mut rt, "voice/watching/u1");
    settle(&mut rt);
    check(&rt, "strip");
}

/// The bottom row of a stream's tile (the streamer's name, LIVE and who
/// watches) stays on the tile, on the grid and in the strip, where the
/// tiles are narrow.
#[test]
fn who_watches_a_stream_stays_on_its_tile() {
    let mut rt = stage_watching_alice();
    let voice = &mut rt.state.client.app.state.voice;
    voice.watching[0].viewers = vec!["u1".into(), "u2".into()];
    voice.watching.push(Watching {
        user: "u2".into(),
        name: "Bob".into(),
        opening: false,
        undecodable: false,
        frames: None,
        viewers: vec!["u1".into(), "u2".into()],
    });
    rt.invalidate();
    settle(&mut rt);
    let check = |rt: &rune::Runtime<icebreak_rune_kit::window::Window>, layout: &str| {
        // Alice's stream has a tile of its own; Bob's shows in his, as he
        // has no camera.
        for tile in ["voice/watching/u1", "voice/video/u2"] {
            let pill = rect(rt, &format!("{tile}/viewers"));
            let at = rect(rt, tile);
            assert!(
                inside(pill, at),
                "{layout}: who watches {pill:?} off {tile} {at:?}"
            );
        }
    };
    check(&rt, "grid");
    // Bob's stream large: Alice's goes to the strip.
    press(&mut rt, "voice/video/u2");
    settle(&mut rt);
    check(&rt, "strip");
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
    voice.room = Some(room.clone());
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

    // Settings covers the window, the call under it still drawn: nobody
    // sees the tile, so the worker stops.
    rt.state.dispatch(Action::Open(room));
    rt.state.around.focused = true;
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!worker.preview_paused(), "shown in the call");
    rt.state.settings.open = true;
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("voice/sharing").is_some(), "the call stays drawn");
    assert!(worker.preview_paused(), "Settings covers the tile");
    rt.state.settings.open = false;
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!worker.preview_paused(), "shown again once Settings closes");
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
    // A picture from before the video stopped decoding gives way to the words.
    rt.state.call_video.watching_frames.insert(
        "u1".into(),
        StreamPicture::Pixels(rune::Pixels::from_rgba(2, 2, vec![255; 16])),
    );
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

/// Someone else's camera is asked for, and so decoded, only while its tile
/// shows: not under a page that covers the window, nor while another tile
/// is in full screen.
#[test]
fn a_camera_is_asked_for_only_while_it_shows() {
    let mut rt = stage_watching_alice();
    settle(&mut rt);
    let feed = rt.state.client.state().voice.participants[0]
        .video
        .clone()
        .expect("Alice films");
    assert!(feed.shown_at().is_some(), "its tile shows");

    rt.state.settings.open = true;
    rt.invalidate();
    settle(&mut rt);
    assert!(feed.shown_at().is_none(), "Settings covers the window");
    rt.state.settings.open = false;
    rt.invalidate();
    settle(&mut rt);
    assert!(feed.shown_at().is_some(), "shown again");

    press(&mut rt, "voice/watching/u1");
    press(&mut rt, "stage/full");
    settle(&mut rt);
    assert!(rt.find("voice/video/u1").is_none(), "only the stream shows");
    assert!(feed.shown_at().is_none(), "the camera is out of sight");
    press(&mut rt, "stage/full");
    settle(&mut rt);
    assert!(feed.shown_at().is_some(), "back in the strip");
}

/// A camera that comes in a codec nothing here decodes, as VP9 does on a GPU
/// without it, says so on its tile in place of a picture.
#[test]
fn a_camera_nothing_here_decodes_says_so() {
    let mut rt = stage_watching_alice();
    settle(&mut rt);
    let feed = rt.state.client.state().voice.participants[0]
        .video
        .clone()
        .expect("Alice films");
    let words = "This stream's video can't be decoded on this computer.";
    let says = |rt: &rune::Runtime<icebreak_rune_kit::window::Window>| {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(words) && !e.exiting)
    };
    assert!(!says(&rt), "nothing wrong yet");

    feed.set_undecodable(true);
    rt.invalidate();
    settle(&mut rt);
    assert!(says(&rt), "the camera's tile says so");

    // A camera that decodes again shows no note.
    feed.set_undecodable(false);
    rt.invalidate();
    settle(&mut rt);
    assert!(!says(&rt), "the note goes with the cause");
}
