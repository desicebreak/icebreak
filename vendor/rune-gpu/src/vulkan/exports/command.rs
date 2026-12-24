//! Concrete zero-vtable command encoder, render/compute pass, and descriptor types for
//! `vulkan::exports`.

use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::ops::{Range, RangeBounds};
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::super::vk_ffi as vk;

use crate::error_hub::ErrorHub;
use crate::types::{
    BufferAddress, BufferAsyncError, BufferTransition, Color, DynamicOffset, Extent3d,
    ImageSubresourceRange, IndexFormat, MapMode, TexelCopyBufferInfo, TexelCopyTextureInfo,
    TextureTransition,
};

use super::super::command::{
    ColorAttachment, DepthStencilAttachment, RenderPassDesc, VulkanCommandBuffer,
    VulkanCommandEncoder,
};
use super::super::query::{VulkanQuerySet, validate};
pub use super::descriptors::*;
use super::resources::{
    BindGroup, Buffer, BufferSlice, ComputePipeline, QuerySet, RenderPipeline, Texture,
    report_vk_error, resolve_bounds,
};

pub struct CommandBuffer {
    pub(crate) raw: Option<VulkanCommandBuffer>,
}

impl fmt::Debug for CommandBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VulkanExportCommandBuffer").field("valid", &self.raw.is_some()).finish()
    }
}

pub(crate) type SharedEncoder = Arc<Mutex<Option<VulkanCommandEncoder>>>;

pub struct CommandEncoder {
    id: u64,
    pub(crate) enc: SharedEncoder,
    pub(crate) active_pass: Arc<AtomicBool>,
    hub: Arc<ErrorHub>,
}

impl fmt::Debug for CommandEncoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let valid = self.enc.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        f.debug_struct("VulkanExportCommandEncoder")
            .field("id", &self.id)
            .field("valid", &valid)
            .finish()
    }
}

impl PartialEq for CommandEncoder {
    fn eq(&self, other: &Self) -> bool { self.id == other.id }
}
impl Eq for CommandEncoder {}
impl Hash for CommandEncoder {
    fn hash<H: Hasher>(&self, state: &mut H) { self.id.hash(state); }
}

impl CommandEncoder {
    pub(super) fn new(id: u64, raw: Option<VulkanCommandEncoder>, hub: Arc<ErrorHub>) -> Self {
        Self {
            id,
            enc: Arc::new(Mutex::new(raw)),
            active_pass: Arc::new(AtomicBool::new(false)),
            hub,
        }
    }

    fn with_enc(&self, f: impl FnOnce(&mut VulkanCommandEncoder)) {
        if self.active_pass.load(Ordering::Acquire) {
            self.hub.report_validation(
                "CommandEncoder: cannot record commands while a render or compute pass is active",
            );
            return;
        }
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(enc) = guard.as_mut() { f(enc); }
    }

    /// Typed raw Vulkan command-buffer escape hatch for dmabuf / `AHardwareBuffer` interop.
    ///
    /// # Safety
    /// Any handles used inside `f` must belong to this device and stay alive until GPU completion.
    pub unsafe fn with_raw_vk_cmd<R>(
        &mut self,
        f: impl FnOnce(&vk::Device, vk::CommandBuffer) -> R,
    ) -> Option<R> {
        if self.active_pass.load(Ordering::Acquire) {
            self.hub.report_validation(
                "CommandEncoder::with_raw_vk_cmd: cannot record commands while a pass is active",
            );
            return None;
        }
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let enc = guard.as_mut()?;
        // SAFETY: caller upholds handle validity and lifetime through GPU completion.
        Some(unsafe { enc.with_raw_vk_cmd(f) })
    }

