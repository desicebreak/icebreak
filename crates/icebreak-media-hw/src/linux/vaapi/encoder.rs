//! Encodes a capture's DMA-BUFs on the GPU through VA-API: video processing
//! turns each RGB picture into NV12 of the stream's size in a surface of
//! the encoder's pool, and cros-codecs' stateless encoder compresses it.
//! The pixels never reach the CPU; the bitstream does, for the RTP sender.

use std::{borrow::Borrow, rc::Rc};

use anyhow::{Context, Result, anyhow, bail};
use cros_codecs::{
    BlockingMode, Fourcc, FrameLayout, PlaneLayout, Resolution,
    backend::vaapi::{
        encoder::VaapiBackend,
        surface_pool::{PooledVaSurface, VaSurfacePool},
    },
    codec::h264::parser::{Level, Profile},
    decoder::FramePool,
    encoder::{
        FrameMetadata, PredictionStructure, RateControl, Tunings, VideoEncoder,
        h264::EncoderConfig, stateless::h264,
    },
    libva::{self, Display, UsageHint, VAEntrypoint, VAProfile},
};

use super::convert::Converter;
use crate::{GpuFrame, HwEncoder, VideoCodec, frame::Shared, linux::nodes::RenderNode};

/// A pooled NV12 surface the encoder reads.
type Input = PooledVaSurface<()>;

/// The surfaces in the encoder's pool: one being converted, and those the
/// encoder holds while it works on them.
const INPUTS: usize = 4;

/// The longest run of frames before the encoder makes a keyframe of its
/// own: three seconds at the fastest share, as the CPU's encoders do.
/// Discord asks for one whenever a viewer joins.
const KEYFRAME_EVERY: u16 = 360;

/// Encodes one codec on one GPU's VA-API driver, from DMA-BUFs of any size
/// to pictures of the stream's.
pub struct VaapiEncoder {
    codec: VideoCodec,
    engine: String,
    /// The stream's size, and the size the encoder codes, in whole blocks.
    size: (u32, u32),
    coded: Resolution,
    fps: u32,
    pub(super) convert: Converter,
    pool: VaSurfacePool<()>,
    encoder: Box<dyn VideoEncoder<Input>>,
    frames: u64,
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
        let coded = Resolution {
            width: width.next_multiple_of(16),
            height: height.next_multiple_of(16),
        };
        let tunings = tunings(kbps, fps);
        let encoder: Box<dyn VideoEncoder<Input>> = match codec {
            VideoCodec::H264 => {
                let low_power = low_power(display, VAProfile::VAProfileH264Main)?;
                let config = EncoderConfig {
                    resolution: Resolution { width, height },
                    profile: Profile::Main,
                    level: Level::L5_1,
                    pred_structure: PredictionStructure::LowDelay {
                        limit: KEYFRAME_EVERY,
                    },
                    initial_tunings: tunings,
                };
                let backend = VaapiBackend::<(), Input>::new(
                    display.clone(),
                    VAProfile::VAProfileH264Main,
                    Fourcc::from(b"NV12"),
                    coded,
                    libva::VA_RC_CBR,
                    low_power,
                )
                .map_err(|error| anyhow!("VA-API's {codec:?} encoder didn't open: {error}"))?;
                Box::new(
                    h264::StatelessEncoder::new_h264(backend, config, BlockingMode::Blocking)
                        .map_err(|error| {
                            anyhow!("VA-API's {codec:?} encoder didn't open: {error:?}")
                        })?,
                )
            }
            _ => bail!("VA-API doesn't encode {codec:?} here"),
        };
        let mut pool = VaSurfacePool::new(
            display.clone(),
            libva::VA_RT_FORMAT_YUV420,
            Some(UsageHint::USAGE_HINT_ENCODER | UsageHint::USAGE_HINT_VPP_WRITE),
            coded,
        );
        pool.add_frames(vec![(); INPUTS])
            .context("VA-API made no surfaces to encode from")?;
        Ok(Self {
            codec,
            engine: format!("VA-API ({})", node.label()),
            size: (width, height),
            coded,
            fps,
            convert: Converter::new(display)?,
            pool,
            encoder,
            frames: 0,
        })
    }

    /// The stream's size.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The layout cros-codecs is told the encoder's NV12 surfaces have.
    fn layout(&self) -> FrameLayout {
        let Resolution { width, height } = self.coded;
        FrameLayout {
            format: (Fourcc::from(b"NV12"), 0),
            size: self.coded,
            planes: vec![
                PlaneLayout {
                    buffer_index: 0,
                    offset: 0,
                    stride: width as usize,
                },
                PlaneLayout {
                    buffer_index: 0,
                    offset: (width * height) as usize,
                    stride: width as usize,
                },
            ],
        }
    }
}

