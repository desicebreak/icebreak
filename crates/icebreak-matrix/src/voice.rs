//! Matrix voice: a MatrixRTC call over LiveKit, from joining until leaving.
#[cfg(feature = "matrix-libwebrtc")]
use std::collections::HashMap;
use std::{collections::HashSet, path::Path, time::Duration};

use anyhow::{Context, Result, bail, ensure};
#[cfg(feature = "matrix-libwebrtc")]
use livekit::{
    PlatformAudio, RoomEvent,
    options::TrackPublishOptions,
    prelude::{LocalAudioTrack, RemoteTrack, TrackSource},
    rtc_engine::lk_runtime::LkRuntime,
    webrtc::peer_connection_factory::native::PeerConnectionFactoryExt,
};
#[cfg(feature = "matrix-libwebrtc")]
use matrix_rtc_livekit::compat::ElementCallCompat;
use matrix_rtc_livekit::{Call, CallOptions};
use matrix_rtc_media::{CallEvent, MediaStreamKind};
use matrix_sdk::{
    Client, Room,
    ruma::{OwnedRoomId, api::client::state::get_state_event_for_key},
};
use tokio::sync::{mpsc, watch};
#[cfg(feature = "matrix-libwebrtc")]
use tokio::time::Instant;

#[cfg(feature = "matrix-libwebrtc")]
use icebreak_audio::audio_io::listing::{audio, collect_devices, device_id};
use icebreak_media::{
    camera::{self, Opening},
    voice_devices::{Chosen, ShareAudio, devices},
};
#[cfg(feature = "matrix-libwebrtc")]
use icebreak_model::voice::Participant;
use icebreak_model::voice::{CameraPhase, Command, Phase, State, said};

#[cfg(feature = "matrix-libwebrtc")]
use crate::video::{Filming, Watching};
use crate::{calls::require_trusted_encrypted_room, session::SessionLease};

#[cfg(not(any(feature = "matrix-rust-webrtc", feature = "matrix-libwebrtc")))]
compile_error!("Matrix calls need an engine: matrix-rust-webrtc or matrix-libwebrtc");

/// The MatrixRTC slot every Icebreak voice channel uses.
const SLOT: &str = "m.call#ROOM";
/// How long a membership survives without refreshes, for example after a
/// crash. MSC4354 does not allow less than five minutes.
const STICKY_DURATION_MS: u64 = 300_000;

/// A Matrix call in a voice channel, from joining until leaving.
pub async fn call(
    session: &SessionLease,
    id: String,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    match joining(session, id, state, commands, snapshots).await? {
        // The pure-Rust engine brings its own audio, not libwebrtc's.
        #[cfg(feature = "matrix-rust-webrtc")]
        Some((call, Media::Rust(media))) => {
            let client = &session.client;
            rust_engine::connected(call, media, client, state, commands, snapshots, remembered)
                .await
        }
        #[cfg(feature = "matrix-libwebrtc")]
        Some((call, Media::Libwebrtc(audio))) => {
            connected(
                call,
                audio,
                &session.client,
                state,
                commands,
                snapshots,
                remembered,
            )
            .await
        }
        None => Ok(()),
    }
}

/// Removes memberships this device left in voice channels, for example after
/// Icebreak was killed.
pub async fn leave_stale(session: &SessionLease) {
    for room in session
        .client
        .joined_rooms()
        .into_iter()
        .filter(|room| room.is_call())
    {
        leave_stale_memberships(&session.client, &room).await;
    }
}

