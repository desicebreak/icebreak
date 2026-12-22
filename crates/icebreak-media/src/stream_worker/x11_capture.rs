//! Screens and windows on Linux outside Wayland: listed and glanced at
//! through X11, and shared on the GPU (`gpu_share`), never captured here.
//! In a Wayland session the portal's dialog picks them, and nothing is
//! listed.

use std::sync::atomic::AtomicBool;

use crate::packed::Planes;
use anyhow::Result;
use icebreak_media_hw::linux::x11::{self, Target, X11Capture};

use super::{Shareable, Source, portal_picks};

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

/// A picture of the display or window listed by `id`, at its own size;
/// none while a window isn't shown.
pub(super) fn glance_at(id: u64, window: bool, _stop: &AtomicBool) -> Result<Option<Planes>> {
    let target = if window {
        Target::Window(id)
    } else {
        Target::Screen(id)
    };
    let Some(taken) = X11Capture::open(None, target, false)?.take()? else {
        return Ok(None);
    };
    let picture = Planes::from_bgra(
        taken.bytes.as_ref().as_ref(),
        taken.stride,
        taken.width,
        taken.height,
    )?;
    Ok(Some(picture))
}
