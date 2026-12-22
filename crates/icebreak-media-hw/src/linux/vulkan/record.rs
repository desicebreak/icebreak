//! The commands of one frame: on the compute queue, the convert pass and
//! the copy into the encoder's input; on the encode queue, the encode.

use anyhow::Result;
use vulkanalia::{
    prelude::v1_3::*,
    vk::{self, KhrVideoQueueExtensionDeviceCommands as _},
};

use super::{
    codec::{self, CodecRate, Frame, Targets},
    context::Context,
    convert::{Converter, Output, Sampled},
    session::{SLOTS, Session},
};

/// An image barrier on the whole of `image`'s `aspect`.
pub(super) fn image_barrier(
    image: vk::Image,
    (old, new): (vk::ImageLayout, vk::ImageLayout),
    (src_stage, src_access): (vk::PipelineStageFlags2, vk::AccessFlags2),
    (dst_stage, dst_access): (vk::PipelineStageFlags2, vk::AccessFlags2),
    (src_family, dst_family): (u32, u32),
    layers: u32,
) -> vk::ImageMemoryBarrier2 {
    vk::ImageMemoryBarrier2::builder()
        .src_stage_mask(src_stage)
        .src_access_mask(src_access)
        .dst_stage_mask(dst_stage)
        .dst_access_mask(dst_access)
        .old_layout(old)
        .new_layout(new)
        .src_queue_family_index(src_family)
        .dst_queue_family_index(dst_family)
        .image(image)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: layers,
        })
        .build()
}

pub(super) unsafe fn barriers(
    context: &Context,
    command: vk::CommandBuffer,
    images: &[vk::ImageMemoryBarrier2],
    buffers: &[vk::BufferMemoryBarrier2],
) {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let info = vk::DependencyInfo::builder()
            .image_memory_barriers(images)
            .buffer_memory_barriers(buffers);
        context.device.cmd_pipeline_barrier2(command, &info);
    }
}

/// Takes a captured picture from the compositor's side for the compute
/// queue, or gives it back, in `GENERAL` layout.
pub(super) fn source(
    context: &Context,
    image: vk::Image,
    acquire: bool,
) -> vk::ImageMemoryBarrier2 {
    let compute = context.compute_family;
    let general = (vk::ImageLayout::GENERAL, vk::ImageLayout::GENERAL);
    let none = (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE);
    let read = (
        vk::PipelineStageFlags2::COMPUTE_SHADER,
        vk::AccessFlags2::SHADER_SAMPLED_READ,
    );
    if acquire {
        image_barrier(image, general, none, read, (context.foreign, compute), 1)
    } else {
        image_barrier(image, general, read, none, (compute, context.foreign), 1)
    }
}

