//! Icebreak: `NV12` and `P010` in NVIDIA's block-linear layout, imported one plane per image.
//!
//! NVIDIA's driver reads the chroma of a `G8_B8R8_2PLANE_420_UNORM` image imported from a
//! dmabuf as zeros when the planes come in two dmabufs, and mis-detiles it when they share one.
//! mpv and GStreamer import such buffers one plane per image instead: luma as `R8`, chroma as
//! `RG8` (`R16` and `RG16` for `P010`, which fails the same way), each from its plane's file,
//! offset, pitch and modifier. This does the same, and the YUV pass samples the two images
//! directly, as it samples the copy fallback's two textures.

use super::DmabufBuffer;
use super::vulkan;
use crate::native_surface::dmabuf_format::{
    BarrierAspects, DRM_FORMAT_MOD_VENDOR_NVIDIA, DRM_FORMAT_NV12, DRM_FORMAT_P010,
};
use crate::native_surface::pipeline;
use rune_gpu::vk;

/// The two images a biplanar buffer's planes are imported as: luma, then chroma.
fn plane_formats(fourcc: u32) -> Option<[(vk::Format, rune_gpu::TextureFormat); 2]> {
    use rune_gpu::TextureFormat as Texture;
    match fourcc {
        DRM_FORMAT_NV12 => {
            Some([(vk::Format::R8_UNORM, Texture::R8Unorm), (vk::Format::R8G8_UNORM, Texture::Rg8Unorm)])
        }
        DRM_FORMAT_P010 => Some([
            (vk::Format::R16_UNORM, Texture::R16Unorm),
            (vk::Format::R16G16_UNORM, Texture::Rg16Unorm),
        ]),
        _ => None,
    }
}

/// The modifiers this device imports and samples as single-plane images, `[luma, chroma]`, of each
/// format it takes per plane.
pub(super) struct PlaneModifiers {
    formats: Vec<(u32, [Vec<u64>; 2])>,
}

impl PlaneModifiers {
    pub(super) fn query(device: &rune_gpu::Device) -> Self {
        let (Some(instance), Some(physical)) =
            (device.try_raw_vk_instance(), device.try_raw_physical_device())
        else {
            return Self { formats: Vec::new() };
        };
        let sixteen_bit = device.features().contains(rune_gpu::Features::TEXTURE_FORMAT_16BIT_NORM);
        let formats = [(DRM_FORMAT_NV12, true), (DRM_FORMAT_P010, sixteen_bit)]
            .into_iter()
            .filter(|&(_, usable)| usable)
            .filter_map(|(fourcc, _)| {
                let planes = plane_formats(fourcc)?;
                Some((fourcc, planes.map(|(format, _)| sampled_modifiers(instance, physical, format))))
            })
            .collect();
        Self { formats }
    }

    /// Whether `buffer` is two-plane `NV12` or `P010` in NVIDIA's layout that this device imports
    /// per plane. A short picture's chroma may be tiled in shorter blocks than its luma: each plane
    /// is checked at its own modifier.
    pub(super) fn applies(&self, buffer: &DmabufBuffer) -> bool {
        let [luma, chroma] = match buffer.planes.as_slice() {
            [luma, chroma] => [luma.modifier, chroma.modifier],
            _ => return false,
        };
        [luma, chroma].iter().all(|modifier| modifier >> 56 == DRM_FORMAT_MOD_VENDOR_NVIDIA)
            && self.formats.iter().any(|(fourcc, [lumas, chromas])| {
                *fourcc == buffer.spec.fourcc && lumas.contains(&luma) && chromas.contains(&chroma)
            })
    }
}

#[allow(unsafe_code)]
fn sampled_modifiers(
    instance: &vk::Instance,
    physical: vk::PhysicalDevice,
    format: vk::Format,
) -> Vec<u64> {
    let mut count = vk::DrmFormatModifierPropertiesListEXT::default();
    let mut props = vk::FormatProperties2::default();
    // SAFETY: Vulkan 1.1+ read-only count query on live handles; the list pointer is null.
    unsafe {
        vk::push_next(&mut props, &mut count);
        instance.get_physical_device_format_properties2(physical, format, &mut props);
    }
    let mut raw =
        vec![vk::DrmFormatModifierPropertiesEXT::default(); count.drm_format_modifier_count as usize];
    if raw.is_empty() {
        return Vec::new();
    }
    let mut list = vk::DrmFormatModifierPropertiesListEXT {
        drm_format_modifier_count: raw.len() as u32,
        p_drm_format_modifier_properties: raw.as_mut_ptr(),
        ..Default::default()
    };
    let mut props = vk::FormatProperties2::default();
    // SAFETY: `raw` holds `drm_format_modifier_count` writable elements for the call.
    unsafe {
        vk::push_next(&mut props, &mut list);
        instance.get_physical_device_format_properties2(physical, format, &mut props);
    }
    raw.truncate(list.drm_format_modifier_count as usize);
    let sampled =
        vk::FormatFeatureFlags::SAMPLED_IMAGE | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    raw.iter()
        .filter(|m| {
            m.drm_format_modifier_plane_count == 1
                && m.drm_format_modifier_tiling_features.contains(sampled)
                && vulkan::query_importable(
                    instance,
                    physical,
                    format,
                    m.drm_format_modifier,
                    vk::ImageUsageFlags::SAMPLED,
                    vk::ImageCreateFlags::empty(),
                )
        })
        .map(|m| m.drm_format_modifier)
        .collect()
}

