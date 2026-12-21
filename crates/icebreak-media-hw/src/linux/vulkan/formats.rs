//! The capture formats a device imports for the convert pass: each RGB
//! fourcc a compositor shares, in the modifiers the driver says it samples
//! from a DMA-BUF of one plane.

use vulkanalia::{prelude::v1_3::*, vk};

use super::{context::Context, import::format};
use crate::frame::{
    DRM_FORMAT_ABGR8888, DRM_FORMAT_ARGB8888, DRM_FORMAT_XBGR8888, DRM_FORMAT_XRGB8888,
};

/// The fourccs a capture may come in.
const CAPTURED: [u32; 4] = [
    DRM_FORMAT_XRGB8888,
    DRM_FORMAT_ARGB8888,
    DRM_FORMAT_XBGR8888,
    DRM_FORMAT_ABGR8888,
];

impl Context {
    /// Each captured fourcc this device imports, with its modifiers; a
    /// fourcc with none is left out.
    pub fn capture_formats(&self) -> Vec<(u32, Vec<u64>)> {
        CAPTURED
            .iter()
            .filter_map(|&fourcc| {
                let modifiers = self.modifiers(format(fourcc)?);
                (!modifiers.is_empty()).then_some((fourcc, modifiers))
            })
            .collect()
    }

    /// The modifiers of one plane that `format` is sampled in, as an
    /// imported DMA-BUF.
    fn modifiers(&self, format: vk::Format) -> Vec<u64> {
        // SAFETY: queries of the physical device, with the lists' lengths
        // asked first and storage of that length given after.
        unsafe {
            let mut list = vk::DrmFormatModifierPropertiesListEXT::default();
            let mut properties = vk::FormatProperties2::builder().push_next(&mut list);
            self.instance.get_physical_device_format_properties2(
                self.physical,
                format,
                &mut properties,
            );
            let mut found = vec![
                vk::DrmFormatModifierPropertiesEXT::default();
                list.drm_format_modifier_count as usize
            ];
            list.drm_format_modifier_properties = found.as_mut_ptr();
            let mut properties = vk::FormatProperties2::builder().push_next(&mut list);
            self.instance.get_physical_device_format_properties2(
                self.physical,
                format,
                &mut properties,
            );
            found.truncate(list.drm_format_modifier_count as usize);
            found
                .iter()
                .filter(|found| {
                    found.drm_format_modifier_plane_count == 1
                        && found
                            .drm_format_modifier_tiling_features
                            .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE)
                        && self.imports(format, found.drm_format_modifier)
                })
                .map(|found| found.drm_format_modifier)
                .collect()
        }
    }

    /// Whether the driver imports a DMA-BUF of `format` at `modifier` as a
    /// sampled image.
    unsafe fn imports(&self, format: vk::Format, modifier: u64) -> bool {
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            let mut modifier_info = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::builder()
                .drm_format_modifier(modifier)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            let mut external_info = vk::PhysicalDeviceExternalImageFormatInfo::builder()
                .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
            let info = vk::PhysicalDeviceImageFormatInfo2::builder()
                .format(format)
                .type_(vk::ImageType::_2D)
                .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                .usage(vk::ImageUsageFlags::SAMPLED)
                .push_next(&mut external_info)
                .push_next(&mut modifier_info);
            let mut external = vk::ExternalImageFormatProperties::default();
            let mut properties = vk::ImageFormatProperties2::builder().push_next(&mut external);
            self.instance
                .get_physical_device_image_format_properties2(self.physical, &info, &mut properties)
                .is_ok()
                && external
                    .external_memory_properties
                    .external_memory_features
                    .contains(vk::ExternalMemoryFeatureFlags::IMPORTABLE)
        }
    }
}
