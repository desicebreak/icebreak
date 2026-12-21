//! A joined call: its commands, roster, speaking and reconnection until it ends.
use super::*;

pub(super) async fn connected(
    mut call: Call,
    audio: PlatformAudio,
    client: &Client,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    let result = async {
        collect_devices(&audio, state);
        state.cameras = icebreak_media::camera::list();
        ensure!(!state.speakers.is_empty(), "No speakers found. Connect an audio output and retry.");
        // A remembered device may be unplugged; the system default stands in
        // for it, and the choice is kept for when it returns.
        if let Some(id) = &state.microphone && let Err(error) = use_microphone(&audio, id) {
            tracing::warn!(%error, "using the default microphone");
        }
        if let Some(id) = &state.speaker && let Err(error) = use_speakers(&audio, id) {
            tracing::warn!(%error, "using the default speakers");
        }
        Chosen::write(remembered, state);
        let mut microphone: Option<LocalAudioTrack> = None;
        let mut roster = call.subscribe_participants();
        let mut events = call.subscribe_call_events();
        let mut speaking = HashSet::new();
        let mut encryption_fault = false;
        let mut reconnect_deadline = None;
        let own_member = call.membership_id().to_owned();
        let identity = matrix_rtc_livekit::identity_mapper(ElementCallCompat::default());
        // Key problems wait out the normal exchange after someone appears.
        let mut seen: HashMap<String, Instant> = HashMap::new();
        // LiveKit lists a participant only while they publish, and Icebreak joins
        // without a microphone track, so only a lost connection is visible.
        let mut published = HashSet::new();
        let mut device_problems: HashMap<String, Option<&'static str>> = HashMap::new();
        let mut undecryptable = HashSet::new();
        // Frames can arrive just before their key; only a lasting gap is a problem.
        let mut missing_since: HashMap<String, Instant> = HashMap::new();
        let mut checks = tokio::time::interval(KEY_CHECK_INTERVAL);
        checks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut volumes = icebreak_audio::volume::changes();
        let mut talk = icebreak_audio::push_to_talk::changes();
        // The volume each remote audio track plays at, by track id.
        let mut volumes_set: HashMap<String, f32> = HashMap::new();
        let mut filming: Option<Filming> = None;
        let mut opening: Opening = None;
        let mut watching = Watching::default();
        // The LiveKit identity of each member, to match cameras to people.
        let mut members: HashMap<String, String> = HashMap::new();
        state.can_film = cfg!(any(target_os = "linux", windows));
        state.phase = Phase::Connected;
        // Icebreak joins only encrypted rooms' calls, whose media LiveKit
        // encrypts frame by frame with the call's keys.
        state.end_to_end = true;
        loop {
            // In push-to-talk the microphone's track is off while the key is
            // up: it sends silence, so nobody hears it or sees it speak, and
            // others don't see it muted. Muting turns it off on its own.
            if let Some(track) = &microphone && !state.muted {
                let sending = icebreak_audio::push_to_talk::sending();
                if track.rtc_track().enabled() != sending {
                    track.rtc_track().set_enabled(sending);
                }
            }
            let people = roster.borrow_and_update().clone();
            let now = Instant::now();
            seen.retain(|member, _| people.iter().any(|person| &person.member_id == member));
            published.retain(|member| people.iter().any(|person| &person.member_id == member));
            device_problems.retain(|member, _| people.iter().any(|person| &person.member_id == member));
            missing_since.retain(|member, _| people.iter().any(|person| &person.member_id == member));
            for person in people.iter().filter(|person| !person.is_local) {
                seen.entry(person.member_id.clone()).or_insert(now);
                if !device_problems.contains_key(&person.member_id) {
                    device_problems.insert(person.member_id.clone(), device_problem(client, person).await);
                }
            }
            let present: HashSet<String> = call.session().room().remote_participants().keys().map(ToString::to_string).collect();
            let known = members.len();
            members = people.iter()
                .filter_map(|person| Some((identity(&person.user_id, person.device_id.as_deref()?, &person.member_id), person.member_id.clone())))
                .collect();
            if members.len() != known {
                watching.constrain_all(&call, &members);
            }
            state.participants = people.iter().map(|person| {
                let sfu_identity = person.device_id.as_deref().map(|device| identity(&person.user_id, device, &person.member_id));
                let present = sfu_identity.as_ref().is_some_and(|id| present.contains(id));
                // Element mutes its camera track rather than unpublishing it.
                let filmed = person.streams.iter().any(|stream| stream.kind == MediaStreamKind::Camera && !stream.muted);
                let video = if person.is_local {
                    filming.as_ref().filter(|_| state.camera_phase != CameraPhase::Off).map(|filming| filming.feed.clone())
                } else {
                    let feed = sfu_identity.as_deref().and_then(|id| watching.feed(id));
                    // A muted camera's tile shows the avatar: its buffers go,
                    // and the server stops sending it.
                    if !filmed && let Some(feed) = feed {
                        feed.show_at(None);
                    }
                    feed.filter(|_| filmed).cloned()
                };
                if present {
                    published.insert(person.member_id.clone());
                }
                let connected = person.is_local || present || !published.contains(&person.member_id);
                let settled = seen.get(&person.member_id).is_some_and(|since| now.duration_since(*since) >= KEY_GRACE);
                let problem = if person.is_local {
                    None
                } else if let Some(Some(problem)) = device_problems.get(&person.member_id).filter(|_| settled) {
                    Some(*problem)
                } else if undecryptable.contains(&person.member_id) {
                    Some("Their audio can't be decrypted. They may need to rejoin.")
                } else if missing_since.get(&person.member_id).is_some_and(|since| now.duration_since(*since) >= KEY_GRACE)
                    || (settled && connected && sfu_identity.is_some_and(|id| !call.imported_key_for(&id))) {
                    Some("Their audio key hasn't arrived, so you can't hear them yet.")
                } else {
                    None
                };
                Participant {
                    id: person.member_id.clone(), user: person.user_id.clone(), person: person.user_id.clone(), local: person.is_local,
                    muted: if person.is_local { state.muted } else { person.streams.iter().filter(|stream| stream.kind == MediaStreamKind::Microphone).all(|stream| stream.muted) },
                    deafened: person.is_local && state.deafened,
                    server_muted: false,
                    speaking_blocked: false,
                    server_deafened: false,
                    speaking: speaking.contains(&person.member_id),
                    connected,
                    problem: problem.map(str::to_owned),
                    avatar: None,
                    streaming: false,
                    video,
                }
            }).collect();
            state.participants.sort_by(|a,b| b.local.cmp(&a.local).then_with(|| a.user.cmp(&b.user)).then_with(|| a.id.cmp(&b.id)));
            let users: HashMap<String, String> = people.iter()
                .filter_map(|person| Some((identity(&person.user_id, person.device_id.as_deref()?, &person.member_id), person.user_id.clone())))
                .collect();
            set_volumes(&call, &users, &mut volumes_set);
            state.warning = state.participants.iter().find_map(|person| person.problem.as_ref().map(|problem| format!("{}: {problem}", person.user)));
            snapshots.send_replace(state.clone());
            tokio::select! {
                command = commands.recv() => match command {
                    None | Some(Command::Leave) => break,
                    Some(Command::Join(_)) => state.error = Some("Leave your current voice channel before joining another.".into()),
                    Some(command @ (Command::Mute(_) | Command::Deafen(false))) => {
                        // Unmuting while deafened means wanting to talk, which needs hearing too.
                        // Undeafening unmutes only one who wasn't muted when deafening.
                        let unmute = std::mem::take(&mut state.unmute_on_undeafen);
                        let muted = match command { Command::Mute(muted) => Some(muted), _ => unmute.then_some(false) };
                        if muted != Some(true) && state.deafened {
                            set_hearing(&call, true);
                            state.deafened = false;
                        }
                        if let Some(muted) = muted {
                            let result = set_muted(&call, &audio, &mut microphone, muted).await;
                            match result { Ok(()) => { state.muted = muted; state.error = None; }, Err(error) => { state.muted = true; state.error = Some(said(&error.to_string(), "Could not open your microphone. Check permissions or choose another device.", "Your microphone isn't connected. Choose another in Voice settings.")); } }
                        }
                    }
                    Some(command @ (Command::Deafen(true) | Command::DeafenUnmuted)) => {
                        // The user's own mute stays as it was beneath the deafening, as in Discord's client.
                        state.unmute_on_undeafen |= !state.muted || matches!(command, Command::DeafenUnmuted);
                        set_muted(&call, &audio, &mut microphone, true).await?;
                        state.muted = true;
                        state.deafened = true;
                        set_hearing(&call, false);
                    }
                    Some(Command::Devices) => {
                        collect_devices(&audio, state);
                        state.cameras = icebreak_media::camera::list();
                    }
                    Some(Command::Microphone(id)) => {
                        match use_microphone(&audio, &id) {
                            Ok(()) => { state.microphone = Some(id); state.error = None; Chosen::write(remembered, state); },
                            Err(_) => {
                                set_muted(&call, &audio, &mut microphone, true).await?;
                                state.muted = true;
                                state.error = Some("Could not switch microphone. Refresh devices and choose another.".into());
                            }
                        }
                    }
                    Some(Command::Speaker(id)) => {
                        match use_speakers(&audio, &id) {
                            Ok(()) => { state.speaker = Some(id); state.error = None; Chosen::write(remembered, state); },
                            Err(_) => state.error = Some("Could not switch speakers. Refresh devices and choose another.".into()),
                        }
                    }
                    Some(Command::Camera(id)) => {
                        if state.camera_phase != CameraPhase::Off && let Some(filming) = &mut filming {
                            opening = Some(Box::pin(filming.open(Some(&id))));
                        }
                        state.camera = Some(id);
                        Chosen::write(remembered, state);
                    }
                    Some(Command::Video(true)) => if state.camera_phase == CameraPhase::Off {
                        let made = match &mut filming {
                            Some(filming) => Ok(filming),
                            None => Filming::new().map(|made| filming.insert(made)),
                        };
                        match made {
                            Ok(filming) => {
                                opening = Some(Box::pin(filming.open(state.camera.as_deref())));
                                state.camera_phase = CameraPhase::Starting;
                                state.error = None;
                            }
                            Err(error) => state.error = Some(said(&error.to_string(), "Could not start your camera.", "No camera found. Connect one and try again.")),
                        }
                    }
                    Some(Command::Video(false)) => {
                        opening = None;
                        if let Some(filming) = &mut filming {
                            filming.pause();
                            icebreak_media::voice_devices::trim_after_call();
                        }
                        state.camera_phase = CameraPhase::Off;
                    }
                    Some(Command::StreamAudio(audio)) => { state.share_audio(audio); Chosen::write(remembered, state); },
                    Some(Command::GoLive { .. }) => state.error = Some("Screen sharing works in Discord calls for now.".into()),
                    Some(Command::StreamResolution(_) | Command::StreamFps(_) | Command::StopLive | Command::SwitchLive | Command::Watch(_) | Command::StopWatching(_) | Command::Soundboard(_) | Command::PreviewSound(_) | Command::FavoriteSound(..) | Command::LeaveStale) => {}
                },
                result = camera::opened(&mut opening) => {
                    opening = None;
                    let result = match (result, filming.as_mut()) {
                        (Ok(camera), Some(filming)) => filming.opened(&call, camera).await,
                        (result, _) => result.map(drop),
                    };
                    match result {
                        Ok(()) => state.camera_phase = CameraPhase::On,
                        Err(error) => {
                            if let Some(filming) = &mut filming {
                                filming.pause();
                            }
                            state.camera_phase = CameraPhase::Off;
                            state.error = Some(said(&error.to_string(), "Could not start your camera.", "No camera found. Connect one and try again."));
                        }
                    }
                }
                changed = roster.changed() => if changed.is_err() { bail!("Voice ended. Join again to reconnect."); },
                () = icebreak_audio::push_to_talk::changed(&mut talk) => {}
                // Device trust can change while connected, for example after
                // verifying someone in another client.
                _ = checks.tick() => device_problems.clear(),
                event = events.recv() => match event {
                    Ok(CallEvent::ActiveSpeakers { speakers }) => speaking = speakers.into_iter().map(|speaker| speaker.member_id).collect(),
                    Ok(CallEvent::MediaConnectionState { degraded }) => {
                        state.phase = if degraded { Phase::Reconnecting } else { Phase::Connected };
                        if degraded { reconnect_deadline.get_or_insert(Instant::now() + Duration::from_secs(60)); } else { reconnect_deadline = None; }
                    }
                    Ok(CallEvent::Ended { .. }) => bail!("Voice disconnected. Check your connection and join again."),
                    // Only our own sender failing means our audio is unprotected.
                    Ok(CallEvent::FrameEncryptionState { member_id, state: encryption, .. }) if member_id == own_member => {
                        if encryption.is_failure() {
                            set_muted(&call, &audio, &mut microphone, true).await?;
                            state.muted = true;
                            encryption_fault = true;
                            state.end_to_end = false;
                            state.error = Some("Audio encryption failed. Your microphone is muted. Check device verification or rejoin.".into());
                        } else if encryption_fault {
                            encryption_fault = false;
                            state.end_to_end = true;
                            state.error = None;
                        }
                    }
                    Ok(CallEvent::FrameEncryptionState { member_id, state: encryption, .. }) => {
                        match encryption {
                            matrix_rtc_media::FrameEncryptionState::Ok => {
                                missing_since.remove(&member_id);
                                if undecryptable.remove(&member_id) {
                                    tracing::info!(member = %member_id, "participant audio decrypts again");
                                }
                            }
                            matrix_rtc_media::FrameEncryptionState::MissingKey => {
                                missing_since.entry(member_id).or_insert_with(Instant::now);
                            }
                            _ => {
                                tracing::warn!(member = %member_id, state = ?encryption, "participant audio cannot be decrypted");
                                missing_since.remove(&member_id);
                                undecryptable.insert(member_id);
                            }
                        }
                    }
                    Ok(CallEvent::KeyDiscarded { .. }) => state.error = Some("A participant's audio key was refused. They may need to verify their device.".into()),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => bail!("Voice ended. Join again to reconnect."),
                    _ => {}
                },
                // A camera's tile came into sight, went, or changed size.
                () = watching.shown.notified() => watching.constrain_all(&call, &members),
                event = call.events().recv() => match event {
                    Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(track), .. }) => {
                        if state.deafened { track.disable(); }
                    },
                    Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Video(track), publication, participant }) => {
                        if publication.source() == TrackSource::Camera {
                            watching.subscribed(participant.identity().to_string(), &track);
                            watching.constrain_all(&call, &members);
                        }
                    }
                    Some(RoomEvent::TrackUnsubscribed { publication, participant, .. }) if publication.source() == TrackSource::Camera => {
                        watching.unsubscribed(participant.identity().as_str());
                    }
                    // A full reconnect republishes our microphone with a new
                    // frame cryptor at key index 0, which late joiners cannot use.
                    Some(RoomEvent::LocalTrackRepublished { .. }) => {
                        tracing::info!("microphone republished after reconnecting; restoring its key index");
                        call.reassert_local_key_index();
                    }
                    Some(RoomEvent::Disconnected { .. }) | None => bail!("Voice disconnected. Check your connection and join again."),
                    _ => {}
                },
                // The next turn plays everyone at their new volumes.
                Ok(()) = volumes.changed() => {}
                _ = reconnect_timeout(reconnect_deadline) => bail!("Voice could not reconnect within 60 seconds. Join again when your connection returns."),
            }
        }
        // Leaving takes the track out of the call; the camera closes here.
        drop(opening);
        drop(filming);
        drop(watching);
        if let Some(track) = microphone.take() {
            track.mute();
            if audio.is_recording_initialized() { let _ = audio.stop_recording(); }
        }
        Ok(())
    }.await;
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

