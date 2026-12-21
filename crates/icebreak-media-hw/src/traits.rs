//! What every hardware codec backend does, whatever the OS API under it.

use anyhow::Result;

use crate::{GpuFrame, VideoCodec, frame::Orientation};

/// Decodes one codec on one GPU into [`GpuFrame`]s. Fed whole access units
/// (a frame's NAL units for H264 and H265, a temporal unit for AV1), it
/// hands back the newest picture each made, if any; a decoder holding
/// pictures back for reordering hands them back later. A backend may be
/// tied to the thread that made it, as libva's display is.
pub trait HwDecoder {
    fn codec(&self) -> VideoCodec;

    /// The API and GPU that decode, as the Stream tab names them, such as
    /// `VA-API (renderD128, iHD)`.
    fn engine(&self) -> &str;

    /// Decodes one access unit; the newest picture it finished, if any.
    /// An error leaves the decoder waiting for the next keyframe.
    fn decode(&mut self, unit: &[u8], orientation: Orientation) -> Result<Option<Decoded>>;
}

/// A decoded picture.
#[derive(Debug)]
pub struct Decoded {
    pub frame: GpuFrame,
    /// The size to show, in pixels.
    pub width: u32,
    pub height: u32,
}

/// Encodes [`GpuFrame`]s from a capture into one codec's bitstream on the
/// GPU that holds them, at a bitrate that may change from frame to frame
/// without a keyframe.
pub trait HwEncoder {
    fn codec(&self) -> VideoCodec;

    /// The API and GPU that encode, as the Stream tab names them.
    fn engine(&self) -> &str;

    /// Encodes `frame` into `out`, replacing what it held; a keyframe when
    /// `keyframe` asks, or when the encoder needs one. Returns whether it
    /// made a keyframe.
    fn encode(&mut self, frame: &GpuFrame, keyframe: bool, out: &mut Vec<u8>) -> Result<bool>;

    /// The bitrate frames from now on are made at, in kilobits a second.
    fn set_bitrate(&mut self, kbps: u32);
}
