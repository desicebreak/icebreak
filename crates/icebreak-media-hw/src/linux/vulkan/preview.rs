//! Pictures read back from the encoder's GPU, scaled there to the size
//! they show at, as RGBA: Discord's preview of a stream, once every five
//! minutes, and a camera's self-view in a window that draws on the CPU.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use vulkanalia::{prelude::v1_3::*, vk};

use super::{
    context::Context,
    convert::{Output, Sampled},
    encoder::{VulkanEncoder, begin, submit},
    memory::{Buffer, buffer},
    record,
};
use crate::frame::DmabufBuffer;

/// A buffer pictures are read back into, `size` RGBA pixels.
pub(super) struct Readback {
    context: Arc<Context>,
    size: (u32, u32),
    buffer: Buffer,
}

impl Readback {
    fn new(context: &Arc<Context>, size: (u32, u32)) -> Result<Self> {
        let bytes = u64::from(size.0) * u64::from(size.1) * 4;
        // SAFETY: made as the spec gives it, and destroyed in `Drop`.
        let buffer = unsafe {
            buffer(
                context,
                bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                None,
            )?
        };
        Ok(Self {
            context: context.clone(),
            size,
            buffer,
        })
    }
}

impl Drop for Readback {
    fn drop(&mut self) {
        // SAFETY: each read back waits for its work, so nothing uses it.
        unsafe { self.buffer.destroy(&self.context.device) };
    }
}

impl VulkanEncoder {
    /// A `size` copy of a captured buffer as RGBA, scaled on the GPU: the
    /// one picture of a stream read back to the CPU, for Discord's preview.
    pub fn snapshot(&mut self, captured: &Arc<DmabufBuffer>, size: (u32, u32)) -> Result<Vec<u8>> {
        let imported = self.importer.get(captured)?;
        let sampled = Sampled::rgb(imported.view, imported.tone);
        let source = (imported.image, sampled);
        // Made for this one: it comes once every five minutes.
        let out = Readback::new(&self.context, size)?;
        self.read_back(source, &out.buffer, size, <[u8]>::to_vec)
    }

    /// Hands `take` the picture [`Self::encode_shared`] took last, scaled to
    /// `size` on the GPU, as RGBA rows: a camera's self-view.
    pub fn preview_uploaded(
        &mut self,
        size: (u32, u32),
        take: &mut dyn FnMut(&[u8]),
    ) -> Result<()> {
        if self.readback.as_ref().is_none_or(|kept| kept.size != size) {
            self.readback = None;
            self.readback = Some(Readback::new(&self.context, size)?);
        }
        let (Some(upload), Some(out)) = (&self.upload, &self.readback) else {
            bail!("nothing uploaded to preview");
        };
        // An upload stays in the compute queue's hands: nothing to acquire.
        let source = (vk::Image::null(), upload.sampled());
        self.read_back(source, &out.buffer, size, take)
    }

    /// Converts `source` (an imported image, or an upload's with a null
    /// image) to `size` RGBA on the GPU into `out`, and hands it to `take`.
    fn read_back<T>(
        &self,
        (image, sampled): (vk::Image, Sampled),
        out: &Buffer,
        size: (u32, u32),
        take: impl FnOnce(&[u8]) -> T,
    ) -> Result<T> {
        let context = &*self.context;
        let device = &context.device;
        let compute = &self.session.held.compute;
        let imported = !image.is_null();
        // SAFETY: the compute commands are idle (each frame's work is waited
        // for), and the readback buffer outlives this work, which is
        // waited for.
        unsafe {
            let read = (|| {
                device.reset_fences(&[compute.done])?;
                begin(context, compute.buffer)?;
                if imported {
                    record::barriers(
                        context,
                        compute.buffer,
                        &[record::source(context, image, true)],
                        &[],
                    );
                }
                self.converter.record(
                    compute.buffer,
                    sampled,
                    out.buffer,
                    Output::Rgba,
                    size,
                    size,
                )?;
                let written = vk::BufferMemoryBarrier2::builder()
                    .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                    .src_access_mask(vk::AccessFlags2::SHADER_STORAGE_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::HOST)
                    .dst_access_mask(vk::AccessFlags2::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(out.buffer)
                    .offset(0)
                    .size(vk::WHOLE_SIZE)
                    .build();
                let given_back: Vec<_> = imported
                    .then(|| record::source(context, image, false))
                    .into_iter()
                    .collect();
                record::barriers(context, compute.buffer, &given_back, &[written]);
                device.end_command_buffer(compute.buffer)?;
                submit(
                    context,
                    context.compute_queue,
                    compute.buffer,
                    None,
                    None,
                    compute.done,
                )?;
                device.wait_for_fences(&[compute.done], true, u64::MAX)?;
                Ok::<_, anyhow::Error>(())
            })();
            if read.is_err() {
                let _ = device.queue_wait_idle(context.compute_queue);
            }
            read.context("Vulkan didn't scale the preview")?;
            let bytes = out.size as usize;
            // SAFETY: mapped, `bytes` long, and written by the work waited
            // for above; nothing writes it until the next read back.
            Ok(take(std::slice::from_raw_parts(out.mapped, bytes)))
        }
    }
}
