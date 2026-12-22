//! AV1 for Vulkan Video: Main profile, 8-bit 4:2:0; a key frame, then
//! inter frames that each predict from the one before, through the first
//! reference name the driver takes for a single reference. Frame `n` of a
//! group is reconstructed into reference buffer `n % 2`, the DPB slot of the
//! same number. Tiles, loop filters and the rest are the driver's to pick.

use anyhow::{Context as _, Result};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{
        self, KhrVideoEncodeQueueExtensionDeviceCommands as _,
        KhrVideoQueueExtensionDeviceCommands as _,
    },
};

use super::{
    codec::{Frame, Targets, info, slot},
    context::Context,
};

/// `order_hint_bits_minus_1`: order hints count to 256 and wrap.
const ORDER_HINT_BITS_MINUS_1: u8 = 7;

/// The loop filter's deltas for each reference, as AV1 sets them by
/// default.
const LOOP_FILTER_REF_DELTAS: [i8; 8] = [1, 0, 0, 0, -1, 0, -1, -1];

pub(super) fn profile() -> vk::VideoEncodeAV1ProfileInfoKHR {
    vk::VideoEncodeAV1ProfileInfoKHR::builder()
        .std_profile(vk::video::STD_VIDEO_AV1_PROFILE_MAIN)
        .build()
}

fn frame_type(frame: &Frame) -> vk::video::StdVideoAV1FrameType {
    if frame.key {
        vk::video::STD_VIDEO_AV1_FRAME_TYPE_KEY
    } else {
        vk::video::STD_VIDEO_AV1_FRAME_TYPE_INTER
    }
}

/// The picture as a reference, reconstructed into `slot`.
fn reference(
    frame: &Frame,
    slot: i32,
    extension: &vk::video::StdVideoEncodeAV1ExtensionHeader,
) -> vk::video::StdVideoEncodeAV1ReferenceInfo {
    // SAFETY: a plain C struct; all zero is "no flags, nothing set".
    let mut info: vk::video::StdVideoEncodeAV1ReferenceInfo = unsafe { std::mem::zeroed() };
    info.RefFrameId = slot as u32;
    info.frame_type = frame_type(frame);
    info.OrderHint = frame.index as u8;
    info.pExtensionHeader = extension;
    info
}

/// The sequence header of a stream whose frames are `size`, as a session's
/// parameters.
pub(super) unsafe fn parameters(
    context: &Context,
    info: vk::VideoSessionParametersCreateInfoKHRBuilder<'_>,
    capabilities: &vk::VideoEncodeAV1CapabilitiesKHR,
    size: (u32, u32),
) -> Result<vk::VideoSessionParametersKHR> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        use vk::video::*;
        let mut colour: StdVideoAV1ColorConfig = std::mem::zeroed();
        colour.BitDepth = 8;
        colour.subsampling_x = 1;
        colour.subsampling_y = 1;
        colour.color_primaries = STD_VIDEO_AV1_COLOR_PRIMARIES_BT_UNSPECIFIED;
        colour.transfer_characteristics = STD_VIDEO_AV1_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
        colour.matrix_coefficients = STD_VIDEO_AV1_MATRIX_COEFFICIENTS_UNSPECIFIED;
        colour.chroma_sample_position = STD_VIDEO_AV1_CHROMA_SAMPLE_POSITION_UNKNOWN;
        let mut sequence: StdVideoAV1SequenceHeader = std::mem::zeroed();
        sequence.flags.set_enable_order_hint(1);
        sequence.seq_profile = STD_VIDEO_AV1_PROFILE_MAIN;
        // Enough bits to count to the size, less one.
        sequence.frame_width_bits_minus_1 = (31 - size.0.leading_zeros()) as u8;
        sequence.frame_height_bits_minus_1 = (31 - size.1.leading_zeros()) as u8;
        sequence.max_frame_width_minus_1 = (size.0 - 1) as u16;
        sequence.max_frame_height_minus_1 = (size.1 - 1) as u16;
        sequence.order_hint_bits_minus_1 = ORDER_HINT_BITS_MINUS_1;
        sequence.pColorConfig = &raw const colour;
        let mut point: StdVideoEncodeAV1OperatingPointInfo = std::mem::zeroed();
        point.seq_level_idx = capabilities.max_level.0.min(STD_VIDEO_AV1_LEVEL_5_1.0) as u8;
        let points = [point];
        let mut av1 = vk::VideoEncodeAV1SessionParametersCreateInfoKHR::builder()
            .std_sequence_header(&sequence)
            .std_operating_points(&points);
        let info = info.push_next(&mut av1);
        context
            .device
            .create_video_session_parameters_khr(&info, None)
            .context("Vulkan didn't take the AV1 sequence header")
    }
}

