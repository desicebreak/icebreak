use std::panic::AssertUnwindSafe;

use super::*;

/// The time in the video, which runs while it plays.
#[derive(Clone, Copy)]
pub(super) struct Clock {
    pub(super) at_ms: u64,
    pub(super) since: Option<Instant>,
}

impl Clock {
    pub(super) fn now(&self) -> u64 {
        self.at_ms
            + self
                .since
                .map_or(0, |since| since.elapsed().as_millis() as u64)
    }

    pub(super) fn run(&mut self, running: bool) {
        if running != self.since.is_some() {
            self.at_ms = self.now();
            self.since = running.then(Instant::now);
        }
    }

    pub(super) fn set(&mut self, at_ms: u64) {
        self.at_ms = at_ms;
        if self.since.is_some() {
            self.since = Some(Instant::now());
        }
    }
}

pub(super) struct Picture {
    pub(super) time: u64,
    pub(super) pixels: Drawn,
}

pub(super) enum Drawn {
    Pixels {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    /// Left in the GPU's memory, where the window takes it.
    #[cfg(target_os = "android")]
    Gpu(icebreak_media_hw::android::HardwareBufferFrame),
    #[cfg(target_os = "linux")]
    Gpu(super::pictures::GpuPicture),
}

/// Sound at [`RATE`] in [`CHANNELS`], from `time`; `at` frames of it played.
pub(super) struct Sound {
    pub(super) time: u64,
    pub(super) samples: Vec<f32>,
    pub(super) at: usize,
}

impl Sound {
    /// When its next frame plays.
    pub(super) fn next_time(&self) -> u64 {
        self.time + (self.at / CHANNELS) as u64 * 1000 / u64::from(RATE)
    }

    pub(super) fn frames_left(&self) -> usize {
        (self.samples.len() - self.at) / CHANNELS
    }
}

/// What the file is, once the decoder opened it.
pub(super) struct Opened {
    pub(super) duration_ms: Option<u64>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) sound: bool,
}

pub(super) struct State {
    /// Bumped by each move, so what was queued before it goes.
    pub(super) generation: u64,
    pub(super) pictures: VecDeque<Picture>,
    pub(super) free_pixels: Vec<Vec<u8>>,
    pub(super) sound: VecDeque<Sound>,
    /// Frames of sound queued.
    pub(super) sound_frames: usize,
    /// The decoder reached the end of the file.
    pub(super) ended: bool,
    /// A move the decoder hasn't made yet.
    pub(super) seek: Option<u64>,
    /// After a move, the next picture shows even while paused.
    pub(super) show_next: bool,
    /// The largest pictures are drawn.
    pub(super) size: (u32, u32),
    /// When the picture showing shows in the file.
    pub(super) shown: Option<u64>,
    pub(super) playing: bool,
    /// Nothing shows the pictures, so none are decoded and playing waits.
    pub(super) hidden: bool,
    /// Nothing shows the pictures, so none are decoded, while the sound
    /// plays on.
    pub(super) blind: bool,
    /// The GPU decodes the pictures, which come at the video's own size.
    pub(super) on_gpu: bool,
    /// Buffers of the GPU's the window should forget.
    pub(super) forgotten: Vec<u64>,
    pub(super) clock: Clock,
    pub(super) volume: f32,
    pub(super) stop: bool,
    pub(super) opened: Option<Opened>,
    pub(super) failed: Option<String>,
}

impl State {
    pub(super) fn recycle_pixels(&mut self, rgba: Vec<u8>) {
        if self.free_pixels.len() < QUEUED_PICTURES + 2 {
            self.free_pixels.push(rgba);
        }
    }

    pub(super) fn clear_pictures(&mut self) {
        while let Some(picture) = self.pictures.pop_front() {
            if let Drawn::Pixels { rgba, .. } = picture.pixels {
                self.recycle_pixels(rgba);
            }
        }
    }
}

pub(super) struct Shared {
    pub(super) state: Mutex<State>,
    pub(super) changed: Condvar,
    pub(super) interrupt: Arc<AtomicBool>,
}

