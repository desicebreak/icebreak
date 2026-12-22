//! FFmpeg allocates the encode surfaces. VA video processing writes
//! NV12 directly into them, with no transfer of raw pixels through the CPU.
use super::{codec::Codec, convert::Converter};
use crate::{GpuFrame, HwEncoder, VideoCodec, frame::Shared, linux::nodes::RenderNode};
use anyhow::{Result, bail};
use libva::Display;
use std::rc::Rc;
pub struct VaapiEncoder {
    codec: VideoCodec,
    engine: String,
    size: (u32, u32),
    pub(super) convert: Converter,
    pub(super) encoder: Codec,
}

impl VaapiEncoder {
    /// An encoder of `codec` on `node`, of `width` by `height` pictures at
    /// `fps` and `kbps`.
    pub fn new(
        node: &RenderNode,
        codec: VideoCodec,
        size: (u32, u32),
        fps: u32,
        kbps: u32,
    ) -> Result<Self> {
        Self::on(&super::open(node)?, node, codec, size, fps, kbps)
    }

    /// As [`Self::new`], on a display already open on `node`: simulcast's
    /// layers share one, and so the picture uploaded to it
    /// ([`super::VaapiLayers`]).
    pub(super) fn on(
        display: &Rc<Display>,
        node: &RenderNode,
        codec: VideoCodec,
        (width, height): (u32, u32),
        fps: u32,
        kbps: u32,
    ) -> Result<Self> {
        if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 {
            bail!("{codec:?} pictures need an even size, not {width}x{height}");
        }
        if codec != VideoCodec::H264 || fps == 0 || kbps == 0 {
            bail!("unsupported VA-API configuration for {codec:?}")
        }
        let size = (width, height);
        Ok(Self {
            codec,
            engine: format!("FFmpeg VA-API ({})", node.label()),
            size,
            convert: Converter::new(display)?,
            encoder: Codec::open(display.clone(), c"h264_vaapi", size, fps, kbps)?,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }
}
impl HwEncoder for VaapiEncoder {
    fn codec(&self) -> VideoCodec {
        self.codec
    }

    fn engine(&self) -> &str {
        &self.engine
    }

    fn encode(&mut self, frame: &GpuFrame, keyframe: bool, out: &mut Vec<u8>) -> Result<bool> {
        let GpuFrame::Dmabuf(frame) = frame;
        self.encoder.encode(self.size, keyframe, out, |target| {
            self.convert.convert(&frame.buffer, target, self.size)
        })
    }
    fn set_bitrate(&mut self, kbps: u32) {
        self.encoder.rate(kbps);
    }
}
impl VaapiEncoder {
    /// A `size` copy of a captured buffer as RGBA, scaled on the GPU: the
    /// one picture of a stream read back to the CPU, for Discord's preview.
    pub fn snapshot(
        &mut self,
        buffer: &std::sync::Arc<crate::frame::DmabufBuffer>,
        size: (u32, u32),
    ) -> Result<Vec<u8>> {
        self.convert.snapshot(buffer, size)
    }

    /// Hands `take` the picture [`Self::encode_shared`] took last, scaled
    /// to `size` on the GPU, as RGBA rows: a camera's self-view.
    pub fn preview_uploaded(
        &mut self,
        size: (u32, u32),
        take: &mut dyn FnMut(&[u8]),
    ) -> Result<()> {
        self.convert.preview_uploaded(size, take)
    }

    /// Encodes a picture in shared memory, from a compositor that gives no
    /// DMA-BUFs: copied to the GPU once, then as [`HwEncoder::encode`].
    pub fn encode_shared(
        &mut self,
        picture: &Shared<'_>,
        keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        self.encoder.encode(self.size, keyframe, out, |target| {
            self.convert.upload(picture, target, self.size)
        })
    }
}
