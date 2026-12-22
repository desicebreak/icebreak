//! Watched streams' pictures that stay on the GPU on Windows: the stream
//! worker's shared textures, pushed to a surface Rune copies and converts
//! from NV12 or P010 on the GPU, tone mapping HDR ones. See
//! docs/client/video.md.

use icebreak_media_hw::{
    color::{Color, Gamut, Matrix, Range, Transfer},
    display::{self, Display},
    win::SharedPicture,
};
use icebreak_model::frames::Frames;
use icebreak_rune_kit::ui::call_video::GpuStream;
use rune::native_surface::{
    ColorGamut, ColorInfo, Format, Matrix as RuneMatrix, Transfer as RuneTransfer,
    windows::{self as rune_windows, SharedTexture},
};

use crate::orient::orient;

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

/// What Rune is told of a picture's colours: all of them, since it would take
/// an NV12 texture that says nothing for BT.709, and 8-bit streams are
/// BT.601, as the CPU shows them.
fn said(color: Color) -> ColorInfo {
    ColorInfo {
        matrix: match color.matrix {
            Matrix::Bt601 => RuneMatrix::Bt601,
            // Decoded video is never RGB.
            Matrix::Rgb | Matrix::Bt709 => RuneMatrix::Bt709,
            Matrix::Bt2020 => RuneMatrix::Bt2020,
        },
        transfer: match color.transfer {
            Transfer::Pq => RuneTransfer::Pq,
            Transfer::Hlg => RuneTransfer::Hlg,
            Transfer::Srgb | Transfer::Bt709 => RuneTransfer::Bt709,
        },
        gamut: match color.gamut {
            Gamut::Bt709 => ColorGamut::Srgb,
            Gamut::Bt2020 => ColorGamut::Bt2020,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_every_pictures_colours() {
        let sdr = said(Color::BT601);
        assert_eq!(sdr.matrix, RuneMatrix::Bt601);
        assert_eq!(sdr.transfer, RuneTransfer::Bt709);
        assert_eq!(sdr.gamut, ColorGamut::Srgb);
        let hdr = said(Color {
            matrix: Matrix::Bt2020,
            ..Color::pq(Some(1000))
        });
        assert_eq!(hdr.matrix, RuneMatrix::Bt2020);
        assert_eq!(hdr.transfer, RuneTransfer::Pq);
        assert_eq!(hdr.gamut, ColorGamut::Bt2020);
    }
}