impl Shared {
    pub(super) fn new(size: (u32, u32), volume: f32, interrupt: Arc<AtomicBool>) -> Self {
        Self {
            state: Mutex::new(State {
                generation: 0,
                pictures: VecDeque::new(),
                free_pixels: Vec::new(),
                sound: VecDeque::new(),
                sound_frames: 0,
                ended: false,
                seek: None,
                show_next: true,
                size,
                shown: None,
                playing: true,
                hidden: false,
                blind: false,
                on_gpu: false,
                forgotten: Vec::new(),
                clock: Clock {
                    at_ms: 0,
                    since: None,
                },
                volume,
                stop: false,
                opened: None,
                failed: None,
            }),
            changed: Condvar::new(),
            interrupt,
        }
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// What the job needs besides its file.
pub struct Playing {
    pub path: std::path::PathBuf,
    /// The file's size, when Icebreak knows it before it's downloaded.
    pub size: Option<u64>,
    /// Pictures are drawn to fit this.
    pub width: u32,
    pub height: u32,
    /// Whether to play its sound, on these speakers or the default ones.
    pub sound: bool,
    /// A sound file, with no pictures: it plays only with speakers.
    pub audio: bool,
    pub speakers: Option<String>,
    pub volume: f32,
    /// The window's GPU, for a video's pictures, where the window draws on
    /// one.
    pub gpu: Option<super::VideoGpu>,
}

/// Plays the video until Icebreak stops it, reporting what it does.
pub fn play(
    job: Playing,
    mut writer: Writer,
    controls: channel::Receiver<Control>,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let progress = Arc::new(Progress::new(job.size));
    let interrupt = Arc::new(AtomicBool::new(false));
    let download = Download {
        file: File::open(&job.path).context("could not open the video")?,
        at: 0,
        progress: progress.clone(),
        interrupt: interrupt.clone(),
    };
    let shared = Arc::new(Shared::new((job.width, job.height), job.volume, interrupt));
    let audio = job.audio;
    let mut threads = Threads {
        shared: shared.clone(),
        running: Vec::new(),
    };
    // The GPU's driver takes its time to open: it does on a thread of its
    // own, while the CPU plays on from the first picture.
    #[cfg(target_os = "linux")]
    let (warming, screen) = match job.gpu.filter(|_| !audio) {
        Some(gpu) => {
            let (open, warming) = super::pictures::gpu::warm(gpu.node, gpu.importable);
            threads.start("icebreak-video-gpu", move |_| open())?;
            (Some(warming), Some(super::screen::Screen::new(gpu.sender)))
        }
        None => (None, None),
    };
    let speaker = (job.sound || audio)
        .then(|| {
            // About 100 ms queued: enough to ride out a busy moment.
            Output::<f32>::open_or_default(
                job.speakers.as_deref(),
                "Video",
                RATE,
                CHANNELS as u16,
                Some(Duration::from_millis(100)),
            )
            .context("could not open the speakers")
            .inspect_err(|error| {
                tracing::warn!(error = format!("{error:#}"), "playing the video silently");
            })
            .ok()
        })
        .flatten();
    if audio && speaker.is_none() {
        anyhow::bail!("Icebreak couldn't open the speakers.");
    }
    let sound = speaker.is_some();
    threads.start("icebreak-video-decoder", move |shared| {
        // A phone's own decoders play its videos.
        #[cfg(target_os = "android")]
        if !audio {
            return super::android::decode(download, sound, shared);
        }
        #[cfg(target_os = "linux")]
        decode(download, sound, audio, warming, shared);
        #[cfg(not(target_os = "linux"))]
        decode(download, sound, audio, shared);
    })?;
    if let Some(output) = speaker {
        threads.start("icebreak-video-sound", move |shared| {
            play_sound(output, shared);
        })?;
    }
    show(
        &shared,
        Window {
            writer: &mut writer,
            #[cfg(target_os = "linux")]
            screen,
        },
        &controls,
        &progress,
        audio,
        stop,
        report,
    )
}

/// Where the job's thread puts pictures.
struct Window<'a> {
    writer: &'a mut Writer,
    /// Where pictures that stay on the GPU go.
    #[cfg(target_os = "linux")]
    screen: Option<super::screen::Screen>,
}

/// The decoder's and the sound's threads, stopped and joined however the job
/// ends, a panic included: they'd wait for it forever.
pub(super) struct Threads {
    pub(super) shared: Arc<Shared>,
    pub(super) running: Vec<std::thread::JoinHandle<()>>,
}

impl Threads {
    /// Starts a thread of the job's. One that panics fails the job.
    pub(super) fn start(
        &mut self,
        name: &str,
        run: impl FnOnce(&Shared) + Send + 'static,
    ) -> Result<()> {
        let shared = self.shared.clone();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                if std::panic::catch_unwind(AssertUnwindSafe(|| run(&shared))).is_err() {
                    shared.lock().failed = Some("The video stopped unexpectedly.".into());
                    shared.changed.notify_all();
                }
            })
            .context("could not start playing the video")?;
        self.running.push(thread);
        Ok(())
    }
}

