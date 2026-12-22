//! The test screen's picture made by Vulkan on any GPU and exported as a
//! DMA-BUF, as a compositor shares one: for tests of an encoder on the same
//! GPU, in its own tiling, or on another, in a modifier both take.

use std::{os::fd::FromRawFd, sync::Arc};

use anyhow::{Context as _, Result};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{
        self, ExtImageDrmFormatModifierExtensionDeviceCommands as _,
        KhrExternalMemoryFdExtensionDeviceCommands as _,
    },
};

use super::{
    context::{Context, Want},
    import::{colour, format},
    memory::buffer,
    record::{barriers, image_barrier},
};
use crate::{
    frame::{Color, DRM_FORMAT_XRGB8888, DmabufBuffer, DmabufPlane},
    linux::{
        nodes::RenderNode,
        test_screen::{HEIGHT, QUARTERS, WIDTH, quarter},
    },
};

/// The picture, kept while its buffer is shared.
pub struct TestPicture {
    context: Arc<Context>,
    image: vk::Image,
    memory: vk::DeviceMemory,
    pub buffer: Arc<DmabufBuffer>,
}

impl TestPicture {
    /// The picture in XRGB8888 on `node`, in one of `modifiers`.
    pub fn new(node: &RenderNode, modifiers: &[u64]) -> Result<Self> {
        Self::sized(node, modifiers, (WIDTH, HEIGHT))
    }

    /// The picture at `(width, height)`, its quarters as large.
    pub fn sized(node: &RenderNode, modifiers: &[u64], size: (u32, u32)) -> Result<Self> {
        let quarters = |x, y| {
            let [b, g, r] = QUARTERS[quarter(x, y, size.0, size.1)];
            [b, g, r, 255]
        };
        let kind = (DRM_FORMAT_XRGB8888, Color::SRGB);
        Self::filled(node, modifiers, size, kind, &quarters)
    }

