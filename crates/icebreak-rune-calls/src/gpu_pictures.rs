//! Watched streams' pictures that stay on the GPU: the stream worker's
//! DMA-BUFs, each buffer imported once, pushed to a surface Rune samples
//! and converts from NV12 or P010 on the GPU, tone mapping HDR ones. See
//! docs/client/video.md.

use std::sync::Arc;

use icebreak_media_hw::{
    color::{Color, Gamut, Matrix, Range, Transfer},
    display::{self, Display},
    frame::DRM_FORMAT_P010,
    linux::DmabufFrame,
};
use icebreak_rune_kit::ui::call_video::{GpuBuffer, GpuStream};
use rune::native_surface::{
    ColorGamut, ColorInfo, Matrix as RuneMatrix, Orient, Transfer as RuneTransfer,
    linux::{self as rune_linux, Dmabuf, DmabufBuffer, DmabufPlane},
};

/// Tells the stream workers the GPU the window draws on, once Rune has
/// made its device. True once it has.
pub fn note_display() -> bool {
    let Some(gpu) = rune_linux::render_gpu_info() else {
        return false;
    };
    let render_node = rune_linux::import_target().and_then(|target| target.render_node);
    tracing::info!(
        ?render_node,
        vendor = gpu.vendor_id,
        "video decodes on the window's GPU"
    );
    display::set(Display {
        gpu: true,
        render_node,
        formats: rune_linux::import_formats(),
    });
    true
}

/// Shows `frame` on `stream`; false if it couldn't.
pub fn show(frame: DmabufFrame, stream: &mut GpuStream) -> bool {
    // Buffers the worker forgot, with no picture in them left.
    stream
        .buffers
        .retain(|_, buffer| buffer.source.strong_count() > 0);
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

fn push(frame: DmabufFrame, stream: &mut GpuStream) -> Result<(), String> {
    let source = &frame.buffer;
    let imported = match stream.buffers.get(&source.id) {
        Some(buffer) => buffer.imported.clone(),
        None => {
            let planes = source
                .dup_planes()
                .map_err(|error| error.to_string())?
                .into_iter()
                .map(|plane| DmabufPlane {
                    fd: plane.fd,
                    offset: plane.offset,
                    stride: plane.stride,
                    modifier: plane.modifier,
                })
                .collect();
            let imported = Arc::new(DmabufBuffer::from_planes(
                planes,
                [source.width, source.height],
                source.fourcc,
            )?);
            stream.buffers.insert(
                source.id,
                GpuBuffer {
                    source: Arc::downgrade(source),
                    imported: imported.clone(),
                },
            );
            imported
        }
    };
    let orient = orient(frame.orientation.turns, frame.orientation.flip);
    let hold = frame.hold;
    // The worker gets the buffer back once Rune has read it, or dropped
    // the picture unread for a newer one.
    let mut picture = Dmabuf::new(imported).on_read(move |_| drop(hold));
    if let Some(info) = described(source.fourcc, source.color) {
        picture = picture
            .with_color(info)
            .with_full_range(source.color.range == Range::Full);
        if let Some(peak) = source.color.peak_nits {
            picture = picture.with_hdr_peak_nits(f32::from(peak));
        }
    }
    stream.pushed += 1;
    stream
        .surface
        .push_dmabuf_oriented(picture, stream.pushed, orient)
}

/// What Rune is told of the colours of a `fourcc` buffer in `color`: for
/// HDR, which it tone maps to SDR, and for 10-bit video. 8-bit SDR pictures
/// are left as Rune takes them.
fn described(fourcc: u32, color: Color) -> Option<ColorInfo> {
    let transfer = match color.transfer {
        Transfer::Pq => RuneTransfer::Pq,
        Transfer::Hlg => RuneTransfer::Hlg,
        Transfer::Srgb | Transfer::Bt709 if fourcc != DRM_FORMAT_P010 => return None,
        Transfer::Srgb | Transfer::Bt709 => RuneTransfer::Bt709,
    };
    Some(ColorInfo {
        matrix: match color.matrix {
            Matrix::Bt601 => RuneMatrix::Bt601,
            // RGB pictures use no matrix.
            Matrix::Rgb | Matrix::Bt709 => RuneMatrix::Bt709,
            Matrix::Bt2020 => RuneMatrix::Bt2020,
        },
        transfer,
        gamut: match color.gamut {
            Gamut::Bt709 => ColorGamut::Srgb,
            Gamut::Bt2020 => ColorGamut::Bt2020,
        },
    })
}

/// Rune's orientation for a picture turned `turns` quarter turns clockwise
/// to stand upright, then mirrored left to right if `flip`.
fn orient(turns: u8, flip: bool) -> Orient {
    let turned = match turns % 4 {
        1 => Orient::ROTATE_90_CW,
        2 => Orient::ROTATE_180,
        3 => Orient::ROTATE_270_CW,
        _ => Orient::UP,
    };
    let [a, b, c, d] = turned.0;
    // Mirrored in upright space: buffer = turned · flip.
    if flip { Orient([-a, b, -c, d]) } else { turned }
}

#[cfg(test)]
mod colour_tests;
#[cfg(test)]
mod hdr_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_the_colours_of_hdr_and_10_bit_pictures_only() {
        use icebreak_media_hw::frame::{DRM_FORMAT_NV12, DRM_FORMAT_XRGB2101010};

        assert_eq!(described(DRM_FORMAT_NV12, Color::BT601), None);
        assert_eq!(described(DRM_FORMAT_XRGB2101010, Color::SRGB), None);
        let shared = described(DRM_FORMAT_XRGB2101010, Color::pq(Some(1000))).unwrap();
        assert_eq!(shared.transfer, RuneTransfer::Pq);
        assert_eq!(shared.gamut, ColorGamut::Bt2020);
        let ten_bit = described(DRM_FORMAT_P010, Color::BT601).unwrap();
        assert_eq!(ten_bit.matrix, RuneMatrix::Bt601);
        assert_eq!(ten_bit.transfer, RuneTransfer::Bt709);
    }

    #[test]
    fn turns_and_mirrors_as_the_sender_says() {
        assert_eq!(orient(0, false), Orient::UP);
        assert_eq!(orient(1, false), Orient::ROTATE_90_CW);
        assert_eq!(orient(0, true), Orient::FLIP_H);
        assert_eq!(orient(1, true), Orient::TRANSPOSE);
        assert_eq!(orient(2, true), Orient::FLIP_V);
        assert_eq!(orient(3, true), Orient::TRANSVERSE);
    }
}
