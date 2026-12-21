//! The share's thread: what's cast, its newest picture, the encoder, and
//! the window's preview.

use std::collections::HashSet;
use std::sync::mpsc as channel;

use icebreak_media_hw::{
    GpuFrame, HwEncoder, VideoCodec,
    frame::{DmabufBuffer, DmabufFrame, Hold, Orientation, Shared},
    linux::screencast::{MemoryFrame, Offer, Picked, Picture, Portal, Stream},
};
use icebreak_model::picture::fit;

use super::*;

/// The longest a still screen goes without a frame sent: PipeWire sends
/// none while nothing on it changes.
const STILL_EVERY: Duration = Duration::from_secs(1);

/// The preview at most 30 times a second, as Discord's.
const PREVIEW_EVERY: Duration = Duration::from_nanos(1_000_000_000 / 30);

/// A screen or window being captured, and the portal session that keeps it
/// shared, which tests do without.
struct Casting {
    capture: Stream,
    _portal: Option<Portal>,
}

impl Casting {
    fn connect((portal, picked): (Portal, Picked), offer: Offer) -> Result<Self> {
        Ok(Self {
            capture: Stream::connect(Some(picked.remote), picked.node, offer)?,
            _portal: Some(portal),
        })
    }
}

/// The newest picture, kept until another replaces it, so a keyframe or a
/// still screen has one to encode.
enum Last {
    /// Its buffer, and what gives it back once the encoder and the window
    /// have both let go.
    Gpu(Arc<DmabufBuffer>, Arc<Mutex<Hold>>, Instant),
    Memory(MemoryFrame, Instant),
}

impl Last {
    fn size(&self) -> (u32, u32) {
        match self {
            Self::Gpu(buffer, ..) => (buffer.width, buffer.height),
            Self::Memory(frame, _) => (frame.width, frame.height),
        }
    }

    fn captured(&self) -> Instant {
        match self {
            Self::Gpu(.., at) | Self::Memory(_, at) => *at,
        }
    }
}

/// The encoder, the size and rate it was opened for, and its bitrate.
type Encoder = (share::ShareEncoder, ((u32, u32), u32), u32);

pub(super) struct Share {
    writer: Writer,
    /// The window's end for previews, and what it imports.
    preview: Option<(FrameSender, Vec<(u32, u64)>)>,
    destination: Box<dyn Destination>,
    /// The buffers the window was sent, which it forgets when they go.
    shown: HashSet<u64>,
    encoder: Option<Encoder>,
    last: Option<Last>,
    sent: Option<Instant>,
    previewed: Option<Instant>,
    /// Each frame's bytes, kept between frames.
    data: Vec<u8>,
}

impl Share {
    pub(super) fn new(
        writer: Writer,
        preview: Option<(FrameSender, Vec<(u32, u64)>)>,
        destination: Box<dyn Destination>,
    ) -> Self {
        Self {
            writer,
            preview,
            destination,
            shown: HashSet::new(),
            encoder: None,
            last: None,
            sent: None,
            previewed: None,
            data: Vec::new(),
        }
    }