    /// A picture of a four-byte-a-pixel `fourcc` holding what `color` says,
    /// each pixel's bytes from `pixel`.
    pub fn filled(
        node: &RenderNode,
        modifiers: &[u64],
        (width, height): (u32, u32),
        (fourcc, color): (u32, Color),
        pixel: &dyn Fn(u32, u32) -> [u8; 4],
    ) -> Result<Self> {
        let context = Context::open(node, Want::Pictures)?;
        let device = &context.device;
        let format = format(fourcc).context("not a format Vulkan makes a picture in")?;
        // SAFETY: as the spec gives it; what's made is destroyed by the
        // picture, or here when a step fails.
        unsafe {
            let mut listed = vk::ImageDrmFormatModifierListCreateInfoEXT::builder()
                .drm_format_modifiers(modifiers);
            let mut external = vk::ExternalMemoryImageCreateInfo::builder()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
            let image = device.create_image(
                &vk::ImageCreateInfo::builder()
                    .image_type(vk::ImageType::_2D)
                    .format(format)
                    .extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::_1)
                    .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                    .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .push_next(&mut external)
                    .push_next(&mut listed),
                None,
            )?;
            let mut picture = Self {
                context: context.clone(),
                image,
                memory: vk::DeviceMemory::null(),
                buffer: Arc::new(DmabufBuffer {
                    id: 1,
                    fourcc,
                    width,
                    height,
                    color,
                    planes: Vec::new(),
                }),
            };
            let requirements = device.get_image_memory_requirements(image);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::builder().image(image);
            let mut export = vk::ExportMemoryAllocateInfo::builder()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
            picture.memory = device.allocate_memory(
                &vk::MemoryAllocateInfo::builder()
                    .allocation_size(requirements.size)
                    .memory_type_index(context.memory_type(
                        requirements.memory_type_bits,
                        vk::MemoryPropertyFlags::DEVICE_LOCAL,
                    )?)
                    .push_next(&mut dedicated)
                    .push_next(&mut export),
                None,
            )?;
            device.bind_image_memory(image, picture.memory, 0)?;
            picture.fill(&context, pixel)?;
            let mut chosen = vk::ImageDrmFormatModifierPropertiesEXT::default();
            device.get_image_drm_format_modifier_properties_ext(image, &mut chosen)?;
            let layout = device.get_image_subresource_layout(
                image,
                &vk::ImageSubresource {
                    aspect_mask: vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
                    mip_level: 0,
                    array_layer: 0,
                },
            );
            let fd = device.get_memory_fd_khr(
                &vk::MemoryGetFdInfoKHR::builder()
                    .memory(picture.memory)
                    .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT),
            )?;
            let fd = std::os::fd::OwnedFd::from_raw_fd(fd);
            picture.buffer = Arc::new(DmabufBuffer {
                id: 1,
                fourcc,
                width,
                height,
                color,
                planes: vec![DmabufPlane {
                    fd,
                    offset: u32::try_from(layout.offset)?,
                    stride: u32::try_from(layout.row_pitch)?,
                    modifier: chosen.drm_format_modifier,
                }],
            });
            Ok(picture)
        }
    }

    /// Copies the pixels in, and gives the picture to whichever device
    /// imports it.
    unsafe fn fill(&self, context: &Context, pixel: &dyn Fn(u32, u32) -> [u8; 4]) -> Result<()> {
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            let device = &context.device;
            let (width, height) = (self.buffer.width, self.buffer.height);
            let bytes = u64::from(width) * u64::from(height) * 4;
            let staging = buffer(
                context,
                bytes,
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                None,
            )?;
            let pixels = std::slice::from_raw_parts_mut(staging.mapped.cast_mut(), bytes as usize);
            for (index, bytes) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *bytes = pixel(index as u32 % width, index as u32 / width);
            }
            let pool = device.create_command_pool(
                &vk::CommandPoolCreateInfo::builder().queue_family_index(context.compute_family),
                None,
            )?;
            let filled = (|| {
                let command = device.allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::builder()
                        .command_pool(pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )?[0];
                device.begin_command_buffer(command, &vk::CommandBufferBeginInfo::default())?;
                let ignored = (vk::QUEUE_FAMILY_IGNORED, vk::QUEUE_FAMILY_IGNORED);
                let to_copy = image_barrier(
                    self.image,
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
                barriers(context, command, &[to_copy], &[]);
                let region = vk::BufferImageCopy {
                    buffer_offset: 0,
                    buffer_row_length: 0,
                    buffer_image_height: 0,
                    image_subresource: vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: colour().layer_count,
                    },
                    image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
                    image_extent: vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    },
                };
                device.cmd_copy_buffer_to_image(
                    command,
                    staging.buffer,
                    self.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
                // Given away in GENERAL, as the importer takes it.
                let released = image_barrier(
                    self.image,
                    (
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                        vk::ImageLayout::GENERAL,
                    ),
                    (
                        vk::PipelineStageFlags2::COPY,
                        vk::AccessFlags2::TRANSFER_WRITE,
                    ),
                    (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
                    (context.compute_family, context.foreign),
                    1,
                );
                barriers(context, command, &[released], &[]);
                device.end_command_buffer(command)?;
                let commands = [command];
                device.queue_submit(
                    context.compute_queue,
                    &[vk::SubmitInfo::builder().command_buffers(&commands)],
                    vk::Fence::null(),
                )?;
                device.queue_wait_idle(context.compute_queue)?;
                Ok::<_, anyhow::Error>(())
            })();
            device.destroy_command_pool(pool, None);
            staging.destroy(device);
            filled.context("Vulkan didn't fill the test picture")
        }
    }
}

impl Drop for TestPicture {
    fn drop(&mut self) {
        // SAFETY: filling it was waited for; importers hold their own
        // references to the memory.
        unsafe {
            let device = &self.context.device;
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}