/// The sequence header OBU as the driver encodes it, to send before each
/// key frame.
pub(super) unsafe fn headers(
    context: &Context,
    parameters: vk::VideoSessionParametersKHR,
) -> Result<Vec<u8>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let info = vk::VideoEncodeSessionParametersGetInfoKHR::builder()
            .video_session_parameters(parameters);
        context
            .device
            .get_encoded_video_session_parameters_khr(&info, None)
            .context("Vulkan didn't write the AV1 sequence header")
    }
}

/// AV1's part of the rate control, one group of `gop` frames at a time.
pub(super) fn rate_control(gop: u32) -> vk::VideoEncodeAV1RateControlInfoKHR {
    vk::VideoEncodeAV1RateControlInfoKHR::builder()
        .flags(
            vk::VideoEncodeAV1RateControlFlagsKHR::VIDEO_ENCODE_AV1_RATE_CONTROL_REFERENCE_PATTERN_FLAT
                | vk::VideoEncodeAV1RateControlFlagsKHR::VIDEO_ENCODE_AV1_RATE_CONTROL_REGULAR_GOP,
        )
        .gop_frame_count(gop)
        .key_frame_period(gop)
        .consecutive_bipredictive_frame_count(0)
        .temporal_layer_count(1)
        .build()
}

/// AV1's part of the one layer's rate control: no quantizer index under
/// `floor`, held to those the driver counts.
pub(super) fn rate_control_layer(
    capabilities: &vk::VideoEncodeAV1CapabilitiesKHR,
    floor: u32,
) -> vk::VideoEncodeAV1RateControlLayerInfoKHR {
    let lowest = floor.clamp(capabilities.min_q_index, capabilities.max_q_index);
    vk::VideoEncodeAV1RateControlLayerInfoKHR::builder()
        .use_min_q_index(floor > 0)
        .min_q_index(vk::VideoEncodeAV1QIndexKHR {
            intra_q_index: lowest,
            predictive_q_index: lowest,
            bipredictive_q_index: lowest,
        })
        .build()
}

