//! Direct Vulkan queue submission (`VulkanQueue`), lazy device-local texture zero-initialization,
//! submission-ordered layout fixups, mapped-buffer rejection, and deferred map scheduling.

use std::sync::{Arc, Mutex, Weak};

use crate::types::{
    BufferAsyncError, COPY_BYTES_PER_ROW_ALIGNMENT, Extent3d, Origin3d, TextureAspect,
    TextureDimension, TextureUsages,
};
use crate::vulkan::buffer::{
    UploadRef, UploadSlab, UploadSliceGuard, VulkanBuffer, VulkanBufferInner,
};
use crate::vulkan::command::{
    SubresourceTransition, VulkanCommandBuffer, VulkanCommandEncoder,
};
use crate::vulkan::copy_check::{
    CopyTextureMeta, pack_write_texture_data, plan_write_texture_upload,
};
use crate::vulkan::device::{
    ImageAccessState, VulkanDeviceShared, VulkanTexture, VulkanTextureInner,
};
use crate::vulkan::query::QueryStateOp;
use crate::vulkan::swapchain::VulkanSurfaceTexture;
use crate::vulkan::texture::initial_texture_layout;
use crate::vulkan::vk_ffi as vk;
use crate::vulkan::{
    VulkanError, check_same_device, lock_unpoison, state_for_layout, texture_aspect_flags,
    validate_buffer_span,
};

use super::{RetainedObject, SubmitSignal, fixup, release_retained};

const ZERO_INIT_STRIP_BYTES: u64 = 256 * 1024;
const PENDING_UPLOAD_FLUSH_OPS: usize = 64;
const PENDING_UPLOAD_FLUSH_BYTES: u64 = 4 * 1024 * 1024;

pub(crate) type DeferredCallbacks = Vec<Box<dyn FnOnce()>>;

/// Cycle-free staged host-to-GPU upload operation queued in [`PendingUploadBatch`].
///
/// Holds only `Weak` destination handles and an [`UploadRef`] (which holds `Arc<UploadSlab>`,
/// never `Arc<VulkanDeviceShared>`), preventing any reference cycles on device teardown.
enum StagedUploadOp {
    Buffer {
        dst: Weak<VulkanBufferInner>,
        dst_offset: u64,
        src: UploadRef,
    },
    Texture {
        dst: Weak<VulkanTextureInner>,
        mip_level: u32,
        origin: Origin3d,
        extent: Extent3d,
        aspect: TextureAspect,
        src: UploadRef,
    },
}

impl StagedUploadOp {
    #[inline]
    fn byte_size(&self) -> u64 {
        match self {
            Self::Buffer { src, .. } | Self::Texture { src, .. } => src.size,
        }
    }
}

/// Per-device staged queue upload batch drained and prepended to the next `vkQueueSubmit`.
#[derive(Default)]
pub(crate) struct PendingUploadBatch {
    ops: Vec<StagedUploadOp>,
    staged_bytes: u64,
}

impl PendingUploadBatch {
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    fn push_op(&mut self, op: StagedUploadOp, bytes: u64) -> bool {
        self.ops.push(op);
        self.staged_bytes = self.staged_bytes.saturating_add(bytes);
        self.ops.len() >= PENDING_UPLOAD_FLUSH_OPS
            || self.staged_bytes >= PENDING_UPLOAD_FLUSH_BYTES
    }

    fn take_ops(&mut self) -> Vec<StagedUploadOp> {
        self.staged_bytes = 0;
        core::mem::take(&mut self.ops)
    }

