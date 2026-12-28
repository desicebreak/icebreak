//! Sharing on Linux on the GPU. What's shared comes as DMA-BUFs from
//! PipeWire, the screen cast portal's pick, or in shared memory: from a
//! camera's PipeWire node, an X11 server outside Wayland, or the test
//! pattern, copied to the GPU once. Vulkan Video or VA-API converts, scales
//! and encodes the pictures, on the GPU the window draws on where it can
//! (see [`share::engines`]). The window previews the same buffers, and
//! Discord's preview is the one picture read back, every five minutes.
//! Nothing encodes on the CPU: with no GPU that encodes, nothing is shared.
//! See docs/client/video.md.

use icebreak_media_hw::{
    GpuFrame, HwEncoder, VideoCodec,
    frame::{DmabufBuffer, DmabufFrame, Hold, Orientation, Shared},
    linux::{
        FrameSender, RenderNode,
        screencast::{MemoryFrame, Offer, Picked, Picture, Portal, SHOWN, Stream},
        share::{self, Engine, ShareEncoder},
        vulkan,
    },
};
use icebreak_model::voice::NO_HARDWARE_ENCODING;

use super::{
    sink::{Encoding, Video},
    *,
};
use crate::screen_pick;

mod camera;
mod casting;
mod send;
pub(super) use casting::{Capture, Casting};

/// The longest a still screen goes without a frame sent: PipeWire sends
/// none while nothing on it changes.
const STILL_EVERY: Duration = Duration::from_secs(1);

/// Names a PipeWire node to share in place of what the portal's dialog
/// picks, for measurements and tests that have no one to pick.
const SHARE_NODE: &str = "ICEBREAK_SHARE_PIPEWIRE_NODE";

/// The codecs a share may send, most wanted first, as Discord and the
/// GPU's encoders name them.
const CODECS: [(Codec, VideoCodec); 3] = [
    (Codec::Av1, VideoCodec::Av1),
    (Codec::H265, VideoCodec::H265),
    (Codec::H264, VideoCodec::H264),
];

/// What encodes a share, in the order to try: the GPU the window draws on
/// (`gpu`) first, found by asking each GPU. An error the voice panel shows
/// when nothing encodes.
pub(super) fn engines(gpu: Option<&GpuTarget>) -> Result<Vec<Engine>> {
    let window = gpu.map(|gpu| RenderNode::at(&gpu.node));
    let importable = gpu.map(|gpu| gpu.importable.as_slice()).unwrap_or_default();
    let engines = share::engines(window.as_ref(), importable);
    if engines.is_empty() {
        tracing::warn!("no GPU encodes a share");
        bail!(NO_HARDWARE_ENCODING);
    }
    Ok(engines)
}

/// Shares `source` with the engines the window found before, or those
/// found now, encoding it with the first that opens, on `vulkan`'s
/// instance where it's Vulkan Video.
pub(super) fn start(
    source: Source,
    found_before: Option<Vec<Engine>>,
    gpu: Option<&GpuTarget>,
    sink: Sink,
    hide_cursor: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    // One Vulkan instance for the probes and the encoder.
    let vulkan = vulkan::keep();
    let engines = found(found_before, gpu, report)?;
    let order: Vec<String> = engines.iter().map(Engine::label).collect();
    tracing::info!(?order, ?source, "encoders for the share");
    let cursor = !hide_cursor;
    let casting = match &source {
        Source::Camera(id) => Casting::camera(id, &sink)?,
        Source::Screen if portal_picks() => match portal(&engines, cursor)? {
            Some(casting) => casting,
            None => return Ok(()),
        },
        source => Casting::open(source, cursor)?,
    };
    let preview = gpu.and_then(|gpu| Some((FrameSender::from_env()?, gpu.importable.clone())));
    let mut share = GpuShare::new(engines, sink, preview);
    share.vulkan = vulkan;
    share.run(casting, cursor, stop, report)
}

