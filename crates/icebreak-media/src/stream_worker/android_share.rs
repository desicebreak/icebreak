//! Sharing a phone's screen: Android draws it, or the one app the person
//! picks in its dialog, straight onto the surface of the phone's hardware
//! encoder, and what comes out goes to the stream. The pictures never pass
//! through this process, so there's no preview of them to show. See
//! docs/discord/go-live.md.

use std::sync::OnceLock;

use icebreak_media_hw::{
    Capabilities, Direction,
    android::{self, Choice, SurfaceEncoder, SurfaceSetup},
};

use super::{
    sink::{Encoding, Video},
    *,
};

/// What the encoder takes its pictures from.
pub use icebreak_media_hw::android::NativeWindow as Surface;

/// What Android says of the screen it was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenHeard {
    /// The person allowed it, and what they picked is this large.
    Allowed(u32, u32),
    /// They closed the dialog.
    Refused,
    /// It couldn't be shared, which the log explains.
    Failed,
    /// It turned, or its size changed.
    Size(u32, u32),
    /// It stopped being shared, from outside Icebreak or as its app ended.
    Ended,
}

/// Android's side of a share, which the app's Java has.
pub trait Screen: Sync {
    /// Shows the system's dialog. What's heard of it goes to `heard`, until
    /// it's asked again; a screen allowed takes the place of the one before.
    fn ask(&self, heard: channel::Sender<ScreenHeard>);
    /// Draws what's shared onto `surface`, `size` large, from now on.
    fn draw(&self, surface: &Surface, size: (u32, u32));
    /// Draws it again though nothing in it changed.
    fn redraw(&self);
    /// Shares nothing any more.
    fn stop(&self);
}

static SCREEN: OnceLock<&'static dyn Screen> = OnceLock::new();

/// Gives the shares the app's way to the screen; the first call stays.
pub fn set_screen(screen: &'static dyn Screen) {
    let _ = SCREEN.set(screen);
}

/// How long a share waits for a frame before it looks at its controls.
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// How long a picture asked for may take: a screen that doesn't move draws
/// none by itself, so it's asked to after this.
const OVERDUE: Duration = Duration::from_millis(100);

