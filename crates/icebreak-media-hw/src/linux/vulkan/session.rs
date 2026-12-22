//! What one stream's encoding holds on the device: the video session for a
//! codec and size, its input picture, the two pictures it references from,
//! the buffer it writes the bitstream to and the query that says how much.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{self, KhrVideoQueueExtensionDeviceCommands as _},
};

use super::{
    codec,
    context::Context,
    memory::{Buffer, Commands, Picture, bind_session, buffer, commands, picture},
    profile::{Capabilities, Profile, capabilities, picture_format},
    settings::Settings,
};
use crate::VideoCodec;

/// The pictures the encoder reconstructs into: the one it codes now and
/// the one before, which it predicts from.
pub(super) const SLOTS: u32 = 2;

/// Every handle a session holds, null until made, destroyed when dropped:
/// by a session, or part way through making one that failed.
pub(super) struct Held {
    context: Arc<Context>,
    pub session: vk::VideoSessionKHR,
    session_memory: Vec<vk::DeviceMemory>,
    pub parameters: vk::VideoSessionParametersKHR,
    /// The NV12 picture the convert pass fills and the encoder reads.
    pub input: Picture,
    /// The pictures the encoder reconstructs into, one layer a slot.
    pub references: Picture,
    /// The convert pass's NV12, copied into `input`.
    pub nv12: Buffer,
    pub bitstream: Buffer,
    pub query: vk::QueryPool,
    pub compute: Commands,
    pub encode: Commands,
    /// Signalled when the convert pass is done, for the encode to wait on.
    pub converted: vk::Semaphore,
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: each handle was made on this device and is destroyed once,
        // after the device is idle; null ones are no-ops, as the spec allows.
        unsafe {
            let device = &self.context.device;
            let _ = device.device_wait_idle();
            device.destroy_semaphore(self.converted, None);
            for commands in [&self.compute, &self.encode] {
                device.destroy_fence(commands.done, None);
                device.destroy_command_pool(commands.pool, None);
            }
            device.destroy_query_pool(self.query, None);
            self.nv12.destroy(device);
            self.bitstream.destroy(device);
            for picture in [&self.input, &self.references] {
                for &view in &picture.views {
                    device.destroy_image_view(view, None);
                }
                device.destroy_image(picture.image, None);
                device.free_memory(picture.memory, None);
            }
            device.destroy_video_session_parameters_khr(self.parameters, None);
            device.destroy_video_session_khr(self.session, None);
            for &memory in &self.session_memory {
                device.free_memory(memory, None);
            }
        }
    }
}

/// One stream's video session and what it codes with.
pub(super) struct Session {
    pub context: Arc<Context>,
    pub capabilities: Capabilities,
    /// What was asked of the driver, and of what it offers the quality level
    /// and the rate control mode the session has.
    pub settings: Settings,
    pub quality_level: u32,
    pub mode: vk::VideoEncodeRateControlModeFlagsKHR,
    /// The parameter sets, as the bitstream carries them before a keyframe.
    pub headers: Vec<u8>,
    pub visible: (u32, u32),
    pub coded: (u32, u32),
    /// The size the encoder codes each picture at: the coded size, which
    /// H264 and H265 crop to the visible one, or AV1's visible size.
    pub frame: (u32, u32),
    pub held: Held,
}

