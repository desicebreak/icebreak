//! The device memory a session's objects live in: pictures, buffers,
//! command buffers and the video session's own memory.

use anyhow::{Context as _, Result, bail};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{self, KhrVideoQueueExtensionDeviceCommands as _},
};

use super::{context::Context, profile::Profile};

/// An image, its memory and a view of each layer.
#[derive(Default)]
pub(super) struct Picture {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub views: Vec<vk::ImageView>,
}

/// A buffer and its memory, mapped when the CPU reads it.
pub(super) struct Buffer {
    pub buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pub mapped: *const u8,
    pub size: u64,
}

impl Buffer {
    /// Destroys the buffer and frees its memory; null ones are no-ops.
    pub unsafe fn destroy(&self, device: &Device) {
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
        }
    }
}

impl Default for Buffer {
    fn default() -> Self {
        Self {
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
            mapped: std::ptr::null(),
            size: 0,
        }
    }
}

/// A command pool of one queue family, its one command buffer and a fence
/// for its work.
#[derive(Default)]
pub(super) struct Commands {
    pub pool: vk::CommandPool,
    pub buffer: vk::CommandBuffer,
    pub done: vk::Fence,
}

/// Gives `session` the memory it asks for.
pub(super) unsafe fn bind_session(
    context: &Context,
    session: vk::VideoSessionKHR,
) -> Result<Vec<vk::DeviceMemory>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let device = &context.device;
        let mut memories = Vec::new();
        let mut binds = Vec::new();
        for requirement in memory_requirements(device, session)? {
            let needs = requirement.memory_requirements;
            let memory_type = context
                .memory_type(
                    needs.memory_type_bits,
                    vk::MemoryPropertyFlags::DEVICE_LOCAL,
                )
                .or_else(|_| {
                    context.memory_type(needs.memory_type_bits, vk::MemoryPropertyFlags::empty())
                })?;
            let memory = match device.allocate_memory(
                &vk::MemoryAllocateInfo::builder()
                    .allocation_size(needs.size)
                    .memory_type_index(memory_type),
                None,
            ) {
                Ok(memory) => memory,
                Err(error) => {
                    for memory in memories {
                        device.free_memory(memory, None);
                    }
                    bail!("Vulkan gave the video session no memory: {error}");
                }
            };
            memories.push(memory);
            binds.push(
                vk::BindVideoSessionMemoryInfoKHR::builder()
                    .memory_bind_index(requirement.memory_bind_index)
                    .memory(memory)
                    .memory_offset(0)
                    .memory_size(needs.size),
            );
        }
        if let Err(error) = device.bind_video_session_memory_khr(session, &binds) {
            for memory in memories {
                device.free_memory(memory, None);
            }
            bail!("Vulkan didn't bind the video session's memory: {error}");
        }
        Ok(memories)
    }
}

