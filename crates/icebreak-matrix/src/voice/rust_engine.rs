//! A joined call on the pure-Rust engine (`matrix-rust-webrtc`).
//!
//! The microphone and speakers are Icebreak's own streams (`icebreak-audio`),
//! not libwebrtc's audio device module: a thread reads the microphone 10 ms at
//! a time into the published track, and another mixes every remote
//! microphone's frames, and each watched share's sound, which the engine has
//! already put in order and concealed, onto the speakers. The microphone runs through the same chain as Discord's, in
//! the same order and with the same settings (`icebreak_audio::microphone`):
//! WebRTC's echo cancellation (against what that mix played), the chosen
//! noise suppression, WebRTC's gain control, Icebreak's leveling and volume,
//! and the voice gate or the push-to-talk keys. While the gate is shut the
//! track sends silence, so its RTP clock and the listeners' buffers keep
//! running. Those threads are `rust_audio`'s. Who has a tile is
//! `rust_roster`'s, and why someone may not hear this account or it them,
//! `rust_keys`'s; everyone else's cameras show through `rust_video`, and
//! their screen shares through `rust_screens`; this account's camera goes
//! through `rust_filming`, and its screen share, on Linux, through
//! `rust_sharing`.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use icebreak_audio::{audio_io::listing::audio_devices, voice_modules};
use matrix_rtc_media::{
    AudioFrame, AudioSourceConfig, EndedReason, LocalTrackHandle, PublishOptions,
};

use super::rust_audio::{
    Capture, Gains, Listening, Playback, Played, RATE, Voices, attach, detach, hears,
    played_channel, set_gains,
};
use super::rust_filming::Filming;
use super::*;
use crate::rust_webrtc::video::VideoSources;

/// What the transport receives, and where the video it sends comes from.
pub(super) type Media = (crate::rust_webrtc::Remote, VideoSources);

pub(super) async fn connected(
    call: Call,
    media: Media,
    client: &Client,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    let result = run(
        (&call, client),
        media,
        state,
        commands,
        snapshots,
        remembered,
    )
    .await;
    state.phase = Phase::Leaving;
    snapshots.send_replace(state.clone());
    let departure = tokio::time::timeout(Duration::from_secs(10), call.leave()).await;
    if result.is_ok() && !matches!(departure, Ok(Ok(()))) {
        bail!(
            "Audio stopped, but departure could not be confirmed. Channel membership will expire."
        );
    }
    result
}

