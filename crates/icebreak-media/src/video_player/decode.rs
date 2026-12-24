use super::{
    pictures::{Pictures, Step},
    player::Drawn,
    *,
};

/// The decoder's thread: opens the file, then keeps the queues filled. A
/// sound file (`audio`) fills only the sound's. On Linux, pictures decode on
/// the GPU that opens as `warming` where it can.
pub(super) fn decode(
    download: Download,
    sound: bool,
    audio: bool,
    #[cfg(target_os = "linux")] warming: Option<super::pictures::gpu::Warming>,
    shared: &Shared,
) {
    let opened = if audio {
        Video::open_sound(download)
    } else {
        #[cfg(target_os = "linux")]
        let opened = match warming {
            // A codec the CPU can't decode opens too: the GPU may.
            Some(_) => Video::open_for_gpu(download, sound),
            None => Video::open(download, sound),
        };
        #[cfg(not(target_os = "linux"))]
        let opened = Video::open(download, sound);
        opened
    };
    let Some(video) = opened else {
        let mut state = shared.lock();
        if !state.stop {
            state.failed = Some(if audio { NOT_A_FILE } else { NOT_A_VIDEO }.into());
        }
        return;
    };
    let mut resampler = video
        .sound
        .map(|(rate, channels)| Resampler::new(rate, channels));
    shared.lock().opened = Some(Opened {
        duration_ms: video.duration_ms,
        width: video.width,
        height: video.height,
        sound: resampler.is_some(),
    });
    let mut pictures = Pictures::new(video);
    #[cfg(target_os = "linux")]
    if let Some(warming) = warming {
        pictures.use_gpu(super::pictures::gpu::Gpu::new(warming));
    }
    // Pictures and sound before a move's time are decoded, not shown.
    let mut skip_until = 0;
    let mut last_picture = 0;
    // Since the last move, the last picture skipped, and whether one came
    // to show.
    let mut skipped = None;
    let mut queued = false;
    // Reading on to sound held back all the pictures it may; it goes on
    // once some are taken.
    let mut held = false;
    // Nothing shows the pictures, so only the sound is read, and whether
    // that reached its end.
    let mut blind = false;
    let mut sound_done = false;
    let mut pictured = false;
    loop {
        let (generation, size, sound_only) = {
            let mut state = shared.lock();
            let sound_only = loop {
                if state.stop {
                    return;
                }
                if let Some(time_ms) = state.seek.take() {
                    drop(state);
                    shared.interrupt.store(false, Ordering::Relaxed);
                    if let Err(error) = pictures.seek(time_ms) {
                        tracing::debug!(
                            error = format!("{error:#}"),
                            "could not move in the video"
                        );
                    }
                    if let Some(resampler) = resampler.as_mut() {
                        resampler.reset();
                    }
                    skip_until = time_ms;
                    skipped = None;
                    queued = false;
                    held = false;
                    sound_done = false;
                    state = shared.lock();
                    continue;
                }
                if state.blind != blind {
                    blind = state.blind;
                    held = false;
                    sound_done = false;
                    if blind {
                        state.clear_pictures();
                        pictures.leave_out();
                    } else {
                        let now = state.clock.now();
                        drop(state);
                        if let Err(error) = pictures.resume(now) {
                            tracing::debug!(
                                error = format!("{error:#}"),
                                "could not take up the video's pictures again"
                            );
                        }
                        state = shared.lock();
                        state.show_next = true;
                    }
                    continue;
                }
                let sound_ms = state.sound_frames as u64 * 1000 / u64::from(RATE);
                if !state.ended && sound_ms < QUEUED_SOUND_MS {
                    if audio {
                        break true;
                    }
                    if blind {
                        if resampler.is_some() && !sound_done {
                            break true;
                        }
                    } else if state.pictures.len() < pictures.queue() {
                        break false;
                    } else if resampler.is_some() && !held && sound_ms < SOUND_AHEAD_MS {
                        // Sound trails its pictures in the file: read on to
                        // it.
                        break true;
                    }
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            };
            (state.generation, state.size, sound_only)
        };
        let next = if sound_only {
            match pictures.next_sound() {
                // A sound file's sound ends with it.
                Ok(Step::Held) if audio => Ok(Step::End),
                Ok(Step::Held) => {
                    if blind {
                        sound_done = true;
                    } else {
                        held = true;
                    }
                    continue;
                }
                next => next,
            }
        } else {
            held = false;
            pictures.next()
        };
        let mut state = shared.lock();
        state.forgotten.extend(pictures.take_forgotten());
        state.on_gpu = pictures.on_gpu();
        if state.generation != generation || state.seek.is_some() {
            continue;
        }
        match next {
            Ok(Step::Picture { time, gpu }) => {
                let time = time.unwrap_or(last_picture + 40);
                last_picture = time;
                if time < skip_until {
                    skipped = Some(time);
                    continue;
                }
                queued = true;
                pictured = true;
                if let Some(frame) = gpu {
                    #[cfg(target_os = "linux")]
                    {
                        state.pictures.push_back(Picture {
                            time,
                            pixels: Drawn::Gpu(frame),
                        });
                        continue;
                    }
                    #[cfg(not(target_os = "linux"))]
                    match frame {}
                }
                let mut rgba = state.free_pixels.pop().unwrap_or_default();
                drop(state);
                let video = &mut pictures.video;
                let (width, height) = fit(video.width, video.height, size.0, size.1);
                let needed = width as usize * height as usize * 4;
                if rgba.len() != needed {
                    rgba.resize(needed, 0);
                }
                if let Err(error) = video.picture(&mut rgba, width, height) {
                    tracing::debug!(
                        error = format!("{error:#}"),
                        "could not draw a video picture"
                    );
                    shared.lock().recycle_pixels(rgba);
                    continue;
                }
                let mut state = shared.lock();
                if state.generation == generation {
                    state.pictures.push_back(Picture {
                        time,
                        pixels: Drawn::Pixels {
                            width,
                            height,
                            rgba,
                        },
                    });
                } else {
                    state.recycle_pixels(rgba);
                }
            }
            Ok(Step::Sound(time)) => {
                let Some(resampler) = resampler.as_mut() else {
                    continue;
                };
                let sound = pictures.video.sound();
                resampler.follow(sound.rate, sound.channels);
                let samples = resampler.run(sound.samples);
                let time = time.unwrap_or_else(|| {
                    state.sound.back().map_or(skip_until, |sound| {
                        sound.time
                            + sound.samples.len() as u64 / CHANNELS as u64 * 1000 / u64::from(RATE)
                    })
                });
                let length = samples.len() / CHANNELS;
                if time + length as u64 * 1000 / u64::from(RATE) <= skip_until {
                    continue;
                }
                state.sound_frames += length;
                state.sound.push_back(Sound {
                    time,
                    samples,
                    at: 0,
                });
            }
            // A move past the last picture shows the last one.
            Ok(Step::End) if !queued && skipped.is_some() => state.seek = skipped.take(),
            Ok(Step::End) => state.ended = true,
            // Only `next_sound` gives this, handled above.
            Ok(Step::Held) => {}
            // A read a move or stop interrupted; the loop takes the move.
            Err(_) if shared.interrupt.load(Ordering::Relaxed) => {}
            Err(error) => {
                tracing::debug!(error = format!("{error:#}"), "the video stopped decoding");
                // Only the GPU could have decoded it.
                if pictures.stranded() && !pictured {
                    state.failed = Some(NOT_A_VIDEO.into());
                }
                state.ended = true;
            }
        }
    }
}

const NOT_A_VIDEO: &str = "Icebreak can't play this video.";
const NOT_A_FILE: &str = "Icebreak can't play this file.";

/// The sound thread: plays queued sound when the clock reaches it.
pub(super) fn play_sound(mut output: Output<f32>, shared: &Shared) {
    // 10 ms at a time.
    let frames = RATE as usize / 100;
    let mut generation = None;
    let mut flushed = true;
    let mut paused = true;
    let mut chunk = Vec::with_capacity(frames * CHANNELS);
    loop {
        let latency = if paused {
            0
        } else {
            output.latency().as_millis() as u64
        };
        let mut state = shared.lock();
        if state.stop {
            return;
        }
        if !state.playing || state.clock.since.is_none() || generation != Some(state.generation) {
            generation = Some(state.generation);
            let idle = !state.playing || state.clock.since.is_none();
            if !flushed {
                paused = idle;
                drop(state);
                output.flush();
                flushed = true;
                continue;
            }
            if idle {
                paused = true;
                let _ = shared
                    .changed
                    .wait_timeout(state, Duration::from_millis(100));
                continue;
            }
        }
        if paused {
            paused = false;
            drop(state);
            continue;
        }
        flushed = false;
        let before_frames = state.sound_frames;
        // What's written now is heard after the speakers' latency.
        let target = state.clock.now() + latency;
        chunk.clear();
        while chunk.len() < frames * CHANNELS {
            let wanted = frames - chunk.len() / CHANNELS;
            let Some(sound) = state.sound.front_mut() else {
                break;
            };
            let time = sound.next_time();
            if time + SOUND_SLACK_MS < target {
                // Behind the clock: skip to it.
                let behind = ((target - time) * u64::from(RATE) / 1000) as usize;
                let skipped = behind.min(sound.frames_left());
                sound.at += skipped * CHANNELS;
                state.sound_frames -= skipped;
            } else if time > target + SOUND_SLACK_MS {
                // Ahead of it: silence until it's due.
                let early = ((time - target) * u64::from(RATE) / 1000) as usize;
                chunk.resize(chunk.len() + early.min(wanted) * CHANNELS, 0.0);
                break;
            } else {
                let taken = wanted.min(sound.frames_left());
                chunk.extend_from_slice(&sound.samples[sound.at..sound.at + taken * CHANNELS]);
                sound.at += taken * CHANNELS;
                state.sound_frames -= taken;
            }
            if state
                .sound
                .front()
                .is_some_and(|sound| sound.frames_left() == 0)
            {
                state.sound.pop_front();
            }
        }
        // Nothing to play keeps the speakers fed, so their latency holds.
        chunk.resize(frames * CHANNELS, 0.0);
        let before_ms = before_frames as u64 * 1000 / u64::from(RATE);
        let after_ms = state.sound_frames as u64 * 1000 / u64::from(RATE);
        let wake = (before_ms >= QUEUED_SOUND_MS && after_ms < QUEUED_SOUND_MS)
            || (before_ms >= SOUND_AHEAD_MS && after_ms < SOUND_AHEAD_MS)
            || (before_frames > 0 && state.sound_frames == 0);
        let volume = state.volume;
        drop(state);
        if wake {
            shared.changed.notify_all();
        }
        if volume != 1.0 {
            for sample in &mut chunk {
                *sample *= volume;
            }
        }
        if let Err(error) = output.write(&chunk) {
            tracing::warn!(
                error = format!("{error:#}"),
                "stopped playing the video's sound"
            );
            return;
        }
    }
}

/// Turns sound of any rate and channels into [`RATE`] stereo, by linear
/// interpolation.
pub struct Resampler {
    channels: usize,
    /// Input frames for each output frame.
    pub(super) step: f64,
    /// Where the next output frame falls, in input frames after `last`.
    pub(super) position: f64,
    /// The previous input's last frame, or none at the start.
    pub(super) last: Option<[f32; 2]>,
}

impl Resampler {
    pub fn new(rate: u32, channels: usize) -> Self {
        Self {
            channels,
            step: f64::from(rate) / f64::from(RATE),
            position: 0.0,
            last: None,
        }
    }

    pub fn reset(&mut self) {
        self.position = 0.0;
        self.last = None;
    }

    /// Takes sound at `rate` with `channels` from now on, as a file's
    /// decoder can change them partway.
    pub fn follow(&mut self, rate: u32, channels: usize) {
        if rate > 0 {
            self.step = f64::from(rate) / f64::from(RATE);
        }
        if channels > 0 {
            self.channels = channels;
        }
    }

    pub fn run(&mut self, input: &[f32]) -> Vec<f32> {
        let channels = self.channels.max(1);
        let frame_count = input.len() / channels;
        if frame_count == 0 {
            return Vec::new();
        }
        if self.step == 1.0 {
            if channels == 2 {
                return input[..frame_count * 2].to_vec();
            }
            let mut output = Vec::with_capacity(frame_count * 2);
            for frame in input.chunks_exact(channels) {
                let [left, right] = stereo(frame);
                output.push(left);
                output.push(right);
            }
            return output;
        }
        let frame_at = |index: usize| {
            let start = index * channels;
            stereo(&input[start..start + channels])
        };
        // At the start, the first frame stands in for the one before it.
        if self.last.is_none() {
            self.position = 1.0;
        }
        let first = *self.last.get_or_insert_with(|| frame_at(0));
        let end = frame_at(frame_count - 1);
        let at = |index: usize| {
            if index == 0 {
                first
            } else {
                frame_at(index - 1)
            }
        };
        let mut output = Vec::with_capacity((frame_count as f64 / self.step) as usize * 2 + 4);
        let limit = frame_count as f64;
        while self.position < limit {
            let index = self.position as usize;
            let fraction = (self.position - index as f64) as f32;
            let (from, to) = (at(index), at(index + 1));
            output.push(from[0] + (to[0] - from[0]) * fraction);
            output.push(from[1] + (to[1] - from[1]) * fraction);
            self.position += self.step;
        }
        self.position -= limit;
        self.last = Some(end);
        output
    }
}

/// One frame of any channels as stereo: surround's centre goes to both sides.
pub(super) fn stereo(frame: &[f32]) -> [f32; 2] {
    match frame {
        [mono] => [*mono, *mono],
        [left, right] => [*left, *right],
        [left, right, centre, rest @ ..] => {
            let (back_left, back_right) = match rest {
                [_, back_left, back_right, ..] => (*back_left, *back_right),
                _ => (0.0, 0.0),
            };
            [
                (left + 0.7 * centre + 0.7 * back_left) * 0.6,
                (right + 0.7 * centre + 0.7 * back_right) * 0.6,
            ]
        }
        [] => [0.0, 0.0],
    }
}