    pub fn copy_buffer_to_buffer(
        &mut self,
        source: &Buffer,
        source_offset: BufferAddress,
        destination: &Buffer,
        destination_offset: BufferAddress,
        copy_size: impl Into<Option<BufferAddress>>,
    ) {
        let (Some(src), Some(dst)) = (&source.raw, &destination.raw) else { return };
        let size = copy_size
            .into()
            .unwrap_or_else(|| src.size().saturating_sub(source_offset));
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.copy_buffer_to_buffer(src, source_offset, dst, destination_offset, size) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn copy_buffer_to_texture(
        &mut self,
        source: TexelCopyBufferInfo<&Buffer>,
        destination: TexelCopyTextureInfo<&Texture>,
        copy_size: Extent3d,
    ) {
        let (Some(src), Some(dst)) = (&source.buffer.raw, &destination.texture.raw) else { return };
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.copy_buffer_to_texture_aspect(
                src,
                source.layout.offset,
                source.layout.bytes_per_row.unwrap_or(0),
                source.layout.rows_per_image.unwrap_or(0),
                dst,
                destination.mip_level,
                destination.origin,
                copy_size,
                destination.aspect,
            ) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn copy_texture_to_buffer(
        &mut self,
        source: TexelCopyTextureInfo<&Texture>,
        destination: TexelCopyBufferInfo<&Buffer>,
        copy_size: Extent3d,
    ) {
        let (Some(src), Some(dst)) = (&source.texture.raw, &destination.buffer.raw) else { return };
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.copy_texture_to_buffer_aspect(
                src,
                source.mip_level,
                source.origin,
                dst,
                destination.layout.offset,
                destination.layout.bytes_per_row.unwrap_or(0),
                destination.layout.rows_per_image.unwrap_or(0),
                copy_size,
                source.aspect,
            ) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn copy_texture_to_texture(
        &mut self,
        source: TexelCopyTextureInfo<&Texture>,
        destination: TexelCopyTextureInfo<&Texture>,
        copy_size: Extent3d,
    ) {
        let (Some(src), Some(dst)) = (&source.texture.raw, &destination.texture.raw) else { return };
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.copy_texture_to_texture(
                src,
                source.mip_level,
                source.origin,
                source.aspect,
                dst,
                destination.mip_level,
                destination.origin,
                destination.aspect,
                copy_size,
            ) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn clear_buffer(&mut self, buffer: &Buffer, offset: BufferAddress, size: Option<BufferAddress>) {
        let Some(buf) = &buffer.raw else { return };
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.clear_buffer(buf, offset, size) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn clear_texture(&mut self, texture: &Texture, range: &ImageSubresourceRange) {
        let Some(tex) = &texture.raw else { return };
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.clear_texture(tex, range) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn write_timestamp(&mut self, query_set: &QuerySet, query_index: u32) {
        let Some(qs) = &query_set.raw else { return };
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.write_timestamp(qs, query_index) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn resolve_query_set(
        &mut self,
        query_set: &QuerySet,
        query_range: Range<u32>,
        destination: &Buffer,
        destination_offset: BufferAddress,
    ) {
        let (Some(qs), Some(dst)) = (&query_set.raw, &destination.raw) else { return };
        let hub = &self.hub;
        self.with_enc(|enc| {
            if let Err(err) = enc.resolve_query_set(qs, query_range, dst, destination_offset) {
                report_vk_error(hub, &err);
            }
        });
    }

    pub fn map_buffer_on_submit<S: RangeBounds<BufferAddress>>(
        &mut self,
        buffer: &Buffer,
        mode: MapMode,
        bounds: S,
        callback: impl FnOnce(Result<(), BufferAsyncError>) + Send + 'static,
    ) {
        let Some(buf) = &buffer.raw else {
            callback(Err(BufferAsyncError));
            return;
        };
        let range = resolve_bounds(bounds, buf.size());
        let cell = Mutex::new(Some(callback));
        self.with_enc(|enc| {
            enc.map_buffer_on_submit(
                buf,
                mode,
                range,
                Box::new(move |res| {
                    if let Some(cb) = cell.lock().unwrap_or_else(|e| e.into_inner()).take() { cb(res); }
                }),
            )
        });
    }

    pub fn on_submitted_work_done(&self, callback: impl FnOnce() + Send + 'static) {
        let cell = Mutex::new(Some(callback));
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(enc) = guard.as_mut() {
            enc.on_submitted_work_done(move || {
                if let Some(cb) = cell.lock().unwrap_or_else(|e| e.into_inner()).take() { cb(); }
            });
        }
    }

    pub fn transition_resources<'a>(
        &mut self,
        buffer_transitions: impl Iterator<Item = BufferTransition<&'a Buffer>>,
        texture_transitions: impl Iterator<Item = TextureTransition<&'a Texture>>,
    ) {
        let has_buf = buffer_transitions.count() != 0;
        let texs: Vec<_> = texture_transitions.collect();
        let hub = &self.hub;
        self.with_enc(|enc| {
            if has_buf { enc.flush_pending_transfer_barrier(); }
            for tt in texs {
                let Some(raw) = &tt.texture.raw else { continue };
                if let Err(err) = super::super::pass_state::transition_texture_selector(enc, raw, tt.selector, tt.state) {
                    report_vk_error(hub, &err);
                }
            }
        });
    }

    #[allow(dead_code)]
    pub(crate) fn try_generate_mipmaps_blit(&mut self, texture: &Texture) -> bool {
        let Some(raw) = &texture.raw else { return false };
        if self.active_pass.load(Ordering::Acquire) {
            return false;
        }
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(enc) = guard.as_mut() else { return false };
        matches!(enc.generate_mipmaps_blit(raw), Ok(true))
    }

    pub fn push_debug_group(&mut self, _label: &str) {}
    pub fn pop_debug_group(&mut self) {}
    pub fn insert_debug_marker(&mut self, _label: &str) {}

    pub fn begin_render_pass<'a>(&'a mut self, desc: &RenderPassDescriptor<'_>) -> RenderPass<'a> {
        let hub = Arc::clone(&self.hub);
        if self
            .active_pass
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            hub.report_validation(
                "CommandEncoder::begin_render_pass: another pass is already active on this encoder",
            );
            return RenderPass::invalid(Arc::clone(&self.enc), hub);
        }
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(enc) = guard.as_mut() else {
            self.active_pass.store(false, Ordering::Release);
            return RenderPass::invalid(Arc::clone(&self.enc), hub);
        };
        const INLINE_COLOR_ATTS: usize = 8;
        let mut inline_atts: [Option<ColorAttachment<'_>>; INLINE_COLOR_ATTS] = [const { None }; INLINE_COLOR_ATTS];
        let mut heap_atts: Vec<Option<ColorAttachment<'_>>> = Vec::new();
        let use_inline = desc.color_attachments.len() <= INLINE_COLOR_ATTS;
        if !use_inline {
            heap_atts.reserve(desc.color_attachments.len());
        }
        for (idx, slot) in desc.color_attachments.iter().enumerate() {
            let built = match slot {
                None => None,
                Some(att) => {
                    let Some(view) = &att.view.raw else {
                        self.active_pass.store(false, Ordering::Release);
                        return RenderPass::invalid(Arc::clone(&self.enc), hub);
                    };
                    let resolve_target = match att.resolve_target {
                        Some(r) => match &r.raw {
                            Some(v) => Some(v),
                            None => {
                                self.active_pass.store(false, Ordering::Release);
                                return RenderPass::invalid(Arc::clone(&self.enc), hub);
                            }
                        },
                        None => None,
                    };
                    Some(ColorAttachment { view, resolve_target, ops: att.ops })
                }
            };
            if use_inline {
                inline_atts[idx] = built;
            } else {
                heap_atts.push(built);
            }
        }
        let color_slice: &[Option<ColorAttachment<'_>>] = if use_inline {
            &inline_atts[..desc.color_attachments.len()]
        } else {
            &heap_atts
        };
        let ds_att = match &desc.depth_stencil_attachment {
            Some(ds) => match &ds.view.raw {
                Some(view) => Some(DepthStencilAttachment {
                    view,
                    depth_ops: ds.depth_ops,
                    stencil_ops: ds.stencil_ops,
                }),
                None => {
                    self.active_pass.store(false, Ordering::Release);
                    return RenderPass::invalid(Arc::clone(&self.enc), hub);
                }
            },
            None => None,
        };
        let raw_desc = RenderPassDesc {
            color_attachments: color_slice,
            depth_stencil_attachment: ds_att,
        };
        let ts_in = desc.timestamp_writes.as_ref().map(|t| {
            (t.query_set.raw.as_ref(), t.beginning_of_pass_write_index, t.end_of_pass_write_index)
        });
        let occ_in = desc.occlusion_query_set.map(|q| q.raw.as_ref());
        let queries = validate::resolve_pass_timestamps(&enc.shared, ts_in)
            .and_then(|(b, e)| validate::resolve_pass_occlusion(&enc.shared, occ_in).map(|o| (b, e, o)));
        let began = queries.and_then(|(begin_ts, end_ts, oqs)| {
            enc.begin_render_pass_with_pre(&raw_desc, |e| {
                // Reset occlusion pool outside the pass and write begin timestamp only after pass setup succeeds (P1-7).
                if let Some(ref o) = oqs { e.reset_query_set(o, 0..o.count())?; }
                if let Some((qs, idx)) = begin_ts { e.write_timestamp(qs, idx)?; }
                Ok(())
            })
            .map(core::mem::forget)?;
            if let Some(ref o) = oqs { enc.uses.push_query_set(o); }
            Ok((oqs, end_ts))
        });
        match began {
            Ok((occlusion_query_set, end_timestamp)) => RenderPass {
                enc: Arc::clone(&self.enc),
                active_pass: Some(Arc::clone(&self.active_pass)),
                hub,
                active: true,
                occlusion_query_set,
                active_occlusion_query: None,
                end_timestamp,
                _marker: PhantomData,
            },
            Err(err) => {
                self.active_pass.store(false, Ordering::Release);
                report_vk_error(&hub, &err);
                RenderPass::invalid(Arc::clone(&self.enc), hub)
            }
        }
    }

    #[must_use]
    pub fn begin_compute_pass<'a>(&'a mut self, desc: &ComputePassDescriptor<'_>) -> ComputePass<'a> {
        let hub = Arc::clone(&self.hub);
        if self
            .active_pass
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            hub.report_validation(
                "CommandEncoder::begin_compute_pass: another pass is already active on this encoder",
            );
            return ComputePass::invalid(Arc::clone(&self.enc), hub);
        }
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(enc) = guard.as_mut() else {
            self.active_pass.store(false, Ordering::Release);
            return ComputePass::invalid(Arc::clone(&self.enc), hub);
        };
        let ts_in = desc.timestamp_writes.as_ref().map(|t| {
            (t.query_set.raw.as_ref(), t.beginning_of_pass_write_index, t.end_of_pass_write_index)
        });
        let queries = validate::resolve_pass_timestamps(&enc.shared, ts_in);
        let end_timestamp = match queries.and_then(|(begin_ts, end_ts)| {
            if let Some((qs, idx)) = begin_ts { enc.write_timestamp(qs, idx)?; }
            Ok(end_ts)
        }) {
            Ok(end_ts) => end_ts,
            Err(err) => {
                self.active_pass.store(false, Ordering::Release);
                report_vk_error(&hub, &err);
                return ComputePass::invalid(Arc::clone(&self.enc), hub);
            }
        };
        enc.flush_pending_transfer_barrier();
        enc.reset_pass_state();
        ComputePass {
            enc: Arc::clone(&self.enc),
            active_pass: Some(Arc::clone(&self.active_pass)),
            hub,
            active: true,
            end_timestamp,
            _marker: PhantomData,
        }
    }

    #[must_use]
    pub fn finish(self) -> CommandBuffer {
        if self.active_pass.load(Ordering::Acquire) {
            self.hub.report_validation(
                "CommandEncoder::finish: cannot finish encoder while a render or compute pass is still active",
            );
            return CommandBuffer { raw: None };
        }
        let enc = self.enc.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(enc) = enc else {
            return CommandBuffer { raw: None };
        };
        match enc.finish() {
            Ok(cb) => CommandBuffer { raw: Some(cb) },
            Err(err) => {
                report_vk_error(&self.hub, &err);
                CommandBuffer { raw: None }
            }
        }
    }
}

pub struct RenderPass<'a> {
    enc: SharedEncoder,
    active_pass: Option<Arc<AtomicBool>>,
    hub: Arc<ErrorHub>,
    pub(crate) active: bool,
    pub(crate) occlusion_query_set: Option<VulkanQuerySet>,
    active_occlusion_query: Option<u32>,
    pub(crate) end_timestamp: Option<(VulkanQuerySet, u32)>,
    _marker: PhantomData<&'a mut CommandEncoder>,
}

impl RenderPass<'_> {
    fn invalid(enc: SharedEncoder, hub: Arc<ErrorHub>) -> Self {
        Self {
            enc,
            active_pass: None,
            hub,
            active: false,
            occlusion_query_set: None,
            active_occlusion_query: None,
            end_timestamp: None,
            _marker: PhantomData,
        }
    }

    /// Erases the borrow on [`CommandEncoder`], matching `wgpu::RenderPass::forget_lifetime`.
    #[must_use]
    pub fn forget_lifetime(mut self) -> RenderPass<'static> {
        let active = core::mem::replace(&mut self.active, false);
        RenderPass {
            enc: Arc::clone(&self.enc),
            active_pass: self.active_pass.take(),
            hub: Arc::clone(&self.hub),
            active,
            occlusion_query_set: self.occlusion_query_set.take(),
            active_occlusion_query: self.active_occlusion_query.take(),
            end_timestamp: self.end_timestamp.take(),
            _marker: PhantomData,
        }
    }

    #[inline]
    fn with_raw_pass(&mut self, f: impl FnOnce(&mut super::super::command::VulkanRenderPass<'_>)) {
        if !self.active { return; }
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(enc) = guard.as_mut() else { return };
        let mut temp = super::super::command::VulkanRenderPass {
            encoder: enc,
            occlusion_query_set: self.occlusion_query_set.take(),
            active_occlusion_query: self.active_occlusion_query.take(),
            end_timestamp: None,
        };
        f(&mut temp);
        self.occlusion_query_set = temp.occlusion_query_set.take();
        self.active_occlusion_query = temp.active_occlusion_query.take();
        // Do not run `VulkanRenderPass::drop` (which ends the render pass); `exports::RenderPass::drop` ends it.
        core::mem::forget(temp);
    }

    #[inline]
    fn with_raw_pass_res(
        &mut self,
        f: impl FnOnce(&mut super::super::command::VulkanRenderPass<'_>) -> Result<(), super::super::VulkanError>,
    ) {
        if !self.active { return; }
        let res = {
            let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
            let Some(enc) = guard.as_mut() else { return };
            let mut temp = super::super::command::VulkanRenderPass {
                encoder: enc,
                occlusion_query_set: self.occlusion_query_set.take(),
                active_occlusion_query: self.active_occlusion_query.take(),
                end_timestamp: None,
            };
            let res = f(&mut temp);
            self.occlusion_query_set = temp.occlusion_query_set.take();
            self.active_occlusion_query = temp.active_occlusion_query.take();
            // Do not run `VulkanRenderPass::drop` (which ends the render pass); `exports::RenderPass::drop` ends it.
            core::mem::forget(temp);
            res
        };
        if let Err(err) = res {
            report_vk_error(&self.hub, &err);
        }
    }

    pub fn set_pipeline(&mut self, pipeline: &RenderPipeline) {
        match pipeline.raw() {
            Some(pl) => self.with_raw_pass_res(|p| p.set_pipeline(pl)),
            None => self.with_raw_pass(|p| p.encoder.clear_bound_graphics_pipeline()),
        }
    }

    pub fn set_bind_group<'b>(
        &mut self,
        index: u32,
        bind_group: impl Into<Option<&'b BindGroup>>,
        offsets: &[DynamicOffset],
    ) {
        match bind_group.into() {
            None => self.with_raw_pass_res(|p| p.set_bind_group(index, None, offsets)),
            Some(bg) => match &bg.raw {
                Some(raw) => self.with_raw_pass_res(|p| p.set_bind_group(index, Some(raw), offsets)),
                None => self.with_raw_pass_res(|p| p.encoder.pass_binds.poison_bind_group(index)),
            },
        }
    }

    pub fn set_vertex_buffer(&mut self, slot: u32, buffer_slice: BufferSlice<'_>) {
        let Some(buf) = &buffer_slice.buffer.raw else { return };
        let offset = buffer_slice.offset;
        self.with_raw_pass_res(|p| p.set_vertex_buffer(slot, buf, offset));
    }

    pub fn set_index_buffer(&mut self, buffer_slice: BufferSlice<'_>, index_format: IndexFormat) {
        let Some(buf) = &buffer_slice.buffer.raw else { return };
        let offset = buffer_slice.offset;
        self.with_raw_pass_res(|p| p.set_index_buffer(buf, offset, index_format));
    }

    pub fn set_immediates(&mut self, offset: u32, data: &[u8]) {
        self.with_raw_pass_res(|p| p.set_immediates(offset, data));
    }

    pub fn set_viewport(&mut self, x: f32, y: f32, w: f32, h: f32, min_depth: f32, max_depth: f32) {
        self.with_raw_pass(|p| p.set_viewport(x, y, w, h, min_depth, max_depth));
    }
    pub fn set_scissor_rect(&mut self, x: u32, y: u32, w: u32, h: u32) {
        self.with_raw_pass(|p| p.set_scissor_rect(x, y, w, h));
    }
    pub fn set_blend_constant(&mut self, color: Color) {
        self.with_raw_pass(|p| p.set_blend_constant(color));
    }
    pub fn set_stencil_reference(&mut self, reference: u32) {
        self.with_raw_pass(|p| p.set_stencil_reference(reference));
    }

    pub fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) {
        self.with_raw_pass(|p| {
            p.draw(
                vertices.end.saturating_sub(vertices.start),
                instances.end.saturating_sub(instances.start),
                vertices.start,
                instances.start,
            );
        });
    }

    pub fn draw_indexed(&mut self, indices: Range<u32>, base_vertex: i32, instances: Range<u32>) {
        self.with_raw_pass(|p| {
            p.draw_indexed(
                indices.end.saturating_sub(indices.start),
                instances.end.saturating_sub(instances.start),
                indices.start,
                base_vertex,
                instances.start,
            );
        });
    }

    pub fn draw_indirect(&mut self, indirect_buffer: &Buffer, indirect_offset: BufferAddress) {
        let Some(buf) = &indirect_buffer.raw else { return };
        self.with_raw_pass_res(|p| p.draw_indirect(buf, indirect_offset));
    }

    pub fn draw_indexed_indirect(&mut self, indirect_buffer: &Buffer, indirect_offset: BufferAddress) {
        let Some(buf) = &indirect_buffer.raw else { return };
        self.with_raw_pass_res(|p| p.draw_indexed_indirect(buf, indirect_offset));
    }

    pub fn begin_occlusion_query(&mut self, query_index: u32) {
        self.with_raw_pass_res(|p| p.begin_occlusion_query(query_index));
    }

    pub fn end_occlusion_query(&mut self) {
        self.with_raw_pass_res(|p| p.end_occlusion_query());
    }

    pub fn push_debug_group(&mut self, _label: &str) {}
    pub fn pop_debug_group(&mut self) {}
    pub fn insert_debug_marker(&mut self, _label: &str) {}
}

impl Drop for RenderPass<'_> {
    fn drop(&mut self) {
        if !self.active { return; }
        self.active = false;
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(enc) = guard.as_mut() else { return };
        if let (Some(qs), Some(index)) = (self.occlusion_query_set.as_ref(), self.active_occlusion_query.take()) {
            // SAFETY: closes an unclosed occlusion query before ending the render pass (VUID-07004).
            unsafe { enc.shared.raw.cmd_end_query(enc.active, qs.raw(), index) };
            enc.record_cmd(1);
            self.hub.report_validation("RenderPass ended with an active occlusion query (missing end_occlusion_query)");
        }
        // SAFETY: closes the render pass opened by `CommandEncoder::begin_render_pass`.
        unsafe { enc.shared.raw.cmd_end_render_pass(enc.active) };
        enc.record_cmd(1);
        enc.reset_pass_state();
        enc.flush_post_pass_transitions();
        if let Some((qs, idx)) = self.end_timestamp.take() {
            if let Err(err) = enc.write_timestamp(&qs, idx) { report_vk_error(&self.hub, &err); }
        }
        if let Some(flag) = self.active_pass.take() { flag.store(false, Ordering::Release); }
    }
}

pub struct ComputePass<'a> {
    enc: SharedEncoder,
    active_pass: Option<Arc<AtomicBool>>,
    hub: Arc<ErrorHub>,
    pub(crate) active: bool,
    pub(crate) end_timestamp: Option<(VulkanQuerySet, u32)>,
    _marker: PhantomData<&'a mut CommandEncoder>,
}