/// A constant bitrate of `kbps` at `fps`, within the codec's quantisers.
fn tunings(kbps: u32, fps: u32) -> Tunings {
    Tunings {
        rate_control: RateControl::ConstantBitrate(u64::from(kbps) * 1000),
        framerate: fps,
        ..Tunings::default()
    }
}

/// Whether the driver encodes `profile` only on its low-power engine.
fn low_power(display: &Rc<Display>, profile: VAProfile::Type) -> Result<bool> {
    let entrypoints = display
        .query_config_entrypoints(profile)
        .context("VA-API doesn't encode this profile")?;
    if entrypoints.contains(&VAEntrypoint::VAEntrypointEncSlice) {
        Ok(false)
    } else if entrypoints.contains(&VAEntrypoint::VAEntrypointEncSliceLP) {
        Ok(true)
    } else {
        bail!("VA-API doesn't encode this profile")
    }
}

/// Appends Annex B `stream` to `out` with each start code four bytes long:
/// cros-codecs writes a zero byte more before the first slice, which its
/// own parser, and so a viewer's decoder, doesn't take. The padding after
/// the last NAL unit goes too ([`VideoCodec::unpadded`]).
fn tidy(codec: VideoCodec, stream: &[u8], out: &mut Vec<u8>) {
    let stream = codec.unpadded(stream);
    for (index, &byte) in stream.iter().enumerate() {
        let extra = byte == 0 && stream[index + 1..].starts_with(&[0, 0, 0, 1]);
        if !extra {
            out.push(byte);
        }
    }
}

#[cfg(test)]
#[test]
fn tidies_start_codes_and_padding() {
    let mut out = Vec::new();
    tidy(
        VideoCodec::H264,
        &[
            0, 0, 0, 1, 0x67, 0x4d, 0, 0, 0, 0, 1, 0x65, 0xb8, 0x80, 0, 0, 0, 0,
        ],
        &mut out,
    );
    assert_eq!(out, [0, 0, 0, 1, 0x67, 0x4d, 0, 0, 0, 1, 0x65, 0xb8, 0x80]);
}

/// Whether an Annex B bitstream of `codec` holds a keyframe its decoder
/// can start from: an IDR picture in H264, an IRAP one in H265.
fn is_keyframe(codec: VideoCodec, stream: &[u8]) -> bool {
    stream
        .windows(4)
        .filter(|start| start[..3] == [0, 0, 1])
        .any(|start| match codec {
            VideoCodec::H264 => start[3] & 0x1f == 5,
            VideoCodec::H265 => (16..=21).contains(&((start[3] >> 1) & 0x3f)),
            _ => false,
        })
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
        let input = self.input()?;
        self.convert
            .convert(&frame.buffer, Borrow::borrow(&input), self.size)?;
        self.encode_input(input, keyframe, out)
    }

    fn set_bitrate(&mut self, kbps: u32) {
        if let Err(error) = self.encoder.tune(tunings(kbps, self.fps)) {
            tracing::warn!(%error, kbps, "VA-API's encoder kept its bitrate");
        }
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
        let input = self.input()?;
        self.convert
            .upload(picture, Borrow::borrow(&input), self.size)?;
        self.encode_input(input, keyframe, out)
    }

    pub(super) fn input(&mut self) -> Result<PooledVaSurface<()>> {
        self.pool
            .get_surface()
            .context("the encoder holds every surface it has")
    }

    pub(super) fn encode_input(
        &mut self,
        input: PooledVaSurface<()>,
        keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        let meta = FrameMetadata {
            timestamp: self.frames,
            layout: self.layout(),
            force_keyframe: keyframe,
        };
        self.frames += 1;
        self.encoder
            .encode(meta, input)
            .map_err(|error| anyhow!("VA-API didn't take the picture: {error:?}"))?;
        out.clear();
        while let Some(coded) = self
            .encoder
            .poll()
            .map_err(|error| anyhow!("VA-API didn't encode: {error:?}"))?
        {
            tidy(self.codec, &coded.bitstream, out);
        }
        Ok(is_keyframe(self.codec, out))
    }
}
