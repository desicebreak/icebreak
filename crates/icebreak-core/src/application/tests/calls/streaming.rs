use super::*;
use icebreak_model::voice::{Device, Devices, Participant, SharePhase, Sharing, State, Watching};

#[test]
fn the_preview_lists_and_chooses_real_devices_across_calls() {
    let mut app = new_application();
    app.dispatch(Action::Preview);
    let effects = app.dispatch(Action::Voice(icebreak_model::voice::Command::Devices));
    assert!(matches!(effects.as_slice(), [Effect::ListDevices]));
    let device = |id: &str| Device {
        id: id.into(),
        name: id.into(),
    };
    app.preview_devices(Ok(Devices {
        microphones: vec![device("mic-a"), device("mic-b")],
        speakers: vec![device("out")],
        cameras: vec![device("camera-a"), device("camera-b")],
    }));
    assert!(
        app.dispatch(Action::Voice(icebreak_model::voice::Command::Microphone(
            "mic-b".into()
        )))
        .is_empty()
    );
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Camera(
        "camera-b".into(),
    )));
    app.dispatch(Action::RequestJoinVoice("lounge".into()));
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Leave));
    assert_eq!(app.state.voice.microphones.len(), 2);
    assert_eq!(app.state.voice.microphone.as_deref(), Some("mic-b"));
    assert_eq!(app.state.voice.cameras.len(), 2);
    assert_eq!(app.state.voice.camera.as_deref(), Some("camera-b"));
    app.preview_devices(Err("No sound server.".into()));
    assert_eq!(app.state.voice.error, None, "the lists say it");
    assert_eq!(app.state.voice.microphones.len(), 2);
    // A signed-in session lists devices in its voice worker instead.
    app.dispatch(Action::Logout);
    app.preview_devices(Ok(Devices::default()));
    assert!(app.state.voice.microphones.is_empty());
}

#[test]
fn preview_and_voice_switching_need_no_backend_and_voice_survives_navigation() {
    let mut app = new_application();
    assert!(app.dispatch(Action::Preview).is_empty());
    assert_eq!(app.state.messages.len(), 5);
    app.dispatch(Action::SetDraft("Local message".into()));
    assert!(app.dispatch(Action::Send).is_empty());
    assert_eq!(app.state.messages.len(), 6);
    assert_eq!(app.state.messages.last().unwrap().body, "Local message");
    assert!(app.state.draft().is_empty());
    // The preview's calls sound as real ones do.
    assert_eq!(
        sounds(&app.dispatch(Action::RequestJoinVoice("lounge".into()))),
        [Sound::Join]
    );
    assert_eq!(app.state.voice.phase, Phase::Connected);
    assert!(app.state.voice.muted);
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages
        )))
        .is_empty()
    );
    assert_eq!(app.state.voice.room.as_deref(), Some("lounge"));
    assert!(
        app.dispatch(Action::RequestJoinVoice("party-voice".into()))
            .is_empty()
    );
    assert_eq!(app.state.switch_voice.as_deref(), Some("party-voice"));
    app.dispatch(Action::CancelVoiceSwitch);
    assert_eq!(app.state.voice.room.as_deref(), Some("lounge"));
    app.dispatch(Action::RequestJoinVoice("party-voice".into()));
    assert_eq!(
        sounds(&app.dispatch(Action::ConfirmVoiceSwitch)),
        [Sound::Leave, Sound::Join]
    );
    assert_eq!(app.state.voice.room.as_deref(), Some("party-voice"));
    assert_eq!(
        sounds(&app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(true)))),
        [Sound::Deafen]
    );
    assert_eq!(
        sounds(&app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(false)))),
        [Sound::Undeafen]
    );
    // Muted before the deafening, and so after it.
    assert!(app.state.voice.muted);
    // Unmuting while deafened undeafens too.
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(true)));
    assert_eq!(
        sounds(&app.dispatch(Action::Voice(icebreak_model::voice::Command::Mute(false)))),
        [Sound::Undeafen]
    );
    assert!(!app.state.voice.muted && !app.state.voice.deafened);
    // Deafening mutes one who talks, and undeafening gives the microphone
    // back, as Discord's client does.
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(true)));
    assert!(app.state.voice.muted && app.state.voice.deafened);
    assert_eq!(
        sounds(&app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(false)))),
        [Sound::Undeafen]
    );
    assert!(!app.state.voice.muted && !app.state.voice.deafened);
    assert_eq!(
        sounds(&app.dispatch(Action::Voice(icebreak_model::voice::Command::Mute(true)))),
        [Sound::Mute]
    );
    // The preference that unmutes on joining does so without a sound.
    assert!(app.dispatch(Action::UnmuteOnJoin).is_empty());
    assert!(!app.state.voice.muted);
    // And the one that deafens, which mutes as well, until undeafened.
    assert!(
        app.dispatch(Action::DeafenOnJoin { unmuted: false })
            .is_empty()
    );
    assert!(app.state.voice.muted && app.state.voice.deafened);
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(false)));
    assert!(!app.state.voice.muted, "unmuted before the deafening");
    // Joined muted and deafened, undeafening leaves the mute; with the
    // preference to join unmuted, it turns the microphone on.
    for unmuted in [false, true] {
        app.dispatch(Action::Voice(icebreak_model::voice::Command::Mute(true)));
        app.dispatch(Action::DeafenOnJoin { unmuted });
        assert!(app.state.voice.muted && app.state.voice.deafened);
        app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(false)));
        assert_eq!(app.state.voice.muted, !unmuted);
    }
    // Muting while deafened is the user's own mute, which stays.
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(true)));
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Mute(true)));
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Deafen(false)));
    assert!(app.state.voice.muted && !app.state.voice.deafened);
    assert!(app.dispatch(Action::Logout).is_empty());
    assert!(!app.state.preview);
    assert!(!app.state.voice.active());
}

