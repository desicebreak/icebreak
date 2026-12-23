//! Watched streams' and video files' pictures that stay on the GPU on
//! Android: the decoder's AHardwareBuffers, pushed to a surface Rune imports
//! into Vulkan and converts to RGB there, tone mapping HDR ones. See
//! docs/client/video.md.

use icebreak_media_hw::{
    android::HardwareBufferFrame,
    color::Range,
    display::{self, Display},
};
use icebreak_model::frames::Frames;
use icebreak_rune_kit::ui::call_video::GpuStream;
use rune::native_surface::android as rune_android;

use crate::{colours::said, orient::orient};

/// Tells the decoders whether the window takes their pictures, once Rune has
/// made its device. True once it has.
pub fn note_display() -> bool {
    let Some(capabilities) = rune_android::import_capabilities() else {
        return false;
    };
    // A decoder's buffers are in YCbCr layouts of the GPU's own.
    let gpu = capabilities.can_import_external_ycbcr();
    tracing::info!(gpu, "video decodes into pictures the window imports");
    display::set(Display {
        gpu,
        ..Display::default()
    });
    true
}

/// The newest picture of `frames`' decoder, if one arrived.
pub fn take(frames: &Frames) -> Option<HardwareBufferFrame> {
    frames.take_gpu()
}

/// Shows `frame` on `stream`; false if it couldn't.
pub fn show(frame: HardwareBufferFrame, stream: &mut GpuStream) -> bool {
    match push(frame, stream) {
        Ok(()) => {
            // Rune imports a picture as it draws it, and keeps why it couldn't.
            match stream.surface.last_error() {
                // Once a run, not for every picture of it.
                Some(error) if !std::mem::replace(&mut stream.failing, true) => {
                    tracing::warn!(%error, "could not draw a GPU picture");
                }
                Some(_) => {}
                None => stream.failing = false,
            }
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

fn push(frame: HardwareBufferFrame, stream: &mut GpuStream) -> Result<(), String> {
    // SAFETY: the frame holds a reference to the buffer while this takes one
    // of its own.
    let mut picture =
        unsafe { rune_android::HardwareBuffer::from_raw(frame.buffer.as_ptr().cast()) }?;
    if let Some(fence) = frame.fence {
        picture = picture.acquire_fence(fence);
    }
    let color = frame.color;
    picture = picture
        .with_crop(frame.crop)
        .with_color(said(color))
        .with_full_range(color.range == Range::Full);
    if let Some(peak) = color.peak_nits {
        picture = picture.with_hdr_peak_nits(f32::from(peak));
    }
    // The decoder gets the picture back once Rune has read it, or dropped it
    // unread for a newer one.
    let hold = frame.hold;
    picture = picture.on_release(move || drop(hold));
    let orient = orient(frame.orientation.turns, frame.orientation.flip);
    stream.pushed += 1;
    stream
        .surface
        .push_hardware_buffer_oriented(picture, stream.pushed, orient)
}
