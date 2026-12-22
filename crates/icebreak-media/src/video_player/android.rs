//! Decodes a video file on Android: `MediaCodec`'s pictures stay in
//! AHardwareBuffers, which the window imports, and its sound goes to the
//! player's queue. While nothing shows the video, nothing is decoded and the
//! codecs are let go of; shown again, it goes on from where it was.

use std::{collections::VecDeque, time::Duration};

use anyhow::Result;
use icebreak_media_hw::{
    Direction,
    android::{self, AudioDecoder, AudioOutput, Choice, Output, VideoDecoder, VideoSetup},
    display,
    frame::Orientation,
};
use icebreak_text::i18n::tr;

use super::{
    demux::{self, AudioTrack, Demux, Packet, VideoTrack},
    player::{Drawn, move_to},
    *,
};

/// The pictures decoded ahead of their time: a decoder has eight images to
/// draw into, and the window holds a few of them.
const QUEUED_GPU_PICTURES: usize = 3;
/// The most pictures' packets set aside while reading on to sound.
const MOST_WAITING: usize = 240;
/// How long to wait for a codec when there's nothing else to do.
const WAIT: Duration = Duration::from_millis(5);

/// The decoder's thread for a video file: opens it, then keeps the queues
/// filled.
pub(super) fn decode(download: Download, sound: bool, shared: &Shared) {
    match File::open(download, sound, shared) {
        Ok(file) => file.run(shared),
        Err(message) => {
            let mut state = shared.lock();
            if !state.stop {
                state.failed = Some(message.into());
            }
        }
    }
}

/// One of the file's tracks on its way through a codec.
struct Track<D> {
    codec: Option<D>,
    /// The packets read and not yet given to it.
    waiting: VecDeque<Packet>,
    /// It has put something out: only then does a flush keep what it was
    /// configured with.
    used: bool,
    /// It was told the last packet came.
    ending: bool,
    /// All it decodes is out.
    done: bool,
}

impl<D> Track<D> {
    fn new() -> Self {
        Self {
            codec: None,
            waiting: VecDeque::new(),
            used: false,
            ending: false,
            done: false,
        }
    }

    /// Forgets what it holds, for a move, keeping the codec where `flush`
    /// can.
    fn reset(&mut self, flush: impl FnOnce(&mut D) -> Result<()>) {
        self.waiting.clear();
        self.ending = false;
        self.done = false;
        let kept = self.used && self.codec.as_mut().is_some_and(|d| flush(d).is_ok());
        if !kept {
            self.release();
        }
    }

    fn release(&mut self) {
        self.codec = None;
        self.used = false;
    }
}

struct File {
    demux: Box<dyn Demux>,
    video: VideoTrack,
    audio: Option<(AudioTrack, Resampler)>,
    choice: Choice,
    pictures: Track<VideoDecoder>,
    sound: Track<AudioDecoder>,
    /// The file's last packet was read.
    read_all: bool,
    /// Pictures and sound before a move's time are decoded, not shown.
    skip_until: u64,
    /// Since the last move, the last picture skipped, and whether one came
    /// to show.
    skipped: Option<u64>,
    queued: bool,
}

/// What the queues have room for.
#[derive(Clone, Copy)]
struct Wanted {
    generation: u64,
    picture: bool,
    sound: bool,
}