/// The screen, shared until dropped.
struct Shared(&'static dyn Screen);

impl Drop for Shared {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// A screen through Android's dialog, and a camera through the CPU.
pub(super) fn share_screen(
    source: Source,
    sink: Sink,
    hide_cursor: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    if source != Source::Screen {
        return cpu_share::capture_screen(source, sink, hide_cursor, stop, report);
    }
    let screen = *SCREEN.get().context("no way to this phone's screen")?;
    let choice = Choice::from_env();
    let capabilities = android::capabilities(choice);
    let offers = offers(&capabilities);
    tracing::info!(?offers, "the phone's video encoders");
    if offers.is_empty() {
        bail!("This phone has no hardware encoder for a stream.");
    }
    let (heard, hears) = channel::channel();
    screen.ask(heard);
    AndroidShare {
        sink,
        choice,
        offers,
        screen: Shared(screen),
        hears,
        asked: None,
        source: None,
        encoder: None,
        sent: None,
        awaited: None,
        paused: false,
        pool: Arc::new(icebreak_discord_voice_net::pool::Pool::new(512 * 1024)),
    }
    .run(stop, report)
}

/// The codecs to offer, most wanted first: Discord picks the first every
/// viewer decodes.
fn offers(capabilities: &Capabilities) -> Vec<Codec> {
    [Codec::H265, Codec::H264]
        .into_iter()
        .filter(|&codec| {
            hardware(codec).is_some_and(|codec| capabilities.has(codec, Direction::Encode))
        })
        .collect()
}

/// An encoder, and what it was opened for.
struct Running {
    encoder: SurfaceEncoder,
    codec: Codec,
    size: (u32, u32),
    fps: u32,
    kbps: u32,
}

struct AndroidShare {
    // Dropped first: Android stops drawing before the surface goes.
    screen: Shared,
    sink: Sink,
    choice: Choice,
    offers: Vec<Codec>,
    hears: channel::Receiver<ScreenHeard>,
    /// The dialog showing to share something else in its place.
    asked: Option<channel::Receiver<ScreenHeard>>,
    /// The size of what's shared, once the person allowed it.
    source: Option<(u32, u32)>,
    encoder: Option<Running>,
    sent: Option<Instant>,
    /// When a picture was asked for that hasn't come out yet.
    awaited: Option<Instant>,
    /// The encoder drops what's drawn, the sender being backed up.
    paused: bool,
    pool: Arc<icebreak_discord_voice_net::pool::Pool>,
}

impl AndroidShare {
    fn run(mut self, stop: &AtomicBool, report: &mut dyn FnMut(Report)) -> Result<()> {
        while !stop.load(Ordering::Relaxed) {
            if self.sink.check(report)?.is_some() && self.asked.is_none() {
                let (heard, hears) = channel::channel();
                self.screen.0.ask(heard);
                self.asked = Some(hears);
            }
            if !self.hear(report)? {
                return Ok(());
            }
            self.connect()?;
            if !self.encode()? {
                std::thread::sleep(LOOK_EVERY);
            }
            self.stats(report);
        }
        Ok(())
    }

    /// Takes what Android says; false once there's nothing left to share.
    fn hear(&mut self, report: &mut dyn FnMut(Report)) -> Result<bool> {
        // What the dialog gave in place of what's shared, which goes on until
        // then and where there's none.
        match self.asked.as_ref().map(channel::Receiver::try_recv) {
            Some(Ok(ScreenHeard::Allowed(width, height))) => {
                self.hears = self.asked.take().expect("asked");
                self.encoder = None;
                self.shares((width, height), report);
            }
            Some(Ok(ScreenHeard::Failed)) => {
                self.asked = None;
                report(Report::NotSwitched("Could not share your screen.".into()));
            }
            Some(Ok(_) | Err(channel::TryRecvError::Disconnected)) => self.asked = None,
            Some(Err(channel::TryRecvError::Empty)) | None => {}
        }
        while let Ok(heard) = self.hears.try_recv() {
            match heard {
                ScreenHeard::Allowed(width, height) | ScreenHeard::Size(width, height) => {
                    self.shares((width, height), report);
                }
                ScreenHeard::Refused | ScreenHeard::Ended => return Ok(false),
                ScreenHeard::Failed => bail!("Android did not share the screen."),
            }
        }
        Ok(true)
    }

    fn shares(&mut self, size: (u32, u32), report: &mut dyn FnMut(Report)) {
        self.source = Some(size);
        self.sink.captured = Some(("screen", size.0, size.1));
        let (width, height) = Resolution::fit(size.0, size.1, self.sink.bounds);
        report(Report::Sharing { width, height });
        report(Report::SourceSize {
            width: size.0,
            height: size.1,
        });
    }

    /// Connects to the stream's server, once Discord named one.
    fn connect(&mut self) -> Result<()> {
        let Some(source) = self.source else {
            return Ok(());
        };
        let Some(server) = self.sink.server.take() else {
            return Ok(());
        };
        self.encoder = None;
        let (width, height) = Resolution::fit(source.0, source.1, self.sink.bounds);
        let sender = StreamSender::start(
            server,
            width,
            height,
            self.sink.fps,
            self.offers.clone(),
            self.sink.ceiling.bits_per_pixel(),
        )?;
        let sound = self.sink.stream_sound(&sender);
        self.sink.video = Some(Video {
            sender,
            encoder: None,
            gpu_used: true,
            cpu_fallback: false,
            sound,
            measured: (Instant::now(), 0),
            skipped: 0,
            pictures: 0,
        });
        Ok(())
    }

    /// Sends the next frame, waiting a little for one; false without waiting
    /// while there's nothing to encode for.
    fn encode(&mut self) -> Result<bool> {
        let (Some(source), Some(video)) = (self.source, self.sink.video.as_mut()) else {
            return Ok(false);
        };
        let Some(codec) = video.sender.codec() else {
            return Ok(false);
        };
        let Some(kind) = hardware(codec).filter(|_| self.offers.contains(&codec)) else {
            video.sender.withdraw(codec);
            return Ok(false);
        };
        let fps = self.sink.fps;
        let size = Resolution::fit(source.0, source.1, self.sink.bounds);
        let cap =
            stream_connection::max_bitrate(size.0, size.1, fps, self.sink.ceiling.bits_per_pixel());
        let kbps = (video.sender.target().min(cap.into()) / 1000) as u32;
        if self
            .encoder
            .as_ref()
            .is_none_or(|running| (running.codec, running.size, running.fps) != (codec, size, fps))
        {
            // The one before goes first: a phone has few.
            self.encoder = None;
            let opened = SurfaceEncoder::new(&SurfaceSetup {
                codec: kind,
                width: size.0,
                height: size.1,
                fps,
                kbps,
                choice: self.choice,
            });
            let encoder = match opened {
                Ok(encoder) => encoder,
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), ?codec, "no encoder opened");
                    if codec == stream_connection::SEND_CODEC {
                        bail!("This phone could not encode the stream.");
                    }
                    // Discord picks another, H264 at last.
                    video.sender.withdraw(codec);
                    return Ok(false);
                }
            };
            tracing::info!(
                engine = encoder.engine(),
                ?size,
                fps,
                kbps,
                "encoding a share"
            );
            self.screen.0.draw(encoder.surface(), size);
            self.awaited = Some(Instant::now());
            self.paused = false;
            // It starts on a keyframe, which is what was asked for.
            video.sender.take_keyframe_request();
            self.encoder = Some(Running {
                encoder,
                codec,
                size,
                fps,
                kbps,
            });
        }
        let running = self.encoder.as_mut().expect("opened above");
        if stream_connection::follows(running.kbps, kbps, cap / 1000) {
            running.encoder.set_bitrate(kbps)?;
            running.kbps = kbps;
        }
        // A frame that found the queue full would be missing from what a
        // viewer has, so nothing is encoded until there's room, and then the
        // newest picture.
        let paused = video.sender.backed_up();
        if paused != self.paused {
            self.paused = paused;
            running.encoder.pause(paused)?;
            if paused {
                video.skipped += 1;
                self.awaited = None;
            } else {
                self.screen.0.redraw();
                self.awaited = Some(Instant::now());
            }
        }
        if !paused && video.sender.take_keyframe_request() {
            running.encoder.ask_keyframe()?;
            self.awaited.get_or_insert_with(Instant::now);
        }
        if self.awaited.is_some_and(|since| since.elapsed() >= OVERDUE) {
            self.screen.0.redraw();
            self.awaited = Some(Instant::now());
        }
        let mut data = self.pool.checkout();
        let keyframe = running.encoder.next(LOOK_EVERY, |parts, keyframe| {
            data.write_with(|buffer| parts.iter().for_each(|part| buffer.extend(*part)));
            keyframe
        })?;
        let Some(keyframe) = keyframe else {
            return Ok(true);
        };
        self.awaited = None;
        if self.sent.is_none() {
            let after_ms = self.sink.started.elapsed().as_millis() as u64;
            tracing::info!(
                after_ms,
                bytes = data.len(),
                "the share's first frame went out"
            );
        }
        self.sent = Some(Instant::now());
        let pts = self.sink.started.elapsed().as_micros() as u64 * encode::CLOCK / 1_000_000;
        video.pictures += 1;
        video.sender.send_at(
            stream_connection::Frame {
                data,
                codec,
                timestamp: pts as u32,
                keyframe,
            },
            size.0,
            size.1,
            fps,
        );
        Ok(true)
    }

    /// Says how the stream goes out, every second while it streams.
    fn stats(&mut self, report: &mut dyn FnMut(Report)) {
        let (fps, captured, streaming) = (self.sink.fps, self.sink.captured, self.sink.streaming);
        let (Some(video), Some(running)) = (self.sink.video.as_mut(), &self.encoder) else {
            return;
        };
        if !streaming || video.measured.0.elapsed() < SENDING_EVERY {
            return;
        }
        let encoding = Encoding {
            engine: running.encoder.engine().to_owned(),
            hardware: self.choice == Choice::Hardware,
            codec: running.codec,
            size: running.size,
            kbps: running.kbps,
        };
        let mut stats = video.stats(fps, captured, encoding);
        self.sink.describe(&mut stats);
        report(Report::Sending(stats));
    }
}
