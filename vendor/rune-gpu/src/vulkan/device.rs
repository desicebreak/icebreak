//! Direct Vulkan logical device (`VulkanDevice`), `DeviceKey`, per-subresource image access
//! tracking (`ImageAccessState`), concrete textures/views with cycle-free retirement (P1-4),
//! extension dependency gating (P1-9), and external dmabuf / AHardwareBuffer raw import.

use core::ffi::{CStr, c_char};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use super::vk_ffi as vk;

use super::{VulkanError, check_same_device, lock_unpoison};
use super::allocator::{AllocationKind, AllocatorStats, MemoryClass, VulkanAllocator};
use super::buffer::{UploadRing, VulkanBuffer};
use super::command::{CommandPoolRecycler, VulkanCommandEncoder, VulkanCommandPool};
use super::descriptors::{
    DescriptorArena, VulkanBindGroup, VulkanBindGroupEntry, VulkanBindGroupLayout,
    VulkanPipelineLayout, VulkanSampler, VulkanTextureView,
};
use super::instance::{VulkanAdapter, VulkanInstanceShared, VulkanPhysicalProperties, collect_device_extensions};
use super::pipeline::{
    ComputePipelineDesc, RenderPassKey, RenderPipelineDesc, ShaderError, VulkanComputePipeline,
    VulkanPipelineCache, VulkanRenderPipeline, VulkanShaderModule,
};
use super::sync::{VulkanQueue, VulkanSync};
use crate::error_hub::{DeviceLostCallback, ErrorHub, ErrorScopeGuard, UncapturedErrorHandler};
pub use crate::types::DeviceKey;
use crate::types::{
    AdapterInfo, BindGroupLayoutEntry, BufferDescriptor, DeviceDescriptor, DeviceLostReason,
    ErrorFilter, ExternalTextureDescriptor, Features, InternalCounters, Label, Limits,
    PollStatus, PollType, QuerySetDescriptor, SamplerDescriptor,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};

/// Tracked layout, stage, and access mask for one `(mip, layer)` image subresource (P1-1, P1-2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageAccessState {
    pub layout: vk::ImageLayout,
    pub stage: vk::PipelineStageFlags,
    pub access: vk::AccessFlags,
}

impl ImageAccessState {
    pub const UNDEFINED: Self = Self {
        layout: vk::ImageLayout::UNDEFINED,
        stage: vk::PipelineStageFlags::TOP_OF_PIPE,
        access: vk::AccessFlags::empty(),
    };
    pub const GENERAL: Self = Self {
        layout: vk::ImageLayout::GENERAL,
        stage: vk::PipelineStageFlags::ALL_COMMANDS,
        access: vk::AccessFlags::MEMORY_WRITE,
    };

    #[must_use]
    pub const fn has_write_access(self) -> bool {
        let write_bits = vk::AccessFlags::TRANSFER_WRITE.as_raw()
            | vk::AccessFlags::COLOR_ATTACHMENT_WRITE.as_raw()
            | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw()
            | vk::AccessFlags::SHADER_WRITE.as_raw()
            | vk::AccessFlags::MEMORY_WRITE.as_raw()
            | vk::AccessFlags::HOST_WRITE.as_raw();
        (self.access.as_raw() & write_bits) != 0
    }
}

#[must_use]
pub fn supports_dedicated_allocation(
    enabled_extensions: &[&CStr],
    instance_api_version: u32,
    device_api_version: u32,
) -> bool {
    enabled_extensions.contains(&vk::KHR_DEDICATED_ALLOCATION_NAME)
        || (instance_api_version >= vk::API_VERSION_1_1 && device_api_version >= vk::API_VERSION_1_1)
}

pub(crate) const MAX_FRAMEBUFFER_ATTACHMENTS: usize = 17;
const MAX_CACHED_FRAMEBUFFERS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FramebufferKey {
    pub(crate) render_pass: vk::RenderPass,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) attachment_count: u8,
    pub(crate) attachments: [vk::ImageView; MAX_FRAMEBUFFER_ATTACHMENTS],
}

impl FramebufferKey {
    pub(crate) fn new(
        render_pass: vk::RenderPass,
        width: u32,
        height: u32,
        views: &[vk::ImageView],
    ) -> Self {
        debug_assert!(views.len() <= MAX_FRAMEBUFFER_ATTACHMENTS);
        let mut attachments = [vk::ImageView::null(); MAX_FRAMEBUFFER_ATTACHMENTS];
        let count = views.len().min(MAX_FRAMEBUFFER_ATTACHMENTS);
        attachments[..count].copy_from_slice(&views[..count]);
        Self {
            render_pass,
            width,
            height,
            attachment_count: count as u8,
            attachments,
        }
    }

    #[inline]
    pub(crate) fn contains_view(&self, view: vk::ImageView) -> bool {
        self.attachments[..self.attachment_count as usize].contains(&view)
    }
}

/// Cycle-free cached `VkFramebuffer` kept alive across command recording and evicted safely.
pub(crate) struct CachedFramebuffer {
    shared: Weak<VulkanDeviceShared>,
    pub(crate) raw: vk::Framebuffer,
    last_used_serial: AtomicU64,
    destroyed_directly: AtomicBool,
}

impl CachedFramebuffer {
    #[inline]
    pub(crate) fn mark_used(&self, serial: u64) {
        self.last_used_serial.fetch_max(serial, Ordering::AcqRel);
    }
}

impl Drop for CachedFramebuffer {
    fn drop(&mut self) {
        if self.destroyed_directly.load(Ordering::Acquire) {
            return;
        }
        if let Some(shared) = self.shared.upgrade() {
            let used = self.last_used_serial.load(Ordering::Acquire);
            shared
                .sync
                .retire_at(&shared, used, super::sync::RetainedObject::Framebuffer(self.raw));
        }
    }
}

#[derive(Default)]
struct FramebufferCacheState {
    entries: HashMap<FramebufferKey, (Arc<CachedFramebuffer>, u64)>,
    tick: u64,
}

/// Bounded LRU cache of `VkFramebuffer` handles keyed by render pass, extent, and image views.
#[derive(Default)]
pub(crate) struct FramebufferCache {
    state: Mutex<FramebufferCacheState>,
}

