//! Sharing a screen in a call that sends its own video, as Matrix's calls
//! on the Rust engine do, on Linux on the GPU: the screen cast portal picks
//! the screen or window, PipeWire hands its pictures over as DMA-BUFs, and
//! Vulkan Video or VA-API converts, scales and encodes them to H264 on the
//! GPU the window draws on where it can, as Discord's share does
//! (`stream_worker::gpu_share`), but on a thread of the app rather than in
//! a worker. The call publishes the frames ([`Destination`]). The window
//! previews the same buffers; one that doesn't import them gets a copy
//! scaled and read back on the GPU. Nothing encodes on the CPU. See
//! docs/client/video.md.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use icebreak_media_hw::{
    display,
    linux::{FrameSender, RenderNode, channel, share, vulkan},
};
use icebreak_model::frames::{Frames, Writer};
use icebreak_model::voice::NO_HARDWARE_ENCODING;
use tokio::sync::mpsc;

mod run;
#[cfg(test)]
mod tests;

/// The largest preview the window draws of a share: the largest share's own
/// size.
const PREVIEW: (u32, u32) = icebreak_model::voice::Resolution::Source.bounds();

/// Where a share's frames go: the call's published screen share.
pub trait Destination: Send + 'static {
    /// Whether frames `size` large are wanted now: published at that size
    /// and watched. Then whether the next is to be a keyframe, and what
    /// it aims for, in kbit/s.
    fn wanted(&mut self, size: (u32, u32)) -> Option<Wanted>;
    /// Sends a frame of the size wanted, captured at `captured`.
    fn send(&mut self, data: &[u8], keyframe: bool, captured: Instant);
}

/// What [`Destination::wanted`] asks of the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub keyframe: bool,
    pub kbps: u32,
}

/// Names a PipeWire node to share in place of what the portal's dialog
/// picks, for measurements and tests that have no one to pick.
const SHARE_NODE: &str = "ICEBREAK_SHARE_PIPEWIRE_NODE";

/// What to share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// What the portal's dialog picks, with the pointer or without.
    Portal { cursor: bool },
    /// A PipeWire node, as a test's screen.
    Node(u32),
}

impl Pick {
    /// What the portal's dialog picks, or the node
    /// `ICEBREAK_SHARE_PIPEWIRE_NODE` names.
    pub fn chosen(cursor: bool) -> Self {
        std::env::var(SHARE_NODE)
            .ok()
            .and_then(|node| node.parse().ok())
            .map_or(Self::Portal { cursor }, Self::Node)
    }
}

/// What a share tells the call.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// Its pictures come, or came at another size: `sent` large, from a
    /// screen or window `source` large.
    Size {
        sent: (u32, u32),
        source: (u32, u32),
    },
    /// The desktop's dialog couldn't ask for another screen, with what the
    /// voice panel says; the same one stays shared.
    NotSwitched(String),
    /// It ended: cancelled or closed, or with what the voice panel says.
    Ended(Option<String>),
}

/// How large and how often a share sends, which the call may change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Its resolution's bounds, for [`Resolution::fit`].
    ///
    /// [`Resolution::fit`]: icebreak_model::voice::Resolution::fit
    pub bounds: (u32, u32),
    pub fps: u32,
}

/// What the call and the share's thread share.
#[derive(Default)]
struct Control {
    stop: AtomicBool,
    /// Asks the portal's dialog again for what to share in its place.
    switch: AtomicBool,
    /// Until the portal's dialog has answered.
    picking: AtomicBool,
    quality: Mutex<Option<Quality>>,
}

/// A screen being shared. Dropping it ends the share.
pub struct CallShare {
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl CallShare {
    /// Starts sharing what `pick` picks, its pictures fitting `quality`,
    /// encoded into `destination`. It returns the window's
    /// preview and what the share tells the call, which ends with
    /// [`Event::Ended`].
    pub fn start(
        quality: Quality,
        pick: Pick,
        destination: impl Destination,
    ) -> Result<(Self, Frames, mpsc::UnboundedReceiver<Event>)> {
        let frames = Frames::create(PREVIEW.0, PREVIEW.1)?;
        let writer = Writer::open(&frames.path().context("the preview's file has no name")?)?;
        frames.unlink();
        let preview = window_preview(&frames);
        let control = Arc::new(Control {
            picking: AtomicBool::new(true),
            quality: Mutex::new(Some(quality)),
            ..Control::default()
        });
        let (events, told) = mpsc::unbounded_channel();
        let shared = Arc::clone(&control);
        let thread = std::thread::Builder::new()
            .name("screen share".into())
            .spawn(move || {
                let mut share = run::Share::new(writer, preview, Box::new(destination));
                let ended = share.run(&shared, pick, &events);
                let error = match ended {
                    Ok(()) => None,
                    Err(error) => {
                        tracing::info!(error = format!("{error:#}"), "the screen share ended");
                        (!shared.stop.load(Ordering::Relaxed)).then(|| format!("{error:#}"))
                    }
                };
                let _ = events.send(Event::Ended(error));
            })?;
        Ok((
            Self {
                control,
                thread: Some(thread),
            },
            frames,
            told,
        ))
    }

    /// Fits its pictures in other bounds, or sends them at another rate.
    pub fn set_quality(&self, quality: Quality) {
        *lock(&self.control.quality) = Some(quality);
    }

    /// Asks the portal's dialog again; what it picks replaces what's
    /// shared, and a cancelled dialog changes nothing.
    pub fn switch(&self) {
        self.control.switch.store(true, Ordering::Relaxed);
    }
}

impl Drop for CallShare {
    /// Ends the share, waiting for its encoder to close unless the
    /// portal's dialog is still open, which ends it once answered.
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take()
            && !self.control.picking.load(Ordering::Relaxed)
        {
            let _ = thread.join();
        }
    }
}

/// The window's end for a preview on the GPU: its socket set on `frames`,
/// and what the window imports. None where the window draws on the CPU.
fn window_preview(frames: &Frames) -> Option<(FrameSender, Vec<(u32, u64)>)> {
    let display = display::get()?;
    display.render_node.as_ref()?;
    let (receiver, ours) = channel::pair()
        .inspect_err(|error| tracing::warn!(error = format!("{error:#}"), "no GPU preview"))
        .ok()?;
    frames.set_gpu(receiver);
    Some((FrameSender::new(ours), display.formats))
}

/// What encodes a share, in the order to try: the GPU the window draws on
/// first. It probes every GPU, so it runs on the share's thread.
fn engines() -> Result<Vec<share::Engine>> {
    let display = display::get();
    let window = display
        .as_ref()
        .and_then(|display| display.render_node.as_ref())
        .map(RenderNode::at);
    let importable = display.as_ref().map(|display| display.formats.clone());
    let engines = share::engines(window.as_ref(), importable.as_deref().unwrap_or_default());
    if engines.is_empty() {
        tracing::warn!("no GPU encodes a share");
        bail!(NO_HARDWARE_ENCODING);
    }
    Ok(engines)
}

/// Waits for the next frame at `fps`, false once stopped.
fn next_frame(due: &mut Instant, fps: u32, stop: &AtomicBool) -> bool {
    if let Some(wait) = due.checked_duration_since(Instant::now()) {
        std::thread::sleep(wait);
    }
    *due = (*due + Duration::from_secs(1) / fps.max(1)).max(Instant::now());
    !stop.load(Ordering::Relaxed)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