/// The engines the window found before, or found now and reported, so the
/// next share starts without asking the GPUs again.
pub(super) fn found(
    found: Option<Vec<Engine>>,
    gpu: Option<&GpuTarget>,
    report: &mut dyn FnMut(Report),
) -> Result<Vec<Engine>> {
    if let Some(found) = found.filter(|found| !found.is_empty()) {
        return Ok(found);
    }
    let found = engines(gpu)?;
    report(Report::Engines(found.clone()));
    Ok(found)
}

/// The screen or window the portal's dialog picks, in buffers `engines`
/// import; none when the person closes the dialog.
fn portal(engines: &[Engine], cursor: bool) -> Result<Option<Casting>> {
    crate::pipewire::ready();
    let offer = Offer {
        formats: share::offer(engines),
        camera: None,
    };
    match std::env::var(SHARE_NODE)
        .ok()
        .and_then(|node| node.parse().ok())
    {
        Some(node) => Ok(Some(Casting {
            capture: Capture::PipeWire(Stream::connect(None, node, offer)?),
            _portal: None,
            what: "screen",
            title: None,
        })),
        None => screen_pick::ask(cursor)?
            .map(|picked| Casting::connect(picked, offer))
            .transpose(),
    }
}

/// The newest picture, kept until another replaces it, so a viewer's
/// keyframe or a still screen has one to encode.
enum Last {
    /// Its buffer, and what gives it back once the encoder and the window
    /// have both let go.
    Gpu(Arc<DmabufBuffer>, Arc<Mutex<Hold>>),
    Memory(MemoryFrame),
}

pub(super) struct GpuShare {
    /// What may encode, in the order to try.
    engines: Vec<Engine>,
    sink: Sink,
    /// The encoder, the size and rate it was opened for, and its bitrate.
    encoder: Option<(ShareEncoder, (u32, u32, u32), u32)>,
    /// The window's end for previews, and what it imports.
    preview: Option<(FrameSender, Vec<(u32, u64)>)>,
    last: Option<Last>,
    /// The window may hold the capture's buffers; see [`Capture::lends`].
    lends: bool,
    /// The buffers the window was sent, which it forgets when they go.
    shown: std::collections::HashSet<u64>,
    sent: Option<Instant>,
    /// A picture wasn't encoded, the sender being backed up, and is still to
    /// go.
    owed: bool,
    /// The Vulkan instance the probes made, kept until the first encoder
    /// opens, which takes it up rather than load the drivers again.
    vulkan: Option<vulkan::Keep>,
    /// Reusable bitstream buffers for encoded frames handed to the sender.
    pool: Arc<icebreak_discord_voice_net::pool::Pool>,
}

impl GpuShare {
    pub(super) fn new(
        engines: Vec<Engine>,
        sink: Sink,
        preview: Option<(FrameSender, Vec<(u32, u64)>)>,
    ) -> Self {
        Self {
            engines,
            sink,
            encoder: None,
            preview,
            last: None,
            lends: false,
            shown: std::collections::HashSet::new(),
            sent: None,
            owed: false,
            vulkan: None,
            pool: Arc::new(icebreak_discord_voice_net::pool::Pool::new(512 * 1024)),
        }
    }

