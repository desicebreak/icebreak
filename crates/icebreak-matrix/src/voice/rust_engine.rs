//! A joined call on the pure-Rust engine (`matrix-rust-webrtc`): audio only.
//!
//! The microphone and speakers are Icebreak's own streams (`icebreak-audio`),
//! not libwebrtc's audio device module: a thread reads the microphone 10 ms at
//! a time into the published track, and another mixes every remote track's
//! frames, which the engine has already put in order and concealed, onto the
//! speakers. The microphone runs through the same chain as Discord's, in
//! the same order and with the same settings (`icebreak_audio::microphone`):
//! WebRTC's echo cancellation (against what that mix played), the chosen
//! noise suppression, WebRTC's gain control, Icebreak's leveling and volume,
//! and the voice gate or the push-to-talk keys. While the gate is shut the
//! track sends silence, so its RTP clock and the listeners' buffers keep
//! running. Everyone else's cameras show through `rust_video`; this engine
//! doesn't send video or show screen shares yet.
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread::JoinHandle,
};

use futures_util::StreamExt;
use icebreak_audio::{
    audio_io::{Input, Output, listing::audio_devices},
    microphone::Chain,
    noise::{BLOCK, Denoiser, PAIR},
    voice_modules,
};
use matrix_rtc_media::{
    AudioFrame, AudioSourceConfig, EndedReason, LocalTrackHandle, PublishOptions,
};

use super::*;

const RATE: u32 = 48_000;
/// The microphone is sent, and the speakers written, 20 ms at a time: the
/// engine's frame, and a pair of the chain's blocks.
const FRAME: usize = RATE as usize / 50;
const _: () = assert!(FRAME == PAIR * BLOCK);
/// Frames the speakers played that wait for the echo canceller.
const PLAYED_WAITING: usize = 8;
/// The most of one person's audio that waits for the speakers: beyond, the
/// oldest goes, so a stall never turns into lasting delay.
const MOST_WAITING: usize = FRAME * 5;
const STREAM_NAME: &str = "Icebreak voice";

/// Each remote speaker's decoded audio, waiting to be mixed.
type Voices = Arc<Mutex<HashMap<String, VecDeque<i16>>>>;
/// What the speakers played, 20 ms a frame, for the microphone's echo
/// canceller; whichever microphone thread is running holds it.
type Played = Arc<Mutex<Receiver<Vec<i16>>>>;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) async fn connected(
    call: Call,
    videos: crate::rust_webrtc::Videos,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    let result = run(&call, videos, state, commands, snapshots, remembered).await;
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
    call: &Call,
    videos: crate::rust_webrtc::Videos,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    if let Err(error) = audio_devices(state) {
        tracing::warn!(%error, "couldn't list audio devices");
    }
    Chosen::write(remembered, state);
    let mut published = voice_modules::get().channels();
    let mut microphone = publish(call, published, state.muted).await?;
    let (frames, mut captured) = mpsc::channel::<AudioFrame>(8);
    let (playing, played) = sync_channel(PLAYED_WAITING);
    let played: Played = Arc::new(Mutex::new(played));
    let mut capture = Some(Capture::start(
        state.microphone.clone(),
        frames.clone(),
        Arc::clone(&played),
        None,
    ));
    let voices: Voices = Arc::default();
    let deafened = Arc::new(AtomicBool::new(state.deafened));
    let mut playback = Some(Playback::start(
        state.speaker.clone(),
        Arc::clone(&voices),
        Arc::clone(&deafened),
        playing.clone(),
    ));
    let mut roster = call.subscribe_participants();
    let mut events = call.subscribe_call_events();
    let mut speaking = HashSet::new();
    let mut listening: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
    let mut cameras = super::rust_video::Cameras::new(videos);
    let (tracks_changed, sizes) = (cameras.changed(), Arc::clone(&cameras.sizes));
    let identity = matrix_rtc_livekit::identity_mapper(ElementCallCompat::default());
    // The LiveKit identity of each member, to match cameras to people.
    let mut members: HashMap<String, String> = HashMap::new();
    state.phase = Phase::Connected;
    state.end_to_end = true;
    state.can_film = false;
    let ended = loop {
        let people = roster.borrow_and_update().clone();
        // A stream that started before this loop subscribed to events (while
        // the microphone was published, say) shows in the roster instead.
        for person in people.iter().filter(|person| !person.is_local) {
            let speaks = person
                .streams
                .iter()
                .any(|stream| stream.kind == MediaStreamKind::Microphone);
            if speaks && !listening.contains_key(&person.member_id) {
                attach(call, person.member_id.clone(), &mut listening, &voices);
            }
        }
        let known = std::mem::take(&mut members);
        members = people
            .iter()
            .filter_map(|person| {
                let device = person.device_id.as_deref()?;
                let sfu = identity(&person.user_id, device, &person.member_id);
                Some((sfu, person.member_id.clone()))
            })
            .collect();
        if members != known {
            cameras.constrain_all(call, &members);
        }
        state.participants = people
            .iter()
            .map(|person| Participant {
                id: person.member_id.clone(),
                user: person.user_id.clone(),
                person: person.user_id.clone(),
                local: person.is_local,
                muted: if person.is_local {
                    state.muted
                } else {
                    person
                        .streams
                        .iter()
                        .filter(|stream| stream.kind == MediaStreamKind::Microphone)
                        .all(|stream| stream.muted)
                },
                deafened: person.is_local && state.deafened,
                server_muted: false,
                speaking_blocked: false,
                server_deafened: false,
                speaking: speaking.contains(&person.member_id),
                connected: person.is_local || person.reachable,
                problem: None,
                avatar: None,
                streaming: false,
                video: shown_camera(person, &cameras, &identity),
            })
            .collect();
        state.participants.sort_by(|a, b| {
            b.local
                .cmp(&a.local)
                .then_with(|| a.user.cmp(&b.user))
                .then_with(|| a.id.cmp(&b.id))
        });
        snapshots.send_replace(state.clone());
        tokio::select! {
            changed = roster.changed() => if changed.is_err() { break None },
            // A camera came or went, or its tile came into sight, went, or
            // changed size.
            () = tracks_changed.notified() => {
                if cameras.refresh() {
                    cameras.constrain_all(call, &members);
                }
            }
            () = sizes.notified() => cameras.constrain_all(call, &members),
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
                Ok(CallEvent::StreamStarted { member_id, kind: MediaStreamKind::Microphone }) => {
                    if let Some(old) = listening.remove(&member_id) {
                        old.abort();
                    }
                    attach(call, member_id, &mut listening, &voices);
                }
                Ok(CallEvent::StreamStopped { member_id, kind: MediaStreamKind::Microphone })
                | Ok(CallEvent::ParticipantLeft { member_id }) => {
                    if let Some(task) = listening.remove(&member_id) {
                        task.abort();
                    }
                    locked(&voices).remove(&member_id);
                }
                Ok(CallEvent::ActiveSpeakers { speakers }) => {
                    speaking = speakers.into_iter().map(|speaker| speaker.member_id).collect();
                }
                Ok(CallEvent::Ended { reason }) => break Some(reason),
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break None,
            },
            command = commands.recv() => match command {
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
                    playback = Some(Playback::start(state.speaker.clone(), Arc::clone(&voices), Arc::clone(&deafened), playing.clone()));
                    Chosen::write(remembered, state);
                }
                Some(Command::Camera(id)) => state.camera = Some(id),
                Some(Command::Video(true) | Command::GoLive { .. } | Command::Watch(_)) => {
                    state.error = Some("Sending video and watching streams aren't available on this build's voice engine yet.".into());
                }
                Some(_) => {}
            },
        }
    };
    for (_, task) in listening {
        task.abort();
    }
    drop((capture, playback));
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

