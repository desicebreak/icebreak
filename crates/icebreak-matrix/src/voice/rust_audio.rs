//! The pure-Rust engine's sound (`voice/rust_engine.rs`): the microphone's
//! thread, which reads it through Discord's microphone chain 10 ms at a time
//! into the published track, and the speakers' thread, which mixes every
//! remote microphone's frames, and each watched share's sound, which the
//! engine has already put in order and concealed, each at the volume chosen
//! for its person.
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender},
    },
    thread::JoinHandle,
    time::Duration,
};

use futures_util::StreamExt;
use icebreak_audio::{
    audio_io::{Input, Output},
    microphone::Chain,
    noise::{BLOCK, Denoiser, PAIR},
    voice_modules,
};
use matrix_rtc_livekit::Call;
use matrix_rtc_media::{AudioFrame, MediaStreamKind};
use tokio::sync::mpsc;

pub(super) const RATE: u32 = 48_000;
/// The microphone is sent, and the speakers written, 20 ms at a time: the
/// engine's frame, and a pair of the chain's blocks.
const FRAME: usize = RATE as usize / 50;
const _: () = assert!(FRAME == PAIR * BLOCK);
/// Frames the speakers played that wait for the echo canceller.
pub(super) const PLAYED_WAITING: usize = 8;
/// The most of one person's audio that waits for the speakers: beyond, the
/// oldest goes, so a stall never turns into lasting delay.
const MOST_WAITING: usize = FRAME * 5;
const STREAM_NAME: &str = "Icebreak voice";

/// Each remote microphone's and watched share's decoded audio, by member
/// and kind, waiting to be mixed.
pub(super) type Voices = Arc<Mutex<HashMap<Heard, VecDeque<i16>>>>;
pub(super) type Heard = (String, MediaStreamKind);
/// The gain each is mixed at, where it isn't 1.
pub(super) type Gains = Arc<Mutex<Arc<HashMap<Heard, f32>>>>;
/// What mixes each into the speakers.
pub(super) type Listening = HashMap<Heard, tokio::task::JoinHandle<()>>;
/// What the speakers played, 20 ms a frame, for the microphone's echo
/// canceller, paired with the return channel for reusing those buffers;
/// whichever microphone thread is running holds it.
pub(super) struct PlayedQueue {
    filled: Receiver<Vec<i16>>,
    free: SyncSender<Vec<i16>>,
}
pub(super) type Played = Arc<Mutex<PlayedQueue>>;

pub(super) type Recycled = Arc<Mutex<Receiver<Vec<i16>>>>;