    /// Shares what `pick` picks until stopped, or until it ends, telling
    /// `events` its size. A switch asks the portal's dialog again, on a
    /// thread of its own, and what it picks replaces what's cast; until
    /// then, or if it's cancelled, the first goes on.
    pub(super) fn run(
        &mut self,
        control: &Control,
        pick: Pick,
        events: &mpsc::UnboundedSender<Event>,
    ) -> Result<()> {
        // One Vulkan instance for the probes and the encoder.
        let mut vulkan = vulkan::keep();
        let engines = engines()?;
        let order: Vec<String> = engines.iter().map(share::Engine::label).collect();
        tracing::info!(?order, "encoders for the share");
        crate::pipewire::ready();
        let offer = Offer {
            formats: share::offer(&engines),
            camera: None,
        };
        let cursor = match pick {
            Pick::Portal { cursor } => cursor,
            Pick::Node(_) => true,
        };
        let mut casting = match pick {
            Pick::Node(node) => Casting {
                capture: Stream::connect(None, node, offer.clone())?,
                _portal: None,
            },
            Pick::Portal { .. } => Casting::connect(
                Portal::pick(cursor).context(
                    "Screen sharing was cancelled, or this desktop has no screen sharing dialog.",
                )?,
                offer.clone(),
            )?,
        };
        control.picking.store(false, Ordering::Relaxed);
        let mut told = None;
        let mut due = Instant::now();
        let mut switching: Option<channel::Receiver<Result<(Portal, Picked)>>> = None;
        loop {
            let quality = lock(&control.quality).expect("a quality from the start");
            if !next_frame(&mut due, quality.fps, &control.stop) {
                return Ok(());
            }
            if control.switch.swap(false, Ordering::Relaxed) && switching.is_none() {
                let (picked, picking) = channel::channel();
                std::thread::spawn(move || picked.send(Portal::pick(cursor)));
                switching = Some(picking);
            }
            match switching.as_ref().map(channel::Receiver::try_recv) {
                Some(Ok(Ok(picked))) => {
                    switching = None;
                    match Casting::connect(picked, offer.clone()) {
                        Ok(next) => {
                            self.forget_shown()?;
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
            for id in capture.take_removed() {
                if let Some((encoder, ..)) = &mut self.encoder {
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
            let Some(source) = self.last.as_ref().map(Last::size) else {
                continue;
            };
            let sent = fit(source.0, source.1, quality.bounds);
            if told != Some((sent, source)) {
                let _ = events.send(Event::Size { sent, source });
                told = Some((sent, source));
            }
            if fresh {
                self.show();
            }
            self.send(&engines, (sent, quality.fps), fresh)?;
            // The encoder took up the probes' instance.
            drop(vulkan.take());
            if fresh {
                self.show_uploaded();
            }
        }
    }

    fn keep(&mut self, picture: Picture) {
        let now = Instant::now();
        self.last = Some(match picture {
            Picture::Dmabuf(frame) => {
                Last::Gpu(frame.buffer, Arc::new(Mutex::new(frame.hold)), now)
            }
            Picture::Memory(frame) => Last::Memory(frame, now),
        });
    }

    /// The window lets go of the buffers of what was cast before.
    fn forget_shown(&mut self) -> Result<()> {
        if let Some((sender, _)) = &mut self.preview {
            for id in self.shown.drain() {
                sender.forget(id)?;
            }
        }
        Ok(())
    }

    /// Whether the window's preview is due: shown, and not drawn in the
    /// last thirtieth of a second.
    fn preview_due(&mut self) -> bool {
        if self.writer.preview_paused() || self.writer.unseen() {
            return false;
        }
        let now = Instant::now();
        if self.previewed.is_some_and(|at| now < at + PREVIEW_EVERY) {
            return false;
        }
        self.previewed = Some(now);
        true
    }

    /// The size the window draws a `width` by `height` preview at.
    fn preview_size(&self, (width, height): (u32, u32)) -> (u32, u32) {
        let wanted = self.writer.wanted().unwrap_or(PREVIEW);
        fit(
            width,
            height,
            (wanted.0.min(PREVIEW.0), wanted.1.min(PREVIEW.1)),
        )
    }

    /// Hands the newest picture to the window, where it imports its buffer
    /// and has taken the last; reads a small copy back where it doesn't.
    fn show(&mut self) {
        let Some(Last::Gpu(buffer, hold, _)) = &self.last else {
            return;
        };
        let (buffer, hold) = (buffer.clone(), hold.clone());
        let wanted = (buffer.fourcc, buffer.modifier());
        let imports = self
            .preview
            .as_ref()
            .is_some_and(|(_, importable)| importable.contains(&wanted));
        if !imports {
            self.read_back();
            return;
        }
        let held = self.preview.as_ref().map_or(0, |(sender, _)| sender.held());
        if held > 0 || !self.preview_due() {
            return;
        }
        let Some((sender, _)) = &mut self.preview else {
            return;
        };
        let id = buffer.id;
        let frame = DmabufFrame {
            buffer,
            orientation: Orientation::default(),
            hold: Hold::new(move || drop(hold)),
        };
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
        let Some(Last::Gpu(buffer, ..)) = &self.last else {
            return;
        };
        let buffer = buffer.clone();
        if self.encoder.is_none() || !self.preview_due() {
            return;
        }
        let size = self.preview_size((buffer.width, buffer.height));
        let (encoder, ..) = self.encoder.as_mut().expect("checked above");
        match encoder.snapshot(&buffer, size) {
            Ok(rgba) => self
                .writer
                .write(size.0, size.1, |pixels| pixels.copy_from_slice(&rgba)),
            Err(error) => tracing::warn!(error = format!("{error:#}"), "no preview read back"),
        }
    }

    /// A picture in shared memory, uploaded to encode it, scaled to the
    /// size the window draws it and read back.
    fn show_uploaded(&mut self) {
        let Some(Last::Memory(frame, _)) = &self.last else {
            return;
        };
        let size = self.preview_size((frame.width, frame.height));
        if self.encoder.is_none() || !self.preview_due() {
            return;
        }
        let (encoder, ..) = self.encoder.as_mut().expect("checked above");
        let writer = &mut self.writer;
        let mut take =
            |rgba: &[u8]| writer.write(size.0, size.1, |pixels| pixels.copy_from_slice(rgba));
        if let Err(error) = encoder.preview_uploaded(size, &mut take) {
            tracing::debug!(error = format!("{error:#}"), "no preview read back");
        }
    }

    /// Encodes the newest picture `size` large and sends it, while the
    /// call wants it: each new picture, a still one now and then, and one
    /// a viewer asks a keyframe of. A picture in shared memory is encoded
    /// for the preview even unwatched, as it's uploaded to encode it.
    fn send(
        &mut self,
        engines: &[share::Engine],
        (size, fps): ((u32, u32), u32),
        fresh: bool,
    ) -> Result<()> {
        let wanted = self.destination.wanted(size);
        let last = self.last.as_ref().expect("a picture");
        let memory = matches!(last, Last::Memory(..));
        let kbps = wanted.map_or(
            self.encoder.as_ref().map_or(1000, |(_, _, kbps)| *kbps),
            |wanted| wanted.kbps,
        );
        if self
            .encoder
            .as_ref()
            .is_none_or(|(_, running, _)| *running != (size, fps))
        {
            self.encoder = None;
            let format = match last {
                Last::Gpu(buffer, ..) => Some((buffer.fourcc, buffer.modifier())),
                Last::Memory(..) => None,
            };
            let encoder = share::open(engines, format, VideoCodec::H264, size, fps, kbps)
                .context(NO_HARDWARE_ENCODING)?;
            tracing::info!(
                engine = encoder.engine(),
                ?size,
                fps,
                kbps,
                "the share's encoder opened"
            );
            self.encoder = Some((encoder, (size, fps), kbps));
        }
        let (encoder, _, aimed) = self.encoder.as_mut().expect("opened above");
        if kbps.abs_diff(*aimed) > *aimed / 10 {
            encoder.set_bitrate(kbps);
            *aimed = kbps;
        }
        let still = self.sent.is_none_or(|sent| sent.elapsed() >= STILL_EVERY);
        let keyframe = wanted.is_some_and(|wanted| wanted.keyframe);
        let due = fresh || keyframe || still;
        if !(due && (wanted.is_some() || (memory && fresh))) {
            return Ok(());
        }
        self.data.clear();
        let keyframe = match last {
            Last::Gpu(buffer, ..) => {
                let frame = GpuFrame::Dmabuf(DmabufFrame {
                    buffer: buffer.clone(),
                    orientation: Orientation::default(),
                    hold: Hold::none(),
                });
                encoder.encode(&frame, keyframe, &mut self.data)?
            }
            Last::Memory(frame, _) => {
                let picture = Shared {
                    fourcc: frame.fourcc,
                    width: frame.width,
                    height: frame.height,
                    stride: frame.stride,
                    bytes: frame.bytes(),
                };
                encoder.encode_shared(&picture, keyframe, &mut self.data)?
            }
        };
        if wanted.is_none() {
            return Ok(());
        }
        if self.sent.is_none() {
            tracing::info!(bytes = self.data.len(), "the share's first frame went out");
        }
        self.sent = Some(Instant::now());
        self.destination.send(&self.data, keyframe, last.captured());
        Ok(())
    }
}
