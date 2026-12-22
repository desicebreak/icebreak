//! A capture's DMA-BUF as a Vulkan image the convert pass samples, made
//! once for each buffer the capture cycles through. Nothing is copied: the
//! image is the buffer's memory.

use std::{collections::VecDeque, os::fd::IntoRawFd, sync::Arc};

use anyhow::{Context as _, Result, bail};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{self, KhrExternalMemoryFdExtensionDeviceCommands as _},
};

use super::{context::Context, convert::Tone};
use crate::frame::{
    DRM_FORMAT_ABGR8888, DRM_FORMAT_ABGR2101010, DRM_FORMAT_ARGB8888, DRM_FORMAT_ARGB2101010,
    DRM_FORMAT_XBGR8888, DRM_FORMAT_XBGR2101010, DRM_FORMAT_XRGB8888, DRM_FORMAT_XRGB2101010,
    DmabufBuffer,
};

/// The most buffers kept imported: a capture cycles through a few, and one
/// it dropped falls out as new ones come.
const KEPT: usize = 8;

/// The Vulkan format a DRM fourcc's single plane samples as, its colours in
/// the shader's red, green and blue.
pub(super) fn format(fourcc: u32) -> Option<vk::Format> {
    match fourcc {
        DRM_FORMAT_XRGB8888 | DRM_FORMAT_ARGB8888 => Some(vk::Format::B8G8R8A8_UNORM),
        DRM_FORMAT_XBGR8888 | DRM_FORMAT_ABGR8888 => Some(vk::Format::R8G8B8A8_UNORM),
        DRM_FORMAT_XRGB2101010 | DRM_FORMAT_ARGB2101010 => {
            Some(vk::Format::A2R10G10B10_UNORM_PACK32)
        }
        DRM_FORMAT_XBGR2101010 | DRM_FORMAT_ABGR2101010 => {
            Some(vk::Format::A2B10G10R10_UNORM_PACK32)
        }
        _ => None,
    }
}

/// One imported buffer.
pub(super) struct Imported {
    context: Arc<Context>,
    pub id: u64,
    pub image: vk::Image,
    pub view: vk::ImageView,
    /// How the pass tone maps it, for an HDR picture.
    pub tone: Option<Tone>,
    memory: vk::DeviceMemory,
}

