//! H265 for Vulkan Video: Main profile; one slice segment a picture; an IDR
//! picture, then P pictures that each predict from the one before, named in
//! a short-term reference set the slice header carries. The coding and
//! transform block sizes are the largest the driver offers, as FFmpeg's
//! Vulkan encoder picks them.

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

/// `log2_max_pic_order_cnt_lsb_minus4`: picture order counts are sent to
/// 256 and wrap.
const ORDER_BITS_MINUS4: u8 = 4;

pub(super) fn profile() -> vk::VideoEncodeH265ProfileInfoKHR {
    vk::VideoEncodeH265ProfileInfoKHR::builder()
        .std_profile_idc(vk::video::STD_VIDEO_H265_PROFILE_IDC_MAIN)
        .build()
}

fn picture_type(frame: &Frame) -> vk::video::StdVideoH265PictureType {
    if frame.key {
        vk::video::STD_VIDEO_H265_PICTURE_TYPE_IDR
    } else {
        vk::video::STD_VIDEO_H265_PICTURE_TYPE_P
    }
}

/// The picture as a reference, for the slot it's reconstructed into.
fn reference(frame: &Frame) -> vk::video::StdVideoEncodeH265ReferenceInfo {
    // SAFETY: a plain C struct; all zero is "no flags, nothing set".
    let mut info: vk::video::StdVideoEncodeH265ReferenceInfo = unsafe { std::mem::zeroed() };
    info.pic_type = picture_type(frame);
    info.PicOrderCntVal = frame.index as i32;
    info
}

