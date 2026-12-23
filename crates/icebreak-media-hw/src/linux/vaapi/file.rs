//! A video file's pictures on a GPU: the container's parameters set FFmpeg's
//! decoder up (avcC, hvcC, av1C, its colours and HDR metadata), packets carry
//! their times, and every picture comes out, in display order, in the
//! file's own colours. Also the display opened ahead of them, since a
//! driver takes its time to start.

use std::{ffi::c_void, rc::Rc};

use anyhow::Result;
use libva::Display;

use super::{
    codec::{Codec, Received},
    decoder::{engine, name, publish},
    pool::Pool,
};
use crate::{
    Capabilities, VideoCodec,
    color::Color,
    frame::{DmabufFrame, Orientation},
    linux::nodes::RenderNode,
};

/// A GPU's display, opened ahead of its use, and what it decodes. Opening
/// NVIDIA's driver takes half a second, so a video's player does it on a
/// thread of its own, while its first pictures decode on the CPU.
pub struct Warmed {
    display: Rc<Display>,
    node: RenderNode,
    importable: Vec<(u32, u64)>,
    capabilities: Capabilities,
}

// SAFETY: libva's displays may be used from any thread, one at a time. Every
// reference to this one is inside this value, or in decoders made from it
// after it has moved: `open` drops what `probe_on` made, which borrows it.
unsafe impl Send for Warmed {}

impl Warmed {
    /// Opens `node`'s driver and asks it what it decodes into pictures of
    /// one of the window's `importable` `(fourcc, modifier)` pairs, or any
    /// when it's empty.
    pub fn open(node: RenderNode, importable: Vec<(u32, u64)>) -> Result<Self> {
        let display = super::open(&node)?;
        let capabilities = super::probe_on(&display, &node, &importable)?;
        Ok(Self {
            display,
            node,
            importable,
            capabilities,
        })
    }

    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// A decoder of a video file in `codec`, set up by its `parameters`.
    ///
    /// # Safety
    ///
    /// `parameters` must point to a live `AVCodecParameters`, of the FFmpeg
    /// this crate links.
    pub unsafe fn decoder(
        &self,
        codec: VideoCodec,
        parameters: *const c_void,
    ) -> Result<VaapiFileDecoder> {
        // SAFETY: the caller's.
        let decoder = unsafe { Codec::open_file(self.display.clone(), name(codec), parameters)? };
        Ok(VaapiFileDecoder {
            engine: engine(&self.node),
            decoder,
            pool: Pool::default(),
            importable: self.importable.clone(),
            color: None,
        })
    }
}

/// What [`VaapiFileDecoder::receive`] gives.
pub enum FileOutput {
    /// A picture, in display order, and its time in the packets' units
    /// (`AV_NOPTS_VALUE` where the file says none).
    Picture { frame: DmabufFrame, pts: i64 },
    /// It wants a packet first.
    NeedsPacket,
    /// Every picture is out, after [`VaapiFileDecoder::drain`].
    Drained,
}

/// Decodes a video file's packets on a GPU. A picture stays in the GPU's
/// memory until its frame is dropped.
pub struct VaapiFileDecoder {
    engine: String,
    decoder: Codec,
    pool: Pool,
    importable: Vec<(u32, u64)>,
    /// The last picture's colours.
    color: Option<Color>,
}

impl VaapiFileDecoder {
    pub fn engine(&self) -> &str {
        &self.engine
    }

    /// Takes the next packet, which the decoder keeps a reference of. Call
    /// [`Self::receive`] until it wants one before the next.
    ///
    /// # Safety
    ///
    /// `packet` must point to a live `AVPacket`, of the FFmpeg this crate
    /// links.
    pub unsafe fn send(&mut self, packet: *const c_void) -> Result<()> {
        // SAFETY: the caller's.
        unsafe { self.decoder.send(packet) }
    }

    /// Says no packet follows, so the pictures held back for reordering
    /// come out.
    pub fn drain(&mut self) -> Result<()> {
        // SAFETY: no packet is how FFmpeg is told to drain.
        unsafe { self.decoder.send(std::ptr::null()) }
    }

    /// The next picture, turned as `orientation` says.
    pub fn receive(&mut self, orientation: Orientation) -> Result<FileOutput> {
        self.pool.release();
        let (picture, pts) = match self.decoder.receive()? {
            Received::Picture(picture, pts) => (picture, pts),
            Received::NeedsPacket => return Ok(FileOutput::NeedsPacket),
            Received::Drained => return Ok(FileOutput::Drained),
        };
        let color = picture.signal.file_color(picture.shown.1, self.color);
        self.color = Some(color);
        let frame = publish(
            &mut self.pool,
            picture,
            color,
            &self.importable,
            orientation,
        )?;
        Ok(FileOutput::Picture { frame, pts })
    }

    /// Forgets the packets and pictures held, for a move.
    pub fn flush(&mut self) {
        self.decoder.flush();
    }

    /// The buffers it has retired, for the window to forget.
    pub fn take_forgotten(&mut self) -> Vec<u64> {
        self.pool.forgotten()
    }

    /// The buffers it still uses.
    pub fn buffers(&self) -> Vec<u64> {
        self.pool.ids().collect()
    }

    /// The picture in `frame`, which this decoder made, read back and hashed
    /// as `read_back` says.
    #[cfg(any(test, feature = "fixtures"))]
    pub fn hash_of(&self, frame: &DmabufFrame) -> u64 {
        let buffer = &frame.buffer;
        let (display, surface) = self.pool.surface(buffer.id).unwrap();
        super::read_back::hash(
            display,
            surface,
            buffer.fourcc,
            buffer.width as usize,
            buffer.height as usize,
        )
    }
}
