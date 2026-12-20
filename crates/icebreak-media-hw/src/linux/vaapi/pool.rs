//! The buffers a VA-API decoder writes pictures into: NV12 surfaces the
//! driver allocates and the pool keeps. The decoder decodes into handles
//! on them; each is exported as a DMA-BUF once, with its first picture, so
//! a buffer the stream never needs costs the window no import. A buffer
//! is free again once neither the decoder nor the window holds it.

use std::{
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use anyhow::{Context, Result};
use cros_codecs::{
    Fourcc, Resolution,
    decoder::StreamInfo,
    libva::{Display, Surface, VASurfaceID},
    video_frame::{ReadMapping, VideoFrame, WriteMapping},
};

use crate::frame::{DRM_FORMAT_NV12, DmabufBuffer};

/// One buffer: its surface's id and size, and the files the window gets,
/// once exported.
#[derive(Debug)]
pub(super) struct Slot {
    surface: VASurfaceID,
    coded: (u32, u32),
    shown: (u32, u32),
    id: u64,
    buffer: Mutex<Option<Arc<DmabufBuffer>>>,
}

/// A buffer the decoder decodes into. It's busy while any copy of it lives.
#[derive(Clone, Debug)]
pub struct PoolFrame(pub(super) Arc<Slot>);

impl VideoFrame for PoolFrame {
    type MemDescriptor = ();
    type NativeHandle = Surface<()>;

    fn fourcc(&self) -> Fourcc {
        Fourcc::from(DRM_FORMAT_NV12)
    }

    fn resolution(&self) -> Resolution {
        let (width, height) = self.0.coded;
        Resolution { width, height }
    }

    /// The planes' nominal sizes: the driver lays them out, and nothing
    /// reads them from the CPU.
    fn get_plane_size(&self) -> Vec<usize> {
        let (width, height) = (self.0.coded.0 as usize, self.0.coded.1 as usize);
        vec![width * height, width * height.div_ceil(2)]
    }

    fn get_plane_pitch(&self) -> Vec<usize> {
        vec![self.0.coded.0 as usize; 2]
    }

    /// Decoded pictures stay on the GPU.
    fn map<'a>(&'a self) -> Result<Box<dyn ReadMapping<'a> + 'a>, String> {
        Err("decoded pictures stay on the GPU".into())
    }

    fn map_mut<'a>(&'a mut self) -> Result<Box<dyn WriteMapping<'a> + 'a>, String> {
        Err("decoded pictures stay on the GPU".into())
    }

    fn to_native_handle(&self, display: &Rc<Display>) -> Result<Self::NativeHandle, String> {
        // SAFETY: the pool keeps the surface until no frame of its slot is
        // left (`Pool::retired`), and this handle lives in a decoder's
        // picture, which holds a frame of the slot.
        Ok(unsafe { Surface::borrowed(display.clone(), self.0.surface, self.0.coded, ()) })
    }
}

/// Buffer ids, unique in the process: a new decoder's buffers never take
/// the id of one the window may still know.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// The decoder's buffers, all of one size.
pub(super) struct Pool {
    display: Rc<Display>,
    slots: Vec<(Surface<()>, Arc<Slot>)>,
    /// Buffers of a stream's earlier size, kept until no picture in them
    /// is left: the decoder's handles on them don't keep their surfaces.
    retired: Vec<(Surface<()>, Arc<Slot>)>,
}

impl Pool {
    pub(super) fn new(display: Rc<Display>) -> Self {
        Self {
            display,
            slots: vec![],
            retired: vec![],
        }
    }

    /// Makes buffers for the stream `info` describes: as many as the
    /// decoder needs, and `held` more for pictures the window holds. Gives
    /// the ids of the buffers it let go.
    pub(super) fn resize(&mut self, info: &StreamInfo, held: usize) -> Result<Vec<u64>> {
        let gone = self.ids().collect();
        self.retired.append(&mut self.slots);
        self.prune();
        let shown = info.display_resolution;
        // The stream's coded size exactly: NVIDIA's driver copies each
        // picture's chroma from as far down as the surface is tall.
        let coded = (info.coded_resolution.width, info.coded_resolution.height);
        for _ in 0..info.min_num_frames + held {
            let surface = super::nv12_surface(&self.display, coded.0, coded.1)?;
            let slot = Slot {
                surface: surface.id(),
                coded,
                shown: (shown.width, shown.height),
                id: NEXT.fetch_add(1, Ordering::Relaxed),
                buffer: Mutex::new(None),
            };
            self.slots.push((surface, Arc::new(slot)));
        }
        Ok(gone)
    }

    /// The surface of buffer `id`, and its display, for tests to read.
    #[cfg(test)]
    pub(super) fn surface(&self, id: u64) -> Option<(&Rc<Display>, &Surface<()>)> {
        self.slots
            .iter()
            .chain(&self.retired)
            .find(|(_, slot)| slot.id == id)
            .map(|(surface, _)| (&self.display, surface))
    }

    /// Lets go of the retired buffers no picture is left in.
    fn prune(&mut self) {
        self.retired.retain(|(_, slot)| Arc::strong_count(slot) > 1);
    }

    /// The ids of its buffers.
    pub(super) fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.slots.iter().map(|(_, slot)| slot.id)
    }

    /// A free buffer, if any: one only the pool holds.
    pub(super) fn alloc(&self) -> Option<PoolFrame> {
        self.slots
            .iter()
            .find(|(_, slot)| Arc::strong_count(slot) == 1)
            .map(|(_, slot)| PoolFrame(slot.clone()))
    }

    /// The DMA-BUF of `frame`'s buffer, which has a picture: exported the
    /// first time.
    pub(super) fn exported(&mut self, frame: &PoolFrame) -> Result<Arc<DmabufBuffer>> {
        self.prune();
        let slot = &frame.0;
        let mut buffer = slot.buffer.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(buffer) = buffer.as_ref() {
            return Ok(buffer.clone());
        }
        let (surface, _) = self
            .slots
            .iter()
            .chain(&self.retired)
            .find(|(_, kept)| Arc::ptr_eq(kept, slot))
            .context("a picture in a buffer the pool doesn't have")?;
        let exported = Arc::new(super::export::export(surface, slot.shown, slot.id)?);
        *buffer = Some(exported.clone());
        Ok(exported)
    }
}

/// Exports a new surface of `width` by `height` at once, as the probe
/// does to learn the driver's format.
pub(super) fn exported_now(
    display: &Rc<Display>,
    (width, height): (u32, u32),
) -> Result<DmabufBuffer> {
    let surface = super::nv12_surface(display, width, height)?;
    super::export::export(&surface, (width, height), 0)
}
