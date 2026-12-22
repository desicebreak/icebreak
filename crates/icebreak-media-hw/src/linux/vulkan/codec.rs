//! What differs between the codecs Vulkan Video encodes here: each one's
//! part of the video profile, of what the driver says it can do, of the
//! rate control, and the parameters, headers and picture information an
//! encode carries, which `h264`, `h265` and `av1` fill. The session, the
//! pictures and the commands around them are the same for each.

use std::ffi::c_void;

use anyhow::{Result, bail};
use vulkanalia::{prelude::v1_3::*, vk};

use super::{av1, context::Context, h264, h265};
use crate::VideoCodec;

/// Where a picture is in its group: whether it's the keyframe that starts
/// it, which keyframe that was, and how many pictures came since. Each
/// picture after the keyframe predicts from the one before.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub key: bool,
    pub key_id: u16,
    pub index: u32,
}

impl Frame {
    /// The picture this one predicts from.
    pub fn previous(&self) -> Self {
        Self {
            key: self.index == 1,
            index: self.index.saturating_sub(1),
            ..*self
        }
    }
}

/// The pictures an encode command reads and writes: the input, the slot
/// the picture is reconstructed into, and the one it predicts from, as
/// `(slot, picture)`; the stream's visible size.
pub(super) struct Targets {
    pub input: vk::VideoPictureResourceInfoKHR,
    pub setup: (i32, vk::VideoPictureResourceInfoKHR),
    pub reference: Option<(i32, vk::VideoPictureResourceInfoKHR)>,
    pub bitstream: vk::Buffer,
    pub size: u64,
    pub visible: (u32, u32),
}

/// A codec's part of a video profile.
pub(super) enum CodecProfile {
    H264(vk::VideoEncodeH264ProfileInfoKHR),
    H265(vk::VideoEncodeH265ProfileInfoKHR),
    Av1(vk::VideoEncodeAV1ProfileInfoKHR),
}

impl CodecProfile {
    pub fn new(codec: VideoCodec) -> Result<Self> {
        Ok(match codec {
            VideoCodec::H264 => Self::H264(h264::profile()),
            VideoCodec::H265 => Self::H265(h265::profile()),
            VideoCodec::Av1 => Self::Av1(av1::profile()),
            _ => bail!("Vulkan Video doesn't encode {codec:?}"),
        })
    }

    pub fn operation(&self) -> vk::VideoCodecOperationFlagsKHR {
        match self {
            Self::H264(_) => vk::VideoCodecOperationFlagsKHR::ENCODE_H264,
            Self::H265(_) => vk::VideoCodecOperationFlagsKHR::ENCODE_H265,
            Self::Av1(_) => vk::VideoCodecOperationFlagsKHR::ENCODE_AV1,
        }
    }

    /// The structure, for another's `next`.
    pub fn head(&self) -> *const c_void {
        match self {
            Self::H264(info) => (info as *const vk::VideoEncodeH264ProfileInfoKHR).cast(),
            Self::H265(info) => (info as *const vk::VideoEncodeH265ProfileInfoKHR).cast(),
            Self::Av1(info) => (info as *const vk::VideoEncodeAV1ProfileInfoKHR).cast(),
        }
    }
}

/// What the driver says it can do with a codec.
#[derive(Clone, Copy)]
pub(super) enum CodecCapabilities {
    H264(vk::VideoEncodeH264CapabilitiesKHR),
    H265(vk::VideoEncodeH265CapabilitiesKHR),
    Av1(vk::VideoEncodeAV1CapabilitiesKHR),
}

impl CodecCapabilities {
    /// Empty, for the driver to fill.
    pub fn asking(profile: &CodecProfile) -> Self {
        match profile {
            CodecProfile::H264(_) => Self::H264(Default::default()),
            CodecProfile::H265(_) => Self::H265(Default::default()),
            CodecProfile::Av1(_) => Self::Av1(Default::default()),
        }
    }

    /// The structure, for another's `next`.
    pub fn head(&mut self) -> *mut c_void {
        match self {
            Self::H264(found) => (found as *mut vk::VideoEncodeH264CapabilitiesKHR).cast(),
            Self::H265(found) => (found as *mut vk::VideoEncodeH265CapabilitiesKHR).cast(),
            Self::Av1(found) => (found as *mut vk::VideoEncodeAV1CapabilitiesKHR).cast(),
        }
    }

    /// The size each picture is coded at, of a stream `visible` in size
    /// whose pictures are `coded`: H264 and H265 code the whole and crop
    /// it in their parameter sets; AV1 codes the visible size, which the
    /// driver pads as it needs, as decoders show a frame's whole size.
    pub fn frame(&self, visible: (u32, u32), coded: (u32, u32)) -> (u32, u32) {
        match self {
            Self::Av1(_) => visible,
            _ => coded,
        }
    }

    /// The multiple a coded picture's width and height are of, beside the
    /// driver's own granularity: a macroblock, a coding block, or what the
    /// AV1 encoder asks.
    pub fn alignment(&self) -> (u32, u32) {
        match self {
            Self::H264(_) | Self::H265(_) => (16, 16),
            Self::Av1(found) => (
                found.coded_picture_alignment.width.max(1),
                found.coded_picture_alignment.height.max(1),
            ),
        }
    }
}