/// Ends of the recycled AEC reference-buffer ring shared by playback and capture.
pub(super) fn played_channel() -> ((SyncSender<Vec<i16>>, Recycled), Played) {
    let (playing, filled) = std::sync::mpsc::sync_channel(PLAYED_WAITING);
    let (free, recycle) = std::sync::mpsc::sync_channel(PLAYED_WAITING);
    (
        (playing, Arc::new(Mutex::new(recycle))),
        Arc::new(Mutex::new(PlayedQueue { filled, free })),
    )
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Starts mixing one person's microphone, if the engine has subscribed it.
pub(super) fn attach(call: &Call, heard: Heard, listening: &mut Listening, voices: &Voices) {
    let Some(stream) = call
        .remote_track(&heard.0, heard.1)
        .and_then(|track| track.audio_frames())
    else {
        return;
    };
    tracing::debug!(member = heard.0, kind = ?heard.1, "hearing a stream");
    let task = tokio::spawn(listen(heard.clone(), stream, Arc::clone(voices)));
    listening.insert(heard, task);
}

/// Whether to mix `heard`: a microphone, or a watched share's sound.
pub(super) fn hears((member, kind): &Heard, screens: &super::rust_screens::Screens) -> bool {
    match kind {
        MediaStreamKind::Microphone => true,
        MediaStreamKind::ScreenShareAudio => screens.is_watched(member),
        _ => false,
    }
}

/// Sets the gain each person's sound is mixed at: their voice's volume,
/// and their share's, as chosen for them.
pub(super) fn set_gains(gains: &Gains, people: &[matrix_rtc_media::Participant]) {
    use icebreak_audio::volume::{Kind, heard};
    let mut set = HashMap::new();
    for person in people.iter().filter(|person| !person.is_local) {
        for (kind, volume) in [
            (MediaStreamKind::Microphone, Kind::Voice),
            (MediaStreamKind::ScreenShareAudio, Kind::Stream),
        ] {
            let gain = heard(volume, &person.user_id);
            if gain != 1.0 {
                set.insert((person.member_id.clone(), kind), gain);
            }
        }
    }
    *locked(gains) = Arc::new(set);
}

/// Stops mixing `heard`.
pub(super) fn detach(heard: &Heard, listening: &mut Listening, voices: &Voices) {
    if let Some(task) = listening.remove(heard) {
        task.abort();
    }
    locked(voices).remove(heard);
}

/// Moves one stream's decoded frames to the mix as they come.
async fn listen(
    heard: Heard,
    mut stream: futures_util::stream::BoxStream<'static, AudioFrame>,
    voices: Voices,
) {
    while let Some(frame) = stream.next().await {
        let mut voices = locked(&voices);
        let waiting = voices.entry(heard.clone()).or_default();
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
pub(super) struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Denoiser>>>,
}

impl Capture {
    /// Reads `device` through the microphone chain into `frames`, with
    /// `denoiser` if it's the suppressor chosen, hearing `played` for echo.
    pub(super) fn start(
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
                while let Ok(frame) = played.filled.try_recv() {
                    let _ = played.free.try_send(frame);
                }
                // The suppressors aren't Send, so the chain lives on this thread.
                let mut chain = Chain::new(1, denoiser);
                let mut waiting = VecDeque::<f32>::with_capacity(
                    (icebreak_audio::microphone::BEFORE_OPENING + PAIR) * BLOCK * 2,
                );
                let mut sending = false;
                let mut reusable: Option<Vec<i16>> = None;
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
                            while let Ok(frame) = played.filled.try_recv() {
                                hear(&frame);
                                let _ = played.free.try_send(frame);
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
                    // `LocalTrackHandle::capture_audio` takes `AudioFrame` by value,
                    // so we can only reclaim `data` when the send queue is full.
                    let mut data = reusable.take().unwrap_or_default();
                    data.clear();
                    if open {
                        let take = waiting.len().min(length);
                        data.extend(
                            waiting
                                .drain(..take)
                                .map(|value| (value * 32768.0).clamp(-32768.0, 32767.0) as i16),
                        );
                    }
                    data.resize(length, 0);
                    let frame = AudioFrame {
                        data,
                        sample_rate: RATE,
                        num_channels: channels.into(),
                        samples_per_channel: FRAME as u32,
                    };
                    // A full queue means the network is behind: drop, as it would.
                    match frames.try_send(frame) {
                        Ok(()) => {}
                        Err(mpsc::error::TrySendError::Full(frame)) => {
                            reusable = Some(frame.data);
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => break,
                    }
                }
                Some(chain.processing.denoiser)
            })
            .ok();
        Self { stop, thread }
    }

    /// Stops the thread and returns its suppressor, for the next one.
    pub(super) fn finish(mut self) -> Option<Denoiser> {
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
pub(super) struct Playback {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Playback {
    pub(super) fn start(
        device: Option<String>,
        (voices, gains): (Voices, Gains),
        deafened: Arc<AtomicBool>,
        played: SyncSender<Vec<i16>>,
        recycle: Recycled,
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
                let recycle = locked(&recycle);
                let mut mix = vec![0i32; FRAME];
                let mut out = vec![0i16; FRAME];
                let mut spare: Option<Vec<i16>> = None;
                while !stopping.load(Ordering::Relaxed) {
                    mix.fill(0);
                    let current_gains = Arc::clone(&locked(&gains));
                    {
                        let mut voices = locked(&voices);
                        for (heard, waiting) in voices.iter_mut() {
                            let take = waiting.len().min(FRAME);
                            let samples = mix.iter_mut().zip(waiting.drain(..take));
                            match current_gains.get(heard) {
                                None => samples.for_each(|(sum, sample)| *sum += i32::from(sample)),
                                Some(&gain) => samples.for_each(|(sum, sample)| {
                                    *sum += (f32::from(sample) * gain) as i32;
                                }),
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
                    let mut ref_buf = spare
                        .take()
                        .or_else(|| recycle.try_recv().ok())
                        .unwrap_or_else(|| Vec::with_capacity(FRAME));
                    ref_buf.clear();
                    ref_buf.extend_from_slice(&out);
                    if let Err(
                        std::sync::mpsc::TrySendError::Full(buf)
                        | std::sync::mpsc::TrySendError::Disconnected(buf),
                    ) = played.try_send(ref_buf)
                    {
                        spare = Some(buf);
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_person_is_mixed_at_their_volume() {
        use icebreak_audio::volume::{Kind, set};
        let person = |member: &str, user: &str| matrix_rtc_media::Participant {
            member_id: member.into(),
            user_id: user.into(),
            device_id: None,
            is_local: false,
            reachable: true,
            streams: Vec::new(),
            hand_raised_at_ms: None,
            joined_at_ms: None,
        };
        let quiet = "@quiet-rust-engine-test:example.org";
        set(Kind::Voice, quiet, 0.5);
        let gains: Gains = Arc::default();
        let people = [
            person("m1", quiet),
            person("m2", "@as-is-rust-engine-test:example.org"),
        ];
        set_gains(&gains, &people);
        let gains = Arc::clone(&locked(&gains));
        let voice = |member: &str| gains.get(&(member.to_owned(), MediaStreamKind::Microphone));
        assert_eq!(voice("m1"), Some(&0.5));
        // Voices as they come aren't scaled; a share's sound starts quieter,
        // as Discord's does.
        assert_eq!(voice("m2"), None);
        let share = gains.get(&("m2".to_owned(), MediaStreamKind::ScreenShareAudio));
        assert_eq!(share, Some(&Kind::Stream.default_gain()));
    }
}