/// What `person`'s tile shows: their camera, while they film. A muted
/// camera's tile shows the avatar: its buffers go, and the server stops
/// sending it.
fn shown_camera(
    person: &matrix_rtc_media::Participant,
    cameras: &super::rust_video::Cameras,
    identity: &matrix_rtc_core::RtcIdentityMapper,
) -> Option<icebreak_model::picture::Feed> {
    if person.is_local {
        return None;
    }
    let device = person.device_id.as_deref()?;
    let feed = cameras.feed(&identity(&person.user_id, device, &person.member_id))?;
    let filmed = person
        .streams
        .iter()
        .any(|stream| stream.kind == MediaStreamKind::Camera && !stream.muted);
    if !filmed {
        feed.show_at(None);
    }
    filmed.then(|| feed.clone())
}

/// Starts mixing one person's microphone, if the engine has subscribed it.
fn attach(
    call: &Call,
    member: String,
    listening: &mut HashMap<String, tokio::task::JoinHandle<()>>,
    voices: &Voices,
) {
    let Some(stream) = call
        .remote_track(&member, MediaStreamKind::Microphone)
        .and_then(|track| track.audio_frames())
    else {
        return;
    };
    tracing::debug!(member, "hearing a microphone");
    let task = tokio::spawn(listen(member.clone(), stream, Arc::clone(voices)));
    listening.insert(member, task);
}

/// Moves one person's decoded frames to the mix as they come.
async fn listen(
    member: String,
    mut stream: futures_util::stream::BoxStream<'static, AudioFrame>,
    voices: Voices,
) {
    while let Some(frame) = stream.next().await {
        let mut voices = locked(&voices);
        let waiting = voices.entry(member.clone()).or_default();
        // The speakers play one channel: a stereo voice is mixed down.
        let channels = frame.num_channels.max(1) as usize;
        waiting.extend(frame.data.chunks(channels).map(|sample| {
            (sample.iter().map(|&value| i32::from(value)).sum::<i32>() / sample.len() as i32) as i16
        }));
        let excess = waiting.len().saturating_sub(MOST_WAITING);
        waiting.drain(..excess);
    }
}

/// The microphone's thread, until dropped.
struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Denoiser>>>,
}

