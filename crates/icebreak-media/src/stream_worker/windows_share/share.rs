//! A screen or window shared without leaving the graphics card: Windows
//! Graphics Capture, the shaders, NVENC. Where any of that fails, the share
//! goes on by the CPU's path (`cpu_share::capture_screen`), and the log says
//! why.

use super::{
    capture::{Capture, Item, adapter},
    convert::Converter,
    curve,
    frame::OnCard,
    screen,
};
use crate::stream_worker::{cpu_share::capture_screen, desktop_capture, outgoing::SendError, *};
use anyhow::Context as _;
use windows_capture::window::Window;

/// How long a screen's capture may take to give its first picture. A window
/// may give none for as long as it's minimised.
const FIRST_PICTURE: Duration = Duration::from_secs(3);
/// How often the screen is asked whether it's in HDR, and what it calls
/// white, which Settings changes while a share runs.
const ASK_SCREEN: Duration = Duration::from_secs(1);

/// Why a share leaves the card's path.
enum Left {
    Stopped,
    /// To a camera or another source this path doesn't capture, which
    /// `capture_screen` does.
    Switched(Source),
    /// A step on the card failed: which, for the Stream tab, and why.
    Failed(LeftCard, anyhow::Error),
}

/// Shares `source` as `capture_screen` does, on the card where it can.
pub(in crate::stream_worker) fn share_screen(
    mut source: Source,
    mut sink: Sink,
    hide_cursor: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    // "Encode streams with the GPU" off leaves x264 to encode.
    if sink.hardware && captured_here(&source) {
        let left = on_card(&mut source, &mut sink, hide_cursor, stop, report);
        // NVIDIA's driver wants an encoder closed before the next opens, and
        // its textures outlive it only as long as it's open.
        if let Some(video) = sink.video.as_mut() {
            video.encoder = None;
        }
        // The CPU's encoders don't say which card they're on.
        sink.adapter = None;
        match left? {
            Left::Stopped => return Ok(()),
            Left::Switched(to) => source = to,
            Left::Failed(why, error) => {
                sink.left_card = Some(why);
                tracing::warn!(
                    error = format!("{error:#}"),
                    "sharing off the graphics card's path, with the pictures in memory"
                );
            }
        }
    }
    capture_screen(source, sink, hide_cursor, stop, report)
}

fn captured_here(source: &Source) -> bool {
    matches!(source, Source::Display(_) | Source::Window(_))
}

/// A screen or window being captured.
struct Running {
    source: Source,
    capture: Capture,
    item: Item,
    /// An HDR screen, captured in float; none for SDR.
    hdr: Option<curve::Hdr>,
    started: Instant,
    title: Option<String>,
}

impl Running {
    fn start(source: Source, cursor: bool, fps: u32) -> Result<Self> {
        let (item, monitor, title) = match source {
            Source::Display(id) => {
                let monitor = screen::monitor(id)?;
                (
                    Item::Screen(monitor),
                    monitor,
                    desktop_capture::screen_title(id),
                )
            }
            Source::Window(id) => {
                let window = Window::from_raw_hwnd(id as *mut std::ffi::c_void);
                if !window.is_valid() {
                    bail!("that window is gone, or isn't one to capture");
                }
                let title = window.title().ok().filter(|title| !title.trim().is_empty());
                (
                    Item::Window(window),
                    screen::monitor_of(window)?,
                    Some(title.unwrap_or_else(|| "Application window".to_owned())),
                )
            }
            _ => bail!("not a screen or window"),
        };
        let hdr = screen::hdr(monitor)?;
        let capture = Capture::start(item, hdr.is_some(), cursor, fps)?;
        match hdr {
            Some(screen) => tracing::info!(
                sdr_white_nits = curve::nits(screen.white),
                peak_nits = curve::nits(screen.white * screen.peak),
                "capturing an HDR screen in scRGB, to tone map on the card"
            ),
            None => tracing::info!("capturing an SDR screen"),
        }
        Ok(Self {
            source,
            capture,
            item,
            hdr,
            started: Instant::now(),
            title,
        })
    }

    /// What's captured, for the Stream tab.
    fn what(&self) -> &'static str {
        match (self.item, self.hdr) {
            (Item::Screen(_), Some(_)) => "HDR screen on the GPU",
            (Item::Screen(_), None) => "screen on the GPU",
            (Item::Window(_), Some(_)) => "HDR window on the GPU",
            (Item::Window(_), None) => "window on the GPU",
        }
    }

    /// Asks the screen again. Whether HDR went on or off, which needs a
    /// capture in another format; a new SDR white or peak applies from the
    /// next frame.
    fn ask_screen(&mut self) -> bool {
        let hdr = match self.item {
            Item::Screen(monitor) => screen::hdr(monitor),
            Item::Window(window) => screen::monitor_of(window).and_then(screen::hdr),
        };
        match hdr {
            Ok(hdr) if hdr.is_some() == self.hdr.is_some() => {
                self.hdr = hdr;
                false
            }
            Ok(_) => true,
            // A screen changing its mode may not answer for a moment.
            Err(error) => {
                tracing::debug!(error = format!("{error:#}"), "the screen didn't say");
                false
            }
        }
    }
}

