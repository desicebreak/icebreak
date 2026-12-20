//! Sharing a screen on Linux on the GPU: the screen cast portal picks it,
//! PipeWire hands its pictures over as DMA-BUFs, and VA-API converts, scales
//! and encodes them on the GPU the window draws on. The window previews the
//! same buffers, and Discord's preview is the one picture read back, every
//! five minutes. See docs/client/video.md.

use icebreak_media_hw::{
    Direction, GpuFrame, HwEncoder, VideoCodec,
    frame::{DmabufBuffer, DmabufFrame, Hold, Orientation},
    linux::{
        FrameSender, RenderNode,
        screencast::{self, MemoryFrame, Offer, Picked, Picture, Portal, Stream},
        vaapi::{self, Shared, VaapiEncoder},
    },
};

use super::{sink::Video, *};

/// The longest a still screen goes without a frame sent: PipeWire sends
/// none while nothing on it changes.
const STILL_EVERY: Duration = Duration::from_secs(1);

unsafe extern "C" {
    /// libwebrtc's `webrtc::InitializePipeWire()`, which loads libpipewire
    /// for the `pw_*` stubs libwebrtc defines in its place, once.
    #[link_name = "_ZN6webrtc18InitializePipeWireEv"]
    fn webrtc_initialize_pipewire() -> bool;
}

/// Readies PipeWire's functions, which libwebrtc's stubs stand in for in
/// this binary; see [`screencast::set_loader`].
pub(super) fn load_pipewire() -> bool {
    // SAFETY: takes nothing, and loads the library once however often
    // it's called.
    unsafe { webrtc_initialize_pipewire() }
}

/// Whether `gpu` encodes a stream: H264 through VA-API, from captured
/// DMA-BUFs.
pub(super) fn encodes(gpu: &GpuTarget) -> bool {
    let node = RenderNode::at(&gpu.node);
    vaapi::probe(&node, &[]).is_ok_and(|found| found.has(VideoCodec::H264, Direction::Encode))
}

/// Shares the screen or window the portal's dialog picks, on `gpu`.
pub(super) fn share(
    gpu: &GpuTarget,
    sink: Sink,
    hide_cursor: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    screencast::set_loader(load_pipewire);
    let node = RenderNode::at(&gpu.node);
    let offer = Offer {
        formats: vaapi::capture_formats(&*vaapi::open(&node)?),
    };
    let picked = Portal::pick(!hide_cursor)
        .context("Screen sharing was cancelled, or this desktop has no screen sharing dialog.")?;
    let casting = Casting::connect(picked, offer)?;
    let preview = FrameSender::from_env().map(|sender| (sender, gpu.importable.clone()));
    GpuShare::new(node, sink, preview).run(casting, !hide_cursor, stop, report)
}

/// A screen or window being captured, and the portal session that keeps
/// it shared, which tests do without.
pub(super) struct Casting {
    pub(super) capture: Stream,
    /// Kept until what's cast is replaced or the share ends, which ends
    /// the session.
    pub(super) _portal: Option<Portal>,
    pub(super) offer: Offer,
}

impl Casting {
    fn connect((portal, picked): (Portal, Picked), offer: Offer) -> Result<Self> {
        let capture = Stream::connect(Some(picked.remote), picked.node, offer.clone())?;
        Ok(Self {
            capture,
            _portal: Some(portal),
            offer,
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
    node: RenderNode,
    sink: Sink,
    encoder: Option<(VaapiEncoder, (u32, u32), u32)>,
    /// The window's end for previews, and what it imports.
    preview: Option<(FrameSender, Vec<(u32, u64)>)>,
    last: Option<Last>,
    /// The buffers the window was sent, which it forgets when they go.
    shown: std::collections::HashSet<u64>,
    sent: Option<Instant>,
}

impl GpuShare {
    pub(super) fn new(
        node: RenderNode,
        sink: Sink,
        preview: Option<(FrameSender, Vec<(u32, u64)>)>,
    ) -> Self {
        Self {
            node,
            sink,
            encoder: None,
            preview,
            last: None,
            shown: std::collections::HashSet::new(),
            sent: None,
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
            if matches!(switch, Some(Source::Screen)) && switching.is_none() {
                let (picked, picking) = channel::channel();
                std::thread::spawn(move || picked.send(Portal::pick(cursor)));
                switching = Some(picking);
            }
            match switching.as_ref().map(channel::Receiver::try_recv) {
                Some(Ok(Ok(picked))) => {
                    switching = None;
                    match Casting::connect(picked, casting.offer.clone()) {
                        Ok(next) => {
                            // The window lets go of the first one's buffers.
                            if let Some((sender, _)) = &mut self.preview {
                                for id in self.shown.drain() {
                                    sender.forget(id)?;
                                }
                            }
                            casting = next;
                        }
                        Err(error) => tracing::warn!(
                            error = format!("{error:#}"),
                            "sharing the same screen or window"
                        ),
                    }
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
            let capture = &casting.capture;
            if let Some((sender, _)) = &mut self.preview {
                for id in capture.take_removed() {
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
            self.sink.captured = Some(("screen", width, height));
            if fresh {
                self.show();
            }
            self.thumbnail()?;
            self.send(fitted, fresh)?;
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
    /// and has taken the last.
    fn show(&mut self) {
        let (Some((sender, importable)), Some(Last::Gpu(buffer, hold))) =
            (&mut self.preview, &self.last)
        else {
            return;
        };
        let wanted = (buffer.fourcc, buffer.modifier);
        if !importable.contains(&wanted)
            || sender.held() > 0
            || !self.sink.local_preview_due(Instant::now())
        {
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
        let (Some((encoder, _, _)), Some(Last::Gpu(buffer, _))) = (&mut self.encoder, &self.last)
        else {
            return Ok(());
        };
        let size = fit(
            buffer.width,
            buffer.height,
            (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT),
        );
        let rgba = encoder.snapshot(buffer, size)?;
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
            let offers = vec![stream_connection::SEND_CODEC];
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
        if codec != stream_connection::SEND_CODEC {
            // VA-API encodes only H264 here so far.
            video.sender.withdraw(codec);
            return Ok(());
        }
        let cap = stream_connection::max_bitrate(size.1);
        let kbps = (video.sender.target().min(cap.into()) / 1000) as u32;
        if self
            .encoder
            .as_ref()
            .is_none_or(|(_, running, rate)| (*running, *rate) != (size, fps))
        {
            self.encoder = None;
            let encoder = VaapiEncoder::new(&self.node, VideoCodec::H264, size, fps, kbps)?;
            tracing::info!(
                engine = encoder.engine(),
                width = size.0,
                height = size.1,
                "encoding the stream"
            );
            self.encoder = Some((encoder, size, kbps));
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
        let (Some(video), Some((encoder, size, kbps))) = (self.sink.video.as_mut(), &self.encoder)
        else {
            return;
        };
        if !streaming || video.measured.0.elapsed() < SENDING_EVERY {
            return;
        }
        let running = (
            encoder.engine().to_owned(),
            stream_connection::SEND_CODEC,
            *size,
            *kbps,
        );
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