/// Records the convert of `source` into the session's input picture, which
/// ends ready for the encode queue.
pub(super) unsafe fn convert(
    session: &Session,
    converter: &Converter,
    command: vk::CommandBuffer,
    source: (vk::Image, Sampled),
    imported: bool,
) -> Result<()> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let context = &*session.context;
        let device = &context.device;
        let held = &session.held;
        let ignored = (vk::QUEUE_FAMILY_IGNORED, vk::QUEUE_FAMILY_IGNORED);
        if imported {
            barriers(
                context,
                command,
                &[self::source(context, source.0, true)],
                &[],
            );
        }
        converter.record(
            command,
            source.1,
            held.nv12.buffer,
            Output::Nv12,
            session.visible,
            session.coded,
        )?;
        let written = vk::BufferMemoryBarrier2::builder()
            .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .src_access_mask(vk::AccessFlags2::SHADER_STORAGE_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::COPY)
            .dst_access_mask(vk::AccessFlags2::TRANSFER_READ)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .buffer(held.nv12.buffer)
            .offset(0)
            .size(vk::WHOLE_SIZE)
            .build();
        // The picture isn't disjoint, so a barrier names its colour, both planes.
        let planes = image_barrier(
            held.input.image,
            (
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            ),
            (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
            (
                vk::PipelineStageFlags2::COPY,
                vk::AccessFlags2::TRANSFER_WRITE,
            ),
            ignored,
            1,
        );
        barriers(context, command, &[planes], &[written]);
        let (width, height) = session.coded;
        let region = |offset: u64, aspect, (w, h): (u32, u32)| vk::BufferImageCopy {
            buffer_offset: offset,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: vk::ImageSubresourceLayers {
                aspect_mask: aspect,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            },
            image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
            image_extent: vk::Extent3D {
                width: w,
                height: h,
                depth: 1,
            },
        };
        let regions = [
            region(0, vk::ImageAspectFlags::PLANE_0, (width, height)),
            region(
                u64::from(width) * u64::from(height),
                vk::ImageAspectFlags::PLANE_1,
                (width / 2, height / 2),
            ),
        ];
        device.cmd_copy_buffer_to_image(
            command,
            held.nv12.buffer,
            held.input.image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &regions,
        );
        // The encode queue waits on a semaphore for the copy, so this barrier
        // only changes the layout.
        let ready = image_barrier(
            held.input.image,
            (
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::ImageLayout::VIDEO_ENCODE_SRC_KHR,
            ),
            (
                vk::PipelineStageFlags2::COPY,
                vk::AccessFlags2::TRANSFER_WRITE,
            ),
            (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
            ignored,
            1,
        );
        let mut images = vec![ready];
        if imported {
            images.push(self::source(context, source.0, false));
        }
        barriers(context, command, &images, &[]);
    }
    Ok(())
}

/// The rate control a stream asks for: at `kbps`, `fps` frames a second, in
/// groups of `gop`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Rate {
    pub kbps: u32,
    pub fps: u32,
    pub gop: u32,
}

/// What the encode of one frame needs besides the session.
pub(super) struct Encode {
    pub frame: Frame,
    /// The slot the picture is reconstructed into, and the one before.
    pub slot: u32,
    /// Lay the reference pictures out for the encoder first.
    pub first: bool,
    /// The rate control in force when the scope begins, none before the
    /// first; and the one to set, when it changes.
    pub applied: Option<Rate>,
    pub wanted: Rate,
}