impl FramebufferCache {
    pub(crate) fn get_or_create(
        &self,
        shared: &Arc<VulkanDeviceShared>,
        key: FramebufferKey,
    ) -> Result<Arc<CachedFramebuffer>, VulkanError> {
        {
            let mut state = lock_unpoison(&self.state);
            state.tick = state.tick.wrapping_add(1);
            let tick = state.tick;
            if let Some((fb, last_tick)) = state.entries.get_mut(&key) {
                *last_tick = tick;
                return Ok(Arc::clone(fb));
            }
        }
        let attachments = &key.attachments[..key.attachment_count as usize];
        let fb_info = vk::FramebufferCreateInfo {
            render_pass: key.render_pass,
            attachment_count: attachments.len() as u32,
            p_attachments: attachments.as_ptr(),
            width: key.width,
            height: key.height,
            layers: 1,
            ..Default::default()
        };
        // SAFETY: `key.render_pass` and every `VkImageView` in `attachments` are live on `shared.raw`.
        let raw = unsafe { shared.raw.create_framebuffer(&fb_info) }
            .map_err(|e| VulkanError::from_vk("vkCreateFramebuffer", e))?;
        let candidate = Arc::new(CachedFramebuffer {
            shared: Arc::downgrade(shared),
            raw,
            last_used_serial: AtomicU64::new(0),
            destroyed_directly: AtomicBool::new(false),
        });
        let (result, evicted, duplicate) = {
            let mut state = lock_unpoison(&self.state);
            state.tick = state.tick.wrapping_add(1);
            let tick = state.tick;
            if let Some((existing, last_tick)) = state.entries.get_mut(&key) {
                *last_tick = tick;
                (Arc::clone(existing), None, Some(candidate))
            } else {
                let evicted = if state.entries.len() >= MAX_CACHED_FRAMEBUFFERS {
                    state
                        .entries
                        .iter()
                        .min_by_key(|(_, (_, t))| *t)
                        .map(|(k, _)| *k)
                        .and_then(|oldest| state.entries.remove(&oldest))
                        .map(|(fb, _)| fb)
                } else {
                    None
                };
                state.entries.insert(key, (Arc::clone(&candidate), tick));
                (candidate, evicted, None)
            }
        };
        // Drop evicted/duplicate handles strictly outside the cache mutex.
        drop(evicted);
        drop(duplicate);
        Ok(result)
    }

    pub(crate) fn evict_for_view(&self, view: vk::ImageView, used_serial: u64) {
        if view.is_null() {
            return;
        }
        let mut evicted = Vec::new();
        {
            let mut state = lock_unpoison(&self.state);
            if state.entries.is_empty() {
                return;
            }
            state.entries.retain(|k, (fb, _)| {
                if k.contains_view(view) {
                    evicted.push(Arc::clone(fb));
                    false
                } else {
                    true
                }
            });
        }
        for fb in evicted {
            fb.mark_used(used_serial);
            drop(fb);
        }
    }

    pub(crate) fn evict_for_views(&self, views: &[vk::ImageView], used_serial: u64) {
        if views.is_empty() {
            return;
        }
        let mut evicted = Vec::new();
        {
            let mut state = lock_unpoison(&self.state);
            if state.entries.is_empty() {
                return;
            }
            state.entries.retain(|k, (fb, _)| {
                if views.iter().any(|&v| !v.is_null() && k.contains_view(v)) {
                    evicted.push(Arc::clone(fb));
                    false
                } else {
                    true
                }
            });
        }
        for fb in evicted {
            fb.mark_used(used_serial);
            drop(fb);
        }
    }

    pub(crate) fn destroy_all(&self, raw: &vk::Device) {
        let drained: Vec<Arc<CachedFramebuffer>> = lock_unpoison(&self.state)
            .entries
            .drain()
            .map(|(_, (fb, _))| fb)
            .collect();
        for fb in drained {
            fb.destroyed_directly.store(true, Ordering::Release);
            // SAFETY: called during `VulkanDeviceShared::drop` after queue idle / `sync.shutdown`.
            unsafe { raw.destroy_framebuffer(fb.raw) };
        }
    }
}

/// Vulkan `VkImageBlit` layout matching the C specification for `vkCmdBlitImage`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct VkImageBlit {
    pub(crate) src_subresource: vk::ImageSubresourceLayers,
    pub(crate) src_offsets: [vk::Offset3D; 2],
    pub(crate) dst_subresource: vk::ImageSubresourceLayers,
    pub(crate) dst_offsets: [vk::Offset3D; 2],
}

/// Device-level `vkCmdBlitImage` function pointer resolved via `vkGetDeviceProcAddr`.
pub(crate) type PfnVkCmdBlitImage = unsafe extern "system" fn(
    command_buffer: vk::CommandBuffer,
    src_image: vk::Image,
    src_image_layout: vk::ImageLayout,
    dst_image: vk::Image,
    dst_image_layout: vk::ImageLayout,
    region_count: u32,
    p_regions: *const VkImageBlit,
    filter: vk::Filter,
);

fn load_cmd_blit_image(instance: &vk::Instance, raw: &vk::Device) -> Option<PfnVkCmdBlitImage> {
    // SAFETY: `libvulkan` is already resident via `VulkanInstanceShared::entry`.
    let lib = unsafe {
        vk::DynLib::open(c"libvulkan.so.1", libc::RTLD_LAZY | libc::RTLD_LOCAL)
            .or_else(|| vk::DynLib::open(c"libvulkan.so", libc::RTLD_LAZY | libc::RTLD_LOCAL))
    }?;
    // SAFETY: `vkGetInstanceProcAddr` is the mandatory Vulkan loader bootstrap symbol.
    let raw_gipa = unsafe { lib.sym(c"vkGetInstanceProcAddr") }?;
    // SAFETY: `raw_gipa` has signature `vk::PFN_vkGetInstanceProcAddr`.
    let gipa: vk::PFN_vkGetInstanceProcAddr = unsafe { core::mem::transmute(raw_gipa) };
    // SAFETY: `instance.handle()` is a live `VkInstance`.
    let raw_gdpa = unsafe { gipa(instance.handle(), c"vkGetDeviceProcAddr".as_ptr()) }?;
    // SAFETY: `vkGetDeviceProcAddr` has signature `vk::PFN_vkGetDeviceProcAddr`.
    let gdpa: vk::PFN_vkGetDeviceProcAddr = unsafe { core::mem::transmute(raw_gdpa) };
    // SAFETY: `raw.handle()` is a live `VkDevice` handle.
    let pfn = unsafe { gdpa(raw.handle(), c"vkCmdBlitImage".as_ptr()) }?;
    // SAFETY: `vkCmdBlitImage` matches `PfnVkCmdBlitImage`.
    Some(unsafe { core::mem::transmute(pfn) })
}