/// An image of `format` for `profile`, with a view of each of `layers`,
/// shared by the queue `families`.
pub(super) unsafe fn picture(
    context: &Context,
    profile: &Profile,
    format: &vk::VideoFormatPropertiesKHR,
    extent: vk::Extent2D,
    layers: u32,
    usage: vk::ImageUsageFlags,
    families: &[u32],
) -> Result<Picture> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let device = &context.device;
        let mut info = vk::ImageCreateInfo::builder()
            .flags(format.image_create_flags)
            .image_type(format.image_type)
            .format(format.format)
            .extent(vk::Extent3D {
                width: extent.width,
                height: extent.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(layers)
            .samples(vk::SampleCountFlags::_1)
            .tiling(format.image_tiling)
            .usage(usage)
            .sharing_mode(if families.len() > 1 {
                vk::SharingMode::CONCURRENT
            } else {
                vk::SharingMode::EXCLUSIVE
            })
            .queue_family_indices(families)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .build();
        info.next = (&raw const profile.list).cast();
        let image = device
            .create_image(&info, None)
            .context("Vulkan made no picture to encode")?;
        let requirements = device.get_image_memory_requirements(image);
        let memory = context
            .memory_type(
                requirements.memory_type_bits,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .and_then(|memory_type| {
                Ok(device.allocate_memory(
                    &vk::MemoryAllocateInfo::builder()
                        .allocation_size(requirements.size)
                        .memory_type_index(memory_type),
                    None,
                )?)
            });
        let memory = match memory {
            Ok(memory) => memory,
            Err(error) => {
                device.destroy_image(image, None);
                return Err(error.context("Vulkan gave a picture no memory"));
            }
        };
        let mut made = Picture {
            image,
            memory,
            views: Vec::new(),
        };
        let bound = device
            .bind_image_memory(image, memory, 0)
            .map_err(anyhow::Error::from);
        let viewed = bound.and_then(|()| {
            for layer in 0..layers {
                let view = device.create_image_view(
                    &vk::ImageViewCreateInfo::builder()
                        .image(image)
                        .view_type(vk::ImageViewType::_2D)
                        .format(format.format)
                        .subresource_range(vk::ImageSubresourceRange {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            base_mip_level: 0,
                            level_count: 1,
                            base_array_layer: layer,
                            layer_count: 1,
                        }),
                    None,
                )?;
                made.views.push(view);
            }
            Ok(())
        });
        if let Err(error) = viewed {
            for view in made.views {
                device.destroy_image_view(view, None);
            }
            device.destroy_image(image, None);
            device.free_memory(memory, None);
            return Err(error.context("Vulkan made no view of a picture"));
        }
        Ok(made)
    }
}

/// A buffer of `size` bytes in memory with `flags`, mapped when the CPU can
/// see it; for video when `profiles` lists its profile.
pub(super) unsafe fn buffer(
    context: &Context,
    size: u64,
    usage: vk::BufferUsageFlags,
    flags: vk::MemoryPropertyFlags,
    profiles: Option<&vk::VideoProfileListInfoKHR>,
) -> Result<Buffer> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let device = &context.device;
        let mut info = vk::BufferCreateInfo::builder()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .build();
        if let Some(profiles) = profiles {
            info.next = (profiles as *const vk::VideoProfileListInfoKHR).cast();
        }
        let buffer = device.create_buffer(&info, None)?;
        let requirements = device.get_buffer_memory_requirements(buffer);
        let memory = context
            .memory_type(requirements.memory_type_bits, flags)
            .and_then(|memory_type| {
                Ok(device.allocate_memory(
                    &vk::MemoryAllocateInfo::builder()
                        .allocation_size(requirements.size)
                        .memory_type_index(memory_type),
                    None,
                )?)
            });
        let memory = match memory {
            Ok(memory) => memory,
            Err(error) => {
                device.destroy_buffer(buffer, None);
                return Err(error);
            }
        };
        let mapped = if flags.contains(vk::MemoryPropertyFlags::HOST_VISIBLE) {
            device
                .bind_buffer_memory(buffer, memory, 0)
                .and_then(|()| device.map_memory(memory, 0, size, vk::MemoryMapFlags::empty()))
                .map(|pointer| pointer.cast::<u8>().cast_const())
        } else {
            device
                .bind_buffer_memory(buffer, memory, 0)
                .map(|()| std::ptr::null())
        };
        match mapped {
            Ok(mapped) => Ok(Buffer {
                buffer,
                memory,
                mapped,
                size,
            }),
            Err(error) => {
                device.destroy_buffer(buffer, None);
                device.free_memory(memory, None);
                bail!("Vulkan didn't bind a buffer: {error}")
            }
        }
    }
}

/// A command pool for `family` with one command buffer and a fence.
pub(super) unsafe fn commands(context: &Context, family: u32) -> Result<Commands> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let device = &context.device;
        let pool = device.create_command_pool(
            &vk::CommandPoolCreateInfo::builder()
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
                .queue_family_index(family),
            None,
        )?;
        let made = device
            .allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::builder()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
            .and_then(|buffers| {
                let done = device.create_fence(
                    &vk::FenceCreateInfo::builder().flags(vk::FenceCreateFlags::SIGNALED),
                    None,
                )?;
                Ok((buffers[0], done))
            });
        match made {
            Ok((buffer, done)) => Ok(Commands { pool, buffer, done }),
            Err(error) => {
                device.destroy_command_pool(pool, None);
                bail!("Vulkan made no command buffer: {error}")
            }
        }
    }
}

/// The memory `session` asks for. Called raw because vulkanalia's wrapper
/// hands the driver output structs without their `sType`, which the spec
/// requires.
unsafe fn memory_requirements(
    device: &Device,
    session: vk::VideoSessionKHR,
) -> Result<Vec<vk::VideoSessionMemoryRequirementsKHR>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let get = device.commands().get_video_session_memory_requirements_khr;
        let mut count = 0;
        let result = get(device.handle(), session, &mut count, std::ptr::null_mut());
        if result != vk::Result::SUCCESS {
            bail!("Vulkan didn't count the video session's memory: {result}");
        }
        let mut requirements =
            vec![vk::VideoSessionMemoryRequirementsKHR::default(); count as usize];
        let result = get(
            device.handle(),
            session,
            &mut count,
            requirements.as_mut_ptr(),
        );
        if result != vk::Result::SUCCESS {
            bail!("Vulkan didn't say what memory the video session needs: {result}");
        }
        requirements.truncate(count as usize);
        Ok(requirements)
    }
}