    /// Takes the pictures of what's cast until stopped, or until it ends.
    /// A switch asks the portal's dialog again, on a thread of its own, and
    /// what it picks replaces what's cast; until then, or if it's
    /// cancelled or fails, which it reports, the first goes on.
    pub(super) fn run(
        &mut self,
        mut casting: Casting,
        cursor: bool,
        stop: &AtomicBool,
        report: &mut dyn FnMut(Report),
    ) -> Result<()> {
        let mut reported = None;
        let mut due = Instant::now();
        let mut switching: Option<channel::Receiver<screen_pick::Choice>> = None;
        while next_frame(&mut due, self.sink.fps, stop) {
            let fps = self.sink.fps;
            let switch = self.sink.check(report)?;
            if fps != self.sink.fps {
                due = Instant::now() + Duration::from_secs(1) / self.sink.fps;
            }
            let mut next = None;
            match switch {
                Some(Source::Screen) if portal_picks() => {
                    if switching.is_none() {
                        let (picked, picking) = channel::channel();
                        std::thread::spawn(move || picked.send(screen_pick::ask(cursor)));
                        switching = Some(picking);
                    }
                }
                Some(Source::Camera(id)) => next = Some(Casting::camera(&id, &self.sink)),
                Some(source) => next = Some(Casting::open(&source, cursor)),
                None => {}
            }
            match switching.as_ref().map(channel::Receiver::try_recv) {
                Some(Ok(Ok(Some(picked)))) => {
                    switching = None;
                    let offer = Offer {
                        formats: share::offer(&self.engines),
                        camera: None,
                    };
                    next = Some(Casting::connect(picked, offer));
                }
                Some(Ok(Err(error))) => {
                    switching = None;
                    report(Report::NotSwitched(format!("{error:#}")));
                }
                Some(Ok(Ok(None)) | Err(channel::TryRecvError::Disconnected)) => switching = None,
                _ => {}
            }
            match next {
                Some(Ok(next)) => {
                    // The window lets go of the first one's buffers.
                    if let Some((sender, _)) = &mut self.preview {
                        for id in self.shown.drain() {
                            sender.forget(id)?;
                        }
                    }
                    casting = next;
                }
                Some(Err(error)) => tracing::warn!(
                    error = format!("{error:#}"),
                    "sharing the same screen, window or camera"
                ),
                None => {}
            }
            let capture = &mut casting.capture;
            for id in capture.take_removed() {
                if let Some((encoder, _, _)) = &mut self.encoder {
                    encoder.forget(id);
                }
                if let Some((sender, _)) = &mut self.preview {
                    self.shown.remove(&id);
                    sender.forget(id)?;
                }
            }
            if let Some(ended) = capture.ended() {
                bail!(ended);
            }
            if capture.retakes() {
                self.last = None;
            }
            let picture = capture.take(picture_wait(self.sink.fps))?;
            let fresh = picture.is_some();
            if let Some(picture) = picture {
                self.keep(picture);
            }
            let Some((width, height)) = self.size() else {
                continue;
            };
            let fitted = Resolution::fit(width, height, self.sink.bounds);
            if reported != Some((fitted, (width, height))) {
                report(Report::Sharing {
                    width: fitted.0,
                    height: fitted.1,
                });
                report(Report::SourceSize { width, height });
                reported = Some((fitted, (width, height)));
            }
            if let Some(title) = casting.title.take() {
                report(Report::SourceTitle(title));
            }
            let what = casting.what;
            self.sink.captured = Some((what, width, height));
            if fresh {
                self.lends = capture.lends();
                self.show();
            }
            self.thumbnail()?;
            self.send(fitted, fresh)?;
            // A picture in shared memory previews once it's uploaded.
            if fresh {
                self.show_uploaded();
            }
            self.stats(report);
        }
        Ok(())
    }

    fn keep(&mut self, picture: Picture) {
        self.last = Some(match picture {
            Picture::Dmabuf(frame) => Last::Gpu(frame.buffer, Arc::new(Mutex::new(frame.hold))),
            Picture::Memory(frame) => Last::Memory(frame),
        });
    }

    fn size(&self) -> Option<(u32, u32)> {
        match self.last.as_ref()? {
            Last::Gpu(buffer, _) => Some((buffer.width, buffer.height)),
            Last::Memory(frame) => Some((frame.width, frame.height)),
        }
    }

