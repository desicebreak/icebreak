//! Watched streams' and video files' pictures that stay on the GPU on
//! Android: the decoder's AHardwareBuffers, pushed to a surface Rune imports
//! into Vulkan and converts to RGB there, tone mapping HDR ones. See
//! docs/client/video.md.

use icebreak_media_hw::{
    android::HardwareBufferFrame,
    color::{Color, Gamut, Matrix, Range, Transfer},
    display::{self, Display},
};
use icebreak_rune_kit::ui::call_video::GpuStream;

use crate::gpu_orient::orient;
use rune::native_surface::{
    ColorGamut, ColorInfo, Matrix as RuneMatrix, Transfer as RuneTransfer, android as rune_android,
};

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

/// Shows `frame` on `stream`; false if it couldn't.
pub fn show(frame: HardwareBufferFrame, stream: &mut GpuStream) -> bool {
    match push(frame, stream) {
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
        .with_color(described(color))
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

/// What Rune is told of a picture's colours. Always said: a decoder's buffer
/// layout suggests nothing Rune can rely on.
fn described(color: Color) -> ColorInfo {
    ColorInfo {
        matrix: match color.matrix {
            Matrix::Bt601 => RuneMatrix::Bt601,
            Matrix::Rgb | Matrix::Bt709 => RuneMatrix::Bt709,
            Matrix::Bt2020 => RuneMatrix::Bt2020,
        },
        transfer: match color.transfer {
            Transfer::Pq => RuneTransfer::Pq,
            Transfer::Hlg => RuneTransfer::Hlg,
            // SDR video's numbers are shown as they are.
            Transfer::Srgb | Transfer::Bt709 => RuneTransfer::Srgb,
        },
        gamut: match color.gamut {
            Gamut::Bt709 => ColorGamut::Srgb,
            Gamut::Bt2020 => ColorGamut::Bt2020,
        },
    }
}