/// Shared Vulkan logical device state (zero `Arc` cycle with `sync::retained`, P1-4).
pub struct VulkanDeviceShared {
    pub key: DeviceKey,
    pub instance: Arc<VulkanInstanceShared>,
    pub physical_device: vk::PhysicalDevice,
    pub raw: vk::Device,
    pub graphics_queue: vk::Queue,
    pub graphics_queue_family: u32,
    pub physical_properties: VulkanPhysicalProperties,
    pub enabled_extensions: Vec<&'static CStr>,
    pub has_dedicated_allocation: bool,
    pub has_incremental_present: bool,
    pub has_display_timing: bool,
    pub has_sampler_ycbcr_conversion: bool,
    pub has_queue_family_foreign: bool,
    pub has_external_semaphore_fd: bool,
    pub has_external_memory_dma_buf: bool,
    pub has_image_drm_format_modifier: bool,
    pub has_android_hardware_buffer: bool,
    pub has_dual_src_blend: bool,
    pub has_independent_blend: bool,
    pub has_descriptor_indexing: bool,
    pub has_descriptor_binding_partially_bound: bool,
    pub has_extended_usage: bool,
    pub has_image_format_list: bool,

    hardware_lost: AtomicBool,
    error_gen: AtomicU64,
    pub(crate) adapter_info: AdapterInfo,
    pub(crate) features: Features,
    pub(crate) limits: Limits,
    pub(crate) error_hub: Arc<ErrorHub>,
    pub(crate) counters: super::query::VulkanCounters,
    /// Active acquired swapchain frames keyed by swapchain `VkImage`, shared between `Surface`,
    /// `Device`, and `Queue` so unrelated submits never consume another surface's sync (P0-2).
    pub(crate) active_surfaces: Mutex<HashMap<vk::Image, Arc<Mutex<Option<super::swapchain::VulkanSurfaceTexture>>>>>,
    pub(crate) queue_lock: Mutex<()>,
    pub(crate) submit_lock: Mutex<()>,
    pub(crate) allocator: VulkanAllocator,
    pub(crate) render_pass_cache: Mutex<HashMap<RenderPassKey, vk::RenderPass>>,
    pub(crate) framebuffer_cache: FramebufferCache,
    pub(crate) cmd_blit_image: Option<PfnVkCmdBlitImage>,
    pub(crate) blit_linear_formats: Mutex<HashMap<vk::Format, bool>>,
    pub(crate) command_pools: CommandPoolRecycler,
    pub(crate) descriptor_arena: DescriptorArena,
    pub(crate) upload_ring: UploadRing,
    pub(crate) pending_uploads: Mutex<super::sync::PendingUploadBatch>,
    pub(crate) pending_init_textures: Mutex<Vec<Weak<VulkanTextureInner>>>,
    pub(crate) sync: VulkanSync,
}

impl VulkanDeviceShared {
    /// API-visible device loss (true on either hardware `VK_ERROR_DEVICE_LOST` or after
    /// logical `destroy()` + `poll()`).
    #[inline] #[must_use] pub fn is_lost(&self) -> bool {
        self.hardware_lost.load(Ordering::Acquire) || self.error_hub.is_lost()
    }
    /// True ONLY on actual hardware `VK_ERROR_DEVICE_LOST` (NOT logical `destroy()`), so
    /// retirement and shutdown continue waiting for in-flight GPU work after `device.destroy()`.
    #[inline] #[must_use] pub fn is_hardware_lost(&self) -> bool {
        self.hardware_lost.load(Ordering::Acquire)
    }
    /// Marks hardware device loss WITHOUT invoking user callbacks (safe to call while holding
    /// internal sync/submit locks; follow with `notify_hardware_lost` after releasing all locks).
    #[inline] pub fn mark_hardware_lost_locked(&self) {
        self.hardware_lost.store(true, Ordering::Release);
        self.error_gen.fetch_add(1, Ordering::AcqRel);
    }
    /// Delivers the hardware device-lost callback strictly outside internal sync/submit locks.
    #[inline] pub fn notify_hardware_lost(&self) {
        self.hardware_lost.store(true, Ordering::Release);
        self.error_hub.mark_lost_now(DeviceLostReason::Unknown, "Vulkan device lost");
    }
    /// Marks hardware device loss and notifies listeners (caller MUST NOT hold internal sync locks).
    #[inline] pub fn mark_lost(&self) {
        self.mark_hardware_lost_locked();
        self.notify_hardware_lost();
    }
    #[inline] #[must_use] pub fn error_gen(&self) -> u64 {
        self.error_gen.load(Ordering::Acquire).saturating_add(self.error_hub.error_gen())
    }
    #[inline] pub fn record_error(&self) { self.error_gen.fetch_add(1, Ordering::AcqRel); }

    pub(crate) fn recycle_command_pool(&self, pool: VulkanCommandPool) {
        self.command_pools.recycle(&self.raw, pool);
    }

    pub(crate) fn evict_framebuffers_for_view(&self, view: vk::ImageView, used_serial: u64) {
        self.framebuffer_cache.evict_for_view(view, used_serial);
    }

    pub(crate) fn evict_framebuffers_for_views(&self, views: &[vk::ImageView], used_serial: u64) {
        self.framebuffer_cache.evict_for_views(views, used_serial);
    }

    /// Returns `true` when `format` supports linear `vkCmdBlitImage` in optimal tiling
    /// (`BLIT_SRC | BLIT_DST | SAMPLED_IMAGE_FILTER_LINEAR | TRANSFER_SRC`) and `vkCmdBlitImage`
    /// was loaded on this device.
    pub(crate) fn supports_linear_blit(&self, format: vk::Format) -> bool {
        if self.cmd_blit_image.is_none() || !self.instance.raw.has_props2() {
            return false;
        }
        if let Some(&cached) = lock_unpoison(&self.blit_linear_formats).get(&format) {
            return cached;
        }
        // VK_FORMAT_FEATURE_BLIT_SRC_BIT (0x0400) | VK_FORMAT_FEATURE_BLIT_DST_BIT (0x0800)
        // | VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT (0x1000)
        // | VK_FORMAT_FEATURE_TRANSFER_SRC_BIT (0x4000)
        // | VK_FORMAT_FEATURE_TRANSFER_DST_BIT (0x8000).
        const REQUIRED_RAW: u32 =
            0x0000_0400 | 0x0000_0800 | 0x0000_1000 | 0x0000_4000 | 0x0000_8000;
        let required = vk::FormatFeatureFlags::from_raw(REQUIRED_RAW);
        let mut props = vk::FormatProperties2::default();
        // SAFETY: `self.physical_device` is a live physical device on `self.instance.raw` and
        // `has_props2()` was checked above.
        unsafe {
            self.instance.raw.get_physical_device_format_properties2(
                self.physical_device,
                format,
                &mut props,
            );
        }
        let supported = props.format_properties.optimal_tiling_features.contains(required);
        lock_unpoison(&self.blit_linear_formats).insert(format, supported);
        supported
    }
}

