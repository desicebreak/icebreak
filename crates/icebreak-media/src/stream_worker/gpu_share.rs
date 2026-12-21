//! Sharing a screen on Linux on the GPU: the screen cast portal picks it,
//! PipeWire hands its pictures over as DMA-BUFs, and Vulkan Video or VA-API
//! converts, scales and encodes them, on the GPU the window draws on where
//! it can (see [`share::engines`]). The window previews the same buffers,
//! and Discord's preview is the one picture read back, every five minutes.
//! Nothing encodes on the CPU. See docs/client/video.md.

use icebreak_media_hw::{
    GpuFrame, HwEncoder, VideoCodec,
    frame::{DmabufBuffer, DmabufFrame, Hold, Orientation, Shared},
    linux::{
        FrameSender, RenderNode,
        screencast::{MemoryFrame, Offer, Picked, Picture, Portal, Stream},
        share::{self, Engine, ShareEncoder},
        vulkan,
    },
};
use icebreak_model::voice::NO_HARDWARE_ENCODING;

use super::{sink::Video, *};

mod camera;
use camera::share as share_camera;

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

/// Whether a GPU share takes `source`: a screen the portal picks, or a
/// camera's PipeWire node. The rest is captured on the CPU.
pub(super) fn takes(source: &Source) -> bool {
    match source {
        Source::Screen => portal_picks(),
        Source::Camera(id) => id != crate::camera::TEST_PATTERN,
        _ => false,
    }
}

/// Shares `source`, which [`takes`] says a GPU share takes, with the
/// engines the window found before, or those found now.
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
    match source {
        Source::Camera(id) => share_camera(&id, gpu, engines, vulkan, sink, stop, report),
        _ => share(gpu, engines, vulkan, sink, hide_cursor, stop, report),
    }
}

