//! Screens and windows on Linux outside Wayland: listed and glanced at
//! through X11, and shared on the GPU (`gpu_share`), never captured here.
//! In a Wayland session the portal's dialog picks them, and nothing is
//! listed.

use std::sync::{Arc, Mutex, atomic::AtomicBool};

use anyhow::{Result, bail};
use icebreak_media_hw::linux::x11::{self, Target, X11Capture};
use livekit::webrtc::{native::yuv_helper, video_frame::I420Buffer};

use super::{Captured, Shareable, Sink, Source, portal_picks};

// libwebrtc's desktop capturer, which webrtc-sys builds on Linux too though
// Icebreak doesn't use it there, brings a screen sharing portal client that
// asks over D-Bus through GIO: webrtc-sys compiles against GIO's headers
// only, so it's linked here.
#[link(name = "gio-2.0")]
#[link(name = "gobject-2.0")]
#[link(name = "glib-2.0")]
unsafe extern "C" {}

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
    let screens = x11::screens(None).unwrap_or_else(|error| {
        tracing::warn!(error = format!("{error:#}"), "no screens listed");
        Vec::new()
    });
    let count = screens.len();
    let screens = screens
        .into_iter()
        .enumerate()
        .map(|(index, screen)| Shareable {
            source: Source::Display(screen.id),
            title: display_title(index, count),
            program: None,
        });
    let windows: Vec<(u64, String)> = x11::windows(None)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, title)| !title.trim().is_empty())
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

/// What the window calls a listed screen or window while it's shared.
pub(super) fn title(source: &Source) -> Option<String> {
    match *source {
        Source::Display(id) => {
            let screens = x11::screens(None).ok()?;
            let index = screens.iter().position(|screen| screen.id == id)?;
            Some(display_title(index, screens.len()))
        }
        Source::Window(id) => Some(
            x11::windows(None)
                .ok()?
                .into_iter()
                .find(|(window, _)| *window == id)
                .map(|(_, title)| title)
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| "Application window".to_owned()),
        ),
        _ => None,
    }
}

/// Stands for the CPU's capturer of a screen or window, which Linux has
/// none of: [`start`] never makes one.
pub(super) struct Capturer(std::convert::Infallible);

impl Capturer {
    pub(super) fn capture_frame(&self) {
        match self.0 {}
    }
}

pub(super) fn start(
    _source: Source,
    _sink: &Arc<Mutex<Sink>>,
    _include_cursor: bool,
) -> Result<(Capturer, String, Arc<Mutex<Captured>>)> {
    bail!("On Linux, screens and windows are shared on the GPU.")
}

/// A picture of the display or window listed by `id`, at its own size;
/// none while a window isn't shown.
pub(super) fn glance_at(id: u64, window: bool, _stop: &AtomicBool) -> Result<Option<I420Buffer>> {
    let target = if window {
        Target::Window(id)
    } else {
        Target::Screen(id)
    };
    let Some(taken) = X11Capture::open(None, target, false)?.take()? else {
        return Ok(None);
    };
    let mut picture = I420Buffer::new(taken.width, taken.height);
    let (y_stride, u_stride, v_stride) = picture.strides();
    let (y, u, v) = picture.data_mut();
    // libyuv's ARGB is B, G, R, A in memory, as X11's pictures are.
    yuv_helper::argb_to_i420(
        &taken.bytes.as_ref().as_ref()[..(taken.stride * taken.height) as usize],
        taken.stride,
        y,
        y_stride,
        u,
        u_stride,
        v,
        v_stride,
        taken.width as i32,
        taken.height as i32,
    );
    Ok(Some(picture))
}