/// Imports `buffer`'s luma and chroma planes as two sampled images.
pub(super) fn import(
    device: &rune_gpu::Device,
    buffer: &DmabufBuffer,
) -> Result<([rune_gpu::Texture; 2], [(vk::Image, BarrierAspects); 2]), String> {
    let [luma_size, chroma_size] = [0, 1].map(|i| buffer.spec.plane_copy_extent(buffer.size, i));
    let (luma, luma_image) = import_plane(device, buffer, 0, luma_size)?;
    let (chroma, chroma_image) = import_plane(device, buffer, 1, chroma_size)?;
    Ok((
        [luma, chroma],
        [(luma_image, BarrierAspects::Color), (chroma_image, BarrierAspects::Color)],
    ))
}

#[allow(unsafe_code)]
fn import_plane(
    device: &rune_gpu::Device,
    buffer: &DmabufBuffer,
    index: usize,
    size: [u32; 2],
) -> Result<(rune_gpu::Texture, vk::Image), String> {
    let (Some(instance), Some(physical), Some(raw_device)) = (
        device.try_raw_vk_instance(),
        device.try_raw_physical_device(),
        device.try_raw_vk_device(),
    ) else {
        return Err("dmabufs need Rune's Vulkan backend".to_string());
    };
    let plane = &buffer.planes[index];
    let Some(formats) = plane_formats(buffer.spec.fourcc) else {
        return Err("only NV12 and P010 are imported one plane per image".to_string());
    };
    let (format, texture_format) = formats[index];
    let layout = vk::SubresourceLayout {
        offset: u64::from(plane.offset),
        row_pitch: u64::from(plane.stride),
        ..Default::default()
    };
    let mut ext_info = vk::ExternalMemoryImageCreateInfo {
        handle_types: vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
        ..Default::default()
    };
    let mut drm_info = vk::ImageDrmFormatModifierExplicitCreateInfoEXT {
        drm_format_modifier: plane.modifier,
        drm_format_modifier_plane_count: 1,
        p_plane_layouts: &layout,
        ..Default::default()
    };
    let mut create_info = vk::ImageCreateInfo {
        image_type: vk::ImageType::TYPE_2D,
        format,
        extent: vk::Extent3D { width: size[0], height: size[1], depth: 1 },
        mip_levels: 1,
        array_layers: 1,
        samples: vk::SampleCountFlags::TYPE_1,
        tiling: vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT,
        usage: vk::ImageUsageFlags::SAMPLED,
        sharing_mode: vk::SharingMode::EXCLUSIVE,
        initial_layout: vk::ImageLayout::UNDEFINED,
        ..Default::default()
    };
    // SAFETY: the modifier was checked importable for this format and usage with one plane;
    // `ext_info`, `drm_info` and `layout` outlive the call.
    let image = unsafe {
        vk::push_next(&mut create_info, &mut ext_info);
        vk::push_next(&mut create_info, &mut drm_info);
        raw_device.create_image(&create_info)
    }
    .map_err(|e| format!("create dmabuf plane {index} VkImage: {e}"))?;
    let destroy = || {
        // SAFETY: `image` was created above and isn't bound or wrapped yet.
        unsafe { raw_device.destroy_image(image) }
    };
    // SAFETY: `image` is a live, non-disjoint `VkImage` created on `raw_device`.
    let req = unsafe { raw_device.get_image_memory_requirements(image) };
    let fd = plane.fd.try_clone().map_err(|e| {
        destroy();
        format!("dup dmabuf plane {index}: {e}")
    })?;
    let memory = vulkan::allocate_dmabuf_memory(
        instance,
        physical,
        raw_device,
        fd,
        buffer.fd_lens[index],
        req,
        Some(image),
    )
    .inspect_err(|_| destroy())?;
    // SAFETY: `memory` is a dedicated allocation satisfying `req`; the plane's offset is in
    // `drm_info`.
    if let Err(e) = unsafe { raw_device.bind_image_memory(image, memory, 0) } {
        // SAFETY: `memory` was allocated above and is bound to nothing.
        unsafe { raw_device.free_memory(memory) };
        destroy();
        return Err(format!("bind dmabuf plane {index} memory: {e}"));
    }
    let drop_device = raw_device.clone();
    let drop_cb: Box<dyn FnOnce() + Send + Sync> = Box::new(move || {
        // SAFETY: runs once the GPU no longer uses `image`, while the `VkDevice` lives.
        unsafe {
            drop_device.destroy_image(image);
            drop_device.free_memory(memory);
        }
    });
    let desc = pipeline::descriptor(size[0], size[1], texture_format);
    // SAFETY: `image` and its dedicated `memory` belong to `device`, match `desc`, and stay
    // alive until `drop_cb` runs.
    let texture = unsafe {
        device.texture_from_vk_image_with_components(
            image,
            &desc,
            Some(drop_cb),
            vk::ComponentMapping::default(),
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        )
    };
    Ok((texture, image))
}
