//! What a joined call on libwebrtc is told to do: volumes, hearing and muting.
use super::*;

pub(super) async fn reconnect_timeout(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// Plays or silences everyone else in the call.
/// Plays each person's audio at the volume chosen for them, telling WebRTC
/// only of changes. `users` maps LiveKit identities to Matrix user ids.
pub(super) fn set_volumes(
    call: &Call,
    users: &HashMap<String, String>,
    set: &mut HashMap<String, f32>,
) {
    let mut open = HashSet::new();
    for (identity, participant) in call.session().room().remote_participants() {
        let Some(user) = users.get(identity.as_str()) else {
            continue;
        };
        // WebRTC accepts source gains up to 10, even when two boosts combine.
        let volume =
            icebreak_audio::volume::heard(icebreak_audio::volume::Kind::Voice, user).min(10.0);
        for publication in participant.track_publications().values() {
            if let Some(RemoteTrack::Audio(track)) = publication.track() {
                let id = track.rtc_track().id();
                if set.get(&id) != Some(&volume)
                    && webrtc_sys::audio_track::ffi::set_audio_track_volume(&id, f64::from(volume))
                {
                    set.insert(id.clone(), volume);
                }
                open.insert(id);
            }
        }
    }
    set.retain(|id, _| open.contains(id));
}

pub(super) fn set_hearing(call: &Call, hearing: bool) {
    for person in call.session().room().remote_participants().values() {
        for publication in person.track_publications().values() {
            if let Some(RemoteTrack::Audio(track)) = publication.track() {
                if hearing {
                    track.enable();
                } else {
                    track.disable();
                }
            }
        }
    }
}

pub(super) async fn set_muted(
    call: &Call,
    audio: &PlatformAudio,
    microphone: &mut Option<LocalAudioTrack>,
    muted: bool,
) -> Result<()> {
    if muted {
        if let Some(track) = microphone.as_ref() {
            track.mute();
            if audio.is_recording_initialized() {
                audio.stop_recording().context(
                    "Could not stop microphone capture. Leave voice to release the device.",
                )?;
            }
        }
    } else {
        ensure!(
            audio.recording_devices().next().is_some(),
            "No microphone found. Connect a microphone and refresh devices."
        );
        if let Some(track) = microphone.as_ref() {
            audio.start_recording().context(
                "Could not start your microphone. Check permissions or choose another device.",
            )?;
            track.unmute();
        } else {
            let track =
                LocalAudioTrack::create_audio_track("Icebreak microphone", audio.rtc_source());
            let result = tokio::time::timeout(
                Duration::from_secs(10),
                call.publish_audio_track(
                    track.clone(),
                    TrackPublishOptions {
                        source: TrackSource::Microphone,
                        ..Default::default()
                    },
                ),
            )
            .await;
            match result {
                Ok(Ok(_)) => {
                    *microphone = Some(track);
                    if audio.start_recording().is_err() {
                        if let Some(track) = microphone.as_ref() {
                            track.mute();
                        }
                        let _ = audio.stop_recording();
                        bail!(
                            "Could not start your microphone. Check permissions or choose another device."
                        );
                    }
                }
                _ => {
                    track.mute();
                    let _ = audio.stop_recording();
                    bail!(
                        "Could not publish your microphone. Check permissions and connection, then retry."
                    );
                }
            }
        }
    }
    Ok(())
}