    pub(crate) fn discard_all(&mut self) {
        self.ops.clear();
        self.staged_bytes = 0;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VulkanQueueWait {
    pub semaphore: vk::Semaphore,
    pub value: Option<u64>,
    pub stage_mask: vk::PipelineStageFlags,
}

#[derive(Clone)]
pub struct VulkanQueue {
    pub(crate) shared: Arc<VulkanDeviceShared>,
    pending_waits: Arc<Mutex<Vec<VulkanQueueWait>>>,
}

impl VulkanQueue {
    pub(crate) fn new(shared: Arc<VulkanDeviceShared>) -> Self {
        Self {
            shared,
            pending_waits: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Stages an external binary or timeline `VkSemaphore` wait (e.g. `vk_sync_fd.rs` `SYNC_FD`)
    /// consumed by the next submission.
    pub fn queue_add_wait_semaphore(&self, semaphore: vk::Semaphore, value: Option<u64>, stage_mask: vk::PipelineStageFlags) {
        lock_unpoison(&self.pending_waits).push(VulkanQueueWait { semaphore, value, stage_mask });
    }

    /// Alias matching the unified Vulkan interop API.
    pub fn add_vk_wait_semaphore(&self, semaphore: vk::Semaphore, value: Option<u64>, stage_mask: vk::PipelineStageFlags) {
        self.queue_add_wait_semaphore(semaphore, value, stage_mask);
    }

    /// Nanoseconds per GPU timestamp tick reported by `VkPhysicalDeviceLimits::timestampPeriod`.
    #[must_use]
    pub fn get_timestamp_period(&self) -> f32 {
        self.shared.physical_properties.timestamp_period
    }

    pub fn alloc_upload_slice(&self, size: u64, align: u64) -> Result<(UploadRef, UploadSliceGuard<'_>), VulkanError> {
        self.shared.upload_ring.alloc_slice(&self.shared.raw, &self.shared.allocator, size, align)
    }

    /// Stages an already-populated [`UploadRef`] buffer write into `pending_uploads`, flushing
    /// automatically when batch thresholds are exceeded.
    pub(crate) fn stage_write_upload_to_buffer(
        &self,
        buffer: &VulkanBuffer,
        offset: u64,
        uref: UploadRef,
    ) -> Result<(), VulkanError> {
        check_same_device(&self.shared, &buffer.inner.shared)?;
        validate_buffer_span(buffer.size(), offset, uref.size)?;
        if buffer.inner.is_mapped_or_pending_fast() {
            return Err(VulkanError::BufferMapped);
        }
        if uref.size == 0 {
            return Ok(());
        }
        let bytes = uref.size;
        let should_flush = lock_unpoison(&self.shared.pending_uploads).push_op(
            StagedUploadOp::Buffer {
                dst: Arc::downgrade(&buffer.inner),
                dst_offset: offset,
                src: uref,
            },
            bytes,
        );
        if should_flush {
            let _ = self.flush_pending_uploads()?;
        }
        Ok(())
    }

    /// Stages a buffer write into `pending_uploads` without issuing an immediate `vkQueueSubmit`.
    pub(crate) fn stage_write_buffer(
        &self,
        buffer: &VulkanBuffer,
        offset: u64,
        data: &[u8],
    ) -> Result<(), VulkanError> {
        check_same_device(&self.shared, &buffer.inner.shared)?;
        validate_buffer_span(buffer.size(), offset, data.len() as u64)?;
        if buffer.inner.is_mapped_or_pending_fast() {
            return Err(VulkanError::BufferMapped);
        }
        if data.is_empty() {
            return Ok(());
        }
        let (uref, mut slice) = self.alloc_upload_slice(data.len() as u64, 4)?;
        slice.copy_from_slice(data);
        slice.flush()?;
        self.stage_write_upload_to_buffer(buffer, offset, uref)
    }

    /// Stages a tightly-packed texture upload into `pending_uploads`, allocating and copying only
    /// the active sub-rectangle rows rather than the full strided source slice.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stage_write_texture_aspect(
        &self,
        dst: &VulkanTexture,
        mip_level: u32,
        origin: Origin3d,
        data: &[u8],
        bytes_per_row: u32,
        rows_per_image: u32,
        extent: Extent3d,
        aspect: TextureAspect,
    ) -> Result<(), VulkanError> {
        check_same_device(&self.shared, &dst.inner.shared)?;
        if !dst.usage().contains(TextureUsages::COPY_DST) {
            return Err(VulkanError::InvalidArgument(
                "copy_upload_to_texture destination lacks COPY_DST",
            ));
        }
        let Some(plan) = plan_write_texture_upload(
            data.len() as u64,
            bytes_per_row,
            rows_per_image,
            CopyTextureMeta::from_texture(dst),
            mip_level,
            origin,
            extent,
            aspect,
        )? else {
            return Ok(());
        };
        let (uref, mut slice) = self.alloc_upload_slice(plan.packed_bytes, 16)?;
        pack_write_texture_data(&mut slice, data, &plan);
        slice.flush()?;
        let bytes = uref.size;
        let should_flush = lock_unpoison(&self.shared.pending_uploads).push_op(
            StagedUploadOp::Texture {
                dst: Arc::downgrade(&dst.inner),
                mip_level,
                origin,
                extent,
                aspect,
                src: uref,
            },
            bytes,
        );
        if should_flush {
            let _ = self.flush_pending_uploads()?;
        }
        Ok(())
    }

    /// Submits any staged uploads currently queued in `pending_uploads`.
    pub(crate) fn flush_pending_uploads(&self) -> Result<u64, VulkanError> {
        if lock_unpoison(&self.shared.pending_uploads).is_empty() {
            return Ok(self.shared.sync.last_submitted_serial());
        }
        self.submit(Vec::new())
    }

    /// Flushes staged uploads for `shared` without requiring a `VulkanQueue` handle.
    pub(crate) fn flush_pending_uploads_shared(
        shared: &Arc<VulkanDeviceShared>,
    ) -> Result<u64, VulkanError> {
        if lock_unpoison(&shared.pending_uploads).is_empty() {
            return Ok(shared.sync.last_submitted_serial());
        }
        Self::new(Arc::clone(shared)).flush_pending_uploads()
    }

    pub fn write_buffer(&self, buffer: &VulkanBuffer, offset: u64, data: &[u8]) -> Result<u64, VulkanError> {
        self.stage_write_buffer(buffer, offset, data)?;
        self.flush_pending_uploads()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn write_texture(
        &self, dst: &VulkanTexture, mip_level: u32, origin: Origin3d, data: &[u8],
        bytes_per_row: u32, rows_per_image: u32, extent: Extent3d,
    ) -> Result<u64, VulkanError> {
        self.stage_write_texture_aspect(
            dst, mip_level, origin, data, bytes_per_row, rows_per_image, extent, TextureAspect::All,
        )?;
        self.flush_pending_uploads()
    }

    /// Atomically submits `command_buffers` with cross-device validation (P0-5), mapped-buffer
    /// rejection (P0-2), submission-ordered layout fixups (P1-1), and cycle-free retirement (P1-4).
    pub fn submit(&self, cbs: Vec<VulkanCommandBuffer>) -> Result<u64, VulkanError> {
        let (res, callbacks) = self.submit_inner(cbs, &mut [], false);
        run_callbacks(callbacks);
        res
    }

    /// Frame-bound submission pairing `target`'s acquire-wait and present-signal semaphores
    /// strictly to this submission (P0-7, P1-3).
    pub fn submit_for_surface(&self, cbs: Vec<VulkanCommandBuffer>, target: &mut VulkanSurfaceTexture) -> Result<u64, VulkanError> {
        self.submit_for_surfaces(cbs, &mut [target])
    }

    /// Frame-bound submission pairing touched swapchain targets' semaphores to this submission (P0-2).
    pub fn submit_for_surfaces(&self, cbs: Vec<VulkanCommandBuffer>, targets: &mut [&mut VulkanSurfaceTexture]) -> Result<u64, VulkanError> {
        let (res, callbacks) = self.submit_for_surfaces_deferred(cbs, targets);
        run_callbacks(callbacks);
        res
    }

    /// Like [`Self::submit_for_surfaces`], but returns immediate user callbacks (rejected/failed
    /// deferred maps and device-lost notification) so callers can drop surface-slot locks first.
    pub(crate) fn submit_for_surfaces_deferred(
        &self, cbs: Vec<VulkanCommandBuffer>, targets: &mut [&mut VulkanSurfaceTexture],
    ) -> (Result<u64, VulkanError>, DeferredCallbacks) {
        self.submit_for_surfaces_with_mode(cbs, targets, true)
    }

    /// Like [`Self::submit_for_surfaces_deferred`], letting callers choose whether to transition
    /// touched swapchain targets to `PRESENT_SRC_KHR` and signal their present semaphores.
    pub(crate) fn submit_for_surfaces_with_mode(
        &self,
        cbs: Vec<VulkanCommandBuffer>,
        targets: &mut [&mut VulkanSurfaceTexture],
        signal_present: bool,
    ) -> (Result<u64, VulkanError>, DeferredCallbacks) {
        for t in targets.iter() {
            if let Err(err) = check_same_device(&self.shared, &t.generation.device) {
                return (Err(err), fail_and_drop_cbs(cbs));
            }
        }
        self.submit_inner(cbs, targets, signal_present)
    }

    fn submit_inner(
        &self,
        mut command_buffers: Vec<VulkanCommandBuffer>,
        surface_targets: &mut [&mut VulkanSurfaceTexture],
        signal_present: bool,
    ) -> (Result<u64, VulkanError>, DeferredCallbacks) {
        if self.shared.is_lost() || self.shared.error_hub.is_destroyed_or_lost() {
            return (Err(VulkanError::DeviceLost), fail_and_drop_cbs(command_buffers));
        }
        let same_device = command_buffers.iter().try_for_each(|cb| {
            check_same_device(&self.shared, &cb.shared)?;
            cb.uses
                .deferred_maps
                .iter()
                .try_for_each(|(buf, _, _, _)| check_same_device(&self.shared, &buf.inner.shared))
        });
        if let Err(err) = same_device {
            return (Err(err), fail_and_drop_cbs(command_buffers));
        }

        let submit_guard = lock_unpoison(&self.shared.submit_lock);

        // P0-2: reject submission if ANY referenced buffer (direct or via bind group) is mapped/pending.
        let has_mapped = command_buffers.iter().any(|cb| {
            cb.uses.buffers.iter().any(|b| b.inner.is_mapped_or_pending_fast())
                || cb.uses.bind_groups.iter().any(|bg| {
                    bg.inner.bound_buffers.iter().any(|b| b.inner.is_mapped_or_pending_fast())
                })
        });
        if has_mapped {
            drop(submit_guard);
            return (Err(VulkanError::BufferMapped), fail_and_drop_cbs(command_buffers));
        }

        // Drain staged host uploads and prepend a single batched upload command buffer ahead of
        // user command buffers (still reconciled by interleaved layout fixups).
        let staged_uploads = lock_unpoison(&self.shared.pending_uploads).take_ops();
        if !staged_uploads.is_empty() {
            match build_staged_upload_cb(&self.shared, &staged_uploads) {
                Ok(Some(ucb)) => command_buffers.insert(0, ucb),
                Ok(None) => {}
                Err(err) => {
                    restore_pending_uploads(&self.shared, staged_uploads);
                    drop(submit_guard);
                    return (Err(err), fail_and_drop_cbs(command_buffers));
                }
            }
        }

        let pending_inits: Vec<Arc<VulkanTextureInner>> = {
            let mut guard = lock_unpoison(&self.shared.pending_init_textures);
            if guard.is_empty() {
                Vec::new()
            } else {
                guard.drain(..).filter_map(|w| w.upgrade()).collect()
            }
        };
        let mut init_cb = if pending_inits.is_empty() {
            None
        } else {
            match build_pending_texture_init_cb(&self.shared, &pending_inits) {
                Ok(cb) => Some(cb),
                Err(err) => {
                    restore_pending_uploads(&self.shared, staged_uploads);
                    restore_pending_inits(&self.shared, &pending_inits);
                    drop(submit_guard);
                    drop(pending_inits);
                    return (Err(err), fail_and_drop_cbs(command_buffers));
                }
            }
        };

        // P1-1: build per-CB interleaved preamble fixups reconciling both pre-submit global state
        // and intra-batch transitions across command buffers.
        let mut preambles = match fixup::build_interleaved_layout_fixups(&self.shared, &command_buffers) {
            Ok(p) => p,
            Err(err) => {
                restore_pending_uploads(&self.shared, staged_uploads);
                restore_pending_inits(&self.shared, &pending_inits);
                drop(submit_guard);
                drop(init_cb);
                drop(pending_inits);
                return (Err(err), fail_and_drop_cbs(command_buffers));
            }
        };

        // Build an epilogue barrier transitioning touched swapchain targets to `PRESENT_SRC_KHR`
        // inside the SAME `vkQueueSubmit`, eliminating the extra submit in `SurfaceTexture::present`.
        let (mut present_cb, present_transitioned) =
            if signal_present && !command_buffers.is_empty() && !surface_targets.is_empty() {
                match build_surface_present_epilogue_cb(&self.shared, &command_buffers, surface_targets) {
                    Ok(pair) => pair,
                    Err(err) => {
                        restore_pending_uploads(&self.shared, staged_uploads);
                        restore_pending_inits(&self.shared, &pending_inits);
                        drop(submit_guard);
                        drop(preambles);
                        drop(init_cb);
                        drop(pending_inits);
                        return (Err(err), fail_and_drop_cbs(command_buffers));
                    }
                }
            } else {
                (None, Vec::new())
            };

        let (serial, signal) = match self.shared.sync.prepare_submit(&self.shared.raw) {
            Ok(pair) => pair,
            Err(err) => {
                restore_pending_uploads(&self.shared, staged_uploads);
                restore_pending_inits(&self.shared, &pending_inits);
                drop(submit_guard);
                drop(present_cb);
                drop(present_transitioned);
                drop(preambles);
                drop(init_cb);
                drop(pending_inits);
                return (Err(err), fail_and_drop_cbs(command_buffers));
            }
        };

        let preamble_count = preambles.iter().filter(|p| p.is_some()).count();
        let mut raw_cbs = Vec::with_capacity(
            command_buffers.len()
                + preamble_count
                + usize::from(init_cb.is_some())
                + usize::from(present_cb.is_some()),
        );
        let mut retained: Vec<RetainedObject> = Vec::new();
        let mut extra_slabs: Vec<Arc<UploadSlab>> = Vec::new();
        if let Some(ref mut icb) = init_cb {
            raw_cbs.push(icb.raw);
            extra_slabs.extend(icb.uses.upload_slabs.iter().cloned());
            if let Some(pool) = icb.pool.take() {
                retained.push(RetainedObject::CommandPool(pool));
            }
        }
        for (pre_slot, cb) in preambles.iter_mut().zip(command_buffers.iter_mut()) {
            if let Some(mut pre) = pre_slot.take() {
                raw_cbs.push(pre.raw);
                if let Some(pool) = pre.pool.take() { retained.push(RetainedObject::CommandPool(pool)); }
            }
            raw_cbs.push(cb.raw);
            extra_slabs.extend(cb.uses.upload_slabs.iter().cloned());
            if let Some(pool) = cb.pool.take() { retained.push(RetainedObject::CommandPool(pool)); }
        }
        if let Some(ref mut pcb) = present_cb {
            raw_cbs.push(pcb.raw);
            if let Some(pool) = pcb.pool.take() {
                retained.push(RetainedObject::CommandPool(pool));
            }
        }
        for slab in self.shared.upload_ring.seal_pending_pins(&extra_slabs) {
            retained.push(RetainedObject::UploadSlabPin(slab));
        }

        let staged_waits = core::mem::take(&mut *lock_unpoison(&self.pending_waits));
        let wait_cap = staged_waits.len() + surface_targets.len().saturating_mul(2);
        let mut wait_sems = Vec::with_capacity(wait_cap);
        let mut wait_stages = Vec::with_capacity(wait_cap);
        let mut wait_vals = Vec::with_capacity(wait_cap);
        let mut has_timeline_wait = false;
        for w in &staged_waits {
            wait_sems.push(w.semaphore);
            wait_stages.push(w.stage_mask);
            wait_vals.push(w.value.unwrap_or(0));
            has_timeline_wait |= w.value.is_some();
        }
        let sig_cap = if signal_present { surface_targets.len() } else { 0 } + 1;
        let mut sig_sems = Vec::with_capacity(sig_cap);
        let mut sig_vals = Vec::with_capacity(sig_cap);
        for target in surface_targets.iter() {
            if !target.acquire_consumed {
                wait_sems.push(target.acquire_semaphore());
                wait_stages.push(vk::PipelineStageFlags::ALL_COMMANDS);
                wait_vals.push(0);
            }
            if signal_present {
                let present_sem = target.present_semaphore();
                if target.present_signaled && !target.presented {
                    wait_sems.push(present_sem);
                    wait_stages.push(vk::PipelineStageFlags::TOP_OF_PIPE);
                    wait_vals.push(0);
                }
                sig_sems.push(present_sem);
                sig_vals.push(0);
            }
        }

        let fence = match &signal {
            SubmitSignal::Timeline { semaphore, value } => {
                sig_sems.push(*semaphore);
                sig_vals.push(*value);
                vk::Fence::null()
            }
            SubmitSignal::Fence { slot, .. } => slot.raw,
        };
        let needs_timeline = has_timeline_wait || matches!(signal, SubmitSignal::Timeline { .. });
        let mut tl_info = vk::TimelineSemaphoreSubmitInfo {
            wait_semaphore_value_count: wait_vals.len() as u32,
            p_wait_semaphore_values: wait_vals.as_ptr(),
            signal_semaphore_value_count: sig_vals.len() as u32,
            p_signal_semaphore_values: sig_vals.as_ptr(),
            ..Default::default()
        };
        let mut submit_info = vk::SubmitInfo {
            wait_semaphore_count: wait_sems.len() as u32,
            p_wait_semaphores: wait_sems.as_ptr(),
            p_wait_dst_stage_mask: wait_stages.as_ptr(),
            command_buffer_count: raw_cbs.len() as u32,
            p_command_buffers: raw_cbs.as_ptr(),
            signal_semaphore_count: sig_sems.len() as u32,
            p_signal_semaphores: sig_sems.as_ptr(),
            ..Default::default()
        };
        if needs_timeline {
            // SAFETY: `submit_info` and `tl_info` have Vulkan headers and stay live across `vkQueueSubmit`.
            unsafe { vk::push_next(&mut submit_info, &mut tl_info) };
        }

        let submit_res = {
            let _q_guard = lock_unpoison(&self.shared.queue_lock);
            // SAFETY: serialized by `queue_lock`; all handles are live and verified on this device.
            unsafe { self.shared.raw.queue_submit(self.shared.graphics_queue, &[submit_info], fence) }
        };

        match submit_res {
            Ok(()) => {
                // Commit per-subresource global layouts and stamp `last_used_serial` ONLY on success!
                if let Some(ref icb) = init_cb {
                    icb.uses.mark_all_used(serial);
                }
                let mut immediate_fail_maps: Vec<Box<dyn FnOnce()>> = Vec::new();
                let mut deferred_work_done = Vec::new();
                for cb in &mut command_buffers {
                    apply_final_image_states(&cb.uses.image_transitions);
                    for op in &cb.uses.query_ops {
                        match op {
                            QueryStateOp::Reset { query_set, range } => query_set.apply_reset(range),
                            QueryStateOp::Write { query_set, index } => query_set.apply_write(*index),
                        }
                    }
                    cb.uses.mark_all_used(serial);
                    for (buf, mode, range, callback) in cb.uses.deferred_maps.drain(..) {
                        match buf.schedule_map_at_locked(serial, mode, range, callback) {
                            Ok(obj) => retained.push(obj),
                            Err(fail) => immediate_fail_maps.push(fail),
                        }
                    }
                    deferred_work_done.append(&mut cb.uses.work_done);
                }
                if !present_transitioned.is_empty() {
                    let present_state = state_for_layout(vk::ImageLayout::PRESENT_SRC_KHR);
                    for (target_idx, opt_tex, needs_tex_update) in &present_transitioned {
                        let target = &surface_targets[*target_idx];
                        target
                            .generation
                            .set_image_layout(target.index, vk::ImageLayout::PRESENT_SRC_KHR);
                        if *needs_tex_update {
                            if let Some(tex) = opt_tex {
                                if let Some(slot) =
                                    lock_unpoison(&tex.inner.subresource_states).get_mut(0)
                                {
                                    *slot = present_state;
                                }
                            }
                        }
                    }
                }
                for done in deferred_work_done {
                    retained.push(RetainedObject::Callback(done));
                }
                for target in surface_targets.iter_mut() {
                    target.record_submit_consumption(serial, signal_present);
                }
                self.shared.sync.commit_submit(signal, retained);
                drop(submit_guard);
                // Drop `command_buffers`, staged uploads, and `EncoderUses` Arcs strictly outside `submit_lock`.
                drop(present_cb);
                drop(present_transitioned);
                drop(preambles);
                drop(init_cb);
                drop(pending_inits);
                drop(staged_uploads);
                drop(command_buffers);
                (Ok(serial), immediate_fail_maps)
            }
            Err(err) => {
                self.shared.sync.rollback_submit(signal);
                restore_pending_inits(&self.shared, &pending_inits);
                let mapped = VulkanError::from_vk("vkQueueSubmit", err);
                let is_lost = matches!(mapped, VulkanError::DeviceLost);
                if is_lost {
                    self.shared.mark_hardware_lost_locked();
                } else {
                    restore_pending_uploads(&self.shared, staged_uploads);
                    self.shared.record_error();
                }
                // P1-5 & P1-6: release `submit_lock` BEFORE dropping failed resources or running callbacks.
                drop(submit_guard);
                release_retained(&self.shared, retained);
                drop(present_cb);
                drop(present_transitioned);
                drop(preambles);
                drop(init_cb);
                drop(pending_inits);
                let mut callbacks = fail_and_drop_cbs(command_buffers);
                if is_lost {
                    let shared = Arc::clone(&self.shared);
                    callbacks.push(Box::new(move || shared.notify_hardware_lost()));
                }
                (Err(mapped), callbacks)
            }
        }
    }

    pub fn on_submitted_work_done(&self, callback: impl FnOnce() + Send + Sync + 'static) {
        let _ = self.flush_pending_uploads();
        let serial = self.shared.sync.last_submitted_serial();
        self.shared.sync.retire_at(&self.shared, serial, RetainedObject::Callback(Box::new(callback)));
    }
}

fn restore_pending_uploads(shared: &VulkanDeviceShared, mut ops: Vec<StagedUploadOp>) {
    if ops.is_empty() {
        return;
    }
    let restored_bytes: u64 = ops.iter().map(StagedUploadOp::byte_size).sum();
    let mut batch = lock_unpoison(&shared.pending_uploads);
    ops.append(&mut batch.ops);
    batch.ops = ops;
    batch.staged_bytes = batch.staged_bytes.saturating_add(restored_bytes);
}

fn build_staged_upload_cb(
    shared: &Arc<VulkanDeviceShared>,
    ops: &[StagedUploadOp],
) -> Result<Option<VulkanCommandBuffer>, VulkanError> {
    let mut enc: Option<VulkanCommandEncoder> = None;
    let mut touched_textures: Vec<(VulkanTexture, u32, u32, u32)> = Vec::new();
    for op in ops {
        match op {
            StagedUploadOp::Buffer { dst, dst_offset, src } => {
                let Some(inner) = dst.upgrade() else { continue };
                if inner.is_mapped_or_pending_fast() {
                    return Err(VulkanError::BufferMapped);
                }
                let buf = VulkanBuffer { inner };
                let e = match enc.as_mut() {
                    Some(e) => e,
                    None => enc.insert(VulkanCommandEncoder::new(shared)?),
                };
                e.copy_upload_to_buffer(src, &buf, *dst_offset, src.size)?;
            }
            StagedUploadOp::Texture { dst, mip_level, origin, extent, aspect, src } => {
                let Some(inner) = dst.upgrade() else { continue };
                let tex = VulkanTexture { inner };
                let e = match enc.as_mut() {
                    Some(e) => e,
                    None => enc.insert(VulkanCommandEncoder::new(shared)?),
                };
                if let Some((base_layer, layer_count)) = e.copy_upload_to_texture_deferred(
                    src, 0, 0, &tex, *mip_level, *origin, *extent, *aspect,
                )? {
                    let already = touched_textures.iter().any(|(t, m, bl, lc)| {
                        Arc::ptr_eq(&t.inner, &tex.inner)
                            && *m == *mip_level
                            && *bl == base_layer
                            && *lc == layer_count
                    });
                    if !already {
                        touched_textures.push((tex, *mip_level, base_layer, layer_count));
                    }
                }
            }
        }
    }
    let Some(mut e) = enc else {
        return Ok(None);
    };
    for (tex, mip, base_layer, layer_count) in touched_textures {
        if let Some(layout) = tex.post_write_shader_layout() {
            e.transition_subresources(&tex, mip, 1, base_layer, layer_count, state_for_layout(layout));
        }
    }
    e.flush_pending_transfer_barrier();
    Ok(Some(e.finish()?))
}

fn build_surface_present_epilogue_cb(
    shared: &Arc<VulkanDeviceShared>,
    command_buffers: &[VulkanCommandBuffer],
    surface_targets: &[&mut VulkanSurfaceTexture],
) -> Result<(Option<VulkanCommandBuffer>, Vec<(usize, Option<VulkanTexture>, bool)>), VulkanError> {
    let mut barriers: Vec<vk::ImageMemoryBarrier> = Vec::new();
    let mut transitioned: Vec<(usize, Option<VulkanTexture>, bool)> = Vec::new();
    let mut src_stage = vk::PipelineStageFlags::empty();
    for (target_idx, target) in surface_targets.iter().enumerate() {
        let img = target.raw_image();
        let mut last_state: Option<(ImageAccessState, VulkanTexture)> = None;
        let mut touched = false;
        for cb in command_buffers {
            for tr in &cb.uses.image_transitions {
                if tr.texture.raw() == img && tr.mip == 0 && tr.layer == 0 {
                    last_state = Some((tr.final_state, tr.texture.clone()));
                    touched = true;
                }
            }
            if !touched && cb.uses.touched_images.contains(&img) {
                touched = true;
            }
        }
        if !touched {
            continue;
        }
        let (post_state, opt_tex) = match last_state {
            Some((state, tex)) => (state, Some(tex)),
            None => (state_for_layout(target.generation.image_layout(target.index)), None),
        };
        if post_state.layout == vk::ImageLayout::PRESENT_SRC_KHR {
            transitioned.push((target_idx, opt_tex, false));
            continue;
        }
        src_stage |= post_state.stage;
        barriers.push(vk::ImageMemoryBarrier {
            src_access_mask: post_state.access,
            dst_access_mask: vk::AccessFlags::empty(),
            old_layout: post_state.layout,
            new_layout: vk::ImageLayout::PRESENT_SRC_KHR,
            src_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
            image: img,
            subresource_range: vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            },
            ..Default::default()
        });
        transitioned.push((target_idx, opt_tex, true));
    }
    if barriers.is_empty() {
        return Ok((None, transitioned));
    }
    let mut enc = VulkanCommandEncoder::new(shared)?;
    // SAFETY: every target image in `barriers` is kept live by `surface_targets` and
    // `command_buffers`, and `enc.active` is recording outside any render pass.
    unsafe {
        enc.pipeline_barrier_raw(
            src_stage,
            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            &[],
            &[],
            &barriers,
        );
    }
    let cb = enc.finish()?;
    Ok((Some(cb), transitioned))
}

fn restore_pending_inits(shared: &VulkanDeviceShared, inits: &[Arc<VulkanTextureInner>]) {
    if !inits.is_empty() {
        lock_unpoison(&shared.pending_init_textures).extend(inits.iter().map(Arc::downgrade));
    }
}

fn run_callbacks(callbacks: DeferredCallbacks) {
    for callback in callbacks {
        callback();
    }
}

fn fail_and_drop_cbs(mut command_buffers: Vec<VulkanCommandBuffer>) -> DeferredCallbacks {
    let mut callbacks: DeferredCallbacks = Vec::new();
    for cb in &mut command_buffers {
        cb.uses.work_done.clear();
        for (_, _, _, callback) in cb.uses.deferred_maps.drain(..) {
            callbacks.push(Box::new(move || callback(Err(BufferAsyncError))));
        }
    }
    drop(command_buffers);
    callbacks
}

fn build_pending_texture_init_cb(
    shared: &Arc<VulkanDeviceShared>,
    textures: &[Arc<VulkanTextureInner>],
) -> Result<VulkanCommandBuffer, VulkanError> {
    for tex in textures {
        if tex.format.is_multi_planar_format() {
            return Err(VulkanError::Unsupported(
                "multi-planar textures cannot be lazily zero-initialized",
            ));
        }
    }
    let mut enc = VulkanCommandEncoder::new(shared)?;
    let mut zero_buf: Option<UploadRef> = None;
    let mut to_dst_barriers = Vec::with_capacity(textures.len());
    for tex in textures {
        let range = vk::ImageSubresourceRange {
            aspect_mask: texture_aspect_flags(tex.format, TextureAspect::All),
            base_mip_level: 0,
            level_count: tex.mip_level_count,
            base_array_layer: 0,
            layer_count: tex.array_layer_count,
        };
        to_dst_barriers.push(vk::ImageMemoryBarrier {
            src_access_mask: vk::AccessFlags::empty(),
            dst_access_mask: vk::AccessFlags::TRANSFER_WRITE,
            old_layout: vk::ImageLayout::UNDEFINED,
            new_layout: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            src_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
            image: tex.raw,
            subresource_range: range,
            ..Default::default()
        });
    }
    if !to_dst_barriers.is_empty() {
        // SAFETY: every texture is retained in `enc.uses.textures` below and `enc.active` is recording.
        unsafe {
            enc.pipeline_barrier_raw(
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                &[],
                &[],
                &to_dst_barriers,
            );
        }
    }
    let mut to_init_barriers = Vec::with_capacity(textures.len());
    let mut dst_stage = vk::PipelineStageFlags::empty();
    for (tex, to_dst) in textures.iter().zip(to_dst_barriers.iter()) {
        let range = to_dst.subresource_range;
        if tex.format.is_depth_stencil_format() {
            let val = vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 };
            // SAFETY: depth/stencil image is in `TRANSFER_DST_OPTIMAL` and retained below.
            unsafe {
                shared.raw.cmd_clear_depth_stencil_image(
                    enc.active,
                    tex.raw,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &val,
                    &[range],
                );
            }
            enc.record_cmd(1);
        } else if tex.format.is_compressed() {
            record_compressed_zero_init(shared, &mut enc, tex, &mut zero_buf)?;
        } else {
            let val = vk::ClearColorValue { uint32: [0; 4] };
            // SAFETY: color image is in `TRANSFER_DST_OPTIMAL` and retained below.
            unsafe {
                shared.raw.cmd_clear_color_image(
                    enc.active,
                    tex.raw,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &val,
                    &[range],
                );
            }
            enc.record_cmd(1);
        }
        let init_layout = initial_texture_layout(tex.usage);
        if init_layout != vk::ImageLayout::TRANSFER_DST_OPTIMAL {
            let dst = state_for_layout(init_layout);
            dst_stage |= dst.stage;
            to_init_barriers.push(vk::ImageMemoryBarrier {
                src_access_mask: vk::AccessFlags::TRANSFER_WRITE,
                dst_access_mask: dst.access,
                old_layout: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                new_layout: init_layout,
                src_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
                dst_queue_family_index: vk::QUEUE_FAMILY_IGNORED,
                image: tex.raw,
                subresource_range: range,
                ..Default::default()
            });
        }
        enc.uses.textures.push(VulkanTexture { inner: Arc::clone(tex) });
    }
    if !to_init_barriers.is_empty() {
        // SAFETY: all textures are retained in `enc.uses.textures` and transition into their seeded `init_layout`.
        unsafe {
            enc.pipeline_barrier_raw(
                vk::PipelineStageFlags::TRANSFER,
                dst_stage,
                &[],
                &[],
                &to_init_barriers,
            );
        }
    }
    let mut cb = enc.finish()?;
    cb.uses.image_transitions.clear();
    Ok(cb)
}

fn record_compressed_zero_init(
    shared: &Arc<VulkanDeviceShared>,
    enc: &mut VulkanCommandEncoder,
    tex: &VulkanTextureInner,
    zero_buf: &mut Option<UploadRef>,
) -> Result<(), VulkanError> {
    let (bw, bh) = tex.format.block_dimensions();
    let block_bytes = u64::from(tex.format.block_copy_size(None).unwrap_or(16).max(1));
    let is_3d = tex.dimension == TextureDimension::D3;
    let mut regions = Vec::new();
    for mip in 0..tex.mip_level_count {
        let mip_ext = tex.extent.mip_level_size(mip, tex.dimension);
        let blocks_x = mip_ext.width.div_ceil(bw);
        let blocks_y = mip_ext.height.div_ceil(bh);
        let row_bytes = u64::from(blocks_x).saturating_mul(block_bytes).max(1);
        if zero_buf.as_ref().is_none_or(|b| b.size < row_bytes) {
            let strip_size = ZERO_INIT_STRIP_BYTES.max(row_bytes);
            let (uref, mut slice) = shared.upload_ring.alloc_slice(
                &shared.raw,
                &shared.allocator,
                strip_size,
                u64::from(COPY_BYTES_PER_ROW_ALIGNMENT),
            )?;
            slice.fill(0);
            slice.flush()?;
            enc.uses.push_upload_slab(&uref.slab);
            *zero_buf = Some(uref);
        }
        let uref = zero_buf.as_ref().expect("allocated above");
        let rows_per_strip = u32::try_from((uref.size / row_bytes).max(1)).unwrap_or(u32::MAX);
        let slices = if is_3d {
            mip_ext.depth_or_array_layers.max(1)
        } else {
            tex.array_layer_count.max(1)
        };
        regions.clear();
        for z in 0..slices {
            let mut by = 0u32;
            while by < blocks_y {
                let chunk_rows = (blocks_y - by).min(rows_per_strip);
                let y = by * bh;
                let h = (chunk_rows * bh).min(mip_ext.height.saturating_sub(y));
                regions.push(vk::BufferImageCopy {
                    buffer_offset: uref.offset,
                    buffer_row_length: 0,
                    buffer_image_height: 0,
                    image_subresource: vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: mip,
                        base_array_layer: if is_3d { 0 } else { z },
                        layer_count: 1,
                    },
                    image_offset: vk::Offset3D { x: 0, y: y as i32, z: if is_3d { z as i32 } else { 0 } },
                    image_extent: vk::Extent3D { width: mip_ext.width, height: h, depth: 1 },
                });
                by += chunk_rows;
            }
        }
        if !regions.is_empty() {
            // SAFETY: `uref` is zeroed, flushed, and pinned; `tex.raw` is in `TRANSFER_DST_OPTIMAL`.
            unsafe {
                shared.raw.cmd_copy_buffer_to_image(
                    enc.active,
                    uref.buffer,
                    tex.raw,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &regions,
                );
            }
            enc.record_cmd(1);
        }
    }
    Ok(())
}

/// Submits an empty batch waiting on signaled binary `wait_sems` at `TOP_OF_PIPE` to consume them
/// on discarded, dropped, or early-rejected swapchain frames (`VUID-00067`).
pub(crate) fn submit_empty_drain(
    dev: &VulkanDeviceShared,
    wait_sems: &[vk::Semaphore],
) -> Result<u64, VulkanError> {
    let wait_stages = vec![vk::PipelineStageFlags::TOP_OF_PIPE; wait_sems.len()];
    let wait_vals = vec![0u64; wait_sems.len()];
    let (res, hardware_lost) = {
        let _sub = lock_unpoison(&dev.submit_lock);
        match dev.sync.prepare_submit(&dev.raw) {
            Err(err) => {
                let lost = matches!(err, VulkanError::DeviceLost);
                if lost { dev.mark_hardware_lost_locked(); }
                (Err(err), lost)
            }
            Ok((serial, signal)) => {
                let (mut sig_sems, mut sig_vals) = (Vec::new(), Vec::new());
                let fence = match &signal {
                    SubmitSignal::Timeline { semaphore, value } => {
                        sig_sems.push(*semaphore);
                        sig_vals.push(*value);
                        vk::Fence::null()
                    }
                    SubmitSignal::Fence { slot, .. } => slot.raw,
                };
                let mut tl = vk::TimelineSemaphoreSubmitInfo {
                    wait_semaphore_value_count: wait_vals.len() as u32,
                    p_wait_semaphore_values: wait_vals.as_ptr(),
                    signal_semaphore_value_count: sig_vals.len() as u32,
                    p_signal_semaphore_values: sig_vals.as_ptr(),
                    ..Default::default()
                };
                let mut info = vk::SubmitInfo {
                    wait_semaphore_count: wait_sems.len() as u32,
                    p_wait_semaphores: wait_sems.as_ptr(),
                    p_wait_dst_stage_mask: wait_stages.as_ptr(),
                    signal_semaphore_count: sig_sems.len() as u32,
                    p_signal_semaphores: sig_sems.as_ptr(),
                    ..Default::default()
                };
                if matches!(signal, SubmitSignal::Timeline { .. }) {
                    // SAFETY: `info`, `tl`, and wait/signal slices stay live across `vkQueueSubmit`.
                    unsafe { vk::push_next(&mut info, &mut tl) };
                }
                let q_res = {
                    let _q = lock_unpoison(&dev.queue_lock);
                    // SAFETY: minimal empty submit consuming signaled acquire/present semaphores.
                    unsafe { dev.raw.queue_submit(dev.graphics_queue, &[info], fence) }
                };
                match q_res {
                    Ok(()) => {
                        dev.sync.commit_submit(signal, Vec::new());
                        (Ok(serial), false)
                    }
                    Err(err) => {
                        dev.sync.rollback_submit(signal);
                        let mapped = VulkanError::from_vk("vkQueueSubmit", err);
                        let lost = matches!(mapped, VulkanError::DeviceLost);
                        if lost { dev.mark_hardware_lost_locked(); }
                        (Err(mapped), lost)
                    }
                }
            }
        }
    };
    if hardware_lost {
        dev.notify_hardware_lost();
    }
    res
}

fn apply_final_image_states(transitions: &[SubresourceTransition]) {
    for tr in transitions {
        let idx = tr.texture.inner.subresource_index(tr.mip, tr.layer);
        if let Some(slot) = lock_unpoison(&tr.texture.inner.subresource_states).get_mut(idx) {
            *slot = tr.final_state;
        }
        if let Some(valid) = tr.final_valid_aspects {
            tr.texture.inner.set_transient_valid_aspects(tr.mip, tr.layer, valid);
        }
    }
}