impl Capture {
    /// Reads `device` through the microphone chain into `frames`, with
    /// `denoiser` if it's the suppressor chosen, hearing `played` for echo.
    fn start(
        device: Option<String>,
        frames: mpsc::Sender<AudioFrame>,
        played: Played,
        denoiser: Option<Denoiser>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("matrix-microphone".into())
            .spawn(move || {
                icebreak_audio::audio_io::raise_thread_priority("matrix-microphone");
                let block_time = Duration::from_millis(10);
                let open = |channels| {
                    Input::<i16>::open(device.as_deref(), STREAM_NAME, RATE, channels, block_time)
                        .or_else(|_| Input::open(None, STREAM_NAME, RATE, channels, block_time))
                };
                // In two channels while the stereo setting is on, as Discord's.
                let mut channels = voice_modules::get().channels();
                let mut input = match open(channels) {
                    Ok(input) => input,
                    Err(error) => {
                        tracing::warn!(%error, "couldn't open the microphone");
                        return denoiser;
                    }
                };
                let played = locked(&played);
                // Drop what played before the microphone opened.
                while played.try_recv().is_ok() {}
                // The suppressors aren't Send, so the chain lives on this thread.
                let mut chain = Chain::new(1, denoiser);
                let mut waiting = VecDeque::<f32>::with_capacity(
                    (icebreak_audio::microphone::BEFORE_OPENING + PAIR) * BLOCK * 2,
                );
                let mut sending = false;
                // The channels last asked for, opened or not, so a microphone
                // that won't open in stereo isn't asked again every block.
                let mut asked = channels;
                while !stopping.load(Ordering::Relaxed) {
                    let wanted = voice_modules::get().channels();
                    if wanted != asked {
                        asked = wanted;
                        match open(asked) {
                            Ok(opened) => {
                                input = opened;
                                channels = asked;
                                waiting.clear();
                                sending = false;
                            }
                            Err(error) => tracing::warn!(
                                %error,
                                channels = asked,
                                "the microphone keeps its channels"
                            ),
                        }
                    }
                    let mut failed = false;
                    let sent = chain.pair(
                        channels,
                        |block| failed |= input.read(block).is_err(),
                        |hear| {
                            while let Ok(frame) = played.try_recv() {
                                hear(&frame);
                            }
                        },
                    );
                    if failed {
                        break;
                    }
                    // As Discord's call does, what the gate kept from before
                    // it opened goes out first, and speech that much later.
                    let open = sent.is_some();
                    if open && !sending {
                        waiting.clear();
                    }
                    sending = open;
                    waiting.extend(sent.unwrap_or_default());
                    let length = FRAME * usize::from(channels);
                    let mut data = vec![0i16; length];
                    if open {
                        let take = waiting.len().min(length);
                        for (sample, value) in data.iter_mut().zip(waiting.drain(..take)) {
                            *sample = (value * 32768.0).clamp(-32768.0, 32767.0) as i16;
                        }
                    }
                    let frame = AudioFrame {
                        data,
                        sample_rate: RATE,
                        num_channels: channels.into(),
                        samples_per_channel: FRAME as u32,
                    };
                    // A full queue means the network is behind: drop, as it would.
                    if let Err(mpsc::error::TrySendError::Closed(_)) = frames.try_send(frame) {
                        break;
                    }
                }
                Some(chain.processing.denoiser)
            })
            .ok();
        Self { stop, thread }
    }

    /// Stops the thread and returns its suppressor, for the next one.
    fn finish(mut self) -> Option<Denoiser> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take()?.join().ok().flatten()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The speakers' thread, until dropped: mixes 20 ms of everyone a write,
/// paced by the speakers' queue.
struct Playback {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Playback {
    fn start(
        device: Option<String>,
        voices: Voices,
        deafened: Arc<AtomicBool>,
        played: SyncSender<Vec<i16>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("matrix-speakers".into())
            .spawn(move || {
                icebreak_audio::audio_io::raise_thread_priority("matrix-speakers");
                let queue = Some(Duration::from_millis(60));
                let mut output = match Output::<i16>::open_or_default(
                    device.as_deref(),
                    STREAM_NAME,
                    RATE,
                    1,
                    queue,
                ) {
                    Ok(output) => output,
                    Err(error) => {
                        tracing::warn!(%error, "couldn't open the speakers");
                        return;
                    }
                };
                let mut mix = vec![0i32; FRAME];
                let mut out = vec![0i16; FRAME];
                while !stopping.load(Ordering::Relaxed) {
                    mix.fill(0);
                    {
                        let mut voices = locked(&voices);
                        for waiting in voices.values_mut() {
                            let take = waiting.len().min(FRAME);
                            for (sum, sample) in mix.iter_mut().zip(waiting.drain(..take)) {
                                *sum += i32::from(sample);
                            }
                        }
                    }
                    let silent = deafened.load(Ordering::Relaxed);
                    for (sample, sum) in out.iter_mut().zip(&mix) {
                        *sample = if silent {
                            0
                        } else {
                            (*sum).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
                        };
                    }
                    // Silence played is silence the canceller should expect;
                    // with the microphone closed, nothing hears it.
                    let _ = played.try_send(out.clone());
                    if output.write(&out).is_err() {
                        break;
                    }
                }
            })
            .ok();
        Self { stop, thread }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