/// Commands remain responsive while signalling and transport connection are
/// pending. Cancellation is polled through membership cleanup, never dropped.
async fn joining(
    session: &SessionLease,
    id: String,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
) -> Result<Option<(Call, Media)>> {
    let id = OwnedRoomId::try_from(id)?;
    let room = session
        .client
        .get_room(&id)
        .context("Join this channel in a Matrix client first.")?;
    state.name = room
        .cached_display_name()
        .map(|name| name.to_string())
        .unwrap_or_else(|| id.to_string());
    snapshots.send_replace(state.clone());
    let (cancel, mut cancellation) = watch::channel(false);
    let result = async {
        // Before membership exists, cancellation can discard a slow room check.
        tokio::select! {
            biased;
            _ = cancellation.changed() => return Ok(None),
            result = require_voice_channel(&room) => result?,
        }
        let mut options = call_options(&room)?;
        // libwebrtc's audio device module, unless another engine carries media.
        let media = match media_backend() {
            Some((backend, media)) => {
                options.media_backend = Some(backend);
                media
            }
            #[cfg(feature = "matrix-libwebrtc")]
            None => Media::Libwebrtc(audio()?),
            #[cfg(not(feature = "matrix-libwebrtc"))]
            None => bail!("This build has no engine for calls."),
        };
        // A membership left by a crash would otherwise appear beside the new one.
        leave_stale_memberships(&session.client, &room).await;
        let call = Call::join_cancellable(&room, options, cancellation)
            .await
            .map_err(join_error)?;
        let Some(call) = call else {
            return Ok(None);
        };
        // The Rust engine always encrypts, with the call's key ring.
        #[cfg(feature = "matrix-libwebrtc")]
        if matches!(media, Media::Libwebrtc(_)) && !call.session().room().e2ee_manager().enabled() {
            let _ = tokio::time::timeout(Duration::from_secs(10), call.leave()).await;
            bail!("Voice encryption is unavailable. This connection was refused.");
        }
        Ok::<_, anyhow::Error>(Some((call, media)))
    };
    tokio::pin!(result);
    let deadline = tokio::time::sleep(Duration::from_secs(35));
    tokio::pin!(deadline);
    let mut cancelled = false;
    loop {
        tokio::select! {
            biased;
            command = commands.recv(), if !cancelled => {
                match command {
                    None | Some(Command::Leave) => {
                        cancelled = true;
                        state.phase = Phase::Leaving;
                        cancel.send_replace(true);
                    }
                    // Saved once the call connects.
                    Some(Command::Microphone(id)) => state.microphone = Some(id),
                    Some(Command::Speaker(id)) => state.speaker = Some(id),
                    Some(Command::Camera(id)) => state.camera = Some(id),
                    Some(Command::Devices) => { let _ = devices(state); }
                    _ => {}
                }
                snapshots.send_replace(state.clone());
            }
            _ = &mut deadline, if !cancelled => {
                cancelled = true;
                state.phase = Phase::Leaving;
                state.error = Some("Voice joining timed out. Check the calling service and retry.".into());
                cancel.send_replace(true);
                snapshots.send_replace(state.clone());
            }
            result = &mut result => {
                // A connection may finish in the same turn as Leave. Never
                // publish Connected for a join the user has cancelled.
                if cancelled {
                    return match result {
                        Ok(Some((call, _media))) => {
                            tokio::time::timeout(Duration::from_secs(10), call.leave()).await
                                .context("Voice departure timed out. Check the connection before retrying.")?
                                .map_err(|_| anyhow::anyhow!("Could not finish leaving voice. Check the connection before retrying."))?;
                            Ok(None)
                        }
                        other => other,
                    };
                }
                return result;
            }
        }
    }
}

/// The library reports join failures as text; keep the cause users can act on.
fn join_error(error: matrix_rtc_livekit::CallError) -> anyhow::Error {
    let text = error.to_string();
    let message = if text.contains("no livekit transport") {
        "This homeserver doesn't advertise a MatrixRTC calling service (MSC4143). Ask its administrator to add one, or set ICEBREAK_RTC_AUTHORIZATION_URL."
    } else if matches!(error, matrix_rtc_livekit::CallError::Media(_)) {
        "The calling service refused the voice connection. Check that it allows this homeserver, then retry."
    } else {
        "Could not join or finish leaving voice. Check the calling service and connection, then retry."
    };
    tracing::warn!(kind = call_error_kind(&error), "voice join failed");
    anyhow::anyhow!(message)
}