/// Records the encode of the session's input picture.
pub(super) unsafe fn encode(session: &Session, command: vk::CommandBuffer, encode: &Encode) {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let context = &*session.context;
        let device = &context.device;
        let held = &session.held;
        let encode_family = (vk::QUEUE_FAMILY_IGNORED, vk::QUEUE_FAMILY_IGNORED);
        if encode.first {
            let laid = image_barrier(
                held.references.image,
                (
                    vk::ImageLayout::UNDEFINED,
                    vk::ImageLayout::VIDEO_ENCODE_DPB_KHR,
                ),
                (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
                (
                    vk::PipelineStageFlags2::VIDEO_ENCODE_KHR,
                    vk::AccessFlags2::VIDEO_ENCODE_READ_KHR
                        | vk::AccessFlags2::VIDEO_ENCODE_WRITE_KHR,
                ),
                encode_family,
                SLOTS,
            );
            barriers(context, command, &[laid], &[]);
        }
        let extent = vk::Extent2D {
            width: session.frame.0,
            height: session.frame.1,
        };
        let resource = |view| {
            vk::VideoPictureResourceInfoKHR::builder()
                .coded_offset(vk::Offset2D { x: 0, y: 0 })
                .coded_extent(extent)
                .base_array_layer(0)
                .image_view_binding(view)
                .build()
        };
        let setup = resource(held.references.views[encode.slot as usize]);
        let previous = (encode.slot + 1) % SLOTS;
        let reference = (!encode.frame.key).then(|| {
            (
                previous as i32,
                resource(held.references.views[previous as usize]),
            )
        });
        // The slot being written isn't active until the encode; the one it
        // predicts from is.
        let mut bound = vec![
            vk::VideoReferenceSlotInfoKHR::builder()
                .slot_index(-1)
                .picture_resource(&setup)
                .build(),
        ];
        if let Some((slot, resource)) = &reference {
            bound.push(
                vk::VideoReferenceSlotInfoKHR::builder()
                    .slot_index(*slot)
                    .picture_resource(resource)
                    .build(),
            );
        }
        let mut begin = vk::VideoBeginCodingInfoKHR::builder()
            .video_session(held.session)
            .video_session_parameters(held.parameters)
            .reference_slots(&bound)
            .build();
        let mut applied = encode.applied.map(|rate| RateControl::new(rate, session));
        if let Some(applied) = &mut applied {
            begin.next = applied.chain();
        }
        device.cmd_begin_video_coding_khr(command, &begin);
        if encode.applied != Some(encode.wanted) {
            let mut wanted = RateControl::new(encode.wanted, session);
            let mut flags = vk::VideoCodingControlFlagsKHR::ENCODE_RATE_CONTROL;
            let mut quality = vk::VideoEncodeQualityLevelInfoKHR::builder()
                .quality_level(session.quality_level)
                .build();
            let mut next = wanted.chain();
            // A reset puts the session back to quality level zero, so the
            // parameters' level is set again with it.
            if encode.applied.is_none() {
                flags |= vk::VideoCodingControlFlagsKHR::RESET
                    | vk::VideoCodingControlFlagsKHR::ENCODE_QUALITY_LEVEL;
                quality.next = next;
                next = (&raw const quality).cast();
            }
            let mut control = vk::VideoCodingControlInfoKHR::builder()
                .flags(flags)
                .build();
            control.next = next;
            device.cmd_control_video_coding_khr(command, &control);
        }
        device.cmd_begin_query(command, held.query, 0, vk::QueryControlFlags::empty());
        let targets = Targets {
            input: resource(held.input.views[0]),
            setup: (encode.slot as i32, setup),
            reference,
            bitstream: held.bitstream.buffer,
            size: held.bitstream.size,
            visible: session.visible,
        };
        codec::encode(
            context,
            command,
            &session.capabilities.codec,
            encode.frame,
            &targets,
        );
        device.cmd_end_query(command, held.query, 0);
        device.cmd_end_video_coding_khr(command, &vk::VideoEndCodingInfoKHR::default());
    }
}

/// A rate control's chain of structures, pinned while a command reads it.
struct RateControl {
    codec: CodecRate,
    layer: vk::VideoEncodeRateControlLayerInfoKHR,
    info: vk::VideoEncodeRateControlInfoKHR,
}

impl RateControl {
    fn new(rate: Rate, session: &Session) -> Box<Self> {
        let bits = u64::from(rate.kbps) * 1000;
        Box::new(Self {
            layer: vk::VideoEncodeRateControlLayerInfoKHR::builder()
                .average_bitrate(bits)
                .max_bitrate(bits)
                .frame_rate_numerator(rate.fps)
                .frame_rate_denominator(1)
                .build(),
            codec: CodecRate::new(
                &session.capabilities.codec,
                rate.gop,
                session.settings.min_q_index,
            ),
            info: vk::VideoEncodeRateControlInfoKHR::builder()
                .rate_control_mode(session.mode)
                .virtual_buffer_size_in_ms(session.settings.buffer_ms)
                .initial_virtual_buffer_size_in_ms(session.settings.initial_ms)
                .build(),
        })
    }

    /// The chain's head, for a structure's `next`.
    fn chain(self: &mut Box<Self>) -> *const std::ffi::c_void {
        let (codec, layer) = self.codec.heads();
        self.layer.next = layer;
        // The driver's own rate control takes no layer.
        if self.info.rate_control_mode != vk::VideoEncodeRateControlModeFlagsKHR::DEFAULT {
            self.info.layer_count = 1;
            self.info.layers = &raw const self.layer;
        }
        self.info.next = codec;
        (&raw const self.info).cast()
    }
}
