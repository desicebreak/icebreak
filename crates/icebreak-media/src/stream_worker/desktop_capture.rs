//! Screens and windows, captured with libwebrtc's desktop capturer, which
//! Android and iOS don't have: `unsupported_capture.rs` stands in there.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use livekit::webrtc::{
    desktop_capturer::{
        CaptureError, CaptureSource, DesktopCaptureSourceType, DesktopCapturer,
        DesktopCapturerOptions, DesktopFrame,
    },
    native::yuv_helper,
    video_frame::{I420Buffer, VideoBuffer},
};

use super::{Captured, Shareable, Sink, Source, is_black, portal_picks};
use icebreak_model::picture::fit;

/// How long [`glance_at`] waits for a picture of a screen that isn't black,
/// before giving the last it took, or none.
const GLANCE_WAIT: Duration = Duration::from_millis(1500);

fn display_title(index: usize, count: usize) -> String {
    if count == 1 {
        "Entire screen".to_owned()
    } else {
        format!("Screen {}", index + 1)
    }
}

/// What [`shareable`](super::shareable) lists of screens and windows.
pub(super) fn screens_and_windows() -> Vec<Shareable> {
    if portal_picks() {
        return Vec::new();
    }
    let screens = sources(DesktopCaptureSourceType::Screen);
    let count = screens.len();
    let screens = screens
        .into_iter()
        .enumerate()
        .map(|(index, screen)| Shareable {
            source: Source::Display(screen.id()),
            title: display_title(index, count),
            program: None,
        });
    // The console belongs to its host, so libwebrtc lists it as another
    // application's window.
    #[cfg(windows)]
    // SAFETY: no arguments; it only reads this process's console.
    let console = unsafe { windows::Win32::System::Console::GetConsoleWindow() }.0 as u64;
    #[cfg(not(windows))]
    let console = 0;
    let windows: Vec<(u64, String)> = sources(DesktopCaptureSourceType::Window)
        .into_iter()
        .filter_map(|window| {
            let title = window.title();
            (!title.trim().is_empty() && window.id() != console).then(|| (window.id(), title))
        })
        .collect();
    let ids: Vec<u64> = windows.iter().map(|(id, _)| *id).collect();
    let programs = icebreak_audio::audio_io::window_programs(&ids);
    let windows = windows
        .into_iter()
        .zip(programs)
        .map(|((id, title), program)| Shareable {
            source: Source::Window(id),
            title,
            program,
        });
    screens.chain(windows).collect()
}

fn sources(kind: DesktopCaptureSourceType) -> Vec<CaptureSource> {
    DesktopCapturer::new(DesktopCapturerOptions::new(kind))
        .map(|capturer| capturer.get_source_list())
        .unwrap_or_default()
}

/// A screen's or window's capturer, which gives a frame when asked.
pub(super) struct Capturer(DesktopCapturer);

impl Capturer {
    pub(super) fn capture_frame(&mut self) {
        self.0.capture_frame();
    }
}