fn call_error_kind(error: &matrix_rtc_livekit::CallError) -> &'static str {
    match error {
        matrix_rtc_livekit::CallError::Signalling(_) => "signalling",
        matrix_rtc_livekit::CallError::Media(_) => "media",
        _ => "other",
    }
}

pub(crate) async fn require_voice_channel(room: &Room) -> Result<()> {
    ensure!(
        room.state() == matrix_sdk::RoomState::Joined,
        "Join this channel in a Matrix client first."
    );
    ensure!(room.is_call(), "Select a voice channel to join voice.");
    require_trusted_encrypted_room(room).await?;
    // Read authoritative slot content before joining. An encrypted Matrix room
    // alone does not require the RTC slot to encrypt its media.
    let slot = room
        .client()
        .send(get_state_event_for_key::v3::Request::new(
            room.room_id().to_owned(),
            "m.rtc.slot".into(),
            SLOT.into(),
        ))
        .await
        .map_err(|_| {
            anyhow::anyhow!("This voice channel has no available call. Ask its owner to set it up.")
        })?;
    let content: serde_json::Value = serde_json::from_str(slot.event_or_content.get())?;
    ensure!(
        content
            .get("encryption")
            .and_then(|value| value.get("type"))
            .and_then(|value| value.as_str())
            == Some("m.per_member"),
        "This voice channel does not require encrypted audio. Ask its owner to enable it."
    );
    Ok(())
}

fn call_options(room: &Room) -> Result<CallOptions> {
    let configured = std::env::var("ICEBREAK_RTC_AUTHORIZATION_URL").ok();
    let fallback = configured.or_else(|| {
        (room.client().homeserver().as_str() == "http://localhost:18008/")
            .then(|| "http://localhost:16080".into())
    });
    if let Some(url) = &fallback {
        let url = url::Url::parse(url)
            .context("Invalid calling-service URL. Check Icebreak's configuration.")?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        ensure!(
            url.scheme() == "https" || (url.scheme() == "http" && local),
            "The calling-service URL needs HTTPS."
        );
        ensure!(
            url.username().is_empty() && url.password().is_none(),
            "The calling-service URL must not contain credentials."
        );
    }
    Ok(CallOptions {
        livekit_service_url_fallback: fallback,
        sticky_duration_ms: Some(STICKY_DURATION_MS),
        ..Default::default()
    })
}

/// Asks for `member`'s camera at the size its feed shows, or pauses it.
pub(crate) fn constrain(call: &Call, member: &str, feed: &icebreak_model::picture::Feed) {
    use matrix_rtc_media::{Dimensions, MediaConstraints, VideoDetail};
    let shown = feed.shown_at();
    call.set_constraints(
        member,
        MediaStreamKind::Camera,
        MediaConstraints {
            visible: shown.is_some(),
            detail: shown.map_or(VideoDetail::Auto, |(width, height)| {
                VideoDetail::Dimensions(Dimensions { width, height })
            }),
            ..MediaConstraints::default()
        },
    );
}

/// What carries a joined call's media.
enum Media {
    /// libwebrtc, through its audio device module.
    #[cfg(feature = "matrix-libwebrtc")]
    Libwebrtc(PlatformAudio),
    /// The pure-Rust engine, and the video it receives.
    #[cfg(feature = "matrix-rust-webrtc")]
    #[cfg_attr(
        feature = "matrix-libwebrtc",
        expect(dead_code, reason = "the build runs calls on libwebrtc")
    )]
    Rust(rust_engine::Media),
}

type Backend = std::sync::Arc<dyn matrix_rtc_livekit::backend::MediaBackend>;

/// The media engine other than libwebrtc a call runs on: the pure-Rust one,
/// unless the build asks for libwebrtc's (`matrix-libwebrtc`).
#[cfg(all(feature = "matrix-rust-webrtc", not(feature = "matrix-libwebrtc")))]
fn media_backend() -> Option<(Backend, Media)> {
    let backend = crate::rust_webrtc::RustBackend::default();
    let media = Media::Rust((backend.remote.clone(), backend.sources.clone()));
    Some((std::sync::Arc::new(backend), media))
}