/// A codec's part of the rate control, and of its one layer.
pub(super) enum CodecRate {
    H264(
        vk::VideoEncodeH264RateControlInfoKHR,
        vk::VideoEncodeH264RateControlLayerInfoKHR,
    ),
    H265(
        vk::VideoEncodeH265RateControlInfoKHR,
        vk::VideoEncodeH265RateControlLayerInfoKHR,
    ),
    Av1(
        vk::VideoEncodeAV1RateControlInfoKHR,
        vk::VideoEncodeAV1RateControlLayerInfoKHR,
    ),
}

impl CodecRate {
    /// One group of `gop` pictures at a time, each predicting from the one
    /// before.
    pub fn new(capabilities: &CodecCapabilities, gop: u32, min_q_index: u32) -> Self {
        match capabilities {
            CodecCapabilities::H264(_) => Self::H264(h264::rate_control(gop), Default::default()),
            CodecCapabilities::H265(_) => Self::H265(h265::rate_control(gop), Default::default()),
            CodecCapabilities::Av1(found) => Self::Av1(
                av1::rate_control(gop),
                av1::rate_control_layer(found, min_q_index),
            ),
        }
    }

    /// The control's structure and the layer's, for others' `next`.
    pub fn heads(&self) -> (*const c_void, *const c_void) {
        fn head<T>(structure: &T) -> *const c_void {
            (structure as *const T).cast()
        }
        match self {
            Self::H264(info, layer) => (head(info), head(layer)),
            Self::H265(info, layer) => (head(info), head(layer)),
            Self::Av1(info, layer) => (head(info), head(layer)),
        }
    }
}

/// The session's parameters: the sequence and picture parameter sets, or
/// AV1's sequence header, of a stream `visible` in size, coded at `coded`,
/// for `quality_level`.
pub(super) unsafe fn parameters(
    context: &Context,
    session: vk::VideoSessionKHR,
    capabilities: &CodecCapabilities,
    (visible, coded): ((u32, u32), (u32, u32)),
    quality_level: u32,
) -> Result<vk::VideoSessionParametersKHR> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live.
    unsafe {
        let mut quality = vk::VideoEncodeQualityLevelInfoKHR::builder()
            .quality_level(quality_level)
            .build();
        let mut info = vk::VideoSessionParametersCreateInfoKHR::builder().video_session(session);
        info = info.push_next(&mut quality);
        match capabilities {
            CodecCapabilities::H264(_) => h264::parameters(context, info, visible, coded),
            CodecCapabilities::H265(found) => {
                h265::parameters(context, info, found, visible, coded)
            }
            CodecCapabilities::Av1(found) => av1::parameters(context, info, found, visible),
        }
    }
}

/// The parameters as the driver encodes them, to send before each
/// keyframe.
pub(super) unsafe fn headers(
    context: &Context,
    capabilities: &CodecCapabilities,
    parameters: vk::VideoSessionParametersKHR,
) -> Result<Vec<u8>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live.
    unsafe {
        match capabilities {
            CodecCapabilities::H264(_) => h264::headers(context, parameters),
            CodecCapabilities::H265(_) => h265::headers(context, parameters),
            CodecCapabilities::Av1(_) => av1::headers(context, parameters),
        }
    }
}

/// Records the encode of `frame` into `command`, inside a video coding
/// scope that has `targets`' pictures bound.
pub(super) unsafe fn encode(
    context: &Context,
    command: vk::CommandBuffer,
    capabilities: &CodecCapabilities,
    frame: Frame,
    targets: &Targets,
) {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live.
    unsafe {
        match capabilities {
            CodecCapabilities::H264(_) => h264::encode(context, command, frame, targets),
            CodecCapabilities::H265(found) => {
                h265::encode(context, command, found, frame, targets);
            }
            CodecCapabilities::Av1(found) => av1::encode(context, command, found, frame, targets),
        }
    }
}

/// `info` as the setup or reference slot it describes, its codec's part
/// chained on.
pub(super) fn slot<T>(
    (index, resource): (i32, &vk::VideoPictureResourceInfoKHR),
    codec: &mut T,
) -> vk::VideoReferenceSlotInfoKHR {
    let mut slot = vk::VideoReferenceSlotInfoKHR::builder()
        .slot_index(index)
        .picture_resource(resource)
        .build();
    slot.next = (codec as *mut T).cast();
    slot
}

/// The encode command's info, `picture` (the codec's part) chained on.
pub(super) fn info<T>(
    targets: &Targets,
    setup: &vk::VideoReferenceSlotInfoKHR,
    references: &[vk::VideoReferenceSlotInfoKHR],
    picture: &mut T,
) -> vk::VideoEncodeInfoKHR {
    let mut info = vk::VideoEncodeInfoKHR::builder()
        .dst_buffer(targets.bitstream)
        .dst_buffer_offset(0)
        .dst_buffer_range(targets.size)
        .src_picture_resource(targets.input)
        .setup_reference_slot(setup)
        .reference_slots(references)
        .build();
    info.next = (picture as *mut T).cast();
    info
}