async fn run(
    (call, client): (&Call, &Client),
    (remote, sources): Media,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    if let Err(error) = audio_devices(state) {
        tracing::warn!(%error, "couldn't list audio devices");
    }
    state.cameras = icebreak_media::camera::list();
    Chosen::write(remembered, state);
    let mut published = voice_modules::get().channels();
    let mut microphone = publish(call, published, state.muted).await?;
    let (frames, mut captured) = mpsc::channel::<AudioFrame>(8);
    let ((playing, recycle), played): (_, Played) = played_channel();
    let mut capture = Some(Capture::start(
        state.microphone.clone(),
        frames.clone(),
        Arc::clone(&played),
        None,
    ));
    let voices: Voices = Arc::default();
    let gains: Gains = Arc::default();
    let mut volumes = icebreak_audio::volume::changes();
    let mut keys = super::rust_keys::KeyProblems::default();
    let mut encryption_fault = false;
    let mut checks = tokio::time::interval(super::trust::KEY_CHECK_INTERVAL);
    checks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let deafened = Arc::new(AtomicBool::new(state.deafened));
    let mut playback = Some(Playback::start(
        state.speaker.clone(),
        (Arc::clone(&voices), Arc::clone(&gains)),
        Arc::clone(&deafened),
        playing.clone(),
        Arc::clone(&recycle),
    ));
    let mut roster = call.subscribe_participants();
    let mut events = call.subscribe_call_events();
    let mut speaking = HashSet::new();
    let mut listening = Listening::new();
    let mut cameras = super::rust_video::Cameras::new(remote.clone());
    let (tracks_changed, sizes) = (cameras.changed(), Arc::clone(&cameras.sizes));
    let mut shown = super::rust_roster::Roster::new();
    let mut screens = super::rust_screens::Screens::new(remote.clone());
    let screen_shown = Arc::clone(&screens.shown);
    let mut filming = Filming::new(&sources);
    let mut opening: Opening = None;
    let mut sharing = super::rust_sharing::Sharing::new(&sources);
    state.phase = Phase::Connected;
    state.end_to_end = true;
    state.can_film = cfg!(any(target_os = "linux", windows));
    state.can_share = super::rust_sharing::CAN_SHARE;
    let mut people = roster.borrow_and_update().clone();
    let mut roster_dirty = true;
    let mut dirty = true;
    let mut wake_at: Option<tokio::time::Instant> = None;
    let ended = loop {
        let now = tokio::time::Instant::now();
        if dirty {
            if roster_dirty {
                // A stream that started before this loop subscribed to events (while
                // the microphone was published, say) shows in the roster instead.
                screens.follow(call, &people);
                for person in people.iter().filter(|person| !person.is_local) {
                    for stream in &person.streams {
                        let heard = (person.member_id.clone(), stream.kind);
                        if hears(&heard, &screens) && !listening.contains_key(&heard) {
                            attach(call, heard, &mut listening, &voices);
                        }
                    }
                }
                set_gains(&gains, &people);
                let _ = keys.update(client, &people, now).await;
                roster_dirty = false;
            }
            if shown.update(&people, &remote, now) {
                cameras.constrain_all(call, &shown.members());
            }
            state.participants =
                shown.participants(&people, state, &speaking, (&cameras, &remote), now);
            keys.mark(call, &shown, state, now);
            filming.show(state);
            super::rust_sharing::Sharing::show(state);
            state.watching = screens.watching(&state.participants);
            wake_at = match (shown.next_departure(now), keys.next_deadline(now)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            snapshots.send_replace(state.clone());
            dirty = false;
        }
        tokio::select! {
            changed = roster.changed() => {
                if changed.is_err() { break None }
                people.clone_from(&roster.borrow_and_update());
                roster_dirty = true;
                dirty = true;
            }
            // A camera came or went, or someone joined or left the SFU's room.
            () = tracks_changed.notified() => {
                if cameras.refresh() {
                    cameras.constrain_all(call, &shown.members());
                }
                screens.refresh();
                dirty = true;
            }
            // A watched share showed its first picture.
            () = screen_shown.notified() => dirty = true,
            // Someone's volume changed: the next turn mixes them at it.
            Ok(()) = volumes.changed() => set_gains(&gains, &people),
            // Device trust can change during a call, as after verifying
            // someone in another client; and a key's grace runs out.
            _ = checks.tick() => {
                keys.recheck();
                roster_dirty = true;
                dirty = true;
            }
            result = camera::opened(&mut opening) => {
                opening = None;
                match async { filming.opened(call, result?).await }.await {
                    Ok(()) => state.camera_phase = CameraPhase::On,
                    Err(error) => {
                        filming.pause();
                        state.camera_phase = CameraPhase::Off;
                        state.error = Some(said(&error.to_string(), "Could not start your camera.", "No camera found. Connect one and try again."));
                    }
                }
                dirty = true;
            }
            // The share's first picture came, or one of another size; or
            // it ended.
            event = sharing.next() => {
                sharing.on(call, state, event).await;
                dirty = true;
            }
            // A camera's tile came into sight, went, or changed size.
            () = sizes.notified() => cameras.constrain_all(call, &shown.members()),
            // A member missing from the SFU's room for long loses their tile,
            // or a key grace period expires.
            () = tokio::time::sleep_until(wake_at.unwrap_or(now)), if wake_at.is_some() => dirty = true,
            // Muted, the track drops what it encodes but keeps its clock;
            // the gate and the keys choose silence in the chain.
            Some(frame) = captured.recv() => {
                // The stereo setting changed: Opus's channels are the track's.
                let channels = frame.num_channels as u16;
                if channels != published {
                    let _ = microphone.unpublish().await;
                    microphone = publish(call, channels, state.muted).await?;
                    published = channels;
                    tracing::info!(channels, "the microphone is published again");
                }
                let _ = microphone.capture_audio(frame).await;
            }
            event = events.recv() => match event {
                Ok(CallEvent::StreamStarted { member_id, kind }) => {
                    let heard = (member_id, kind);
                    detach(&heard, &mut listening, &voices);
                    if hears(&heard, &screens) {
                        attach(call, heard, &mut listening, &voices);
                    }
                    dirty = true;
                }
                Ok(CallEvent::StreamStopped { member_id, kind }) => {
                    detach(&(member_id, kind), &mut listening, &voices);
                    dirty = true;
                }
                Ok(CallEvent::ParticipantLeft { member_id }) => {
                    for kind in [MediaStreamKind::Microphone, MediaStreamKind::ScreenShareAudio] {
                        detach(&(member_id.clone(), kind), &mut listening, &voices);
                    }
                    dirty = true;
                }
                Ok(CallEvent::ActiveSpeakers { speakers }) => {
                    let next: HashSet<String> = speakers.into_iter().map(|speaker| speaker.member_id).collect();
                    if next != speaking {
                        speaking = next;
                        dirty = true;
                    }
                }
                Ok(CallEvent::Ended { reason }) => break Some(reason),
                Ok(CallEvent::MediaConnectionState { degraded }) => {
                    let phase = if degraded { Phase::Reconnecting } else { Phase::Connected };
                    if state.phase != phase {
                        state.phase = phase;
                        dirty = true;
                    }
                }
                // Only our own frames failing to encrypt leaves our audio
                // unprotected: the microphone mutes, as on libwebrtc.
                Ok(CallEvent::FrameEncryptionState { member_id, state: encryption, .. }) => {
                    if people.iter().any(|person| person.is_local && person.member_id == member_id) {
                        if encryption.is_failure() {
                            let _ = microphone.set_muted(true);
                            if !encryption_fault || !state.muted || state.end_to_end {
                                dirty = true;
                            }
                            state.muted = true;
                            state.end_to_end = false;
                            state.error = Some("Audio encryption failed. Your microphone is muted. Check device verification or rejoin.".into());
                            encryption_fault = true;
                        } else if std::mem::take(&mut encryption_fault) {
                            state.end_to_end = true;
                            state.error = None;
                            dirty = true;
                        }
                    } else if keys.verdict(member_id, encryption, now) {
                        dirty = true;
                    }
                }
                Ok(CallEvent::KeyDiscarded { .. }) => {
                    state.error = Some("A participant's audio key was refused. They may need to verify their device.".into());
                    dirty = true;
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break None,
            },
            command = commands.recv() => {
                let mut command_dirty = true;
                match command {
                None | Some(Command::Leave) => break Some(EndedReason::Left),
                Some(Command::Join(_)) => state.error = Some("Leave your current voice channel before joining another.".into()),
                Some(command @ (Command::Mute(_) | Command::Deafen(false))) => {
                    let unmute = std::mem::take(&mut state.unmute_on_undeafen);
                    let muted = match command { Command::Mute(muted) => Some(muted), _ => unmute.then_some(false) };
                    if muted != Some(true) && state.deafened {
                        state.deafened = false;
                        deafened.store(false, Ordering::Relaxed);
                    }
                    if let Some(muted) = muted {
                        let _ = microphone.set_muted(muted);
                        state.muted = muted;
                    }
                }
                Some(command @ (Command::Deafen(true) | Command::DeafenUnmuted)) => {
                    state.unmute_on_undeafen |= !state.muted || matches!(command, Command::DeafenUnmuted);
                    let _ = microphone.set_muted(true);
                    state.muted = true;
                    state.deafened = true;
                    deafened.store(true, Ordering::Relaxed);
                }
                Some(Command::Devices) => {
                    if let Err(error) = audio_devices(state) {
                        tracing::warn!(%error, "couldn't list audio devices");
                    }
                    state.cameras = icebreak_media::camera::list();
                }
                Some(Command::StreamAudio(audio)) => {
                    state.share_audio(audio);
                    Chosen::write(remembered, state);
                }
                Some(Command::Microphone(id)) => {
                    state.microphone = Some(id);
                    // The next microphone keeps the suppressor, and what it learned.
                    let denoiser = capture.take().and_then(Capture::finish);
                    capture = Some(Capture::start(state.microphone.clone(), frames.clone(), Arc::clone(&played), denoiser));
                    Chosen::write(remembered, state);
                }
                Some(Command::Speaker(id)) => {
                    state.speaker = Some(id);
                    drop(playback.take());
                    playback = Some(Playback::start(state.speaker.clone(), (Arc::clone(&voices), Arc::clone(&gains)), Arc::clone(&deafened), playing.clone(), Arc::clone(&recycle)));
                    Chosen::write(remembered, state);
                }
                Some(Command::Camera(id)) => {
                    if state.camera_phase != CameraPhase::Off {
                        opening = Some(Box::pin(filming.open(Some(&id))));
                    }
                    state.camera = Some(id);
                    Chosen::write(remembered, state);
                }
                Some(Command::Video(true)) => if state.camera_phase == CameraPhase::Off {
                    opening = Some(Box::pin(filming.open(state.camera.as_deref())));
                    state.camera_phase = CameraPhase::Starting;
                    state.error = None;
                }
                Some(Command::Video(false)) => {
                    opening = None;
                    filming.pause();
                    icebreak_media::voice_devices::trim_after_call();
                    state.camera_phase = CameraPhase::Off;
                }
                Some(Command::Watch(member)) => {
                    let watched = shown.identity(&member).map(|identity| screens.watch(call, &member, identity));
                    if let Some(Err(error)) = watched {
                        tracing::warn!(error = format!("{error:#}"), "could not watch a screen share");
                        state.error = Some("Could not show the stream.".into());
                    }
                }
                Some(Command::StopWatching(member)) => {
                    screens.stop(call, &member);
                    detach(&(member, MediaStreamKind::ScreenShareAudio), &mut listening, &voices);
                }
                Some(Command::GoLive { quality, effective_resolution }) => sharing.go_live(state, (quality, effective_resolution), remembered),
                Some(command @ (Command::StreamResolution(_) | Command::StreamFps(_))) => {
                    sharing.quality(state, &command, remembered);
                }
                Some(Command::SwitchLive) => sharing.switch(state),
                Some(Command::StopLive) => sharing.stop(state).await,
                Some(_) => command_dirty = false,
                }
                dirty |= command_dirty;
            },
        }
    };
    for (_, task) in listening {
        task.abort();
    }
    drop((capture, playback, opening));
    sharing.stop(state).await;
    filming.stop().await;
    let _ = microphone.unpublish().await;
    match ended {
        Some(EndedReason::ConnectionClosed { message }) => {
            tracing::warn!(message, "the voice connection closed");
            bail!("The voice connection closed. Rejoin to continue.")
        }
        _ => Ok(()),
    }
}

/// Publishes the microphone in `channels`: stereo Opus in two.
async fn publish(call: &Call, channels: u16, muted: bool) -> Result<Arc<dyn LocalTrackHandle>> {
    call.publish(PublishOptions {
        muted,
        audio: Some(AudioSourceConfig {
            sample_rate: RATE,
            num_channels: channels.into(),
        }),
        ..PublishOptions::microphone()
    })
    .await
    .map_err(|_| anyhow::anyhow!("Could not send your microphone. Leave and rejoin."))
}
