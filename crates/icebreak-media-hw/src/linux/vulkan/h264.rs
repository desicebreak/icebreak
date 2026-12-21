//! H264 for Vulkan Video: Main profile, as VA-API's encoder sends it; one
//! slice a picture; an IDR picture, then P pictures that each predict from
//! the one before. The picture order count follows the frame number (type
//! 2), as a stream with no B pictures allows.

use anyhow::{Context as _, Result};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{
        self, KhrVideoEncodeQueueExtensionDeviceCommands as _,
        KhrVideoQueueExtensionDeviceCommands as _,
    },
};

use super::context::Context;

/// `log2_max_frame_num_minus4`: frame numbers count to 256 and wrap.
const FRAME_NUM_BITS_MINUS4: u8 = 4;

/// Where a picture is in its group: whether it's the IDR one that starts
/// it, which IDR it is, and how many pictures came since.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub idr: bool,
    pub idr_id: u16,
    pub index: u32,
}

impl Frame {
    fn frame_num(&self) -> u32 {
        self.index % (1 << (FRAME_NUM_BITS_MINUS4 + 4))
    }

    fn order(&self) -> i32 {
        2 * self.index as i32
    }

    fn picture_type(&self) -> vk::video::StdVideoH264PictureType {
        if self.idr {
            vk::video::STD_VIDEO_H264_PICTURE_TYPE_IDR
        } else {
            vk::video::STD_VIDEO_H264_PICTURE_TYPE_P
        }
    }

    /// The picture as a reference, for the slot it's reconstructed into.
    fn reference(&self) -> vk::video::StdVideoEncodeH264ReferenceInfo {
        // SAFETY: a plain C struct; all zero is "no flags, nothing set".
        let mut info: vk::video::StdVideoEncodeH264ReferenceInfo = unsafe { std::mem::zeroed() };
        info.primary_pic_type = self.picture_type();
        info.FrameNum = self.frame_num();
        info.PicOrderCnt = self.order();
        info
    }
}

pub(super) fn profile() -> vk::VideoEncodeH264ProfileInfoKHR {
    vk::VideoEncodeH264ProfileInfoKHR::builder()
        .std_profile_idc(vk::video::STD_VIDEO_H264_PROFILE_IDC_MAIN)
        .build()
}

/// The sequence and picture parameter sets of a stream `visible` in size,
/// coded at `coded`, as a session's parameters.
pub(super) unsafe fn parameters(
    context: &Context,
    session: vk::VideoSessionKHR,
    visible: (u32, u32),
    coded: (u32, u32),
) -> Result<vk::VideoSessionParametersKHR> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        use vk::video::*;
        let mut sps: StdVideoH264SequenceParameterSet = std::mem::zeroed();
        sps.flags.set_frame_mbs_only_flag(1);
        sps.flags.set_direct_8x8_inference_flag(1);
        sps.profile_idc = STD_VIDEO_H264_PROFILE_IDC_MAIN;
        sps.level_idc = STD_VIDEO_H264_LEVEL_IDC_5_1;
        sps.chroma_format_idc = STD_VIDEO_H264_CHROMA_FORMAT_IDC_420;
        sps.log2_max_frame_num_minus4 = FRAME_NUM_BITS_MINUS4;
        sps.pic_order_cnt_type = STD_VIDEO_H264_POC_TYPE_2;
        sps.max_num_ref_frames = 1;
        sps.pic_width_in_mbs_minus1 = coded.0 / 16 - 1;
        sps.pic_height_in_map_units_minus1 = coded.1 / 16 - 1;
        if coded != visible {
            // In 4:2:0, cropping counts pairs of pixels.
            sps.flags.set_frame_cropping_flag(1);
            sps.frame_crop_right_offset = (coded.0 - visible.0) / 2;
            sps.frame_crop_bottom_offset = (coded.1 - visible.1) / 2;
        }
        let mut pps: StdVideoH264PictureParameterSet = std::mem::zeroed();
        pps.flags.set_entropy_coding_mode_flag(1);
        pps.flags.set_deblocking_filter_control_present_flag(1);
        pps.weighted_bipred_idc = STD_VIDEO_H264_WEIGHTED_BIPRED_IDC_DEFAULT;
        let spss = [sps];
        let ppss = [pps];
        let add = vk::VideoEncodeH264SessionParametersAddInfoKHR::builder()
            .std_sp_ss(&spss)
            .std_pp_ss(&ppss);
        let mut h264 = vk::VideoEncodeH264SessionParametersCreateInfoKHR::builder()
            .max_std_sps_count(1)
            .max_std_pps_count(1)
            .parameters_add_info(&add);
        let info = vk::VideoSessionParametersCreateInfoKHR::builder()
            .video_session(session)
            .push_next(&mut h264);
        context
            .device
            .create_video_session_parameters_khr(&info, None)
            .context("Vulkan didn't take the H264 parameter sets")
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
        let mut h264 = vk::VideoEncodeH264SessionParametersGetInfoKHR::builder()
            .write_std_sps(true)
            .write_std_pps(true);
        let info = vk::VideoEncodeSessionParametersGetInfoKHR::builder()
            .video_session_parameters(parameters)
            .push_next(&mut h264);
        context
            .device
            .get_encoded_video_session_parameters_khr(&info, None)
            .context("Vulkan didn't write the H264 parameter sets")
    }
}