/// Frees what was made for a capture: the encoder first, then its textures.
fn release(sink: &mut Sink, converter: &mut Option<Converter>) {
    if let Some(video) = sink.video.as_mut() {
        video.encoder = None;
    }
    *converter = None;
}

/// The share loop on the card. An error is the stream's own.
fn on_card(
    source: &mut Source,
    sink: &mut Sink,
    hide_cursor: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<Left> {
    let mut fps = sink.fps;
    let mut running = match Running::start(source.clone(), !hide_cursor, fps) {
        Ok(running) => running,
        Err(error) => return Ok(Left::Failed(LeftCard::Capture, error)),
    };
    // A screen or window to share in its place, until it gives a picture.
    let mut switching: Option<Running> = None;
    // Declared after `running` and dropped before it: textures of its device.
    let mut converter: Option<Converter> = None;
    let mut due = Instant::now();
    let mut asked = Instant::now();
    let mut reported = None;
    let mut reported_source = None;
    while next_frame(&mut due, fps, stop) {
        if asked.elapsed() >= ASK_SCREEN {
            asked = Instant::now();
            if switching.is_none() && running.ask_screen() {
                tracing::info!("the screen's HDR changed; capturing again");
                match Running::start(running.source.clone(), !hide_cursor, fps) {
                    Ok(next) => switching = Some(next),
                    Err(error) => return Ok(Left::Failed(LeftCard::Capture, error)),
                }
            }
        }
        if let Some(next) = &switching {
            let (ready, failed) = {
                let latest = next.capture.latest();
                (
                    latest.texture.is_some(),
                    latest.failed.is_some() || latest.closed,
                )
            };
            if ready {
                release(sink, &mut converter);
                running = switching.take().expect("switching");
                *source = running.source.clone();
                // Discord shows what's shared now.
                if sink.streaming {
                    sink.preview_due = Some(Instant::now());
                }
            } else if failed || next.started.elapsed() >= FIRST_PICTURE {
                tracing::info!("sharing the same screen or window");
                switching = None;
            }
        }
        let switch = sink.check(report)?;
        if fps != sink.fps {
            fps = sink.fps;
            due = Instant::now() + Duration::from_secs(1) / fps;
        }
        if let Some(to) = switch {
            // A switch asked for while another waits replaces it.
            switching = None;
            if !captured_here(&to) {
                return Ok(Left::Switched(to));
            }
            match Running::start(to, !hide_cursor, fps) {
                Ok(next) => switching = Some(next),
                Err(error) => tracing::warn!(
                    error = format!("{error:#}"),
                    "sharing the same screen or window"
                ),
            }
        }
        let latest = running.capture.latest();
        if let Some(failed) = &latest.failed {
            let failed = anyhow!("the capture failed: {failed}");
            return Ok(Left::Failed(LeftCard::CaptureStopped, failed));
        }
        if latest.closed {
            bail!("Screen sharing stopped.");
        }
        let Some(picture) = latest.texture.clone() else {
            drop(latest);
            let screen = matches!(running.item, Item::Screen(_));
            if running.capture.ended() || (screen && running.started.elapsed() >= FIRST_PICTURE) {
                let gave_none = anyhow!("the capture gave no picture");
                return Ok(Left::Failed(LeftCard::NoPicture, gave_none));
            }
            continue;
        };
        if running.capture.ended() {
            let stopped = anyhow!("the capture stopped");
            return Ok(Left::Failed(LeftCard::CaptureStopped, stopped));
        }
        let (device, context) = latest.device.clone().context("a picture but no device")?;
        let source_size = latest.size;
        let size = Resolution::fit(source_size.0, source_size.1, sink.bounds);
        if converter.as_ref().is_none_or(|made| made.size() != size) {
            release(sink, &mut converter);
            match Converter::new(&device, &context, size) {
                Ok(made) => {
                    converter = Some(made);
                    sink.adapter = Some(adapter(&device));
                }
                Err(error) => return Ok(Left::Failed(LeftCard::Convert, error)),
            }
        }
        let converting = converter.as_mut().expect("made above");
        let planes = match converting.convert(&picture, source_size, running.hdr, latest.serial) {
            Ok(planes) => planes.clone(),
            Err(error) => return Ok(Left::Failed(LeftCard::Convert, error)),
        };
        drop(latest);
        sink.captured = Some((running.what(), source_size.0, source_size.1));
        let sent = sink
            .card_preview(converting)
            .map_err(SendError::Path)
            .and_then(|()| {
                sink.send_picture(&mut OnCard {
                    planes: &planes,
                    device: &device,
                    size,
                })
            });
        match sent {
            Ok(()) => {}
            Err(SendError::Path(error)) => {
                return Ok(Left::Failed(LeftCard::Encoder, error));
            }
            Err(SendError::Stream(error)) => return Err(error),
        }
        if reported != Some(size) {
            reported = Some(size);
            report(Report::Sharing {
                width: size.0,
                height: size.1,
            });
        }
        if let Some(title) = running.title.take() {
            report(Report::SourceTitle(title));
        }
        if reported_source != Some(source_size) {
            reported_source = Some(source_size);
            report(Report::SourceSize {
                width: source_size.0,
                height: source_size.1,
            });
        }
    }
    Ok(Left::Stopped)
}