impl Drop for Threads {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.interrupt.store(true, Ordering::Relaxed);
        self.shared.changed.notify_all();
        for thread in self.running.drain(..) {
            let _ = thread.join();
        }
    }
}

/// The job's own thread: shows pictures as the clock reaches them, or for
/// a sound file (`audio`) reports its time, and takes Icebreak's controls,
/// until it stops.
#[allow(
    clippy::too_many_arguments,
    reason = "the shared state, where pictures go, and the job's controls and reports"
)]
fn show(
    shared: &Shared,
    window: Window<'_>,
    controls: &channel::Receiver<Control>,
    progress: &Progress,
    audio: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let mut opened = false;
    let mut finished = false;
    // The time last reported, of a sound file or a phone's video.
    let mut played = None;
    let writer = window.writer;
    #[cfg(target_os = "linux")]
    let mut screen = window.screen;
    // Where a phone's window takes pictures that stay on the GPU.
    #[cfg(target_os = "android")]
    let gpu = writer.take_gpu();
    while !stop.load(Ordering::Relaxed) {
        let wait = {
            let state = shared.lock();
            match state.pictures.front() {
                _ if !state.playing || state.hidden => Duration::from_millis(100),
                // Shown again, its pictures come back soon.
                _ if state.blind => Duration::from_millis(50),
                Some(picture) => Duration::from_millis(
                    picture.time.saturating_sub(state.clock.now()).clamp(1, 20),
                ),
                None if audio => Duration::from_millis(50),
                None => Duration::from_millis(10),
            }
        };
        match controls.recv_timeout(wait) {
            Ok(control) => {
                finished &= !matches!(control, Control::Seek(_) | Control::Play);
                take(shared, progress, control);
            }
            Err(channel::RecvTimeoutError::Timeout) => {}
            Err(channel::RecvTimeoutError::Disconnected) => break,
        }
        let mut state = shared.lock();
        if let Some(error) = state.failed.take() {
            anyhow::bail!(error);
        }
        if let Some(at) = progress.needed() {
            report(Report::Needs { at });
        }
        if !opened && let Some(file) = &state.opened {
            opened = true;
            report(Report::Opened {
                duration_ms: file.duration_ms,
                width: file.width,
                height: file.height,
                sound: file.sound,
            });
        }
        // A video nothing shows waits where it is, on a phone.
        #[cfg(target_os = "android")]
        if let Some(hidden) = gpu.as_ref().map(|gpu| gpu.hidden())
            && hidden != state.hidden
        {
            state.hidden = hidden;
            if hidden {
                state.clear_pictures();
            }
            shared.changed.notify_all();
        }
        // A video nothing shows plays its sound on, on Linux; only once a
        // picture showed, so a window yet to say it shows one gets it.
        #[cfg(target_os = "linux")]
        if let Some(screen) = screen.as_mut() {
            let blind = screen.blind() && state.shown.is_some();
            if blind != state.blind {
                state.blind = blind;
                shared.changed.notify_all();
            }
        }
        // The clock waits while there's nothing to play.
        let now = state.clock.now();
        let waiting = !state.blind
            && state.pictures.is_empty()
            && !state.ended
            && !state.sound.iter().any(|sound| sound.next_time() >= now);
        let running = state.playing && !waiting && !state.hidden;
        state.clock.run(running);
        let now = state.clock.now();
        // A video nothing shows ends by the clock.
        let past = state
            .opened
            .as_ref()
            .and_then(|file| file.duration_ms)
            .is_some_and(|duration| now >= duration);
        if state.blind && state.sound.is_empty() && past {
            state.ended = true;
        }
        // Pictures on a phone's GPU carry no time of their own.
        if (audio || cfg!(target_os = "android"))
            && opened
            && played.is_none_or(|played: u64| {
                now.abs_diff(played) >= PLAYED_EVERY_MS || (!running && now != played)
            })
        {
            played = Some(now);
            report(Report::Played { time_ms: now });
        }
        let mut shown = false;
        while let Some(picture) = state.pictures.front() {
            let due = state.show_next || (state.playing && picture.time <= now);
            if !due {
                break;
            }
            // The one picture of a still video waits for the window to take
            // it.
            #[cfg(target_os = "linux")]
            if state.show_next
                && matches!(picture.pixels, Drawn::Gpu(_))
                && screen.as_ref().is_some_and(|screen| !screen.has_room())
            {
                break;
            }
            // A picture whose successor is due too came too late to show.
            let late =
                !state.show_next && state.pictures.get(1).is_some_and(|next| next.time <= now);
            let picture = state.pictures.pop_front().expect("a picture");
            shown = true;
            if late {
                if let Drawn::Pixels { rgba, .. } = picture.pixels {
                    state.recycle_pixels(rgba);
                }
                continue;
            }
            drop(state);
            let mut recycled = None;
            let presented = match picture.pixels {
                Drawn::Pixels {
                    width,
                    height,
                    rgba,
                } => {
                    let wrote = writer.fits(width, height);
                    if wrote {
                        writer.write_timed(width, height, picture.time, |pixels| {
                            pixels.copy_from_slice(&rgba);
                        });
                    }
                    recycled = Some(rgba);
                    wrote
                }
                #[cfg(target_os = "android")]
                Drawn::Gpu(frame) => gpu.as_ref().is_some_and(|gpu| {
                    gpu.send(frame);
                    true
                }),
                #[cfg(target_os = "linux")]
                Drawn::Gpu(frame) => screen
                    .as_mut()
                    .is_some_and(|screen| screen.send(frame, picture.time)),
            };
            state = shared.lock();
            if let Some(rgba) = recycled {
                state.recycle_pixels(rgba);
            }
            if presented {
                state.show_next = false;
                state.shown = Some(picture.time);
            }
        }
        if shown {
            shared.changed.notify_all();
        }
        // Once no queued picture is in one, the window can forget a buffer.
        #[cfg(target_os = "linux")]
        let gone = (screen.is_some() && !state.forgotten.is_empty()).then(|| {
            let (kept, gone) = std::mem::take(&mut state.forgotten)
                .into_iter()
                .partition(|&id| {
                    state.pictures.iter().any(|picture| {
                        matches!(&picture.pixels, Drawn::Gpu(frame) if frame.buffer.id == id)
                    })
                });
            state.forgotten = kept;
            gone
        });
        if state.ended && state.pictures.is_empty() && state.sound.is_empty() && state.playing {
            state.playing = false;
            state.clock.run(false);
            shared.changed.notify_all();
            if !finished {
                finished = true;
                report(Report::Finished);
            }
        }
        drop(state);
        #[cfg(target_os = "linux")]
        if let Some(screen) = screen.as_mut()
            && let Some(gone) = gone.filter(|gone| !gone.is_empty())
        {
            screen.forget(&gone);
        }
    }
    Ok(())
}