/// The video, sequence and picture parameter sets of a stream `visible`
/// in size, coded at `coded`, as a session's parameters.
pub(super) unsafe fn parameters(
    context: &Context,
    session: vk::VideoSessionKHR,
    capabilities: &vk::VideoEncodeH265CapabilitiesKHR,
    visible: (u32, u32),
    coded: (u32, u32),
) -> Result<vk::VideoSessionParametersKHR> {
    use vk::{
        VideoEncodeH265CtbSizeFlagsKHR as Ctb, VideoEncodeH265TransformBlockSizeFlagsKHR as Tb,
    };
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        use vk::video::*;
        let ctb = [(Ctb::_64, 6), (Ctb::_32, 5), (Ctb::_16, 4)]
            .into_iter()
            .find(|(flag, _)| capabilities.ctb_sizes.contains(*flag))
            .map_or(4, |(_, log2)| log2);
        let blocks = [(Tb::_4, 2), (Tb::_8, 3), (Tb::_16, 4), (Tb::_32, 5)];
        let max_tb = blocks
            .iter()
            .rev()
            .find(|(flag, _)| capabilities.transform_block_sizes.contains(*flag))
            .map_or(5, |(_, log2)| *log2);
        let min_tb = blocks
            .iter()
            .find(|(flag, _)| capabilities.transform_block_sizes.contains(*flag))
            .map_or(2, |(_, log2)| *log2);
        // A 16x16 smallest coding block where the largest is 32 or more:
        // 8x8 costs some encoders much more for little.
        let min_cb = if ctb >= 5 { 4 } else { 3 };

        let mut level: StdVideoH265ProfileTierLevel = std::mem::zeroed();
        level.flags.set_general_progressive_source_flag(1);
        level.flags.set_general_frame_only_constraint_flag(1);
        level.general_profile_idc = STD_VIDEO_H265_PROFILE_IDC_MAIN;
        level.general_level_idc = if capabilities.max_level_idc.0 < STD_VIDEO_H265_LEVEL_IDC_5_1.0 {
            capabilities.max_level_idc
        } else {
            STD_VIDEO_H265_LEVEL_IDC_5_1
        };
        // The picture coded now and the one it predicts from.
        let mut buffering: StdVideoH265DecPicBufMgr = std::mem::zeroed();
        buffering.max_dec_pic_buffering_minus1[0] = 1;

        let mut vps: StdVideoH265VideoParameterSet = std::mem::zeroed();
        vps.flags.set_vps_temporal_id_nesting_flag(1);
        vps.flags.set_vps_sub_layer_ordering_info_present_flag(1);
        vps.pDecPicBufMgr = &raw const buffering;
        vps.pProfileTierLevel = &raw const level;

        let mut sps: StdVideoH265SequenceParameterSet = std::mem::zeroed();
        sps.flags.set_sps_temporal_id_nesting_flag(1);
        sps.flags.set_sps_sub_layer_ordering_info_present_flag(1);
        sps.flags.set_sample_adaptive_offset_enabled_flag(u32::from(
            capabilities
                .std_syntax_flags
                .contains(vk::VideoEncodeH265StdFlagsKHR::SAMPLE_ADAPTIVE_OFFSET_ENABLED_FLAG_SET),
        ));
        sps.chroma_format_idc = STD_VIDEO_H265_CHROMA_FORMAT_IDC_420;
        sps.pic_width_in_luma_samples = coded.0;
        sps.pic_height_in_luma_samples = coded.1;
        sps.log2_max_pic_order_cnt_lsb_minus4 = ORDER_BITS_MINUS4;
        sps.log2_min_luma_coding_block_size_minus3 = min_cb - 3;
        sps.log2_diff_max_min_luma_coding_block_size = ctb - min_cb;
        sps.log2_min_luma_transform_block_size_minus2 = min_tb - 2;
        sps.log2_diff_max_min_luma_transform_block_size = max_tb - min_tb;
        sps.max_transform_hierarchy_depth_inter = ctb - min_tb;
        sps.max_transform_hierarchy_depth_intra = ctb - min_tb;
        if coded != visible {
            // In 4:2:0, the conformance window counts pairs of pixels.
            sps.flags.set_conformance_window_flag(1);
            sps.conf_win_right_offset = (coded.0 - visible.0) / 2;
            sps.conf_win_bottom_offset = (coded.1 - visible.1) / 2;
        }
        sps.pProfileTierLevel = &raw const level;
        sps.pDecPicBufMgr = &raw const buffering;

        let mut pps: StdVideoH265PictureParameterSet = std::mem::zeroed();
        // The rate control sets each block's quantiser.
        pps.flags.set_cu_qp_delta_enabled_flag(1);
        pps.flags.set_transform_skip_enabled_flag(u32::from(
            capabilities
                .std_syntax_flags
                .contains(vk::VideoEncodeH265StdFlagsKHR::TRANSFORM_SKIP_ENABLED_FLAG_SET),
        ));

        let (vpss, spss, ppss) = ([vps], [sps], [pps]);
        let add = vk::VideoEncodeH265SessionParametersAddInfoKHR::builder()
            .std_vp_ss(&vpss)
            .std_sp_ss(&spss)
            .std_pp_ss(&ppss);
        let mut h265 = vk::VideoEncodeH265SessionParametersCreateInfoKHR::builder()
            .max_std_vps_count(1)
            .max_std_sps_count(1)
            .max_std_pps_count(1)
            .parameters_add_info(&add);
        let info = vk::VideoSessionParametersCreateInfoKHR::builder()
            .video_session(session)
            .push_next(&mut h265);
        context
            .device
            .create_video_session_parameters_khr(&info, None)
            .context("Vulkan didn't take the H265 parameter sets")
    }
}

/// The parameter sets as the driver encodes them, to send before each IDR
/// picture.
pub(super) unsafe fn headers(
    context: &Context,
    parameters: vk::VideoSessionParametersKHR,
) -> Result<Vec<u8>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let mut h265 = vk::VideoEncodeH265SessionParametersGetInfoKHR::builder()
            .write_std_vps(true)
            .write_std_sps(true)
            .write_std_pps(true);
        let info = vk::VideoEncodeSessionParametersGetInfoKHR::builder()
            .video_session_parameters(parameters)
            .push_next(&mut h265);
        context
            .device
            .get_encoded_video_session_parameters_khr(&info, None)
            .context("Vulkan didn't write the H265 parameter sets")
    }
}