impl Drop for Imported {
    fn drop(&mut self) {
        // SAFETY: the encoder waits for each frame's work before the next,
        // so nothing uses the image any more.
        unsafe {
            let device = &self.context.device;
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}

/// The buffers imported so far, newest last.
pub(super) struct Importer {
    context: Arc<Context>,
    kept: VecDeque<Imported>,
}

impl Importer {
    pub fn new(context: Arc<Context>) -> Self {
        Self {
            context,
            kept: VecDeque::new(),
        }
    }

    /// `buffer` as an image, imported now or kept from before.
    pub fn get(&mut self, buffer: &DmabufBuffer) -> Result<&Imported> {
        if let Some(index) = self.kept.iter().position(|kept| kept.id == buffer.id) {
            return Ok(&self.kept[index]);
        }
        let imported = import(&self.context, buffer)?;
        if self.kept.len() == KEPT {
            self.kept.pop_front();
        }
        self.kept.push_back(imported);
        Ok(self.kept.back().expect("pushed above"))
    }

    /// Lets go of the buffer `id`, which the capture has dropped.
    pub fn forget(&mut self, id: u64) {
        self.kept.retain(|kept| kept.id != id);
    }
}

/// Imports `buffer`, one plane of RGB at its modifier.
fn import(context: &Arc<Context>, buffer: &DmabufBuffer) -> Result<Imported> {
    let Some(format) = format(buffer.fourcc) else {
        bail!(
            "Vulkan doesn't take pictures of fourcc {:#x}",
            buffer.fourcc
        );
    };
    let [plane] = &buffer.planes[..] else {
        bail!("a picture of {} planes, not one", buffer.planes.len());
    };
    let device = &context.device;
    // SAFETY: the image and memory are made, bound and viewed as the spec
    // gives it, and destroyed by `Imported`, or here if a step fails.
    unsafe {
        let layouts = [vk::SubresourceLayout {
            offset: u64::from(plane.offset),
            size: 0,
            row_pitch: u64::from(plane.stride),
            array_pitch: 0,
            depth_pitch: 0,
        }];
        let mut modifier = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::builder()
            .drm_format_modifier(buffer.modifier())
            .plane_layouts(&layouts);
        let mut external = vk::ExternalMemoryImageCreateInfo::builder()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let info = vk::ImageCreateInfo::builder()
            .image_type(vk::ImageType::_2D)
            .format(format)
            .extent(vk::Extent3D {
                width: buffer.width,
                height: buffer.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::_1)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external)
            .push_next(&mut modifier);
        let image = device
            .create_image(&info, None)
            .context("Vulkan didn't take the capture's buffer as an image")?;
        let memory = match bind(context, image, plane.fd.try_clone()?.into_raw_fd()) {
            Ok(memory) => memory,
            Err(error) => {
                device.destroy_image(image, None);
                return Err(error);
            }
        };
        let view_info = vk::ImageViewCreateInfo::builder()
            .image(image)
            .view_type(vk::ImageViewType::_2D)
            .format(format)
            .subresource_range(colour());
        let view = match device.create_image_view(&view_info, None) {
            Ok(view) => view,
            Err(error) => {
                device.destroy_image(image, None);
                device.free_memory(memory, None);
                bail!("Vulkan made no view of the capture's buffer: {error}");
            }
        };
        Ok(Imported {
            context: context.clone(),
            id: buffer.id,
            image,
            view,
            tone: Tone::of(&buffer.color),
            memory,
        })
    }
}

/// Imports the buffer's file descriptor `fd`, which Vulkan owns from here
/// when it succeeds, as `image`'s memory.
unsafe fn bind(context: &Context, image: vk::Image, fd: i32) -> Result<vk::DeviceMemory> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let device = &context.device;
        let mut fd_properties = vk::MemoryFdPropertiesKHR::default();
        if let Err(error) = device.get_memory_fd_properties_khr(
            vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
            fd,
            &mut fd_properties,
        ) {
            libc_close(fd);
            bail!("Vulkan can't import the capture's buffer: {error}");
        }
        let requirements = device.get_image_memory_requirements(image);
        let bits = requirements.memory_type_bits & fd_properties.memory_type_bits;
        let Ok(memory_type) = context.memory_type(bits, vk::MemoryPropertyFlags::empty()) else {
            libc_close(fd);
            bail!("the capture's buffer is in memory Vulkan can't sample here");
        };
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::builder().image(image);
        let mut import = vk::ImportMemoryFdInfoKHR::builder()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
            .fd(fd);
        let info = vk::MemoryAllocateInfo::builder()
            .allocation_size(requirements.size)
            .memory_type_index(memory_type)
            .push_next(&mut import)
            .push_next(&mut dedicated);
        let memory = match device.allocate_memory(&info, None) {
            Ok(memory) => memory,
            Err(error) => {
                libc_close(fd);
                bail!("Vulkan didn't import the capture's buffer: {error}");
            }
        };
        if let Err(error) = device.bind_image_memory(image, memory, 0) {
            device.free_memory(memory, None);
            bail!("Vulkan didn't bind the capture's buffer: {error}");
        }
        Ok(memory)
    }
}

/// Closes `fd`, which a failed import left with us.
fn libc_close(fd: i32) {
    use std::os::fd::FromRawFd;
    // SAFETY: `fd` came from `into_raw_fd` and nothing else owns it.
    drop(unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) });
}

/// The whole of a one-plane colour image.
pub(super) fn colour() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    }
}