/// How often device trust is checked again while connected.
pub(super) const KEY_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// Media keys normally arrive within a few seconds of someone joining.
pub(super) const KEY_GRACE: Duration = Duration::from_secs(10);

/// Icebreak's media-key policy shares keys only with cross-signed devices, and the
/// SDK reports withheld keys only in its log. Predict that outcome here so the
/// user learns why someone cannot hear them, instead of hearing silence.
pub(super) async fn device_problem(
    client: &Client,
    person: &matrix_rtc_media::Participant,
) -> Option<&'static str> {
    let Ok(user) = matrix_sdk::ruma::OwnedUserId::try_from(person.user_id.as_str()) else {
        return Some("Unrecognized account; audio keys can't be exchanged.");
    };
    // One verified user with a changed identity blocks every key we send.
    if let Ok(Some(identity)) = client.encryption().get_user_identity(&user).await
        && identity.has_verification_violation()
    {
        return Some(
            "Changed identity since you verified them. Nobody can receive your audio key until you verify them again in a Matrix client.",
        );
    }
    let Some(device) = person.device_id.as_deref() else {
        return Some("Unknown device; audio keys can't be exchanged.");
    };
    match client.encryption().get_device(&user, device.into()).await {
        Ok(Some(device)) if device.is_cross_signed_by_owner() => None,
        Ok(Some(_)) => Some(
            "Unverified device. It can't receive your audio key, and Icebreak refuses its key.",
        ),
        _ => Some("Unknown device; your audio key may not reach it."),
    }
}
