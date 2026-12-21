//! The Vulkan device of one render node, with a queue that encodes video
//! and one that computes.

use std::{ffi::CStr, os::unix::fs::MetadataExt, sync::Arc};

use anyhow::{Context as _, Result, anyhow, bail};
use vulkanalia::{
    Device, Entry, Instance,
    loader::{LIBRARY, LibloadingLoader},
    prelude::v1_3::*,
    vk,
};

use crate::{VideoCodec, linux::nodes::RenderNode};

/// The codecs the encoder drives, best first, with the extension and the
/// codec operation each needs.
pub(super) const CODECS: [(
    VideoCodec,
    vk::ExtensionName,
    vk::VideoCodecOperationFlagsKHR,
); 1] = [(
    VideoCodec::H264,
    vk::KHR_VIDEO_ENCODE_H264_EXTENSION.name,
    vk::VideoCodecOperationFlagsKHR::ENCODE_H264,
)];

/// Extensions every context needs, to import and export DMA-BUFs.
const NEEDED: [vk::ExtensionName; 3] = [
    vk::KHR_EXTERNAL_MEMORY_FD_EXTENSION.name,
    vk::EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION.name,
    vk::EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION.name,
];

/// Extensions an encoder needs besides.
const VIDEO: [vk::ExtensionName; 2] = [
    vk::KHR_VIDEO_QUEUE_EXTENSION.name,
    vk::KHR_VIDEO_ENCODE_QUEUE_EXTENSION.name,
];

/// What a context is opened for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Want {
    /// Encoding this codec, or every codec here the device encodes.
    Encode(Option<VideoCodec>),
    /// Making pictures to share, as tests do: no video queue.
    #[cfg(all(any(test, feature = "fixtures"), feature = "vaapi"))]
    Pictures,
}

/// A Vulkan device, its two queues and what it encodes. Everything made on
/// it holds it in an [`Arc`], so it outlives them.
pub(super) struct Context {
    // Kept loaded while the instance lives.
    _entry: Entry,
    pub instance: Instance,
    pub physical: vk::PhysicalDevice,
    pub device: Device,
    pub encode_family: u32,
    pub compute_family: u32,
    pub encode_queue: vk::Queue,
    pub compute_queue: vk::Queue,
    /// Whether ownership of an imported buffer is taken from the foreign
    /// queue family that made it, which needs VK_EXT_queue_family_foreign.
    pub foreign: u32,
    pub memory: vk::PhysicalDeviceMemoryProperties,
    /// The device's name, as the Stream tab shows the engine.
    pub name: String,
    codecs: Vec<VideoCodec>,
}

impl Context {
    /// The device of `node`, set up for what's `wanted`.
    pub fn open(node: &RenderNode, wanted: Want) -> Result<Arc<Self>> {
        let numbers = numbers(node)?;
        // SAFETY: the instance is destroyed here, or kept in the context
        // with the loader it came from.
        unsafe {
            let (entry, instance) = instance()?;
            match pick(&instance, numbers, wanted) {
                Ok(Some(found)) => Self::finish(entry, instance, found),
                Ok(None) => {
                    instance.destroy_instance(None);
                    bail!("Vulkan has no video encoder for {}", node.label())
                }
                Err(error) => {
                    instance.destroy_instance(None);
                    Err(error)
                }
            }
        }
    }

    /// The codecs this device was set up for, best first.
    pub fn codecs(&self) -> Vec<VideoCodec> {
        self.codecs.clone()
    }

    /// A memory type of `bits` with `flags`.
    pub fn memory_type(&self, bits: u32, flags: vk::MemoryPropertyFlags) -> Result<u32> {
        (0..self.memory.memory_type_count)
            .find(|&index| {
                bits & (1 << index) != 0
                    && self.memory.memory_types[index as usize]
                        .property_flags
                        .contains(flags)
            })
            .ok_or_else(|| anyhow!("Vulkan has no memory of {flags:?} for this"))
    }

