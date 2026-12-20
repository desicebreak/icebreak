//! The buffers a VA-API decoder writes pictures into: NV12 surfaces the
//! driver allocates, exported once as DMA-BUFs. The decoder imports one
//! for each picture; the window imports the same files to show it. A buffer
//! is free again once neither the decoder nor the window holds it.

use std::{
    fs::File,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use anyhow::{Context, Result, bail};
use cros_codecs::{
    Fourcc, FrameLayout, PlaneLayout, Resolution,
    decoder::StreamInfo,
    libva::{Display, Surface},
    video_frame::{
        ReadMapping, VideoFrame, WriteMapping, generic_dma_video_frame::GenericDmaVideoFrame,
    },
};

use crate::frame::{DRM_FORMAT_MOD_INVALID, DRM_FORMAT_NV12, DmabufBuffer, DmabufPlane};

/// One buffer: the frame the decoder imports, and the same files as the
/// window gets them.
#[derive(Debug)]
pub(super) struct Slot {
    frame: GenericDmaVideoFrame,
    pub(super) buffer: Arc<DmabufBuffer>,
}

/// A buffer the decoder decodes into. It's busy while any copy of it lives.
#[derive(Clone, Debug)]
pub struct PoolFrame(pub(super) Arc<Slot>);

impl VideoFrame for PoolFrame {
    type MemDescriptor = GenericDmaVideoFrame;
    type NativeHandle = Surface<GenericDmaVideoFrame>;

    fn fourcc(&self) -> Fourcc {
        self.0.frame.fourcc()
    }

    fn resolution(&self) -> Resolution {
        self.0.frame.resolution()
    }

    fn get_plane_size(&self) -> Vec<usize> {
        self.0.frame.get_plane_size()
    }

    fn get_plane_pitch(&self) -> Vec<usize> {
        self.0.frame.get_plane_pitch()
    }

    fn map<'a>(&'a self) -> Result<Box<dyn ReadMapping<'a> + 'a>, String> {
        self.0.frame.map()
    }

    /// Nothing writes a decoder's buffers from the CPU.
    fn map_mut<'a>(&'a mut self) -> Result<Box<dyn WriteMapping<'a> + 'a>, String> {
        Err("decoded pictures stay on the GPU".into())
    }

    fn to_native_handle(&self, display: &Rc<Display>) -> Result<Self::NativeHandle, String> {
        self.0.frame.to_native_handle(display)
    }
}

/// Makes an NV12 surface of `width` by `height` (the coded size, which the
/// decoder writes), exports it, and gives the frame the decoder imports and
/// the buffer the window does, named `id` and shown at `shown`.
pub(super) fn exported(
    display: &Rc<Display>,
    (width, height): (u32, u32),
    shown: (u32, u32),
    id: u64,
) -> Result<(GenericDmaVideoFrame, Arc<DmabufBuffer>)> {
    let surface = super::nv12_surface(display, width, height)?;
    let prime = surface
        .export_prime()
        .context("VA-API didn't export its surface as a DMA-BUF")?;
    // The files keep the memory; the surface may go.
    drop(surface);
    let [layer] = prime.layers.as_slice() else {
        bail!(
            "VA-API exported {} layers for one NV12 picture",
            prime.layers.len()
        );
    };
    if layer.drm_format != DRM_FORMAT_NV12 || layer.num_planes != 2 {
        bail!("VA-API exported NV12 as format {:#x}", layer.drm_format);
    }
    let modifier = prime
        .objects
        .first()
        .map_or(DRM_FORMAT_MOD_INVALID, |o| o.drm_format_modifier);
    if modifier == DRM_FORMAT_MOD_INVALID {
        bail!("VA-API exported its surface without a modifier");
    }
    let planes = (0..2)
        .map(|plane| {
            let object = &prime.objects[usize::from(layer.object_index[plane])];
            Ok(DmabufPlane {
                fd: object.fd.try_clone()?,
                offset: layer.offset[plane],
                stride: layer.pitch[plane],
            })
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    // cros-codecs puts plane n in file n when there are several files.
    let one_file = prime.objects.len() == 1;
    if !one_file && (0..2).any(|plane| usize::from(layer.object_index[plane]) != plane) {
        bail!("VA-API exported NV12 planes out of order");
    }
    let files: Vec<File> = prime
        .objects
        .into_iter()
        .map(|object| File::from(object.fd))
        .collect();
    let layout = FrameLayout {
        format: (Fourcc::from(DRM_FORMAT_NV12), modifier),
        size: Resolution { width, height },
        planes: (0..2)
            .map(|plane| PlaneLayout {
                buffer_index: if one_file { 0 } else { plane },
                offset: layer.offset[plane] as usize,
                stride: layer.pitch[plane] as usize,
            })
            .collect(),
    };
    let frame = GenericDmaVideoFrame::new(files, layout).map_err(anyhow::Error::msg)?;
    let buffer = DmabufBuffer {
        id,
        fourcc: DRM_FORMAT_NV12,
        modifier,
        width: shown.0,
        height: shown.1,
        planes,
    };
    Ok((frame, Arc::new(buffer)))
}

/// Buffer ids, unique in the process: a new decoder's buffers never take
/// the id of one the window may still know.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// The decoder's buffers, all of one size.
pub(super) struct Pool {
    display: Rc<Display>,
    slots: Vec<Arc<Slot>>,
}

impl Pool {
    pub(super) fn new(display: Rc<Display>) -> Self {
        Self {
            display,
            slots: vec![],
        }
    }

    /// Makes buffers for the stream `info` describes: as many as the
    /// decoder needs, and `held` more for pictures the window holds. Gives
    /// the ids of the buffers it let go.
    pub(super) fn resize(&mut self, info: &StreamInfo, held: usize) -> Result<Vec<u64>> {
        let gone = self.slots.drain(..).map(|slot| slot.buffer.id).collect();
        let shown = info.display_resolution;
        let coded = info.coded_resolution;
        for _ in 0..info.min_num_frames + held {
            let (frame, buffer) = exported(
                &self.display,
                (coded.width, coded.height),
                (shown.width, shown.height),
                NEXT.fetch_add(1, Ordering::Relaxed),
            )?;
            self.slots.push(Arc::new(Slot { frame, buffer }));
        }
        Ok(gone)
    }

    /// The ids of its buffers.
    pub(super) fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.slots.iter().map(|slot| slot.buffer.id)
    }

    /// A free buffer, if any: one only the pool holds.
    pub(super) fn alloc(&self) -> Option<PoolFrame> {
        self.slots
            .iter()
            .find(|slot| Arc::strong_count(slot) == 1)
            .map(|slot| PoolFrame(slot.clone()))
    }
}