impl Session {
    /// A session encoding `codec` at `visible` size, as `settings` ask.
    pub fn new(
        context: Arc<Context>,
        codec: VideoCodec,
        visible: (u32, u32),
        settings: Settings,
    ) -> Result<Self> {
        let profile = Profile::new(codec, &settings)?;
        // SAFETY: each object is made as the spec gives it and kept in
        // `held`, which destroys it, whether `new` finishes or not.
        unsafe {
            let capabilities = capabilities(&context, &profile)?;
            let granularity = capabilities.video.picture_access_granularity;
            let alignment = capabilities.codec.alignment();
            let coded = (
                visible
                    .0
                    .next_multiple_of(granularity.width.max(alignment.0)),
                visible
                    .1
                    .next_multiple_of(granularity.height.max(alignment.1)),
            );
            let (min, max) = (
                capabilities.video.min_coded_extent,
                capabilities.video.max_coded_extent,
            );
            if coded.0 < min.width
                || coded.1 < min.height
                || coded.0 > max.width
                || coded.1 > max.height
            {
                bail!(
                    "Vulkan's encoder doesn't code {}x{} pictures",
                    visible.0,
                    visible.1
                );
            }
            if capabilities.video.max_dpb_slots < SLOTS
                || capabilities.video.max_active_reference_pictures < 1
            {
                bail!("Vulkan's encoder keeps no picture to predict from");
            }
            let device = &context.device;
            let mut held = Held {
                context: context.clone(),
                session: vk::VideoSessionKHR::null(),
                session_memory: Vec::new(),
                parameters: vk::VideoSessionParametersKHR::null(),
                input: Picture::default(),
                references: Picture::default(),
                nv12: Buffer::default(),
                bitstream: Buffer::default(),
                query: vk::QueryPool::null(),
                compute: Commands::default(),
                encode: Commands::default(),
                converted: vk::Semaphore::null(),
            };
            let input_format = picture_format(
                &context,
                &profile,
                vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR | vk::ImageUsageFlags::TRANSFER_DST,
            )?;
            let dpb_format = picture_format(
                &context,
                &profile,
                vk::ImageUsageFlags::VIDEO_ENCODE_DPB_KHR,
            )?;
            let extent = vk::Extent2D {
                width: coded.0,
                height: coded.1,
            };
            let session_info = vk::VideoSessionCreateInfoKHR::builder()
                .queue_family_index(context.encode_family)
                .video_profile(&profile.info)
                .picture_format(input_format.format)
                .max_coded_extent(extent)
                .reference_picture_format(dpb_format.format)
                .max_dpb_slots(SLOTS)
                .max_active_reference_pictures(1)
                .std_header_version(&capabilities.video.std_header_version);
            held.session = device
                .create_video_session_khr(&session_info, None)
                .context("Vulkan made no video session")?;
            held.session_memory = bind_session(&context, held.session)?;
            let quality_level = settings.level(capabilities.encode.max_quality_levels);
            let mode = settings.mode(capabilities.encode.rate_control_modes);
            held.parameters = codec::parameters(
                &context,
                held.session,
                &capabilities.codec,
                (visible, coded),
                quality_level,
            )?;
            let headers = codec::headers(&context, &capabilities.codec, held.parameters)?;
            let families = [context.compute_family, context.encode_family];
            let shared = if families[0] == families[1] {
                &families[..1]
            } else {
                &families[..]
            };
            held.input = picture(
                &context,
                &profile,
                &input_format,
                extent,
                1,
                vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR | vk::ImageUsageFlags::TRANSFER_DST,
                shared,
            )?;
            held.references = picture(
                &context,
                &profile,
                &dpb_format,
                extent,
                SLOTS,
                vk::ImageUsageFlags::VIDEO_ENCODE_DPB_KHR,
                &families[1..],
            )?;
            let raw = u64::from(coded.0) * u64::from(coded.1) * 3 / 2;
            held.nv12 = buffer(
                &context,
                raw,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
                None,
            )?;
            held.bitstream = buffer(
                &context,
                raw.next_multiple_of(
                    capabilities
                        .video
                        .min_bitstream_buffer_size_alignment
                        .max(1),
                ),
                vk::BufferUsageFlags::VIDEO_ENCODE_DST_KHR,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                Some(&profile.list),
            )?;
            let mut feedback = vk::QueryPoolVideoEncodeFeedbackCreateInfoKHR::builder()
                .encode_feedback_flags(
                    vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BUFFER_OFFSET
                        | vk::VideoEncodeFeedbackFlagsKHR::BITSTREAM_BYTES_WRITTEN,
                )
                .build();
            feedback.next = (&raw const profile.info).cast();
            let mut query_info = vk::QueryPoolCreateInfo::builder()
                .query_type(vk::QueryType::VIDEO_ENCODE_FEEDBACK_KHR)
                .query_count(1)
                .build();
            query_info.next = (&raw const feedback).cast();
            held.query = device.create_query_pool(&query_info, None)?;
            held.compute = commands(&context, context.compute_family)?;
            held.encode = commands(&context, context.encode_family)?;
            held.converted = device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
            let frame = capabilities.codec.frame(visible, coded);
            Ok(Self {
                context,
                capabilities,
                settings,
                quality_level,
                mode,
                headers,
                visible,
                coded,
                frame,
                held,
            })
        }
    }
}