    /// Makes the device from what [`pick`] found.
    unsafe fn finish(entry: Entry, instance: Instance, found: Found) -> Result<Arc<Self>> {
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            let priorities = [1.0];
            let mut queues = vec![
                vk::DeviceQueueCreateInfo::builder()
                    .queue_family_index(found.encode_family)
                    .queue_priorities(&priorities)
                    .build(),
            ];
            if found.compute_family != found.encode_family {
                queues.push(
                    vk::DeviceQueueCreateInfo::builder()
                        .queue_family_index(found.compute_family)
                        .queue_priorities(&priorities)
                        .build(),
                );
            }
            let extensions: Vec<*const i8> =
                found.extensions.iter().map(|name| name.as_ptr()).collect();
            let mut features13 =
                vk::PhysicalDeviceVulkan13Features::builder().synchronization2(true);
            let mut features12 =
                vk::PhysicalDeviceVulkan12Features::builder().host_query_reset(true);
            let info = vk::DeviceCreateInfo::builder()
                .queue_create_infos(&queues)
                .enabled_extension_names(&extensions)
                .push_next(&mut features13)
                .push_next(&mut features12);
            let device = match instance.create_device(found.physical, &info, None) {
                Ok(device) => device,
                Err(error) => {
                    instance.destroy_instance(None);
                    bail!("Vulkan made no device on {}: {error}", found.name);
                }
            };
            let memory = instance.get_physical_device_memory_properties(found.physical);
            Ok(Arc::new(Self {
                encode_queue: device.get_device_queue(found.encode_family, 0),
                compute_queue: device.get_device_queue(found.compute_family, 0),
                _entry: entry,
                physical: found.physical,
                encode_family: found.encode_family,
                compute_family: found.compute_family,
                foreign: found.foreign,
                memory,
                name: found.name,
                codecs: found.codecs,
                device,
                instance,
            }))
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: everything made on the device holds this context, so it
        // has all been destroyed by now.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// Whether `node` is an integrated GPU, which reads system memory only:
/// it can't take buffers a discrete GPU made in its own. Its import of one
/// succeeds; the kernel refuses the first submission that reads it, after
/// retrying for seconds, and the device is lost.
pub fn integrated(node: &RenderNode) -> Result<bool> {
    let numbers = numbers(node)?;
    // SAFETY: the instance is made, asked and destroyed here, and the
    // loader outlives it.
    unsafe {
        let (_entry, instance) = instance()?;
        let found = (|| {
            for physical in instance.enumerate_physical_devices()? {
                if let Some(properties) = properties(&instance, physical, numbers)? {
                    return Ok(Some(properties.device_type));
                }
            }
            Ok::<_, anyhow::Error>(None)
        })();
        instance.destroy_instance(None);
        match found? {
            Some(kind) => Ok(kind == vk::PhysicalDeviceType::INTEGRATED_GPU),
            None => bail!("Vulkan has no device for {}", node.label()),
        }
    }
}

/// The major and minor numbers of `node`'s device file.
fn numbers(node: &RenderNode) -> Result<(i64, i64)> {
    let rdev = std::fs::metadata(&node.path)
        .with_context(|| format!("no render node at {}", node.path.display()))?
        .rdev();
    let major = ((rdev >> 8) & 0xfff) | ((rdev >> 32) & !0xfff);
    let minor = (rdev & 0xff) | ((rdev >> 12) & !0xff);
    Ok((major as i64, minor as i64))
}

/// The system's Vulkan loader and an instance of it, which the caller
/// destroys before the loader goes.
unsafe fn instance() -> Result<(Entry, Instance)> {
    // SAFETY: libvulkan is the system's Vulkan loader; its functions are
    // called as the spec gives them.
    unsafe {
        let loader =
            LibloadingLoader::new(LIBRARY).map_err(|error| anyhow!("no Vulkan loader: {error}"))?;
        let entry = Entry::new(loader).map_err(|error| anyhow!("no Vulkan loader: {error}"))?;
        let application = vk::ApplicationInfo::builder()
            .application_name(b"Icebreak\0")
            .api_version(vk::make_version(1, 3, 0));
        let instance = entry
            .create_instance(
                &vk::InstanceCreateInfo::builder().application_info(&application),
                None,
            )
            .context("Vulkan made no instance")?;
        Ok((entry, instance))
    }
}

/// `physical`'s properties if its render node is `node`, with the
/// extensions it offers.
unsafe fn properties(
    instance: &Instance,
    physical: vk::PhysicalDevice,
    node: (i64, i64),
) -> Result<Option<vk::PhysicalDeviceProperties>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let offered = instance.enumerate_device_extension_properties(physical, None)?;
        if !offered
            .iter()
            .any(|offer| offer.extension_name == vk::EXT_PHYSICAL_DEVICE_DRM_EXTENSION.name)
        {
            return Ok(None);
        }
        let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
        let mut properties = vk::PhysicalDeviceProperties2 {
            next: (&raw mut drm).cast(),
            ..Default::default()
        };
        instance.get_physical_device_properties2(physical, &mut properties);
        let matches = drm.has_render != 0 && (drm.render_major, drm.render_minor) == node;
        Ok(matches.then_some(properties.properties))
    }
}