/// The engines the window found before, or found now and reported, so the
/// next share starts without asking the GPUs again.
fn found(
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

/// Shares the screen or window the portal's dialog picks, encoding it with
/// the first of `engines` that opens, on `vulkan`'s instance where it's
/// Vulkan Video.
fn share(
    gpu: Option<&GpuTarget>,
    engines: Vec<Engine>,
    vulkan: Option<vulkan::Keep>,
    sink: Sink,
    hide_cursor: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let order: Vec<String> = engines.iter().map(Engine::label).collect();
    tracing::info!(?order, "encoders for the share");
    crate::pipewire::ready();
    let offer = Offer {
        formats: share::offer(&engines),
        camera: None,
    };
    let casting = match std::env::var(SHARE_NODE)
        .ok()
        .and_then(|node| node.parse().ok())
    {
        Some(node) => Casting {
            capture: Stream::connect(None, node, offer.clone())?,
            _portal: None,
            offer,
            title: None,
        },
        None => {
            let picked = Portal::pick(!hide_cursor).context(
                "Screen sharing was cancelled, or this desktop has no screen sharing dialog.",
            )?;
            Casting::connect(picked, offer)?
        }
    };
    let preview = gpu.and_then(|gpu| Some((FrameSender::from_env()?, gpu.importable.clone())));
    let mut share = GpuShare::new(engines, sink, preview);
    share.vulkan = vulkan;
    share.run(casting, !hide_cursor, stop, report)
}

/// A screen or window being captured, and the portal session that keeps
/// it shared, which tests do without.
pub(super) struct Casting {
    pub(super) capture: Stream,
    /// Kept until what's cast is replaced or the share ends, which ends
    /// the session.
    pub(super) _portal: Option<Portal>,
    pub(super) offer: Offer,
    /// What the window calls it, where the capture says: a camera's name.
    pub(super) title: Option<String>,
}

impl Casting {
    fn connect((portal, picked): (Portal, Picked), offer: Offer) -> Result<Self> {
        let capture = Stream::connect(Some(picked.remote), picked.node, offer.clone())?;
        Ok(Self {
            capture,
            _portal: Some(portal),
            offer,
            title: None,
        })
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
    /// The buffers the window was sent, which it forgets when they go.
    shown: std::collections::HashSet<u64>,
    sent: Option<Instant>,
    /// The Vulkan instance the probes made, kept until the first encoder
    /// opens, which takes it up rather than load the drivers again.
    vulkan: Option<vulkan::Keep>,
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
            shown: std::collections::HashSet::new(),
            sent: None,
            vulkan: None,
        }
    }

    /// Takes the pictures of what's cast until stopped, or until it ends.
    /// A switch asks the portal's dialog again, on a thread of its own, and
    /// what it picks replaces what's cast; until then, or if it's
    /// cancelled, the first goes on.
    pub(super) fn run(
        &mut self,
        mut casting: Casting,
        cursor: bool,
        stop: &AtomicBool,
        report: &mut dyn FnMut(Report),
    ) -> Result<()> {
        let mut reported = None;
        let mut due = Instant::now();
        let mut switching: Option<channel::Receiver<Result<(Portal, Picked)>>> = None;
        while next_frame(&mut due, self.sink.fps, stop) {
            let fps = self.sink.fps;
            let switch = self.sink.check(report)?;
            if fps != self.sink.fps {
                due = Instant::now() + Duration::from_secs(1) / self.sink.fps;
            }
            let mut next = None;
            match switch {
                Some(Source::Screen) if switching.is_none() => {
                    let (picked, picking) = channel::channel();
                    std::thread::spawn(move || picked.send(Portal::pick(cursor)));
                    switching = Some(picking);
                }
                Some(Source::Camera(id)) => next = Some(Casting::camera(&id, &self.sink)),
                _ => {}
            }
            match switching.as_ref().map(channel::Receiver::try_recv) {
                Some(Ok(Ok(picked))) => {
                    switching = None;
                    let offer = Offer {
                        formats: share::offer(&self.engines),
                        camera: None,
                    };
                    next = Some(Casting::connect(picked, offer));
                }
                Some(Ok(Err(error))) => {
                    switching = None;
                    tracing::info!(
                        error = format!("{error:#}"),
                        "sharing the same screen or window"
                    );
                }
                Some(Err(channel::TryRecvError::Disconnected)) => switching = None,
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
            let capture = &casting.capture;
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
            let picture = capture.take(Duration::ZERO);
            let fresh = picture.is_some();
            if let Some(picture) = picture {
                self.keep(picture);
            }
            let Some((width, height)) = self.size() else {
                continue;
            };
            let fitted = fit(width, height, self.sink.bounds);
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
            let what = if casting.offer.camera.is_some() {
                "camera"
            } else {
                "screen"
            };
            self.sink.captured = Some((what, width, height));
            if fresh {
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
    /// and has taken the last; reads a small copy back where it doesn't.
    fn show(&mut self) {
        let Some(Last::Gpu(buffer, hold)) = &self.last else {
            return;
        };
        let wanted = (buffer.fourcc, buffer.modifier());
        let Some((sender, _)) = self
            .preview
            .as_mut()
            .filter(|(_, importable)| importable.contains(&wanted))
        else {
            self.read_back();
            return;
        };
        if sender.held() > 0 || !self.sink.local_preview_due(Instant::now()) {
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
        if !self.sink.local_preview_due(Instant::now()) {
            return;
        }
        let size = self.sink.preview_size(buffer.width, buffer.height);
        match encoder.snapshot(buffer, size) {
            Ok(rgba) => self
                .sink
                .writer
                .write(size.0, size.1, |pixels| pixels.copy_from_slice(&rgba)),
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
                (size, camera::uploaded(encoder, size)?)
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
        match jpeg(rgba, size) {
            Ok(thumbnail) => self.sink.thumbnail = Some(thumbnail),
            Err(error) => tracing::warn!(error = format!("{error:#}"), "could not make a preview"),
        }
        self.sink.preview_due = Some(Instant::now() + THUMBNAIL_EVERY);
        Ok(())
    }

    /// Encodes the picture at `size` and sends it, once the stream has a
    /// server: each new picture, a still one now and then, and one a viewer
    /// asks a keyframe of.
    fn send(&mut self, size: (u32, u32), fresh: bool) -> Result<()> {
        if let Some(server) = self.sink.server.take() {
            self.encoder = None;
            // Each codec an engine encodes; Discord picks the first every
            // viewer decodes.
            let offers: Vec<Codec> = CODECS
                .iter()
                .filter(|(_, codec)| {
                    self.engines
                        .iter()
                        .any(|engine| engine.codecs.contains(codec))
                })
                .map(|&(offer, _)| offer)
                .collect();
            let sender = StreamSender::start(server, size.0, size.1, self.sink.fps, offers)?;
            let sound = self.sink.stream_sound(&sender);
            self.sink.video = Some(Video {
                sender,
                encoder: None,
                gpu_used: true,
                cpu_fallback: false,
                sound,
                measured: (Instant::now(), 0),
            });
        }
        let fps = self.sink.fps;
        let Some(video) = self.sink.video.as_mut() else {
            return Ok(());
        };
        let Some(codec) = video.sender.codec() else {
            return Ok(());
        };
        let Some(&(_, wanted)) = CODECS.iter().find(|(offer, _)| *offer == codec) else {
            video.sender.withdraw(codec);
            return Ok(());
        };
        let cap = stream_connection::max_bitrate(size.1);
        let kbps = (video.sender.target().min(cap.into()) / 1000) as u32;
        if self.encoder.as_ref().is_none_or(|(encoder, running, _)| {
            (encoder.codec(), *running) != (wanted, (size.0, size.1, fps))
        }) {
            self.encoder = None;
            let format = match self.last.as_ref().expect("a picture") {
                Last::Gpu(buffer, _) => Some((buffer.fourcc, buffer.modifier())),
                Last::Memory(_) => None,
            };
            let Some(encoder) = share::open(&self.engines, format, wanted, size, fps, kbps) else {
                if codec == stream_connection::SEND_CODEC {
                    bail!(NO_HARDWARE_ENCODING);
                }
                // Discord picks another, H264 at last.
                video.sender.withdraw(codec);
                return Ok(());
            };
            self.encoder = Some((encoder, (size.0, size.1, fps), kbps));
            self.vulkan = None;
        }
        let (encoder, _, aimed) = self.encoder.as_mut().expect("opened above");
        if kbps.abs_diff(*aimed) > *aimed / 10 {
            encoder.set_bitrate(kbps);
            *aimed = kbps;
        }
        let keyframe = video.sender.take_keyframe_request();
        let still = self.sent.is_none_or(|sent| sent.elapsed() >= STILL_EVERY);
        if !(fresh || keyframe || still) {
            return Ok(());
        }
        let mut data = Vec::new();
        let keyframe = match self.last.as_ref().expect("a picture") {
            Last::Gpu(buffer, _) => {
                let frame = GpuFrame::Dmabuf(DmabufFrame {
                    buffer: buffer.clone(),
                    orientation: Orientation::default(),
                    hold: Hold::none(),
                });
                encoder.encode(&frame, keyframe, &mut data)?
            }
            Last::Memory(frame) => {
                let picture = Shared {
                    fourcc: frame.fourcc,
                    width: frame.width,
                    height: frame.height,
                    stride: frame.stride,
                    bytes: frame.bytes(),
                };
                encoder.encode_shared(&picture, keyframe, &mut data)?
            }
        };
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
        video.sender.send_at(
            stream_connection::Frame {
                data: data.into(),
                codec,
                timestamp: pts as u32,
                keyframe,
            },
            size.0,
            size.1,
            fps,
        );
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
        let running = (encoder.engine().to_owned(), codec, (*width, *height), *kbps);
        report(Report::Sending(video.stats(fps, captured, running)));
    }
}

/// A JPEG of `rgba`, `size` large, as a data URI: Discord's preview.
fn jpeg(rgba: Vec<u8>, (width, height): (u32, u32)) -> Result<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use image::{RgbaImage, codecs::jpeg::JpegEncoder};
    let picture = RgbaImage::from_raw(width, height, rgba).context("a preview of its size")?;
    let mut jpeg = vec![];
    JpegEncoder::new_with_quality(&mut jpeg, 92).encode_image(&picture)?;
    let mut url = String::from("data:image/jpeg;base64,");
    STANDARD.encode_string(jpeg, &mut url);
    Ok(url)
}