impl Drop for VulkanDeviceShared {
    fn drop(&mut self) {
        lock_unpoison(&self.pending_uploads).discard_all();
        lock_unpoison(&self.pending_init_textures).clear();
        if !self.sync.shutdown(self) {
            // Non-device-loss idle wait failure: conservatively leak the parent `VkInstance` ref
            // and skip destroying child pools/allocations/`VkDevice` while live children may run.
            core::mem::forget(Arc::clone(&self.instance));
            return;
        }
        self.upload_ring.destroy_all(&self.raw, &self.allocator);
        self.descriptor_arena.destroy_all(&self.raw);
        self.command_pools.destroy_all(&self.raw);
        self.framebuffer_cache.destroy_all(&self.raw);
        let rps: Vec<vk::RenderPass> = lock_unpoison(&self.render_pass_cache).drain().map(|(_, rp)| rp).collect();
        for rp in rps {
            // SAFETY: all pipelines, framebuffers, and command pools are already destroyed.
            unsafe { self.raw.destroy_render_pass(rp) };
        }
        self.allocator.destroy_all(&self.raw);
        // SAFETY: zero child objects remain live when `VulkanDeviceShared` drops.
        unsafe { self.raw.destroy_device() };
    }
}

/// Concrete direct Vulkan logical device handle.
#[derive(Clone)]
pub struct VulkanDevice {
    pub(crate) shared: Arc<VulkanDeviceShared>,
}