/// Starts capturing `source`, or the screen or window chosen in the system's
/// dialog where [`portal_picks`]: the capturer, the title of what it
/// captures, and what the frames' callback keeps of them.
pub(super) fn start(
    source: Source,
    sink: &Arc<Mutex<Sink>>,
    include_cursor: bool,
) -> Result<(Capturer, String, Arc<Mutex<Captured>>)> {
    let portal = portal_picks();
    let what = match source {
        _ if portal => "screen or window",
        Source::Window(_) => "window",
        _ => "screen",
    };
    let kind = match source {
        // The system's screen sharing dialog picks a screen or window.
        // libwebrtc has the generic capturer only on Linux and macOS, and
        // `portal_picks` is false elsewhere.
        #[cfg(target_os = "linux")]
        _ if portal => DesktopCaptureSourceType::Generic,
        Source::Window(_) => DesktopCaptureSourceType::Window,
        _ => DesktopCaptureSourceType::Screen,
    };
    let mut options = DesktopCapturerOptions::new(kind);
    options.set_include_cursor(include_cursor);
    let mut capturer =
        DesktopCapturer::new(options).context("Screen sharing isn't available on this system.")?;
    let captured = Arc::new(Mutex::new(Captured::default()));
    let (into, seen) = (sink.clone(), captured.clone());
    let (source, title) = if portal {
        (None, "Screen or window".to_owned())
    } else {
        let listed = capturer.get_source_list();
        let count = listed.len();
        let (index, found) = listed
            .into_iter()
            .enumerate()
            .find(|(_, candidate)| match source {
                Source::Display(id) | Source::Window(id) => candidate.id() == id,
                _ => true,
            })
            .context("That screen or window is gone.")?;
        let title = if kind == DesktopCaptureSourceType::Window {
            let title = found.title();
            if title.trim().is_empty() {
                "Application window".to_owned()
            } else {
                title
            }
        } else {
            display_title(index, count)
        };
        (Some(found), title)
    };
    capturer.start_capture(source, move |result| {
        let mut seen = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match result {
            Ok(frame) => {
                let mut picture = picture_of(&frame);
                let (width, height) = (picture.width(), picture.height());
                let (size, taken) = {
                    let mut sink = into.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    let size = fit(width, height, sink.bounds);
                    if size != (width, height) {
                        picture = picture.scale(size.0 as i32, size.1 as i32);
                    }
                    sink.captured = Some((what, width, height));
                    (size, sink.frame(&picture))
                };
                match taken {
                    Ok(()) => {
                        seen.size = Some(size);
                        seen.source_size = Some((width, height));
                    }
                    Err(error) => seen.failed = Some(format!("{error:#}")),
                }
            }
            // While the dialog is open, or between frames.
            Err(CaptureError::Temporary) => {}
            Err(CaptureError::Permanent) => {
                seen.failed
                    .get_or_insert_with(|| "Screen sharing stopped.".into());
            }
        }
    });
    Ok((Capturer(capturer), title, captured))
}

/// A captured frame as an I420 picture of its size.
fn picture_of(frame: &DesktopFrame) -> I420Buffer {
    let (width, height) = (frame.width().max(1) as u32, frame.height().max(1) as u32);
    let mut picture = I420Buffer::new(width, height);
    let (y_stride, u_stride, v_stride) = picture.strides();
    let (y, u, v) = picture.data_mut();
    // libyuv's ARGB is B, G, R, A in memory, as the capturer's frames are.
    yuv_helper::argb_to_i420(
        frame.data(),
        frame.stride(),
        y,
        y_stride,
        u,
        u_stride,
        v,
        v_stride,
        width as i32,
        height as i32,
    );
    picture
}

/// A picture of the display or window listed by `id`, at its own size.
pub(super) fn glance_at(id: u64, window: bool, stop: &AtomicBool) -> Result<Option<I420Buffer>> {
    let mut capturer = DesktopCapturer::new(DesktopCapturerOptions::new(if window {
        DesktopCaptureSourceType::Window
    } else {
        DesktopCaptureSourceType::Screen
    }))
    .context("Screen sharing isn't available on this system.")?;
    let source = capturer
        .get_source_list()
        .into_iter()
        .find(|listed| listed.id() == id)
        .context("That screen is gone.")?;
    // The last picture taken, and whether capture stopped for good.
    let taken = Arc::new(Mutex::new((None::<I420Buffer>, false)));
    let into = taken.clone();
    capturer.start_capture(Some(source), move |result| {
        let mut taken = into.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match result {
            Ok(frame) => taken.0 = Some(picture_of(&frame)),
            Err(CaptureError::Temporary) => {}
            Err(CaptureError::Permanent) => taken.1 = true,
        }
    });
    // A screen's first picture can come black, before the system has
    // drawn it for the capturer.
    let deadline = Instant::now() + GLANCE_WAIT;
    loop {
        capturer.capture_frame();
        let mut taken = taken
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let lit = taken.0.as_ref().is_some_and(|picture| !is_black(picture));
        if lit || taken.1 || Instant::now() >= deadline || stop.load(Ordering::Relaxed) {
            return Ok(taken.0.take());
        }
        drop(taken);
        std::thread::sleep(Duration::from_millis(50));
    }
}