/// H264's part of the rate control, one group of `gop` pictures at a time.
pub(super) fn rate_control(gop: u32) -> vk::VideoEncodeH264RateControlInfoKHR {
    vk::VideoEncodeH264RateControlInfoKHR::builder()
        .flags(
            vk::VideoEncodeH264RateControlFlagsKHR::REFERENCE_PATTERN_FLAT
                | vk::VideoEncodeH264RateControlFlagsKHR::REGULAR_GOP,
        )
        .gop_frame_count(gop)
        .idr_period(gop)
        .consecutive_b_frame_count(0)
        .temporal_layer_count(1)
        .build()
}

/// The pictures an encode command reads and writes: the input, the slot
/// the picture is reconstructed into, and the one it predicts from.
pub(super) struct Targets {
    pub input: vk::VideoPictureResourceInfoKHR,
    pub setup: (i32, vk::VideoPictureResourceInfoKHR),
    pub reference: Option<(i32, vk::VideoPictureResourceInfoKHR)>,
    pub bitstream: vk::Buffer,
    pub size: u64,
}

/// Records the encode of `frame` into `command`, inside a video coding
/// scope that has `targets`' pictures bound.
pub(super) unsafe fn encode(
    context: &Context,
    command: vk::CommandBuffer,
    frame: Frame,
    targets: &Targets,
) {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        use vk::video::*;
        let previous = Frame {
            idr: frame.index == 1,
            index: frame.index.saturating_sub(1),
            ..frame
        };
        let mut lists: StdVideoEncodeH264ReferenceListsInfo = std::mem::zeroed();
        lists.RefPicList0 = [STD_VIDEO_H264_NO_REFERENCE_PICTURE as u8; 32];
        lists.RefPicList1 = [STD_VIDEO_H264_NO_REFERENCE_PICTURE as u8; 32];
        if let Some((slot, _)) = targets.reference {
            lists.RefPicList0[0] = slot as u8;
        }
        let mut header: StdVideoEncodeH264SliceHeader = std::mem::zeroed();
        header.slice_type = if frame.idr {
            STD_VIDEO_H264_SLICE_TYPE_I
        } else {
            STD_VIDEO_H264_SLICE_TYPE_P
        };
        header.cabac_init_idc = STD_VIDEO_H264_CABAC_INIT_IDC_0;
        header.disable_deblocking_filter_idc =
            STD_VIDEO_H264_DISABLE_DEBLOCKING_FILTER_IDC_DISABLED;
        header.flags.set_direct_spatial_mv_pred_flag(1);
        let mut picture: StdVideoEncodeH264PictureInfo = std::mem::zeroed();
        picture.flags.set_IdrPicFlag(u32::from(frame.idr));
        picture.flags.set_is_reference(1);
        picture.idr_pic_id = frame.idr_id;
        picture.primary_pic_type = frame.picture_type();
        picture.frame_num = frame.frame_num();
        picture.PicOrderCnt = frame.order();
        if !frame.idr {
            picture.pRefLists = &raw const lists;
        }
        let slices = [vk::VideoEncodeH264NaluSliceInfoKHR::builder()
            .std_slice_header(&header)
            .build()];
        let mut h264 = vk::VideoEncodeH264PictureInfoKHR::builder()
            .nalu_slice_entries(&slices)
            .std_picture_info(&picture)
            .build();

        let setup_reference = frame.reference();
        let mut setup_dpb = vk::VideoEncodeH264DpbSlotInfoKHR::builder()
            .std_reference_info(&setup_reference)
            .build();
        let mut setup = vk::VideoReferenceSlotInfoKHR::builder()
            .slot_index(targets.setup.0)
            .picture_resource(&targets.setup.1)
            .build();
        setup.next = (&raw mut setup_dpb).cast();
        let previous_reference = previous.reference();
        let mut previous_dpb = vk::VideoEncodeH264DpbSlotInfoKHR::builder()
            .std_reference_info(&previous_reference)
            .build();
        let references: Vec<vk::VideoReferenceSlotInfoKHR> = targets
            .reference
            .iter()
            .map(|(slot, resource)| {
                let mut reference = vk::VideoReferenceSlotInfoKHR::builder()
                    .slot_index(*slot)
                    .picture_resource(resource)
                    .build();
                reference.next = (&raw mut previous_dpb).cast();
                reference
            })
            .collect();
        let mut info = vk::VideoEncodeInfoKHR::builder()
            .dst_buffer(targets.bitstream)
            .dst_buffer_offset(0)
            .dst_buffer_range(targets.size)
            .src_picture_resource(targets.input)
            .setup_reference_slot(&setup)
            .reference_slots(&references)
            .build();
        info.next = (&raw mut h264).cast();
        context.device.cmd_encode_video_khr(command, &info);
    }
}