impl File {
    /// Opens the file, or says why it can't play.
    fn open(download: Download, sound: bool, shared: &Shared) -> Result<Self, &'static str> {
        const CANNOT: &str = "Icebreak can't play this video.";
        let (demux, tracks) = demux::open(download).map_err(|error| {
            tracing::warn!(error = format!("{error:#}"), "could not read a video");
            CANNOT
        })?;
        let video = tracks.video.ok_or(CANNOT)?;
        let choice = Choice::from_env();
        // A window that can't import a decoder's pictures would show none.
        let takes = !display::get().is_some_and(|display| !display.gpu);
        if !takes || !android::capabilities(choice).has(video.codec, Direction::Decode) {
            tracing::warn!(codec = ?video.codec, takes, "the phone can't show a video");
            return Err(tr("This phone can't play this video."));
        }
        let audio = tracks.audio.filter(|_| sound).map(|track| {
            let resampler = Resampler::new(track.rate, usize::from(track.channels));
            (track, resampler)
        });
        let (width, height) = if video.turns % 2 == 1 {
            (video.height, video.width)
        } else {
            (video.width, video.height)
        };
        shared.lock().opened = Some(Opened {
            duration_ms: tracks.duration_ms,
            width,
            height,
            sound: audio.is_some(),
        });
        Ok(Self {
            demux,
            video,
            audio,
            choice,
            pictures: Track::new(),
            sound: Track::new(),
            read_all: false,
            skip_until: 0,
            skipped: None,
            queued: false,
        })
    }

    fn run(mut self, shared: &Shared) {
        while let Some(wanted) = self.wanted(shared) {
            match self.step(wanted, shared) {
                Ok(true) => {}
                Ok(false) => {
                    let state = shared.lock();
                    let wait = if state.playing { WAIT } else { WAIT * 10 };
                    let _ = shared.changed.wait_timeout(state, wait);
                }
                // A read a move or stop interrupted; the next round takes it.
                Err(_) if shared.interrupt.load(Ordering::Relaxed) => {}
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), "a video stopped decoding");
                    let mut state = shared.lock();
                    if state.shown.is_none() && !self.queued {
                        state.failed = Some("Icebreak can't play this video.".into());
                        return;
                    }
                    self.pictures.release();
                    self.sound.release();
                    self.pictures.done = true;
                    self.sound.done = true;
                    state.ended = true;
                }
            }
        }
    }

    /// Waits for room in the queues, making the moves asked for and letting
    /// the codecs go while nothing shows the video; `None` to stop.
    fn wanted(&mut self, shared: &Shared) -> Option<Wanted> {
        let mut released = false;
        let mut state = shared.lock();
        loop {
            if state.stop {
                return None;
            }
            if let Some(time_ms) = state.seek.take() {
                drop(state);
                shared.interrupt.store(false, Ordering::Relaxed);
                self.seek(time_ms);
                state = shared.lock();
                continue;
            }
            if state.hidden {
                self.pictures.release();
                self.sound.release();
                released = true;
            } else if released {
                // Shown again: decode from where it was.
                released = false;
                let now = state.clock.now();
                move_to(shared, &mut state, now);
                continue;
            } else if !state.ended {
                let picture = !self.pictures.done && state.pictures.len() < QUEUED_GPU_PICTURES;
                let sound_ms = state.sound_frames as u64 * 1000 / u64::from(RATE);
                // Sound trails its pictures in the file: with their queue
                // full, read on to it a little.
                let most = if picture || self.pictures.done {
                    QUEUED_SOUND_MS
                } else {
                    SOUND_AHEAD_MS
                };
                let sound = self.audio.is_some() && !self.sound.done && sound_ms < most;
                if picture || sound {
                    return Some(Wanted {
                        generation: state.generation,
                        picture,
                        sound,
                    });
                }
            }
            state = shared
                .changed
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn seek(&mut self, time_ms: u64) {
        self.read_all = false;
        if let Err(error) = self.demux.seek(time_ms) {
            tracing::debug!(error = format!("{error:#}"), "could not move in the video");
        }
        self.pictures.reset(VideoDecoder::flush);
        self.sound.reset(AudioDecoder::flush);
        if let Some((_, resampler)) = &mut self.audio {
            resampler.reset();
        }
        self.skip_until = time_ms;
        self.skipped = None;
        self.queued = false;
    }

    /// Reads and decodes a little; false when nothing moved.
    fn step(&mut self, wanted: Wanted, shared: &Shared) -> Result<bool> {
        let mut moved = self.read(wanted, shared)?;
        if wanted.sound {
            moved |= self.step_sound(wanted, shared)?;
        }
        if wanted.picture {
            moved |= self.step_picture(wanted, shared, moved)?;
        }
        self.finish(shared, wanted.generation);
        Ok(moved)
    }

    /// Reads a packet where a codec in want has none waiting.
    fn read(&mut self, wanted: Wanted, shared: &Shared) -> Result<bool> {
        let picture = wanted.picture && self.pictures.waiting.is_empty();
        let sound = wanted.sound
            && self.sound.waiting.is_empty()
            && self.pictures.waiting.len() < MOST_WAITING;
        if self.read_all || !(picture || sound) {
            return Ok(false);
        }
        match self.demux.next() {
            Ok(Some(packet)) if packet.video => self.pictures.waiting.push_back(packet),
            Ok(Some(packet)) if self.audio.is_some() => self.sound.waiting.push_back(packet),
            Ok(Some(_)) => {}
            Ok(None) => self.read_all = true,
            Err(error) if shared.interrupt.load(Ordering::Relaxed) => return Err(error),
            // A file cut short plays as far as it goes.
            Err(error) => {
                tracing::debug!(error = format!("{error:#}"), "could not read on in a video");
                self.read_all = true;
            }
        }
        Ok(true)
    }

    fn step_picture(&mut self, wanted: Wanted, shared: &Shared, moved: bool) -> Result<bool> {
        let decoder = match &mut self.pictures.codec {
            Some(decoder) => decoder,
            empty => empty.insert(VideoDecoder::new(&VideoSetup {
                codec: self.video.codec,
                width: self.video.width,
                height: self.video.height,
                config: self.video.config.clone(),
                largest: Some(self.video.largest + 4096),
                color: self.video.color,
                live: false,
                choice: self.choice,
            })?),
        };
        let mut moved_now = false;
        if let Some(packet) = self.pictures.waiting.front() {
            if decoder.input(&packet.data, packet.time_us, Duration::ZERO)? {
                self.pictures.waiting.pop_front();
                moved_now = true;
            }
        } else if self.read_all && !self.pictures.ending {
            self.pictures.ending = decoder.end()?;
        }
        let orientation = Orientation {
            turns: self.video.turns,
            flip: false,
        };
        let skip_until = self.skip_until;
        let wait = if moved || moved_now {
            Duration::ZERO
        } else {
            WAIT
        };
        match decoder.output(wait, orientation, |time| millis(time) >= skip_until)? {
            Output::Picture(frame, time) => {
                self.pictures.used = true;
                self.queued = true;
                let mut state = shared.lock();
                if state.generation == wanted.generation {
                    state.pictures.push_back(Picture {
                        time: millis(time),
                        pixels: Drawn::Gpu(frame),
                    });
                }
            }
            Output::Skipped(time) => {
                self.pictures.used = true;
                self.skipped = Some(millis(time));
            }
            Output::End => self.pictures.done = true,
            Output::Nothing => return Ok(moved_now),
        }
        Ok(true)
    }

    fn step_sound(&mut self, wanted: Wanted, shared: &Shared) -> Result<bool> {
        let Some((track, resampler)) = &mut self.audio else {
            return Ok(false);
        };
        let decoder = match &mut self.sound.codec {
            Some(decoder) => decoder,
            empty => {
                match AudioDecoder::new(track.mime, track.rate, track.channels, &track.config) {
                    Ok(decoder) => empty.insert(decoder),
                    // The pictures play on without it.
                    Err(error) => {
                        tracing::warn!(error = format!("{error:#}"), "playing a video silently");
                        self.audio = None;
                        self.sound.waiting.clear();
                        return Ok(true);
                    }
                }
            }
        };
        let mut moved = false;
        if let Some(packet) = self.sound.waiting.front() {
            if decoder.input(&packet.data, packet.time_us)? {
                self.sound.waiting.pop_front();
                moved = true;
            }
        } else if self.read_all && !self.sound.ending {
            self.sound.ending = decoder.end()?;
        }
        let wait = if moved || wanted.picture {
            Duration::ZERO
        } else {
            WAIT
        };
        match decoder.output(wait)? {
            AudioOutput::Sound { time_us, samples } => {
                self.sound.used = true;
                resampler.follow(decoder.rate(), decoder.channels());
                let samples = resampler.run(&samples);
                let time = millis(time_us);
                let length = samples.len() / CHANNELS;
                if time + length as u64 * 1000 / u64::from(RATE) > self.skip_until {
                    let mut state = shared.lock();
                    if state.generation == wanted.generation {
                        state.sound_frames += length;
                        state.sound.push_back(Sound {
                            time,
                            samples,
                            at: 0,
                        });
                    }
                }
            }
            AudioOutput::End => self.sound.done = true,
            AudioOutput::Nothing => return Ok(moved),
        }
        Ok(true)
    }

    /// Says the file has ended once both tracks are out.
    fn finish(&mut self, shared: &Shared, generation: u64) {
        if !self.pictures.done || (self.audio.is_some() && !self.sound.done) {
            return;
        }
        let mut state = shared.lock();
        if state.generation != generation || state.seek.is_some() {
            return;
        }
        // A move past the last picture shows the last one.
        match self.skipped.take().filter(|_| !self.queued) {
            Some(last) => state.seek = Some(last),
            None => state.ended = true,
        }
    }
}

/// A codec's time, in the player's milliseconds.
fn millis(time_us: i64) -> u64 {
    u64::try_from(time_us / 1000).unwrap_or(0)
}

#[cfg(test)]
mod tests;