/// Records the encode of `frame` into `command`, inside a video coding
/// scope that has `targets`' pictures bound.
pub(super) unsafe fn encode(
    context: &Context,
    command: vk::CommandBuffer,
    capabilities: &vk::VideoEncodeAV1CapabilitiesKHR,
    frame: Frame,
    targets: &Targets,
) {
    use vk::{VideoEncodeAV1PredictionModeKHR as Mode, VideoEncodeAV1RateControlGroupKHR as Group};
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        use vk::video::*;
        let extension: StdVideoEncodeAV1ExtensionHeader = std::mem::zeroed();
        let quantization: StdVideoAV1Quantization = std::mem::zeroed();
        let segmentation: StdVideoAV1Segmentation = std::mem::zeroed();
        let cdef: StdVideoAV1CDEF = std::mem::zeroed();
        let motion: StdVideoAV1GlobalMotion = std::mem::zeroed();
        let mut filter: StdVideoAV1LoopFilter = std::mem::zeroed();
        filter.loop_filter_ref_deltas = LOOP_FILTER_REF_DELTAS;
        filter.update_mode_delta = 1;
        let mut restoration: StdVideoAV1LoopRestoration = std::mem::zeroed();
        restoration.FrameRestorationType = [STD_VIDEO_AV1_FRAME_RESTORATION_TYPE_NONE; 3];
        restoration.LoopRestorationSize = [1; 3];

        let setup_slot = targets.setup.0;
        let mut picture: StdVideoEncodeAV1PictureInfo = std::mem::zeroed();
        picture.flags.set_error_resilient_mode(u32::from(frame.key));
        picture.flags.set_show_frame(1);
        picture.flags.set_showable_frame(u32::from(!frame.key));
        let (width, height) = targets.visible;
        if (width, height)
            != (
                targets.input.coded_extent.width,
                targets.input.coded_extent.height,
            )
        {
            picture.flags.set_render_and_frame_size_different(1);
        }
        picture.frame_type = frame_type(&frame);
        picture.current_frame_id = setup_slot as u32;
        picture.order_hint = frame.index as u8;
        picture.render_width_minus_1 = (width - 1) as u16;
        picture.render_height_minus_1 = (height - 1) as u16;
        picture.interpolation_filter = STD_VIDEO_AV1_INTERPOLATION_FILTER_EIGHTTAP;
        picture.TxMode = STD_VIDEO_AV1_TX_MODE_SELECT;
        picture.pQuantization = &raw const quantization;
        picture.pSegmentation = &raw const segmentation;
        picture.pLoopFilter = &raw const filter;
        picture.pCDEF = &raw const cdef;
        picture.pLoopRestoration = &raw const restoration;
        picture.pGlobalMotion = &raw const motion;
        picture.pExtensionHeader = &raw const extension;
        let mut names = [-1; vk::MAX_VIDEO_AV1_REFERENCES_PER_FRAME_KHR];
        let (mode, group) = match targets.reference {
            None => {
                picture.refresh_frame_flags = 0xff;
                picture.primary_ref_frame = STD_VIDEO_AV1_PRIMARY_REF_NONE as u8;
                (
                    Mode::VIDEO_ENCODE_AV1_PREDICTION_MODE_INTRA_ONLY,
                    Group::VIDEO_ENCODE_AV1_RATE_CONTROL_GROUP_INTRA,
                )
            }
            Some((previous, _)) => {
                picture.refresh_frame_flags = 1 << setup_slot;
                picture.ref_frame_idx = [previous as i8; 7];
                picture.ref_order_hint[previous as usize] = frame.previous().index as u8;
                // LAST_FRAME, or the first name the driver takes.
                let name = (0..names.len())
                    .find(|name| capabilities.single_reference_name_mask & (1 << name) != 0)
                    .unwrap_or(0);
                names[name] = previous;
                picture.primary_ref_frame = name as u8;
                (
                    Mode::VIDEO_ENCODE_AV1_PREDICTION_MODE_SINGLE_REFERENCE,
                    Group::VIDEO_ENCODE_AV1_RATE_CONTROL_GROUP_PREDICTIVE,
                )
            }
        };
        let mut av1 = vk::VideoEncodeAV1PictureInfoKHR::builder()
            .prediction_mode(mode)
            .rate_control_group(group)
            .std_picture_info(&picture)
            .reference_name_slot_indices(names)
            .build();

        let setup_reference = reference(&frame, setup_slot, &extension);
        let mut setup_dpb = vk::VideoEncodeAV1DpbSlotInfoKHR::builder()
            .std_reference_info(&setup_reference)
            .build();
        let setup = slot((setup_slot, &targets.setup.1), &mut setup_dpb);
        let previous_slot = targets.reference.map_or(0, |(index, _)| index);
        let previous_reference = reference(&frame.previous(), previous_slot, &extension);
        let mut previous_dpb = vk::VideoEncodeAV1DpbSlotInfoKHR::builder()
            .std_reference_info(&previous_reference)
            .build();
        let references: Vec<_> = targets
            .reference
            .iter()
            .map(|(index, resource)| slot((*index, resource), &mut previous_dpb))
            .collect();
        let info = info(targets, &setup, &references, &mut av1);
        context.device.cmd_encode_video_khr(command, &info);
    }
}