impl ComputePass<'_> {
    fn invalid(enc: SharedEncoder, hub: Arc<ErrorHub>) -> Self {
        Self { enc, active_pass: None, hub, active: false, end_timestamp: None, _marker: PhantomData }
    }

    /// Erases the borrow on [`CommandEncoder`], matching `wgpu::ComputePass::forget_lifetime`.
    #[must_use]
    pub fn forget_lifetime(mut self) -> ComputePass<'static> {
        let active = core::mem::replace(&mut self.active, false);
        ComputePass {
            enc: Arc::clone(&self.enc),
            active_pass: self.active_pass.take(),
            hub: Arc::clone(&self.hub),
            active,
            end_timestamp: self.end_timestamp.take(),
            _marker: PhantomData,
        }
    }

    #[inline]
    fn with_raw_pass(&mut self, f: impl FnOnce(&mut super::super::command::VulkanComputePass<'_>)) {
        if !self.active { return; }
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(enc) = guard.as_mut() else { return };
        let mut temp = super::super::command::VulkanComputePass {
            encoder: enc,
            end_timestamp: None,
        };
        f(&mut temp);
        core::mem::forget(temp);
    }

    #[inline]
    fn with_raw_pass_res(
        &mut self,
        f: impl FnOnce(&mut super::super::command::VulkanComputePass<'_>) -> Result<(), super::super::VulkanError>,
    ) {
        if !self.active { return; }
        let res = {
            let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
            let Some(enc) = guard.as_mut() else { return };
            let mut temp = super::super::command::VulkanComputePass {
                encoder: enc,
                end_timestamp: None,
            };
            let res = f(&mut temp);
            core::mem::forget(temp);
            res
        };
        if let Err(err) = res {
            report_vk_error(&self.hub, &err);
        }
    }

    pub fn set_pipeline(&mut self, pipeline: &ComputePipeline) {
        match &pipeline.raw {
            Some(pl) => self.with_raw_pass_res(|p| p.set_pipeline(pl)),
            None => self.with_raw_pass(|p| p.encoder.clear_bound_compute_pipeline()),
        }
    }

    pub fn set_bind_group<'b>(
        &mut self,
        index: u32,
        bind_group: impl Into<Option<&'b BindGroup>>,
        offsets: &[DynamicOffset],
    ) {
        match bind_group.into() {
            None => self.with_raw_pass_res(|p| p.set_bind_group(index, None, offsets)),
            Some(bg) => match &bg.raw {
                Some(raw) => self.with_raw_pass_res(|p| p.set_bind_group(index, Some(raw), offsets)),
                None => self.with_raw_pass_res(|p| p.encoder.pass_binds.poison_bind_group(index)),
            },
        }
    }

    pub fn set_immediates(&mut self, offset: u32, data: &[u8]) {
        self.with_raw_pass_res(|p| p.set_immediates(offset, data));
    }

    pub fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) {
        self.with_raw_pass(|p| p.dispatch_workgroups(x, y, z));
    }

    pub fn dispatch_workgroups_indirect(&mut self, indirect_buffer: &Buffer, indirect_offset: BufferAddress) {
        let Some(buf) = &indirect_buffer.raw else { return };
        self.with_raw_pass_res(|p| p.dispatch_workgroups_indirect(buf, indirect_offset));
    }

    pub fn push_debug_group(&mut self, _label: &str) {}
    pub fn pop_debug_group(&mut self) {}
    pub fn insert_debug_marker(&mut self, _label: &str) {}
}

impl Drop for ComputePass<'_> {
    fn drop(&mut self) {
        if !self.active { return; }
        self.active = false;
        let mut guard = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(enc) = guard.as_mut() else { return };
        enc.reset_pass_state();
        enc.flush_post_pass_transitions();
        if let Some((qs, idx)) = self.end_timestamp.take() {
            if let Err(err) = enc.write_timestamp(&qs, idx) { report_vk_error(&self.hub, &err); }
        }
        if let Some(flag) = self.active_pass.take() { flag.store(false, Ordering::Release); }
    }
}