/// The device [`pick`] chose, and how.
struct Found {
    physical: vk::PhysicalDevice,
    name: String,
    encode_family: u32,
    compute_family: u32,
    foreign: u32,
    extensions: Vec<vk::ExtensionName>,
    codecs: Vec<VideoCodec>,
}

/// The device whose render node is `node`, if it does what's `wanted`: for
/// encoding, a queue that encodes the codec, or any codec here when none is
/// asked for.
unsafe fn pick(instance: &Instance, node: (i64, i64), wanted: Want) -> Result<Option<Found>> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        for physical in instance.enumerate_physical_devices()? {
            let Some(properties) = properties(instance, physical, node)? else {
                continue;
            };
            let offered = instance.enumerate_device_extension_properties(physical, None)?;
            let has = |name: &vk::ExtensionName| {
                offered.iter().any(|offer| offer.extension_name == *name)
            };
            let name = CStr::from_ptr(properties.device_name.as_ptr())
                .to_string_lossy()
                .into_owned();
            if !NEEDED.iter().all(&has) {
                return Ok(None);
            }
            let families = queue_families(instance, physical);
            let Some(compute_family) = families
                .iter()
                .position(|(flags, _)| flags.contains(vk::QueueFlags::COMPUTE))
            else {
                return Ok(None);
            };
            let mut codecs = Vec::new();
            let mut extensions: Vec<vk::ExtensionName> = NEEDED.to_vec();
            let mut encode_family = None;
            let codec = match wanted {
                #[cfg(all(any(test, feature = "fixtures"), feature = "vaapi"))]
                Want::Pictures => {
                    encode_family = Some(compute_family);
                    None
                }
                Want::Encode(codec) if VIDEO.iter().all(&has) => {
                    extensions.extend(VIDEO);
                    Some(codec)
                }
                Want::Encode(_) => return Ok(None),
            };
            for (candidate, extension, operation) in CODECS.into_iter().filter(|_| codec.is_some())
            {
                if codec.flatten().is_some_and(|codec| codec != candidate) || !has(&extension) {
                    continue;
                }
                let Some(family) = families.iter().position(|(flags, operations)| {
                    flags.contains(vk::QueueFlags::VIDEO_ENCODE_KHR)
                        && operations.contains(operation)
                }) else {
                    continue;
                };
                if encode_family.is_some_and(|chosen| chosen != family) {
                    continue;
                }
                encode_family = Some(family);
                codecs.push(candidate);
                extensions.push(extension);
            }
            let Some(encode_family) = encode_family else {
                return Ok(None);
            };
            let foreign = if has(&vk::EXT_QUEUE_FAMILY_FOREIGN_EXTENSION.name) {
                extensions.push(vk::EXT_QUEUE_FAMILY_FOREIGN_EXTENSION.name);
                vk::QUEUE_FAMILY_FOREIGN_EXT
            } else {
                vk::QUEUE_FAMILY_EXTERNAL
            };
            return Ok(Some(Found {
                physical,
                name,
                encode_family: encode_family as u32,
                compute_family: compute_family as u32,
                foreign,
                extensions,
                codecs,
            }));
        }
        Ok(None)
    }
}

/// Each queue family's flags and the video codec operations it does.
unsafe fn queue_families(
    instance: &Instance,
    physical: vk::PhysicalDevice,
) -> Vec<(vk::QueueFlags, vk::VideoCodecOperationFlagsKHR)> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let get = instance
            .commands()
            .get_physical_device_queue_family_properties2;
        let mut count = 0;
        get(physical, &mut count, std::ptr::null_mut());
        let mut video = vec![vk::QueueFamilyVideoPropertiesKHR::default(); count as usize];
        let mut properties: Vec<vk::QueueFamilyProperties2> = video
            .iter_mut()
            .map(|video| vk::QueueFamilyProperties2 {
                next: (video as *mut vk::QueueFamilyVideoPropertiesKHR).cast(),
                ..Default::default()
            })
            .collect();
        get(physical, &mut count, properties.as_mut_ptr());
        properties
            .iter()
            .zip(&video)
            .map(|(properties, video)| {
                (
                    properties.queue_family_properties.queue_flags,
                    video.video_codec_operations,
                )
            })
            .collect()
    }
}
