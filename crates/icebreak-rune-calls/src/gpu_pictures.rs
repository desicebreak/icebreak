//! Watched streams' pictures that stay on the GPU: the stream worker's
//! DMA-BUFs, each buffer imported once, pushed to a surface Rune samples
//! and converts from NV12 on the GPU. See docs/client/video.md.

use std::sync::Arc;

use icebreak_media_hw::{
    display::{self, Display},
    linux::DmabufFrame,
};
use icebreak_rune_kit::ui::call_video::{GpuBuffer, GpuStream};
use rune::native_surface::{
    Orient,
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
                    modifier: source.modifier,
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
    let picture = Dmabuf::new(imported).on_read(move |_| drop(hold));
    stream.pushed += 1;
    stream
        .surface
        .push_dmabuf_oriented(picture, stream.pushed, orient)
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
mod tests {
    use super::*;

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