impl VulkanDevice {
    pub(crate) fn open(
        adapter: &VulkanAdapter,
        _desc: &DeviceDescriptor<Label<'_>>,
    ) -> Result<(Self, VulkanQueue), VulkanError> {
        let enabled_extensions = collect_device_extensions(adapter);
        let dev_ver = adapter.device_api_version;
        let inst_ver = adapter.instance.api_version;

        // SAFETY: `adapter.physical_device` is valid on `adapter.instance.raw`.
        let sup_v10 = unsafe { adapter.instance.raw.get_physical_device_features(adapter.physical_device) };
        let enabled_v10 = vk::PhysicalDeviceFeatures {
            dual_src_blend: sup_v10.dual_src_blend,
            independent_blend: sup_v10.independent_blend,
            sampler_anisotropy: sup_v10.sampler_anisotropy,
            image_cube_array: sup_v10.image_cube_array,
            depth_clamp: sup_v10.depth_clamp,
            fill_mode_non_solid: sup_v10.fill_mode_non_solid,
            fragment_stores_and_atomics: sup_v10.fragment_stores_and_atomics,
            vertex_pipeline_stores_and_atomics: sup_v10.vertex_pipeline_stores_and_atomics,
            shader_clip_distance: sup_v10.shader_clip_distance,
            ..Default::default()
        };

        let can_f2 = adapter.instance.raw.has_props2();
        let can_ycbcr = dev_ver >= vk::API_VERSION_1_1 || enabled_extensions.contains(&vk::KHR_SAMPLER_YCBCR_CONVERSION_NAME);
        let can_timeline = dev_ver >= vk::API_VERSION_1_2 || enabled_extensions.contains(&vk::KHR_TIMELINE_SEMAPHORE_NAME);
        let can_indexing = dev_ver >= vk::API_VERSION_1_2 || enabled_extensions.contains(&vk::EXT_DESCRIPTOR_INDEXING_NAME);

        let mut q_ycbcr = vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default();
        let mut q_timeline = vk::PhysicalDeviceTimelineSemaphoreFeatures::default();
        let mut q_indexing = vk::PhysicalDeviceDescriptorIndexingFeatures::default();

        if can_f2 {
            let mut f2 = vk::PhysicalDeviceFeatures2::default();
            // SAFETY: chained feature query structs have Vulkan headers and stay live across the query.
            unsafe {
                if can_ycbcr { vk::push_next(&mut f2, &mut q_ycbcr); }
                if can_timeline { vk::push_next(&mut f2, &mut q_timeline); }
                if can_indexing { vk::push_next(&mut f2, &mut q_indexing); }
                adapter.instance.raw.get_physical_device_features2(adapter.physical_device, &mut f2);
            }
        }

        let has_ycbcr = can_ycbcr && q_ycbcr.sampler_ycbcr_conversion == vk::TRUE;
        let has_timeline = can_timeline && q_timeline.timeline_semaphore == vk::TRUE;
        let has_partially_bound = can_indexing && q_indexing.descriptor_binding_partially_bound == vk::TRUE;
        let has_indexing = can_indexing
            && (has_partially_bound || q_indexing.runtime_descriptor_array == vk::TRUE);

        let mut en_ycbcr = vk::PhysicalDeviceSamplerYcbcrConversionFeatures {
            sampler_ycbcr_conversion: vk::Bool32::from(has_ycbcr),
            ..Default::default()
        };
        let mut en_timeline = vk::PhysicalDeviceTimelineSemaphoreFeatures {
            timeline_semaphore: vk::Bool32::from(has_timeline),
            ..Default::default()
        };
        let mut en_indexing = vk::PhysicalDeviceDescriptorIndexingFeatures {
            descriptor_binding_partially_bound: vk::Bool32::from(has_partially_bound),
            runtime_descriptor_array: q_indexing.runtime_descriptor_array,
            shader_sampled_image_array_non_uniform_indexing: q_indexing.shader_sampled_image_array_non_uniform_indexing,
            ..Default::default()
        };

        let priorities = [1.0f32];
        let queue_infos = [vk::DeviceQueueCreateInfo {
            queue_family_index: adapter.graphics_queue_family,
            queue_count: priorities.len() as u32,
            p_queue_priorities: priorities.as_ptr(),
            ..Default::default()
        }];
        let ext_ptrs: Vec<*const c_char> = enabled_extensions.iter().map(|c| c.as_ptr()).collect();

        let mut create_info = vk::DeviceCreateInfo {
            queue_create_info_count: queue_infos.len() as u32,
            p_queue_create_infos: queue_infos.as_ptr(),
            enabled_extension_count: ext_ptrs.len() as u32,
            pp_enabled_extension_names: ext_ptrs.as_ptr(),
            p_enabled_features: &enabled_v10,
            ..Default::default()
        };
        // SAFETY: chained feature structs have Vulkan headers and stay live across `vkCreateDevice`.
        unsafe {
            if has_ycbcr { vk::push_next(&mut create_info, &mut en_ycbcr); }
            if has_timeline { vk::push_next(&mut create_info, &mut en_timeline); }
            if has_indexing { vk::push_next(&mut create_info, &mut en_indexing); }
        }

        let dev_exts = vk::DeviceExtensions::from_enabled(&enabled_extensions);
        // SAFETY: `create_info` and all chained structs outlive `vkCreateDevice`, matching `dev_exts`.
        let raw = unsafe { adapter.instance.raw.create_device(adapter.physical_device, &create_info, dev_ver, dev_exts) }
            .map_err(|e| VulkanError::from_vk("vkCreateDevice", e))?;
        // SAFETY: queue 0 on `graphics_queue_family` was requested in `queue_infos`.
        let graphics_queue = unsafe { raw.get_device_queue(adapter.graphics_queue_family, 0) };

        let has_dedicated = supports_dedicated_allocation(&enabled_extensions, inst_ver, dev_ver);
        let use_timeline = has_timeline && raw.has_timeline_semaphore();
        let has_display_timing =
            enabled_extensions.contains(&vk::GOOGLE_DISPLAY_TIMING_NAME) && raw.has_display_timing();
        // SAFETY: `raw` is stored alongside `sync` in `VulkanDeviceShared`, and `Drop` runs
        // `sync.shutdown` before `raw.destroy_device()`.
        let sync = match unsafe { VulkanSync::new(&raw, use_timeline) } {
            Ok(s) => s,
            Err(err) => {
                // SAFETY: clean up logical device on sync initialization error.
                unsafe { raw.destroy_device() };
                return Err(err);
            }
        };
        let allocator = VulkanAllocator::new(
            adapter.memory_properties,
            adapter.physical_properties.non_coherent_atom_size,
            adapter.physical_properties.max_memory_allocation_count,
            has_dedicated,
        );

        let cmd_blit_image = load_cmd_blit_image(&adapter.instance.raw, &raw);
        let shared = Arc::new(VulkanDeviceShared {
            key: DeviceKey::next(),
            instance: Arc::clone(&adapter.instance),
            physical_device: adapter.physical_device,
            raw,
            graphics_queue,
            graphics_queue_family: adapter.graphics_queue_family,
            physical_properties: adapter.physical_properties,
            has_dedicated_allocation: has_dedicated,
            has_incremental_present: enabled_extensions.contains(&vk::KHR_INCREMENTAL_PRESENT_NAME),
            has_display_timing,
            has_sampler_ycbcr_conversion: has_ycbcr,
            has_queue_family_foreign: enabled_extensions.contains(&vk::EXT_QUEUE_FAMILY_FOREIGN_NAME),
            has_external_semaphore_fd: enabled_extensions.contains(&vk::KHR_EXTERNAL_SEMAPHORE_FD_NAME),
            has_external_memory_dma_buf: enabled_extensions.contains(&vk::EXT_EXTERNAL_MEMORY_DMA_BUF_NAME),
            has_image_drm_format_modifier: enabled_extensions.contains(&vk::EXT_IMAGE_DRM_FORMAT_MODIFIER_NAME),
            has_android_hardware_buffer: enabled_extensions.contains(&vk::ANDROID_EXTERNAL_MEMORY_ANDROID_HARDWARE_BUFFER_NAME),
            has_dual_src_blend: enabled_v10.dual_src_blend == vk::TRUE,
            has_independent_blend: enabled_v10.independent_blend == vk::TRUE,
            has_descriptor_indexing: has_indexing,
            has_descriptor_binding_partially_bound: has_partially_bound,
            has_extended_usage: dev_ver >= vk::API_VERSION_1_1,
            has_image_format_list: dev_ver >= vk::API_VERSION_1_2
                || enabled_extensions.contains(&vk::KHR_IMAGE_FORMAT_LIST_NAME),
            features: {
                let mut f = adapter.features();
                if !(enabled_extensions.contains(&vk::EXT_EXTERNAL_MEMORY_DMA_BUF_NAME)
                    && enabled_extensions.contains(&vk::KHR_EXTERNAL_MEMORY_FD_NAME))
                {
                    f.remove(Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF);
                }
                f
            },
            enabled_extensions,
            hardware_lost: AtomicBool::new(false),
            error_gen: AtomicU64::new(0),
            adapter_info: adapter.get_info(),
            limits: adapter.limits().clone(),
            error_hub: ErrorHub::new(),
            counters: super::query::VulkanCounters::default(),
            active_surfaces: Mutex::new(HashMap::new()),
            queue_lock: Mutex::new(()),
            submit_lock: Mutex::new(()),
            allocator,
            render_pass_cache: Mutex::new(HashMap::new()),
            framebuffer_cache: FramebufferCache::default(),
            cmd_blit_image,
            blit_linear_formats: Mutex::new(HashMap::new()),
            command_pools: CommandPoolRecycler::default(),
            descriptor_arena: DescriptorArena::new(),
            upload_ring: UploadRing::new(),
            pending_uploads: Mutex::new(super::sync::PendingUploadBatch::default()),
            pending_init_textures: Mutex::new(Vec::new()),
            sync,
        });

        let queue = VulkanQueue::new(Arc::clone(&shared));
        Ok((Self { shared }, queue))
    }

