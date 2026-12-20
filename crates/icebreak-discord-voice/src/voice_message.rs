//! The voice message playing in the conversation view. Its recording, a
//! small Ogg Opus file, downloads whole, then decodes a packet at a time on
//! a thread of its own as it plays on the speakers chosen for calls, as
//! fast and loud as the person chose, from wherever they move it to. At its
//! end it goes back to the start, kept to play again. One plays at a time;
//! dropping it stops it and lets its recording go.

use std::{
    future::Future,
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc,
    },
    time::Duration,
};

use anyhow::{Context, Result};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use icebreak_audio::audio_io::{Output, RATE};
use icebreak_media::{video::Video, video_player::Resampler};
use icebreak_model::chat::{VoicePlayback, VoiceTuning};

/// How often the time played goes to the UI as it plays.
const REPORT_EVERY: Duration = Duration::from_millis(250);
/// The stretch of sound [`Tempo`] moves at once: 30 ms, about a syllable's
/// pitch period many times over.
const WINDOW: usize = RATE as usize * 3 / 100;
/// How far apart its windows overlap in what plays: half a window.
const HOP: usize = WINDOW / 2;
/// How far, either way, a window may move to continue the last: 5 ms, the
/// period of a voice's lowest pitch.
const SEEK: usize = RATE as usize / 200;
/// How much before a time a move starts decoding, for the decoder to settle
/// there: Opus asks for 80 ms.
const PREROLL_MS: u64 = 80;

/// What the player tells its thread.
#[derive(Debug)]
enum Control {
    /// Play on from where it is (true), or pause.
    Play(bool),
    /// Move to this many milliseconds into it, playing or paused as it was.
    Move(u64),
}

/// What the player's download and thread tell it.
#[derive(Debug, PartialEq)]
pub enum Report {
    /// The recording downloaded and started playing.
    Loaded,
    /// It has played this many milliseconds.
    Position(u64),
    /// It moved to this many milliseconds, as the player asked: one for each
    /// move, after which its positions count again.
    Moved(u64),
    /// It played to its end, and waits at the start.
    Finished,
    /// It stopped, for this reason for the person.
    Failed(&'static str),
}

/// How fast and loud it plays, which the person may change as it plays: an
/// [`f32`] each, by its bits; muted, it plays at no volume.
struct Tuning {
    speed: AtomicU32,
    volume: AtomicU32,
}

impl Tuning {
    fn new(tuning: VoiceTuning) -> Self {
        Self {
            speed: AtomicU32::new(tuning.speed.to_bits()),
            volume: AtomicU32::new(Self::volume(tuning).to_bits()),
        }
    }

    fn set(&self, tuning: VoiceTuning) {
        self.speed.store(tuning.speed.to_bits(), Relaxed);
        self.volume.store(Self::volume(tuning).to_bits(), Relaxed);
    }

    fn volume(tuning: VoiceTuning) -> f32 {
        if tuning.muted { 0.0 } else { tuning.volume }
    }

    /// Its speed, kept between half and twice as fast.
    fn speed(&self) -> f32 {
        f32::from_bits(self.speed.load(Relaxed)).clamp(0.5, 2.0)
    }

    /// The gain of its volume slider, squared as the video's is, so its
    /// middle sounds about half as loud.
    fn gain(&self) -> f32 {
        f32::from_bits(self.volume.load(Relaxed))
            .clamp(0.0, 1.0)
            .powi(2)
    }
}

pub struct Player {
    pub playback: VoicePlayback,
    /// Plays, pauses or moves it; dropping it stops it.
    control: mpsc::Sender<Control>,
    tuning: Arc<Tuning>,
    reports: UnboundedReceiver<Report>,
    /// Moves its thread hasn't made yet, whose positions before them are
    /// out of date.
    moves: usize,
    download: tokio::task::JoinHandle<()>,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.download.abort();
    }
}

