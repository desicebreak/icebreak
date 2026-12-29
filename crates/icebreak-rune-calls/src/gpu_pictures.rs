//! Watched streams' pictures that stay on the GPU: the stream worker's
//! DMA-BUFs, each buffer imported once, pushed to a surface Rune samples
//! and converts from NV12 or P010 on the GPU, tone mapping HDR ones. See
//! docs/client/video.md.

use std::sync::Arc;

use icebreak_media_hw::{
    color::Range,
    display::{self, Display},
    linux::DmabufFrame,
};
use icebreak_model::frames::Frames;
use icebreak_rune_kit::ui::call_video::{GpuBuffer, GpuStream};
use rune::native_surface::linux::{self as rune_linux, Dmabuf, DmabufBuffer, DmabufPlane};

use crate::{colours::said, orient::orient};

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

/// The newest picture of `frames`' worker, if one arrived.
pub fn take(frames: &Frames) -> Option<DmabufFrame> {
    frames.take_gpu()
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
    // A worker started anew numbers its buffers from the start again.
    let known = stream
        .buffers
        .get(&source.id)
        .filter(|buffer| std::ptr::eq(buffer.source.as_ptr(), Arc::as_ptr(source)));
    let imported = match known {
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
    stream.size = if frame.orientation.turns % 2 == 1 {
        (source.height, source.width)
    } else {
        (source.width, source.height)
    };
    let orient = orient(frame.orientation.turns, frame.orientation.flip);
    let hold = frame.hold;
    // The worker gets the buffer back once Rune has read it, or dropped
    // the picture unread for a newer one.
    let mut picture = Dmabuf::new(imported)
        .with_color(said(source.color))
        .with_full_range(source.color.range == Range::Full)
        .on_read(move |_| drop(hold));
    if let Some(peak) = source.color.peak_nits {
        picture = picture.with_hdr_peak_nits(f32::from(peak));
    }
    stream.pushed += 1;
    stream
        .surface
        .push_dmabuf_oriented(picture, stream.pushed, orient)
}

#[cfg(test)]
mod colour_tests;
#[cfg(test)]
mod hdr_tests;
#[cfg(all(test, target_os = "linux"))]
mod video_tests;
