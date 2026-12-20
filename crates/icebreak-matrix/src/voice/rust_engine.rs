//! A joined call on the pure-Rust engine (`matrix-rust-webrtc`): audio only.
//!
//! The microphone and speakers are Icebreak's own streams (`icebreak-audio`),
//! not libwebrtc's audio device module: a thread reads the microphone 10 ms at
//! a time into the published track, and another mixes every remote track's
//! frames, which the engine has already put in order and concealed, onto the
//! speakers. The microphone goes through WebRTC's echo cancellation (against
//! what that mix played) and gain control, as Discord's does
//! (`icebreak_audio::apm`). Cameras and screen sharing aren't on this engine
//! yet.
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

use futures_util::StreamExt;
use icebreak_audio::{
    apm::{Apm, ECHO_DELAY_MS},
    audio_io::{Input, Output, listing::audio_devices},
};
use matrix_rtc_media::{AudioFrame, EndedReason, PublishOptions};

use super::*;

const RATE: u32 = 48_000;
/// The microphone is read and sent 10 ms at a time.
const CHUNK: usize = RATE as usize / 100;
/// The speakers are written 20 ms at a time, the engine's frame.
const FRAME: usize = RATE as usize / 50;
/// The most of one person's audio that waits for the speakers: beyond, the
/// oldest goes, so a stall never turns into lasting delay.
const MOST_WAITING: usize = FRAME * 5;
const STREAM_NAME: &str = "Icebreak voice";

/// Each remote speaker's decoded audio, waiting to be mixed.
type Voices = Arc<Mutex<HashMap<String, VecDeque<i16>>>>;
/// The echo canceller the speakers' thread tells what it played and the
/// microphone's thread takes that out with.
type Echo = Arc<Mutex<Apm>>;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) async fn connected(
    call: Call,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    let result = run(&call, state, commands, snapshots, remembered).await;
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
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    if let Err(error) = audio_devices(state) {
        tracing::warn!(%error, "couldn't list audio devices");
    }
    Chosen::write(remembered, state);
    let microphone = call
        .publish(PublishOptions {
            muted: state.muted,
            ..PublishOptions::microphone()
        })
        .await
        .map_err(|_| anyhow::anyhow!("Could not send your microphone. Leave and rejoin."))?;
    let (frames, mut captured) = mpsc::channel::<AudioFrame>(8);
    let echo: Echo = Arc::new(Mutex::new(Apm::echo(1)));
    locked(&echo).set_stream_delay_ms(ECHO_DELAY_MS);
    let mut capture = Some(Capture::start(
        state.microphone.clone(),
        frames.clone(),
        Arc::clone(&echo),
    ));
    let voices: Voices = Arc::default();
    let deafened = Arc::new(AtomicBool::new(state.deafened));
    let mut playback = Some(Playback::start(
        state.speaker.clone(),
        Arc::clone(&voices),
        Arc::clone(&deafened),
        Arc::clone(&echo),
    ));
    let mut roster = call.subscribe_participants();
    let mut events = call.subscribe_call_events();
    let mut speaking = HashSet::new();
    let mut listening: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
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
                video: None,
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
            Some(frame) = captured.recv() => {
                if !state.muted && icebreak_audio::push_to_talk::sending() {
                    let _ = microphone.capture_audio(frame).await;
                }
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
                    drop(capture.take());
                    capture = Some(Capture::start(state.microphone.clone(), frames.clone(), Arc::clone(&echo)));
                    Chosen::write(remembered, state);
                }
                Some(Command::Speaker(id)) => {
                    state.speaker = Some(id);
                    drop(playback.take());
                    playback = Some(Playback::start(state.speaker.clone(), Arc::clone(&voices), Arc::clone(&deafened), Arc::clone(&echo)));
                    Chosen::write(remembered, state);
                }
                Some(Command::Camera(id)) => state.camera = Some(id),
                Some(Command::Video(true) | Command::GoLive { .. } | Command::Watch(_)) => {
                    state.error = Some("Video isn't available on this build's voice engine yet.".into());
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
        let channels = frame.num_channels.max(1) as usize;
        waiting.extend(frame.data.chunks(channels).map(|sample| sample[0]));
        let excess = waiting.len().saturating_sub(MOST_WAITING);
        waiting.drain(..excess);
    }
}

/// The microphone's thread, until dropped.
struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    fn start(device: Option<String>, frames: mpsc::Sender<AudioFrame>, echo: Echo) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("matrix-microphone".into())
            .spawn(move || {
                icebreak_audio::audio_io::raise_thread_priority("matrix-microphone");
                let opened = Input::<i16>::open(
                    device.as_deref(),
                    STREAM_NAME,
                    RATE,
                    1,
                    Duration::from_millis(10),
                )
                .or_else(|_| Input::open(None, STREAM_NAME, RATE, 1, Duration::from_millis(10)));
                let mut input = match opened {
                    Ok(input) => input,
                    Err(error) => {
                        tracing::warn!(%error, "couldn't open the microphone");
                        return;
                    }
                };
                let mut gain = Apm::gain();
                let mut chunk = vec![0i16; CHUNK];
                while !stopping.load(Ordering::Relaxed) {
                    if input.read(&mut chunk).is_err() {
                        break;
                    }
                    // Muted too, so the canceller and gain stay adapted.
                    locked(&echo).capture(&mut chunk);
                    gain.capture(&mut chunk);
                    let frame = AudioFrame {
                        data: chunk.clone(),
                        sample_rate: RATE,
                        num_channels: 1,
                        samples_per_channel: CHUNK as u32,
                    };
                    // A full queue means the network is behind: drop, as it would.
                    if let Err(mpsc::error::TrySendError::Closed(_)) = frames.try_send(frame) {
                        break;
                    }
                }
            })
            .ok();
        Self { stop, thread }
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
        echo: Echo,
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
                    // Silence played is silence the canceller should expect.
                    locked(&echo).render(&out);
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