#[cfg(not(all(feature = "matrix-rust-webrtc", not(feature = "matrix-libwebrtc"))))]
fn media_backend() -> Option<(Backend, Media)> {
    None
}

/// Chooses a microphone by Icebreak's device id, reopening capture if it was running.
#[cfg(feature = "matrix-libwebrtc")]
fn use_microphone(audio: &PlatformAudio, id: &str) -> Result<()> {
    let index = audio
        .recording_devices()
        .find(|device| device_id(device.id.as_str(), &device.name) == id)
        .and_then(|device| u16::try_from(device.index).ok())
        .context("Selected microphone is unavailable. Choose another device.")?;
    let runtime = LkRuntime::instance();
    let factory = runtime.pc_factory();
    let running = factory.recording_is_initialized();
    ensure!(
        (!running || factory.stop_recording())
            && factory.set_recording_device(index)
            && (!running || (factory.init_recording() && factory.start_recording())),
        "Could not switch microphone. Refresh devices and choose another."
    );
    Ok(())
}

/// Chooses speakers by Icebreak's device id, reopening playout if it was running.
#[cfg(feature = "matrix-libwebrtc")]
fn use_speakers(audio: &PlatformAudio, id: &str) -> Result<()> {
    let index = audio
        .playout_devices()
        .find(|device| device_id(device.id.as_str(), &device.name) == id)
        .and_then(|device| u16::try_from(device.index).ok())
        .context("Selected speakers are unavailable. Choose another device.")?;
    let runtime = LkRuntime::instance();
    let factory = runtime.pc_factory();
    let running = factory.playout_is_initialized();
    ensure!(
        (!running || factory.stop_playout())
            && factory.set_playout_device(index)
            && (!running || (factory.init_playout() && factory.start_playout())),
        "Could not switch speakers. Refresh devices and choose another."
    );
    Ok(())
}

#[cfg(feature = "matrix-libwebrtc")]
mod connected;
#[cfg(feature = "matrix-libwebrtc")]
mod controls;
#[cfg(feature = "matrix-rust-webrtc")]
mod rust_audio;
#[cfg(all(feature = "matrix-rust-webrtc", not(target_os = "linux")))]
pub(crate) mod rust_cpu_simulcast;
#[cfg(feature = "matrix-rust-webrtc")]
mod rust_engine;
#[cfg(feature = "matrix-rust-webrtc")]
pub(crate) mod rust_filming;
#[cfg(all(feature = "matrix-rust-webrtc", target_os = "linux"))]
pub(crate) mod rust_gpu_screens;
#[cfg(all(feature = "matrix-rust-webrtc", target_os = "linux"))]
pub(crate) mod rust_gpu_simulcast;
#[cfg(feature = "matrix-rust-webrtc")]
mod rust_keys;
#[cfg(feature = "matrix-rust-webrtc")]
mod rust_roster;
#[cfg(feature = "matrix-rust-webrtc")]
mod rust_screens;
#[cfg(all(feature = "matrix-rust-webrtc", target_os = "linux"))]
pub(crate) mod rust_sharing;
#[cfg(all(feature = "matrix-rust-webrtc", not(target_os = "linux")))]
#[path = "voice/rust_no_sharing.rs"]
mod rust_sharing;
#[cfg(feature = "matrix-rust-webrtc")]
pub(crate) mod rust_simulcast;
#[cfg(feature = "matrix-rust-webrtc")]
mod rust_video;
#[cfg(all(test, target_os = "linux"))]
mod tests;

mod stale;
mod trust;

#[cfg(feature = "matrix-libwebrtc")]
use connected::*;
#[cfg(feature = "matrix-libwebrtc")]
use controls::*;
use stale::leave_stale_memberships;
