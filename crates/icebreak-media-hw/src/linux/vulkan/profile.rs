//! The video profile a session encodes with and what the device says
//! about it: its capabilities and the picture format it takes.

use std::{ffi::c_void, ptr};

use anyhow::{Context as _, Result, anyhow, bail};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{self, KhrVideoQueueExtensionInstanceCommands as _},
};

use super::{
    codec::{CodecCapabilities, CodecProfile},
    context::Context,
    settings::Settings,
};
use crate::VideoCodec;

/// A video profile, its codec's part and how it'll be used, chained
/// together where the pointers between them stay put.
pub(super) struct Profile {
    pub info: vk::VideoProfileInfoKHR,
    pub list: vk::VideoProfileListInfoKHR,
    usage: vk::VideoEncodeUsageInfoKHR,
    codec: CodecProfile,
}

impl Profile {
    pub fn new(codec: VideoCodec, settings: &Settings) -> Result<Box<Self>> {
        let codec = CodecProfile::new(codec)?;
        let content = if settings.desktop {
            vk::VideoEncodeContentFlagsKHR::DESKTOP
        } else {
            vk::VideoEncodeContentFlagsKHR::DEFAULT
        };
        let tuning = if settings.ultra_low_latency {
            vk::VideoEncodeTuningModeKHR::ULTRA_LOW_LATENCY
        } else {
            vk::VideoEncodeTuningModeKHR::LOW_LATENCY
        };
        let mut profile = Box::new(Self {
            info: vk::VideoProfileInfoKHR::builder()
                .video_codec_operation(codec.operation())
                .chroma_subsampling(vk::VideoChromaSubsamplingFlagsKHR::_420)
                .luma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::_8)
                .chroma_bit_depth(vk::VideoComponentBitDepthFlagsKHR::_8)
                .build(),
            list: vk::VideoProfileListInfoKHR::default(),
            usage: vk::VideoEncodeUsageInfoKHR::builder()
                .video_usage_hints(vk::VideoEncodeUsageFlagsKHR::STREAMING)
                .video_content_hints(content)
                .tuning_mode(tuning)
                .build(),
            codec,
        });
        profile.usage.next = profile.codec.head();
        profile.info.next = (&raw const profile.usage).cast::<c_void>();
        profile.list.profile_count = 1;
        profile.list.profiles = &raw const profile.info;
        Ok(profile)
    }
}

/// What the device says it can do with a profile.
pub(super) struct Capabilities {
    pub video: vk::VideoCapabilitiesKHR,
    pub encode: vk::VideoEncodeCapabilitiesKHR,
    pub codec: CodecCapabilities,
}

/// `profile`'s capabilities on the context's device.
pub(super) unsafe fn capabilities(context: &Context, profile: &Profile) -> Result<Capabilities> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let mut codec = CodecCapabilities::asking(&profile.codec);
        let mut encode = vk::VideoEncodeCapabilitiesKHR {
            next: codec.head(),
            ..Default::default()
        };
        let mut video = vk::VideoCapabilitiesKHR {
            next: (&raw mut encode).cast(),
            ..Default::default()
        };
        context
            .vulkan
            .instance
            .get_physical_device_video_capabilities_khr(context.physical, &profile.info, &mut video)
            .context("Vulkan's driver doesn't encode this profile")?;
        video.next = std::ptr::null_mut();
        encode.next = std::ptr::null_mut();
        Ok(Capabilities {
            video,
            encode,
            codec,
        })
    }
}

/// The format the device takes pictures in for `usage` of `profile`: NV12.
pub(super) unsafe fn picture_format(
    context: &Context,
    profile: &Profile,
    usage: vk::ImageUsageFlags,
) -> Result<vk::VideoFormatPropertiesKHR> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let mut info = vk::PhysicalDeviceVideoFormatInfoKHR::builder()
            .image_usage(usage)
            .build();
        info.next = (&raw const profile.list).cast();
        video_formats(context, &info)
            .context("Vulkan lists no picture format for this profile")?
            .into_iter()
            .find(|found| found.format == vk::Format::G8_B8R8_2PLANE_420_UNORM)
            .ok_or_else(|| anyhow!("Vulkan's encoder doesn't take NV12 pictures"))
    }
}

/// The formats `info` lists. Called raw because vulkanalia's wrapper hands
/// the driver output structs without their `sType`, which the spec requires.
unsafe fn video_formats(
    context: &Context,
    info: &vk::PhysicalDeviceVideoFormatInfoKHR,
) -> Result<Vec<vk::VideoFormatPropertiesKHR>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let get = context
            .vulkan
            .instance
            .commands()
            .get_physical_device_video_format_properties_khr;
        let mut count = 0;
        let result = get(context.physical, info, &mut count, ptr::null_mut());
        if result != vk::Result::SUCCESS {
            bail!("Vulkan didn't count the picture formats: {result}");
        }
        let mut formats = vec![vk::VideoFormatPropertiesKHR::default(); count as usize];
        let result = get(context.physical, info, &mut count, formats.as_mut_ptr());
        if result != vk::Result::SUCCESS {
            bail!("Vulkan didn't list the picture formats: {result}");
        }
        formats.truncate(count as usize);
        Ok(formats)
    }
}