/// As Discord's client: watching a stream while one other is watched
/// takes its place; beside it when asked to, and once two are watched,
/// every next one goes beside them.
#[test]
fn a_second_stream_replaces_the_first_unless_watched_alongside() {
    let mut app = connected();
    let watching = |users: &[&str]| -> Vec<Watching> {
        users
            .iter()
            .map(|&user| Watching {
                user: user.into(),
                name: user.into(),
                opening: false,
                undecodable: false,
                frames: None,
                viewers: vec![],
            })
            .collect()
    };
    let commands = |effects: Vec<Effect>| -> Vec<icebreak_model::voice::Command> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::Voice(command)) => Some(command),
                _ => None,
            })
            .collect()
    };
    let watch = |user: &str| Action::Voice(icebreak_model::voice::Command::Watch(user.into()));
    app.state.voice = State {
        phase: Phase::Connected,
        room: Some("lounge".into()),
        watching: watching(&["sam"]),
        ..Default::default()
    };
    assert!(matches!(
        commands(app.dispatch(watch("kim"))).as_slice(),
        [icebreak_model::voice::Command::StopWatching(sam), icebreak_model::voice::Command::Watch(kim)] if sam == "sam" && kim == "kim"
    ));
    assert!(matches!(
        commands(app.dispatch(Action::WatchAlongside("kim".into()))).as_slice(),
        [icebreak_model::voice::Command::Watch(kim)] if kim == "kim"
    ));
    app.state.voice.watching = watching(&["sam", "kim"]);
    assert!(matches!(
        commands(app.dispatch(watch("lee"))).as_slice(),
        [icebreak_model::voice::Command::Watch(lee)] if lee == "lee"
    ));
    app.state.voice.watching = watching(&[]);
    assert!(matches!(
        commands(app.dispatch(watch("lee"))).as_slice(),
        [icebreak_model::voice::Command::Watch(lee)] if lee == "lee"
    ));
}

