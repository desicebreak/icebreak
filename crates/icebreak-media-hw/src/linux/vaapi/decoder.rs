//! Decode complete access units directly into FFmpeg VA-API surfaces.
use super::{codec::Codec, obus, pool::Pool};
use crate::{
    Decoded, GpuFrame, HwDecoder, VideoCodec,
    color::Color,
    frame::{DRM_FORMAT_P010, DmabufFrame, Orientation},
    linux::nodes::RenderNode,
};
use anyhow::Result;
use libva::Display;
use std::rc::Rc;
pub struct VaapiDecoder {
    codec: VideoCodec,
    engine: String,
    decoder: Codec,
    pool: Pool,
    sized: Vec<u8>,
    importable: Vec<(u32, u64)>,
    /// The last picture's colours.
    color: Option<Color>,
}

/// A picture in a form the window can't import, which this GPU decodes
/// the stream into: the stream has to decode elsewhere. Says why.
#[derive(Debug)]
pub struct Unshowable(pub String);

impl std::fmt::Display for Unshowable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Unshowable {}

/// A stream of a kind this GPU can't decode into a picture the window shows,
/// such as 10-bit H264: it plays nowhere here until the stream changes,
/// though the GPU goes on decoding others. Says why.
#[derive(Debug)]
pub struct Unsupported(pub String);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Unsupported {}

impl VaapiDecoder {
    /// Decodes `codec` on `node` into pictures in one of the window's
    /// `importable` `(fourcc, modifier)` pairs, or any when it's empty.
    pub fn new(node: &RenderNode, codec: VideoCodec, importable: &[(u32, u64)]) -> Result<Self> {
        Self::on(super::open(node)?, node, codec, importable)
    }

    /// As [`Self::new`], on `display`, which [`super::open`] gave for
    /// `node`: decoders of several streams share it.
    pub fn on(
        display: Rc<Display>,
        node: &RenderNode,
        codec: VideoCodec,
        importable: &[(u32, u64)],
    ) -> Result<Self> {
        let name = match codec {
            VideoCodec::H264 => c"h264",
            VideoCodec::H265 => c"hevc",
            VideoCodec::Av1 => c"av1",
            VideoCodec::Vp9 => c"vp9",
            VideoCodec::Vp8 => c"vp8",
        };
        Ok(Self {
            codec,
            engine: format!("FFmpeg VA-API ({})", node.label()),
            decoder: Codec::open(display, name, (0, 0), 0, 0)?,
            pool: Pool::default(),
            sized: Vec::new(),
            importable: importable.to_vec(),
            color: None,
        })
    }

    pub fn take_forgotten(&mut self) -> Vec<u64> {
        self.pool.forgotten()
    }
    pub fn buffers(&self) -> Vec<u64> {
        self.pool.ids().collect()
    }
    #[cfg(test)]
    pub(super) fn pool(&self) -> &Pool {
        &self.pool
    }

    fn decode_whole(&mut self, unit: &[u8], orientation: Orientation) -> Result<Option<Decoded>> {
        self.pool.release();
        let Some(picture) = self.decoder.decode(self.codec.unpadded(unit))? else {
            return Ok(None);
        };
        let (width, height) = picture.shown;
        let color = picture.signal.color(self.color);
        self.color = Some(color);
        let (buffer, hold) = self.pool.publish(picture, color)?;
        if let Some(reason) = super::refused(&buffer, &self.importable) {
            // Only 10-bit streams come out as P010: others still play.
            return Err(if buffer.fourcc == DRM_FORMAT_P010 {
                anyhow::Error::new(Unsupported(reason))
            } else {
                anyhow::Error::new(Unshowable(reason))
            });
        }
        Ok(Some(Decoded {
            frame: GpuFrame::Dmabuf(DmabufFrame {
                buffer,
                orientation,
                hold,
            }),
            width,
            height,
        }))
    }
}

impl HwDecoder for VaapiDecoder {
    fn codec(&self) -> VideoCodec {
        self.codec
    }

    fn engine(&self) -> &str {
        &self.engine
    }

    fn decode(&mut self, unit: &[u8], orientation: Orientation) -> Result<Option<Decoded>> {
        if self.codec == VideoCodec::Av1 && !obus::all_sized(unit) {
            let mut sized = std::mem::take(&mut self.sized);
            obus::with_sizes(unit, &mut sized)?;
            let decoded = self.decode_whole(&sized, orientation);
            self.sized = sized;
            return decoded;
        }
        self.decode_whole(unit, orientation)
    }
}