impl Player {
    /// Starts downloading `playback`'s recording with `download`, then plays
    /// it from the start on `speakers`, tuned as `tuning` says; or with
    /// `paused_at`, waits there paused.
    pub fn start<F>(
        playback: VoicePlayback,
        speakers: Option<String>,
        tuning: VoiceTuning,
        paused_at: Option<u64>,
        download: F,
    ) -> Self
    where
        F: Future<Output = Result<Vec<u8>>> + Send + 'static,
    {
        let (control, controls) = mpsc::channel();
        let tuning = Arc::new(Tuning::new(tuning));
        let tuned = tuning.clone();
        let (reported, reports) = tokio::sync::mpsc::unbounded_channel();
        let download = tokio::spawn(async move {
            let data = match download.await {
                Ok(data) => data,
                Err(error) => {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not download a voice message"
                    );
                    let _ = reported.send(Report::Failed(
                        "Icebreak couldn't download this voice message.",
                    ));
                    return;
                }
            };
            let started = std::thread::Builder::new()
                .name("icebreak-voice-message".into())
                .spawn(move || {
                    let speakers = speakers.as_deref();
                    play_on(&data, speakers, &controls, &tuned, &reported, paused_at);
                });
            if let Err(error) = started {
                tracing::warn!(%error, "could not start a voice message");
            }
        });
        Self {
            playback: VoicePlayback {
                loading: true,
                playing: paused_at.is_none(),
                position_ms: paused_at.unwrap_or(0),
                error: None,
                ..playback
            },
            control,
            tuning,
            reports,
            moves: 0,
            download,
        }
    }

    /// Plays it as fast and loud as `tuning` says, from its next packet.
    pub fn tune(&self, tuning: VoiceTuning) {
        self.tuning.set(tuning);
    }

    /// Plays it on from where it paused, or pauses it.
    pub fn set_playing(&mut self, playing: bool) {
        self.playback.playing = playing;
        let _ = self.control.send(Control::Play(playing));
    }

    /// Moves it to `at_ms` into the recording, playing or paused as it was.
    pub fn move_to(&mut self, at_ms: u64) {
        self.playback.position_ms = at_ms;
        self.moves += 1;
        let _ = self.control.send(Control::Move(at_ms));
    }

    /// Waits for news of it. Cancel safe.
    pub async fn wait(&mut self) -> Option<Report> {
        self.reports.recv().await
    }

    /// Takes news of it. False once it stopped, as when it failed.
    pub fn handle(&mut self, report: Option<Report>) -> bool {
        match report {
            Some(Report::Loaded) => self.playback.loading = false,
            Some(Report::Position(position_ms)) if self.moves == 0 => {
                self.playback.position_ms = position_ms;
            }
            Some(Report::Position(_)) => {}
            Some(Report::Moved(position_ms)) => {
                self.moves = self.moves.saturating_sub(1);
                if self.moves == 0 {
                    self.playback.position_ms = position_ms;
                }
            }
            Some(Report::Finished) => {
                self.playback.playing = false;
                self.playback.position_ms = 0;
            }
            None => return false,
            Some(Report::Failed(why)) => {
                self.playback.loading = false;
                self.playback.playing = false;
                self.playback.error = Some(why.into());
                return false;
            }
        }
        true
    }
}

/// Where a voice message's sound goes: the speakers, or a test's buffer.
trait Speakers {
    /// Queues interleaved stereo samples, waiting while the queue is full.
    fn write(&mut self, samples: &[i16]) -> Result<()>;
    /// How long until what's written now is heard.
    fn latency(&self) -> Duration;
}

impl Speakers for Output<i16> {
    fn write(&mut self, samples: &[i16]) -> Result<()> {
        Output::write(self, samples)
    }

    fn latency(&self) -> Duration {
        Output::latency(self)
    }
}

/// The player's thread: plays the recording, from the start each time it's
/// played after its end, or paused where it's moved to then, until the
/// player is dropped. The speakers are open only while it plays or pauses.
fn play_on(
    data: &[u8],
    speakers: Option<&str>,
    controls: &mpsc::Receiver<Control>,
    tuning: &Tuning,
    reports: &UnboundedSender<Report>,
    mut paused_at: Option<u64>,
) {
    loop {
        // Little queued, so pausing is heard at once.
        let played = Output::<i16>::open_or_default(
            speakers,
            "Voice message",
            RATE,
            2,
            Some(Duration::from_millis(100)),
        )
        .context("could not open the speakers")
        .and_then(|mut output| {
            let ended = play(data, &mut output, controls, tuning, reports, paused_at)?;
            if ended {
                output.drain().context("could not finish playing")?;
            }
            Ok(ended)
        });
        match played {
            Ok(true) => {
                let _ = reports.send(Report::Finished);
            }
            Ok(false) => return,
            Err(error) => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "could not play a voice message"
                );
                let _ = reports.send(Report::Failed("Icebreak couldn't play this voice message."));
                return;
            }
        }
        paused_at = loop {
            match controls.recv() {
                Ok(Control::Play(true)) => break None,
                Ok(Control::Play(false)) => {}
                Ok(Control::Move(at)) => {
                    let _ = reports.send(Report::Moved(at));
                    break Some(at);
                }
                Err(_) => return,
            }
        };
    }
}