    /// Hands the newest picture to the window, where it imports its buffer
    /// and has taken the last; reads a small copy back where it doesn't, or
    /// where the compositor has too few buffers to lend it any.
    fn show(&mut self) {
        let Some(Last::Gpu(buffer, hold)) = &self.last else {
            return;
        };
        let wanted = (buffer.fourcc, buffer.modifier());
        let Some((sender, _)) = self
            .preview
            .as_mut()
            .filter(|(_, importable)| self.lends && importable.contains(&wanted))
        else {
            self.read_back();
            return;
        };
        // At the stream's own rate: a buffer lent costs no copy.
        if sender.held() >= SHOWN || !self.sink.preview_wanted() {
            return;
        }
        let hold = hold.clone();
        let frame = DmabufFrame {
            buffer: buffer.clone(),
            orientation: Orientation::default(),
            hold: Hold::new(move || drop(hold)),
        };
        let id = buffer.id;
        match sender.send(frame) {
            Ok(true) => {
                self.shown.insert(id);
                self.sink.delivery = Some(Delivery::Buffers);
                icebreak_model::frames::tell();
            }
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "the window takes no preview");
                self.preview = None;
            }
        }
    }

    /// The newest picture, scaled on the GPU to the size the window draws
    /// it and read back, for a window that draws on the CPU or doesn't
    /// import the buffer.
    fn read_back(&mut self) {
        let (Some((encoder, _, _)), Some(Last::Gpu(buffer, _))) = (&mut self.encoder, &self.last)
        else {
            return;
        };
        if !self.sink.preview_wanted() {
            return;
        }
        let size = self.sink.preview_size(buffer.width, buffer.height);
        match encoder.snapshot(buffer, size) {
            Ok(rgba) => {
                self.sink
                    .writer
                    .write(size.0, size.1, |pixels| pixels.copy_from_slice(&rgba));
                self.sink.delivery = Some(Delivery::Copies);
            }
            Err(error) => tracing::warn!(error = format!("{error:#}"), "no preview read back"),
        }
    }

    /// Discord's preview of the stream, when due: the one picture read
    /// back, scaled down on the GPU first.
    fn thumbnail(&mut self) -> Result<()> {
        if !self
            .sink
            .preview_due
            .is_some_and(|due| due <= Instant::now())
        {
            return Ok(());
        }
        let (Some((encoder, _, _)), Some(last)) = (&mut self.encoder, &self.last) else {
            return Ok(());
        };
        let bounds = (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT);
        let (size, rgba) = match last {
            Last::Gpu(buffer, _) => {
                let size = fit(buffer.width, buffer.height, bounds);
                (size, encoder.snapshot(buffer, size)?)
            }
            Last::Memory(frame) => {
                let size = fit(frame.width, frame.height, bounds);
                // An encoder just opened has nothing uploaded while the
                // sender is backed up: the preview waits for its first.
                let Ok(rgba) = camera::uploaded(encoder, size) else {
                    return Ok(());
                };
                (size, rgba)
            }
        };
        // A screen is black before what's shared draws.
        if rgba
            .as_chunks::<4>()
            .0
            .iter()
            .step_by(7)
            .all(|pixel| pixel[..3].iter().all(|&value| value <= 24))
        {
            return Ok(());
        }
        let picture = image::RgbaImage::from_raw(size.0, size.1, rgba);
        match picture
            .context("a preview of its size")
            .and_then(|picture| thumbnail::data_uri(&picture))
        {
            Ok(thumbnail) => self.sink.thumbnail = Some(thumbnail),
            Err(error) => tracing::warn!(error = format!("{error:#}"), "could not make a preview"),
        }
        self.sink.preview_due = Some(Instant::now() + THUMBNAIL_EVERY);
        Ok(())
    }

    /// Says how the stream goes out, every second while it streams.
    fn stats(&mut self, report: &mut dyn FnMut(Report)) {
        let (fps, captured, streaming) = (self.sink.fps, self.sink.captured, self.sink.streaming);
        let (Some(video), Some((encoder, (width, height, _), kbps))) =
            (self.sink.video.as_mut(), &self.encoder)
        else {
            return;
        };
        if !streaming || video.measured.0.elapsed() < SENDING_EVERY {
            return;
        }
        let Some(&(codec, _)) = CODECS.iter().find(|(_, codec)| *codec == encoder.codec()) else {
            return;
        };
        let running = Encoding {
            engine: encoder.engine().to_owned(),
            // Linux encodes on a GPU only.
            hardware: true,
            codec,
            size: (*width, *height),
            kbps: *kbps,
        };
        let mut stats = video.stats(fps, captured, running);
        self.sink.describe(&mut stats);
        report(Report::Sending(stats));
    }
}
