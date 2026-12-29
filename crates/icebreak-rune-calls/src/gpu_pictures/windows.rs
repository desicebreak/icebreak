//! Watched streams' pictures that stay on the GPU on Windows: the stream
//! worker's shared textures, pushed to a surface Rune copies and converts
//! from NV12 or P010 on the GPU, tone mapping HDR ones. See
//! docs/client/video.md.

use icebreak_media_hw::{
    color::Range,
    display::{self, Display},
    win::SharedPicture,
};
use icebreak_model::frames::Frames;
use icebreak_rune_kit::ui::call_video::GpuStream;
use rune::native_surface::{
    Format,
    windows::{self as rune_windows, SharedTexture},
};

use crate::{colours::said, orient::orient};

/// Tells the stream workers the adapter the window draws on, once Rune has
/// made its Direct3D 12 device. True once it has.
pub fn note_display() -> bool {
    let Some(adapter) = rune_windows::adapter_luid() else {
        return false;
    };
    tracing::info!("video decodes on the window's adapter");
    display::set(Display {
        gpu: true,
        adapter: Some(adapter),
        ..Display::default()
    });
    true
}

/// The newest picture of `frames`' worker, if one arrived; the worker is
/// told the adapter the window draws on now.
pub fn take(frames: &Frames) -> Option<SharedPicture> {
    if let Some(adapter) = rune_windows::adapter_luid() {
        frames.set_adapter(adapter);
    }
    frames.take_gpu()
}

/// Shows `picture` on `stream`; false if it couldn't.
pub fn show(picture: SharedPicture, stream: &mut GpuStream) -> bool {
    let SharedPicture {
        texture,
        described,
        hold,
    } = picture;
    let format = if described.ten_bit {
        Format::P010Video
    } else {
        Format::Nv12Video
    };
    let color = described.color;
    let mut texture = SharedTexture::named(texture, described.width, described.height)
        .with_format(format)
        .with_color(said(color))
        .with_full_range(color.range == Range::Full)
        // The worker gets the texture back once Rune has read it, or dropped
        // the picture unread for a newer one.
        .on_release(move || drop(hold));
    if let Some(peak) = color.peak_nits {
        texture = texture.with_hdr_peak_nits(f32::from(peak));
    }
    let turned = described.orientation;
    stream.size = if turned.turns % 2 == 1 {
        (described.height, described.width)
    } else {
        (described.width, described.height)
    };
    stream.pushed += 1;
    let shown = stream.surface.push_shared_oriented(
        texture,
        stream.pushed,
        orient(turned.turns, turned.flip),
    );
    match shown {
        Ok(()) => {
            stream.failing = false;
            true
        }
        Err(error) => {
            // Once a run, not for every picture of it.
            if !std::mem::replace(&mut stream.failing, true) {
                tracing::warn!(%error, "could not show a GPU picture");
            }
            false
        }
    }
}