/// Decodes `data` a packet at a time into `speakers`, pausing, playing and
/// moving as `controls` says, at the speed and volume `tuning` has at each
/// packet; with `paused_at`, it starts there paused. True once it played to
/// its end; false when the player was dropped.
fn play(
    data: &[u8],
    speakers: &mut impl Speakers,
    controls: &mpsc::Receiver<Control>,
    tuning: &Tuning,
    reports: &UnboundedSender<Report>,
    paused_at: Option<u64>,
) -> Result<bool> {
    let mut file = Video::open_sound(Cursor::new(data)).context("not a sound Icebreak can play")?;
    let (rate, channels) = file.sound.context("the file has no sound")?;
    let mut resampler = Resampler::new(rate, channels);
    let mut tempo = Tempo::new();
    let _ = reports.send(Report::Loaded);
    // How far into the recording what was written reaches, in frames: at
    // another speed, more or less than was written.
    let mut through = 0.0f64;
    let mut reported = 0;
    let mut frames = Vec::new();
    let mut samples = Vec::new();
    let millis = |frames: f64| (frames.max(0.0) * 1000.0 / f64::from(RATE)) as u64;
    let mut playing = paused_at.is_none();
    let mut moving = paused_at;
    // Since a move, the time before which what's decoded is left out.
    let mut from = None;
    loop {
        if let Some(at) = moving.take() {
            file.seek(at.saturating_sub(PREROLL_MS))?;
            resampler.reset();
            tempo = Tempo::new();
            through = at as f64 * f64::from(RATE) / 1000.0;
            reported = at;
            from = Some(at);
        }
        let Some(time) = file.decode_sound()? else {
            break;
        };
        // Paused, it waits until told to play on: what's queued, 100 ms at
        // most, plays out. A move goes there before anything more.
        while moving.is_none() {
            let control = match controls.try_recv() {
                Ok(control) => control,
                Err(mpsc::TryRecvError::Empty) if playing => break,
                Err(mpsc::TryRecvError::Empty) => {
                    let _ = reports.send(Report::Position(millis(through)));
                    match controls.recv() {
                        Ok(control) => control,
                        Err(_) => return Ok(false),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => return Ok(false),
            };
            match control {
                Control::Play(play) => playing = play,
                Control::Move(at) => {
                    let _ = reports.send(Report::Moved(at));
                    moving = Some(at);
                }
            }
        }
        if moving.is_some() {
            continue;
        }
        let sound = file.sound();
        resampler.follow(sound.rate, sound.channels);
        let mut sound = resampler.run(sound.samples);
        if let Some(at) = from {
            let early = time.map_or(0, |time| at.saturating_sub(time) * u64::from(RATE) / 1000);
            let early = (early as usize * 2).min(sound.len());
            if early == sound.len() {
                continue;
            }
            sound.drain(..early);
            from = None;
        }
        let speed = tuning.speed();
        frames.clear();
        through += tempo.run(&sound, speed, &mut frames);
        louder(&frames, tuning.gain(), &mut samples);
        // The time stretcher gives nothing while it fills its first window,
        // and PulseAudio refuses an empty write.
        if !samples.is_empty() {
            speakers.write(&samples).context("could not play")?;
        }
        // What's queued is heard later, and stands for more or less of the
        // recording at another speed.
        let queued = speakers.latency().as_secs_f64() * f64::from(RATE) * f64::from(speed);
        let played = millis(through - queued);
        if played >= reported + REPORT_EVERY.as_millis() as u64 {
            reported = played;
            let _ = reports.send(Report::Position(played));
        }
    }
    frames.clear();
    tempo.finish(tuning.speed(), &mut frames);
    louder(&frames, tuning.gain(), &mut samples);
    if !samples.is_empty() {
        speakers.write(&samples).context("could not play")?;
    }
    Ok(true)
}

/// Puts stereo frames into `samples` at `gain`, as the speakers take them.
fn louder(frames: &[[f32; 2]], gain: f32, samples: &mut Vec<i16>) {
    samples.clear();
    samples.extend(
        frames
            .iter()
            .flatten()
            .map(|sample| ((sample * gain).clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16),
    );
}

/// Plays interleaved stereo sound faster or slower at the same pitch, as
/// FFmpeg's `atempo` does, by WSOLA: windows of it, taken a speed's worth of
/// hops apart, overlap in what plays a hop apart, each moved a little to
/// where it best continues the one before, so a voice doesn't warble. At
/// the normal speed each window continues the last exactly, and the sound
/// comes out as it went in.
struct Tempo {
    /// Sound still needed, from where the oldest window may start.
    input: Vec<[f32; 2]>,
    /// Where the next window is taken from, around, in `input`.
    next: f64,
    /// Where the sound after the last window's first half is, which the
    /// next window should sound like.
    follows: Option<usize>,
    /// The last window's second half, which the next one's first overlaps.
    tail: Vec<[f32; 2]>,
    /// A Hann window, whose halves add to 1 when overlapped a hop apart.
    window: Vec<f32>,
}

impl Tempo {
    fn new() -> Self {
        Self {
            input: Vec::new(),
            next: 0.0,
            follows: None,
            tail: vec![[0.0; 2]; HOP],
            window: (0..WINDOW)
                .map(|at| 0.5 - 0.5 * (std::f32::consts::TAU * at as f32 / WINDOW as f32).cos())
                .collect(),
        }
    }

    /// Takes interleaved stereo sound and adds to `output` what plays at
    /// `speed`; returns how many frames of the sound that stands for.
    fn run(&mut self, sound: &[f32], speed: f32, output: &mut Vec<[f32; 2]>) -> f64 {
        self.input.extend(sound.as_chunks::<2>().0.iter().copied());
        let mut through = 0.0;
        loop {
            let around = self.next.round() as usize;
            if self.input.len() < around + SEEK + WINDOW {
                return through;
            }
            let start = match self.follows {
                Some(follows) if follows != around => self.best(around, follows),
                _ => around,
            };
            // Its first half overlaps the last's second, read before its own
            // second half takes that one's place.
            let frames = self.input[start..start + WINDOW].iter().zip(&self.window);
            for (at, (frame, weight)) in frames.enumerate() {
                let frame = [frame[0] * weight, frame[1] * weight];
                if at < HOP {
                    let tail = self.tail[at];
                    output.push([tail[0] + frame[0], tail[1] + frame[1]]);
                } else {
                    self.tail[at - HOP] = frame;
                }
            }
            self.follows = Some(start + HOP);
            let hop = HOP as f64 * f64::from(speed);
            self.next += hop;
            through += hop;
            // What no window can reach any more goes, a few windows at once.
            let gone = (self.next as usize).saturating_sub(SEEK).min(start + HOP);
            if gone > WINDOW * 4 {
                self.input.drain(..gone);
                self.next -= gone as f64;
                self.follows = Some(start + HOP - gone);
            }
        }
    }

    /// Where near `around` a window starts that sounds most like the sound at
    /// `follows`, over the hop they overlap, by their correlation. Every
    /// fourth frame of each, in mono, is enough to tell.
    fn best(&self, around: usize, follows: usize) -> usize {
        let mono = |frame: &[f32; 2]| frame[0] + frame[1];
        let target: Vec<f32> = self.input[follows..follows + HOP]
            .iter()
            .step_by(4)
            .map(mono)
            .collect();
        let likeness = |start: usize| {
            let (mut together, mut energy) = (0.0f32, 1e-9f32);
            for (frame, wanted) in self.input[start..].iter().step_by(4).zip(&target) {
                let sample = mono(frame);
                together += sample * wanted;
                energy += sample * sample;
            }
            together / energy.sqrt()
        };
        (around.saturating_sub(SEEK)..=around + SEEK)
            .map(|start| (likeness(start), start))
            .max_by(|one, other| one.0.total_cmp(&other.0))
            .map_or(around, |(_, start)| start)
    }

    /// Adds to `output` what's left at the sound's end: windows over the
    /// last of it, which no whole window reached, with silence after, then
    /// the last window's fading half.
    fn finish(&mut self, speed: f32, output: &mut Vec<[f32; 2]>) {
        if self.input.is_empty() {
            return;
        }
        // Enough for windows a half hop apart, the slowest, to pass its end.
        let silence = [0.0; 2].repeat(2 * WINDOW + SEEK);
        self.run(&silence, speed, output);
        output.append(&mut self.tail);
    }
}

#[cfg(test)]
mod tests;