#[test]
fn streams_sound_as_others_start_and_stop_watching() {
    let mut app = connected();
    let person = |id: &str, local: bool| Participant {
        id: id.into(),
        user: id.into(),
        person: id.into(),
        local,
        muted: false,
        deafened: false,
        server_muted: false,
        speaking_blocked: false,
        server_deafened: false,
        speaking: false,
        connected: true,
        problem: None,
        streaming: false,
        video: None,
        avatar: None,
    };
    let frames = std::sync::Arc::new(icebreak_model::frames::Frames::create(2, 2).unwrap());
    let call = |sharing: Option<&[&str]>, watching: Option<&[&str]>| State {
        phase: Phase::Connected,
        room: Some("lounge".into()),
        name: "Lounge".into(),
        participants: vec![
            person("me", true),
            person("sam", false),
            person("kim", false),
        ],
        sharing: sharing.map(|viewers| Sharing {
            phase: SharePhase::Live,
            gpu_encoding_fallback: false,
            resolution: Default::default(),
            source_size: None,
            source_title: None,
            frames: frames.clone(),
            viewers: viewers.iter().map(|&viewer| viewer.into()).collect(),
        }),
        watching: watching
            .map(|viewers| Watching {
                user: "sam".into(),
                name: "sam".into(),
                opening: false,
                undecodable: false,
                frames: None,
                viewers: viewers.iter().map(|&viewer| viewer.into()).collect(),
            })
            .into_iter()
            .collect(),
        ..Default::default()
    };
    let mut heard = |state: State| sounds(&app.apply(Event::Voice(state)));
    assert_eq!(heard(call(None, None)), [Sound::Join]);
    // Going live, with no one watching yet, and someone starting.
    assert_eq!(heard(call(Some(&[]), None)), []);
    assert_eq!(heard(call(Some(&["sam"]), None)), [Sound::ViewerJoin]);
    assert_eq!(heard(call(Some(&["sam"]), None)), []);
    assert_eq!(heard(call(Some(&[]), None)), [Sound::ViewerLeave]);
    // Watching Sam's stream: this account among its viewers makes no sound,
    // and nor do those already watching; others coming and going do.
    assert_eq!(heard(call(Some(&[]), Some(&["me", "kim"]))), []);
    assert_eq!(
        heard(call(Some(&["kim"]), Some(&["me", "kim"]))),
        [Sound::ViewerJoin]
    );
    assert_eq!(
        heard(call(Some(&["kim"]), Some(&["me"]))),
        [Sound::ViewerLeave]
    );
    // A stream ending makes no viewer sound.
    assert_eq!(heard(call(None, Some(&["me"]))), []);
}

#[test]
fn others_going_live_and_ending_sounds_but_not_as_anyone_comes_or_goes_streaming() {
    let mut app = connected();
    let person = |id: &str, local: bool, streaming: bool| Participant {
        id: id.into(),
        user: id.into(),
        person: id.into(),
        local,
        muted: false,
        deafened: false,
        server_muted: false,
        speaking_blocked: false,
        server_deafened: false,
        speaking: false,
        connected: true,
        problem: None,
        streaming,
        video: None,
        avatar: None,
    };
    let call = |me: bool, people: &[(&str, bool)]| State {
        phase: Phase::Connected,
        room: Some("lounge".into()),
        name: "Lounge".into(),
        participants: std::iter::once(person("me", true, me))
            .chain(
                people
                    .iter()
                    .map(|&(id, streaming)| person(id, false, streaming)),
            )
            .collect(),
        ..Default::default()
    };
    let mut heard = |state: State| sounds(&app.apply(Event::Voice(state)));
    // Sam streams already as this account joins, and Kim as they arrive.
    assert_eq!(heard(call(false, &[("sam", true)])), [Sound::Join]);
    assert_eq!(
        heard(call(false, &[("sam", true), ("kim", true)])),
        [Sound::Join]
    );
    assert_eq!(
        heard(call(false, &[("sam", true), ("kim", false)])),
        [Sound::StreamStop]
    );
    assert_eq!(
        heard(call(false, &[("sam", true), ("kim", true)])),
        [Sound::StreamStart]
    );
    assert_eq!(heard(call(false, &[("sam", true), ("kim", true)])), []);
    assert_eq!(
        heard(call(false, &[("sam", false), ("kim", true)])),
        [Sound::StreamStop]
    );
    // Kim leaving mid-stream makes only the sound of leaving.
    assert_eq!(heard(call(false, &[("sam", false)])), [Sound::Leave]);
    // This account going live and ending makes none.
    assert_eq!(heard(call(true, &[("sam", false)])), []);
    assert_eq!(heard(call(false, &[("sam", false)])), []);
}