/// Applies one of Icebreak's controls.
pub(super) fn take(shared: &Shared, progress: &Progress, control: Control) {
    let mut state = shared.lock();
    match control {
        Control::Play => {
            if state.ended && state.pictures.is_empty() && state.sound.is_empty() {
                move_to(shared, &mut state, 0);
            }
            state.playing = true;
        }
        Control::Pause => {
            state.playing = false;
            state.clock.run(false);
        }
        Control::Seek(time_ms) => move_to(shared, &mut state, time_ms),
        Control::Volume(volume) => state.volume = volume,
        Control::Size { width, height } => {
            // A phone's pictures come at the video's own size.
            if state.size != (width, height) && !cfg!(target_os = "android") && !state.on_gpu {
                state.size = (width, height);
                // A still picture is drawn again at the new size. Playing,
                // the next pictures come at it: moving back to the one
                // showing would decode again from the keyframe before it on
                // each change, holding the video while the window resizes.
                if let Some(shown) = state.shown.filter(|_| !state.playing || state.ended) {
                    move_to(shared, &mut state, shown);
                }
            }
        }
        Control::Arrived { from, to, size } => progress.arrived(from, to, size),
        Control::Downloaded { size } => match size {
            Some(size) => progress.downloaded(size),
            None => progress.failed(),
        },
        Control::Send(_)
        | Control::Switch(_)
        | Control::Audio(_)
        | Control::Quality { .. }
        | Control::Hear(_) => {}
    }
    shared.changed.notify_all();
}

/// Moves to `time_ms`: what's queued goes, and the decoder starts again from
/// the keyframe before it.
pub(super) fn move_to(shared: &Shared, state: &mut State, time_ms: u64) {
    state.generation += 1;
    state.seek = Some(time_ms);
    state.clear_pictures();
    state.sound.clear();
    state.sound_frames = 0;
    state.ended = false;
    state.show_next = true;
    state.clock.set(time_ms);
    // A read while the file opens goes on: the open needs those bytes
    // whatever time plays first.
    if state.opened.is_some() {
        shared.interrupt.store(true, Ordering::Relaxed);
    }
}