/// H265's part of the rate control, one group of `gop` pictures at a time.
pub(super) fn rate_control(gop: u32) -> vk::VideoEncodeH265RateControlInfoKHR {
    vk::VideoEncodeH265RateControlInfoKHR::builder()
        .flags(
            vk::VideoEncodeH265RateControlFlagsKHR::REFERENCE_PATTERN_FLAT
                | vk::VideoEncodeH265RateControlFlagsKHR::REGULAR_GOP,
        )
        .gop_frame_count(gop)
        .idr_period(gop)
        .consecutive_b_frame_count(0)
        .sub_layer_count(1)
        .build()
}

/// Records the encode of `frame` into `command`, inside a video coding
/// scope that has `targets`' pictures bound.
pub(super) unsafe fn encode(
    context: &Context,
    command: vk::CommandBuffer,
    capabilities: &vk::VideoEncodeH265CapabilitiesKHR,
    frame: Frame,
    targets: &Targets,
) {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        use vk::video::*;
        let sao = u32::from(
            capabilities
                .std_syntax_flags
                .contains(vk::VideoEncodeH265StdFlagsKHR::SAMPLE_ADAPTIVE_OFFSET_ENABLED_FLAG_SET),
        );
        let mut lists: StdVideoEncodeH265ReferenceListsInfo = std::mem::zeroed();
        lists.RefPicList0 = [STD_VIDEO_H265_NO_REFERENCE_PICTURE as u8; 15];
        lists.RefPicList1 = [STD_VIDEO_H265_NO_REFERENCE_PICTURE as u8; 15];
        if let Some((slot, _)) = targets.reference {
            lists.RefPicList0[0] = slot as u8;
        }
        // The picture before, one back in order, which this one uses.
        let mut references: StdVideoH265ShortTermRefPicSet = std::mem::zeroed();
        if !frame.key {
            references.num_negative_pics = 1;
            references.used_by_curr_pic_s0_flag = 1;
        }
        let mut header: StdVideoEncodeH265SliceSegmentHeader = std::mem::zeroed();
        header.flags.set_first_slice_segment_in_pic_flag(1);
        header.flags.set_slice_sao_luma_flag(sao);
        header.flags.set_slice_sao_chroma_flag(sao);
        header.flags.set_collocated_from_l0_flag(1);
        header.slice_type = if frame.key {
            STD_VIDEO_H265_SLICE_TYPE_I
        } else {
            STD_VIDEO_H265_SLICE_TYPE_P
        };
        header.MaxNumMergeCand = 5;
        let mut picture: StdVideoEncodeH265PictureInfo = std::mem::zeroed();
        picture.flags.set_is_reference(1);
        picture.flags.set_IrapPicFlag(u32::from(frame.key));
        picture.flags.set_pic_output_flag(1);
        picture.pic_type = picture_type(&frame);
        picture.PicOrderCntVal = frame.index as i32;
        picture.pShortTermRefPicSet = &raw const references;
        if !frame.key {
            picture.pRefLists = &raw const lists;
        }
        let slices = [vk::VideoEncodeH265NaluSliceSegmentInfoKHR::builder()
            .std_slice_segment_header(&header)
            .build()];
        let mut h265 = vk::VideoEncodeH265PictureInfoKHR::builder()
            .nalu_slice_segment_entries(&slices)
            .std_picture_info(&picture)
            .build();

        let setup_reference = reference(&frame);
        let mut setup_dpb = vk::VideoEncodeH265DpbSlotInfoKHR::builder()
            .std_reference_info(&setup_reference)
            .build();
        let setup = slot((targets.setup.0, &targets.setup.1), &mut setup_dpb);
        let previous_reference = reference(&frame.previous());
        let mut previous_dpb = vk::VideoEncodeH265DpbSlotInfoKHR::builder()
            .std_reference_info(&previous_reference)
            .build();
        let references: Vec<_> = targets
            .reference
            .iter()
            .map(|(index, resource)| slot((*index, resource), &mut previous_dpb))
            .collect();
        let info = info(targets, &setup, &references, &mut h265);
        context.device.cmd_encode_video_khr(command, &info);
    }
}
