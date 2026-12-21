//! A picture in shared memory, from a compositor that gives no DMA-BUFs,
//! copied to the GPU once into an image the convert pass samples like an
//! imported one.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use vulkanalia::{prelude::v1_3::*, vk};

use super::{
    context::Context,
    import::{colour, format},
    memory::{Buffer, buffer},
    record::{barriers, image_barrier},
};
use crate::frame::Shared;

/// The image a shared picture is uploaded into, and the buffer it's copied
/// through, made again when the picture's size or format changes.
pub(super) struct Upload {
    context: Arc<Context>,
    /// The picture's fourcc, size and row length in bytes.
    shape: (u32, u32, u32, u32),
    staging: Buffer,
    image: vk::Image,
    memory: vk::DeviceMemory,
    pub view: vk::ImageView,
}

impl Upload {
    /// An upload of `picture`'s shape, or `kept` when it has it already.
    pub fn fit(context: &Arc<Context>, kept: Option<Self>, picture: &Shared<'_>) -> Result<Self> {
        let shape = (
            picture.fourcc,
            picture.width,
            picture.height,
            picture.stride,
        );
        if let Some(kept) = kept.filter(|kept| kept.shape == shape) {
            return Ok(kept);
        }
        let Some(format) = format(picture.fourcc) else {
            bail!(
                "Vulkan doesn't take pictures of fourcc {:#x}",
                picture.fourcc
            );
        };
        if !picture.stride.is_multiple_of(4) || picture.stride / 4 < picture.width {
            bail!(
                "a shared picture's rows of {} bytes don't hold its pixels",
                picture.stride
            );
        }
        let device = &context.device;
        let mut made = Self {
            context: context.clone(),
            shape,
            staging: Buffer::default(),
            image: vk::Image::null(),
            memory: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
        };
        // SAFETY: each object is made as the spec gives it and kept in
        // `made`, which destroys it, whether this finishes or not.
        unsafe {
            made.staging = buffer(
                context,
                u64::from(picture.stride) * u64::from(picture.height),
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                None,
            )?;
            made.image = device.create_image(
                &vk::ImageCreateInfo::builder()
                    .image_type(vk::ImageType::_2D)
                    .format(format)
                    .extent(vk::Extent3D {
                        width: picture.width,
                        height: picture.height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .initial_layout(vk::ImageLayout::UNDEFINED),
                None,
            )?;
            let requirements = device.get_image_memory_requirements(made.image);
            let memory_type = context.memory_type(
                requirements.memory_type_bits,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;
            made.memory = device.allocate_memory(
                &vk::MemoryAllocateInfo::builder()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type),
                None,
            )?;
            device.bind_image_memory(made.image, made.memory, 0)?;
            made.view = device
                .create_image_view(
                    &vk::ImageViewCreateInfo::builder()
                        .image(made.image)
                        .view_type(vk::ImageViewType::_2D)
                        .format(format)
                        .subresource_range(colour()),
                    None,
                )
                .context("Vulkan made no view of an uploaded picture")?;
        }
        Ok(made)
    }

    /// Copies `picture`'s rows into the staging buffer, and records their
    /// copy into the image, which ends in `GENERAL` layout for the pass.
    pub unsafe fn record(&self, command: vk::CommandBuffer, picture: &Shared<'_>) -> Result<()> {
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            let bytes = self.staging.size as usize;
            let Some(rows) = picture.bytes.get(..bytes) else {
                bail!(
                    "a shared picture of {} bytes, not {bytes}",
                    picture.bytes.len()
                );
            };
            // SAFETY: the staging memory is mapped, `bytes` long, and no copy
            // reads it: the last frame's work was waited for.
            std::ptr::copy_nonoverlapping(rows.as_ptr(), self.staging.mapped.cast_mut(), bytes);
            let context = &*self.context;
            let ignored = (vk::QUEUE_FAMILY_IGNORED, vk::QUEUE_FAMILY_IGNORED);
            let to_copy = image_barrier(
                self.image,
                (
                    vk::ImageLayout::UNDEFINED,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                ),
                (
                    vk::PipelineStageFlags2::COMPUTE_SHADER,
                    vk::AccessFlags2::NONE,
                ),
                (
                    vk::PipelineStageFlags2::COPY,
                    vk::AccessFlags2::TRANSFER_WRITE,
                ),
                ignored,
                1,
            );
            barriers(context, command, &[to_copy], &[]);
            let region = vk::BufferImageCopy {
                buffer_offset: 0,
                buffer_row_length: picture.stride / 4,
                buffer_image_height: 0,
                image_subresource: vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
                image_extent: vk::Extent3D {
                    width: picture.width,
                    height: picture.height,
                    depth: 1,
                },
            };
            context.device.cmd_copy_buffer_to_image(
                command,
                self.staging.buffer,
                self.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
            let to_sample = image_barrier(
                self.image,
                (
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    vk::ImageLayout::GENERAL,
                ),
                (
                    vk::PipelineStageFlags2::COPY,
                    vk::AccessFlags2::TRANSFER_WRITE,
                ),
                (
                    vk::PipelineStageFlags2::COMPUTE_SHADER,
                    vk::AccessFlags2::SHADER_SAMPLED_READ,
                ),
                ignored,
                1,
            );
            barriers(context, command, &[to_sample], &[]);
            Ok(())
        }
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        // SAFETY: the encoder waits for each frame's work, so nothing uses
        // these; null handles are no-ops.
        unsafe {
            let device = &self.context.device;
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
            self.staging.destroy(device);
        }
    }
}