    #[must_use] pub fn key(&self) -> DeviceKey { self.shared.key }
    #[must_use] pub fn is_lost(&self) -> bool { self.shared.is_lost() }
    #[must_use] pub fn error_gen(&self) -> u64 { self.shared.error_gen() }
    #[must_use] pub fn physical_properties(&self) -> &VulkanPhysicalProperties { &self.shared.physical_properties }
    #[must_use] pub fn raw(&self) -> &vk::Device { &self.shared.raw }
    #[must_use] pub fn raw_vk_instance(&self) -> &vk::Instance { &self.shared.instance.raw }
    #[must_use] pub fn raw_physical_device(&self) -> vk::PhysicalDevice { self.shared.physical_device }
    #[must_use] pub fn raw_vk_device(&self) -> &vk::Device { &self.shared.raw }
    #[must_use] pub fn instance_api_version(&self) -> u32 { self.shared.instance.api_version }
    #[must_use] pub fn features(&self) -> Features { self.shared.features }
    #[must_use] pub fn limits(&self) -> Limits { self.shared.limits.clone() }
    #[must_use] pub fn adapter_info(&self) -> AdapterInfo { self.shared.adapter_info.clone() }
    #[must_use] pub fn push_error_scope(&self, filter: ErrorFilter) -> ErrorScopeGuard {
        self.shared.error_hub.push_error_scope(filter)
    }
    pub fn on_uncaptured_error(&self, handler: Arc<dyn UncapturedErrorHandler>) {
        self.shared.error_hub.on_uncaptured_error(handler);
    }
    pub fn set_device_lost_callback(&self, cb: DeviceLostCallback) {
        self.shared.error_hub.set_device_lost_callback(cb);
    }
    pub fn destroy(&self) {
        self.shared.error_hub.destroy();
    }
    #[must_use] pub fn get_internal_counters(&self) -> InternalCounters {
        self.shared.counters.snapshot()
    }
    #[must_use] pub fn graphics_queue_family(&self) -> u32 { self.shared.graphics_queue_family }
    #[must_use] pub fn uses_timeline_semaphore(&self) -> bool { self.shared.sync.uses_timeline_semaphore() }
    #[must_use] pub fn allocator_stats(&self) -> AllocatorStats { self.shared.allocator.stats() }
    #[must_use] pub fn has_incremental_present(&self) -> bool { self.shared.has_incremental_present }
    #[must_use] pub fn has_sampler_ycbcr_conversion(&self) -> bool { self.shared.has_sampler_ycbcr_conversion }
    #[must_use] pub fn has_queue_family_foreign(&self) -> bool { self.shared.has_queue_family_foreign }
    #[must_use] pub fn has_external_semaphore_fd(&self) -> bool { self.shared.has_external_semaphore_fd }
    #[must_use] pub fn has_external_memory_dma_buf(&self) -> bool { self.shared.has_external_memory_dma_buf }
    #[must_use] pub fn has_image_drm_format_modifier(&self) -> bool { self.shared.has_image_drm_format_modifier }
    #[must_use] pub fn has_android_hardware_buffer(&self) -> bool { self.shared.has_android_hardware_buffer }
    #[must_use] pub fn has_dual_src_blend(&self) -> bool { self.shared.has_dual_src_blend }
    #[must_use] pub fn has_independent_blend(&self) -> bool { self.shared.has_independent_blend }
    #[must_use] pub fn has_descriptor_indexing(&self) -> bool { self.shared.has_descriptor_indexing }
    #[must_use] pub fn strong_ref_count(&self) -> usize { Arc::strong_count(&self.shared) }

    pub fn create_buffer(&self, desc: &BufferDescriptor<Label<'_>>) -> Result<VulkanBuffer, VulkanError> {
        VulkanBuffer::new(&self.shared, desc)
    }

    pub fn create_texture(&self, desc: &TextureDescriptor<Label<'_>, &[TextureFormat]>) -> Result<VulkanTexture, VulkanError> {
        super::texture::validate_texture_desc(&self.shared, desc)?;
        let vk_format = super::texture_format_to_vk(desc.format);
        let mut vk_view_formats = vec![vk_format];
        let mut has_distinct_alias = false;
        for &vf in desc.view_formats {
            if vf != desc.format { has_distinct_alias = true; }
            let vkf = super::texture_format_to_vk(vf);
            if !vk_view_formats.contains(&vkf) { vk_view_formats.push(vkf); }
        }
        let mut flags = vk::ImageCreateFlags::empty();
        if has_distinct_alias {
            flags |= vk::ImageCreateFlags::MUTABLE_FORMAT;
            if self.shared.has_extended_usage { flags |= vk::ImageCreateFlags::EXTENDED_USAGE; }
        }
        // P2-2: `CUBE_COMPATIBLE` requires single-sampled square 2D images with >= 6 array layers.
        if desc.dimension == TextureDimension::D2
            && desc.sample_count == 1
            && desc.size.width == desc.size.height
            && desc.size.depth_or_array_layers >= 6
        {
            flags |= vk::ImageCreateFlags::CUBE_COMPATIBLE;
        }
        let array_layers = if desc.dimension == TextureDimension::D3 { 1 } else { desc.size.depth_or_array_layers };
        let depth = if desc.dimension == TextureDimension::D3 { desc.size.depth_or_array_layers } else { 1 };
        let mip_levels = desc.mip_level_count;
        let can_blit_mipmaps = mip_levels > 1
            && desc.dimension == TextureDimension::D2
            && !desc.usage.contains(TextureUsages::TRANSIENT_ATTACHMENT)
            && !desc.format.is_compressed()
            && !desc.format.is_depth_stencil_format()
            && desc.sample_count == 1
            && self.shared.supports_linear_blit(vk_format);
        let mut vk_usage = super::texture::owned_image_usage_to_vk(desc.usage, desc.format);
        if can_blit_mipmaps {
            vk_usage |= vk::ImageUsageFlags::TRANSFER_SRC;
        }
        let supports_blit_mipmaps = can_blit_mipmaps
            && vk_usage
                .contains(vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST);
        let mut info = vk::ImageCreateInfo {
            flags,
            image_type: super::texture_dim_to_vk(desc.dimension),
            format: vk_format,
            extent: vk::Extent3D { width: desc.size.width, height: desc.size.height, depth },
            mip_levels,
            array_layers,
            samples: super::sample_count_to_vk(desc.sample_count),
            tiling: vk::ImageTiling::OPTIMAL,
            usage: vk_usage,
            sharing_mode: vk::SharingMode::EXCLUSIVE,
            initial_layout: vk::ImageLayout::UNDEFINED,
            ..Default::default()
        };
        let mut format_list = vk::ImageFormatListCreateInfo {
            view_format_count: vk_view_formats.len() as u32,
            p_view_formats: vk_view_formats.as_ptr(),
            ..Default::default()
        };
        if has_distinct_alias && self.shared.has_image_format_list {
            // SAFETY: `info` and `format_list` have Vulkan headers and stay live across `vkCreateImage`.
            unsafe { vk::push_next(&mut info, &mut format_list) };
        }

        // SAFETY: `info` and any chained `format_list` have valid dimensions, format, and usage flags.
        let raw = unsafe { self.shared.raw.create_image(&info) }
            .map_err(|e| VulkanError::from_vk("vkCreateImage", e))?;
        // SAFETY: `raw` is a live `VkImage` on `self.shared.raw`.
        let reqs = unsafe { self.shared.raw.get_image_memory_requirements(raw) };
        let is_transient = desc.usage.contains(TextureUsages::TRANSIENT_ATTACHMENT);
        let mem_class = if is_transient { MemoryClass::Transient } else { MemoryClass::GpuOnly };
        // SAFETY: `self.shared.raw` owns `self.shared.allocator` and `raw`.
        let alloc = match unsafe { self.shared.allocator.allocate(&self.shared.raw, reqs, mem_class, AllocationKind::Image(raw)) } {
            Ok(a) => a,
            Err(err) => {
                // SAFETY: destroy unbound image on allocation failure.
                unsafe { self.shared.raw.destroy_image(raw) };
                return Err(err);
            }
        };
        // SAFETY: `alloc` satisfies `reqs` for `raw`.
        if let Err(err) = unsafe { self.shared.raw.bind_image_memory(raw, alloc.memory(), alloc.offset()) } {
            // SAFETY: destroy unbound image before freeing memory.
            unsafe { self.shared.raw.destroy_image(raw) };
            // SAFETY: `alloc` came from `self.shared.allocator` on `self.shared.raw`.
            unsafe { self.shared.allocator.free(&self.shared.raw, alloc) };
            return Err(VulkanError::from_vk("vkBindImageMemory", err));
        }

        let init_layout = super::texture::initial_texture_layout(desc.usage);
        let init_state = super::state_for_layout(init_layout);
        let subresources = (mip_levels as usize).saturating_mul(array_layers as usize).max(1);
        let transient_valid_aspects = super::texture::initial_transient_valid_aspects(
            desc.usage, desc.format, init_layout, subresources,
        );
        let tex = VulkanTexture {
            inner: Arc::new(VulkanTextureInner {
                shared: Arc::clone(&self.shared),
                raw,
                memory: TextureMemoryKind::Owned(Some(alloc)),
                format: desc.format,
                extent: desc.size,
                mip_level_count: mip_levels,
                array_layer_count: array_layers,
                sample_count: desc.sample_count,
                dimension: desc.dimension,
                usage: desc.usage,
                supports_blit_mipmaps,
                view_formats: Arc::from(desc.view_formats),
                view_components: vk::ComponentMapping::default(),
                subresource_states: Mutex::new(vec![init_state; subresources]),
                transient_valid_aspects,
                last_used_serial: AtomicU64::new(0),
                swapchain_frame: None,
                _live: Some(super::query::VkLive::new(&self.shared.counters.textures)),
            }),
        };
        if !is_transient {
            lock_unpoison(&self.shared.pending_init_textures).push(Arc::downgrade(&tex.inner));
        }
        Ok(tex)
    }

    /// Wraps an external `VkImage` (dmabuf / `AHardwareBuffer`) with identity component swizzle.
    ///
    /// # Safety
    ///
    /// `raw_image` must be a valid `VkImage` on `self` matching `desc`, kept alive until
    /// `drop_callback` runs.
    pub unsafe fn texture_from_raw(
        &self,
        raw_image: vk::Image,
        desc: &TextureDescriptor<Label<'_>, &[TextureFormat]>,
        drop_callback: Option<Box<dyn FnOnce() + Send + Sync>>,
    ) -> VulkanTexture {
        // SAFETY: delegates to `texture_from_raw_with_components` with identity mapping.
        unsafe { self.texture_from_raw_with_components(raw_image, desc, drop_callback, vk::ComponentMapping::default()) }
    }

    /// Wraps an external `VkImage`, attaching `view_components` to every `VkImageView`.
    ///
    /// # Safety
    ///
    /// Same as [`Self::texture_from_raw`], plus `view_components` must be valid for `desc.usage`.
    pub unsafe fn texture_from_raw_with_components(
        &self,
        raw_image: vk::Image,
        desc: &TextureDescriptor<Label<'_>, &[TextureFormat]>,
        drop_callback: Option<Box<dyn FnOnce() + Send + Sync>>,
        view_components: vk::ComponentMapping,
    ) -> VulkanTexture {
        // SAFETY: delegates with default `GENERAL` initial layout.
        unsafe {
            self.texture_from_raw_with_layout(
                raw_image,
                desc,
                drop_callback,
                view_components,
                vk::ImageLayout::GENERAL,
            )
        }
    }

    /// Wraps an external `VkImage` with explicit component swizzle and initial `VkImageLayout`.
    ///
    /// # Safety
    /// Same as [`Self::texture_from_raw_with_components`], plus `initial_layout` must match the
    /// layout the image enters the first submission in.
    pub unsafe fn texture_from_raw_with_layout(
        &self,
        raw_image: vk::Image,
        desc: &TextureDescriptor<Label<'_>, &[TextureFormat]>,
        drop_callback: Option<Box<dyn FnOnce() + Send + Sync>>,
        view_components: vk::ComponentMapping,
        initial_layout: vk::ImageLayout,
    ) -> VulkanTexture {
        let array_layers = if desc.dimension == TextureDimension::D3 { 1 } else { desc.size.depth_or_array_layers.max(1) };
        let mip_levels = desc.mip_level_count.max(1);
        let subresources = (mip_levels as usize).saturating_mul(array_layers as usize).max(1);
        let init_state = super::state_for_layout(initial_layout);
        VulkanTexture {
            inner: Arc::new(VulkanTextureInner {
                shared: Arc::clone(&self.shared),
                raw: raw_image,
                memory: TextureMemoryKind::External { drop_callback },
                format: desc.format,
                extent: desc.size,
                mip_level_count: mip_levels,
                array_layer_count: array_layers,
                sample_count: desc.sample_count.max(1),
                dimension: desc.dimension,
                usage: desc.usage,
                supports_blit_mipmaps: false,
                view_formats: Arc::from(desc.view_formats),
                view_components,
                subresource_states: Mutex::new(vec![init_state; subresources]),
                transient_valid_aspects: super::texture::initial_transient_valid_aspects(
                    desc.usage, desc.format, initial_layout, subresources,
                ),
                last_used_serial: AtomicU64::new(0),
                swapchain_frame: None,
                _live: Some(super::query::VkLive::new(&self.shared.counters.textures)),
            }),
        }
    }

    pub fn create_sampler(&self, desc: &SamplerDescriptor<Label<'_>>) -> Result<VulkanSampler, VulkanError> {
        VulkanSampler::new(&self.shared, desc)
    }

    pub fn create_bind_group_layout(&self, entries: &[BindGroupLayoutEntry]) -> Result<Arc<VulkanBindGroupLayout>, VulkanError> {
        Ok(Arc::new(VulkanBindGroupLayout::new(&self.shared, entries)?))
    }

    pub fn create_bind_group(
        &self,
        layout: &Arc<VulkanBindGroupLayout>,
        entries: &[VulkanBindGroupEntry<'_>],
    ) -> Result<VulkanBindGroup, VulkanError> {
        VulkanBindGroup::new(&self.shared, layout, entries)
    }

    pub fn create_pipeline_layout(
        &self,
        layouts: &[&Arc<VulkanBindGroupLayout>],
        push_constants: &[vk::PushConstantRange],
    ) -> Result<Arc<VulkanPipelineLayout>, VulkanError> {
        Ok(Arc::new(VulkanPipelineLayout::new(&self.shared, layouts, push_constants)?))
    }

    pub fn create_shader_spv(&self, spirv: &[u32]) -> Result<VulkanShaderModule, ShaderError> {
        VulkanShaderModule::from_spv(&self.shared, spirv)
    }

    pub fn create_shader_spv_bytes(&self, bytes: &[u8]) -> Result<VulkanShaderModule, ShaderError> {
        VulkanShaderModule::from_spv_bytes(&self.shared, bytes)
    }

    /// Creates a shader module from WGSL via `builtin_spv` or the registered `wgsl_hooks` table.
    pub fn create_shader_wgsl(&self, wgsl: &str) -> Result<VulkanShaderModule, VulkanError> {
        self.create_shader_wgsl_with_constants(wgsl, &[])
    }

    /// Same as [`Self::create_shader_wgsl`] with optional pipeline override `constants`.
    pub fn create_shader_wgsl_with_constants(
        &self,
        wgsl: &str,
        constants: &[(&str, f64)],
    ) -> Result<VulkanShaderModule, VulkanError> {
        if let Some(words) = crate::builtin_spv::lookup_builtin_spv_with_constants(wgsl, constants) {
            return Ok(VulkanShaderModule::from_spv(&self.shared, words)?);
        }
        #[cfg(feature = "wgsl-compiler")]
        {
            let Some(table) = crate::wgsl_hooks::get() else {
                return Err(VulkanError::Unsupported(
                    "WGSL source not found in precompiled builtin_spv archive (enable `wgsl-compiler` and call `register_wgsl_compiler()` for runtime compilation)",
                ));
            };
            let req = crate::wgsl_hooks::SpvEmitRequest { source: wgsl, constants, entry_point: None };
            match (table.emit_spv)(&req) {
                Ok(resp) => Ok(VulkanShaderModule::from_spv(&self.shared, &resp.words)?),
                Err(err) => Err(VulkanError::Shader(ShaderError::WgslCompile(err))),
            }
        }
        #[cfg(not(feature = "wgsl-compiler"))]
        Err(VulkanError::Unsupported(
            "WGSL source not found in precompiled builtin_spv archive (enable `rune-gpu/wgsl-compiler` for runtime compilation)",
        ))
    }

    pub fn create_query_set(
        &self,
        desc: &QuerySetDescriptor<Label<'_>>,
    ) -> Result<super::query::VulkanQuerySet, VulkanError> {
        super::query::VulkanQuerySet::new(&self.shared, desc)
    }

    pub fn create_external_texture(
        &self,
        desc: &ExternalTextureDescriptor<Label<'_>>,
        planes: &[&VulkanTextureView],
    ) -> Result<super::query::VulkanExternalTexture, VulkanError> {
        super::query::VulkanExternalTexture::new(&self.shared, desc, planes)
    }

    pub fn create_pipeline_cache(&self, initial_data: Option<&[u8]>) -> Result<VulkanPipelineCache, VulkanError> {
        VulkanPipelineCache::new(&self.shared, initial_data)
    }

    pub fn create_render_pipeline(
        &self,
        desc: &RenderPipelineDesc<'_>,
        vertex: &VulkanShaderModule,
        fragment: Option<&VulkanShaderModule>,
    ) -> Result<VulkanRenderPipeline, VulkanError> {
        check_same_device(&self.shared, &vertex.shared)?;
        if let Some(f) = fragment { check_same_device(&self.shared, &f.shared)?; }
        VulkanRenderPipeline::from_modules(&self.shared, desc, vertex.raw(), fragment.map(VulkanShaderModule::raw))
    }

    pub fn create_render_pipeline_from_spv(
        &self,
        desc: &RenderPipelineDesc<'_>,
        vertex_spv: &[u32],
        fragment_spv: Option<&[u32]>,
    ) -> Result<VulkanRenderPipeline, VulkanError> {
        VulkanRenderPipeline::from_spv(&self.shared, desc, vertex_spv, fragment_spv)
    }

    pub fn create_compute_pipeline(
        &self,
        desc: &ComputePipelineDesc<'_>,
        module: &VulkanShaderModule,
    ) -> Result<VulkanComputePipeline, VulkanError> {
        check_same_device(&self.shared, &module.shared)?;
        VulkanComputePipeline::from_module(&self.shared, desc, module.raw())
    }

    pub fn create_compute_pipeline_from_spv(
        &self,
        desc: &ComputePipelineDesc<'_>,
        compute_spv: &[u32],
    ) -> Result<VulkanComputePipeline, VulkanError> {
        VulkanComputePipeline::from_spv(&self.shared, desc, compute_spv)
    }

    pub fn create_command_encoder(&self) -> Result<VulkanCommandEncoder, VulkanError> {
        VulkanCommandEncoder::new(&self.shared)
    }

    pub fn poll(&self, poll_type: PollType<u64>) -> Result<PollStatus, VulkanError> {
        self.shared.error_hub.fire_pending_destroy_on_poll();
        match poll_type {
            PollType::Poll => {
                let completed = self.shared.sync.poll_completed(&self.shared)?;
                let has_pending_uploads = !lock_unpoison(&self.shared.pending_uploads).is_empty();
                if !has_pending_uploads && completed >= self.shared.sync.last_submitted_serial() {
                    Ok(PollStatus::QueueEmpty)
                } else {
                    Ok(PollStatus::Poll)
                }
            }
            PollType::Wait { submission_index, timeout } => {
                if submission_index.is_none() && !self.shared.is_lost() {
                    let _ = VulkanQueue::flush_pending_uploads_shared(&self.shared)?;
                }
                let last = self.shared.sync.last_submitted_serial();
                let target = match submission_index {
                    Some(req) if req > last => {
                        return Err(VulkanError::WrongSubmissionIndex { requested: req, last });
                    }
                    Some(req) => req,
                    None => last,
                };
                if self.shared.sync.wait_for_serial(&self.shared, target, timeout)? {
                    if self.shared.sync.last_completed_serial() >= self.shared.sync.last_submitted_serial() {
                        Ok(PollStatus::QueueEmpty)
                    } else {
                        Ok(PollStatus::WaitSucceeded)
                    }
                } else {
                    Err(VulkanError::Vulkan { op: "poll(Wait)", code: vk::Result::TIMEOUT })
                }
            }
        }
    }
}

pub use super::texture::{TextureMemoryKind, VulkanTexture};
pub(crate) use super::texture::VulkanTextureInner;
