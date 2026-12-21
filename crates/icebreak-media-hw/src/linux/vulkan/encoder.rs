//! One stream's encoder: for each frame, a compute submission converts the
//! captured picture into the session's NV12 input, and an encode
//! submission, waiting on it, compresses that; the CPU waits for both and
//! reads the bitstream out.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use vulkanalia::{prelude::v1_3::*, vk};

use super::{
    codec::Frame,
    context::{Context, Want},
    convert::{Converter, Output, Sampled},
    import::Importer,
    memory::buffer,
    record::{self, Encode, Rate},
    session::{SLOTS, Session},
    upload::Upload,
};
use crate::{
    GpuFrame, HwEncoder, VideoCodec,
    frame::{DmabufBuffer, Shared},
    linux::nodes::RenderNode,
};

/// The longest run of frames before the encoder makes a keyframe of its
/// own: three seconds at the fastest share, as VA-API's encoder does.
/// Discord asks for one whenever a viewer joins.
const KEYFRAME_EVERY: u32 = 360;

/// Encodes one codec through Vulkan Video on one GPU, from DMA-BUFs of any
/// size to pictures of the stream's.
pub struct VulkanEncoder {
    codec: VideoCodec,
    engine: String,
    // Dropped before the context they were made on.
    importer: Importer,
    upload: Option<Upload>,
    converter: Converter,
    session: Session,
    context: Arc<Context>,
    /// Pictures since the last keyframe, and which keyframe that was.
    index: u32,
    key_id: u16,
    /// The slot the next picture is reconstructed into.
    slot: u32,
    /// Whether the next picture starts over: the first, or the first after
    /// an encode failed.
    fresh: bool,
    applied: Option<Rate>,
    wanted: Rate,
}

impl VulkanEncoder {
    /// An encoder of `codec` on `node`, of `size` pictures at `fps` and
    /// `kbps`.
    pub fn new(
        node: &RenderNode,
        codec: VideoCodec,
        size: (u32, u32),
        fps: u32,
        kbps: u32,
    ) -> Result<Self> {
        let context = Context::open(node, Want::Encode(Some(codec)))?;
        let session = Session::new(context.clone(), codec, size)?;
        let converter = Converter::new(context.clone())?;
        let modes = session.capabilities.encode.rate_control_modes;
        let mode = [
            vk::VideoEncodeRateControlModeFlagsKHR::CBR,
            vk::VideoEncodeRateControlModeFlagsKHR::VBR,
        ]
        .into_iter()
        .find(|mode| modes.contains(*mode))
        .unwrap_or(vk::VideoEncodeRateControlModeFlagsKHR::DEFAULT);
        let name = node
            .path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        Ok(Self {
            codec,
            engine: format!("Vulkan Video ({name}, {})", context.name),
            importer: Importer::new(context.clone()),
            upload: None,
            converter,
            session,
            context,
            index: 0,
            key_id: 0,
            slot: 0,
            fresh: true,
            applied: None,
            wanted: Rate {
                kbps,
                fps: fps.max(1),
                gop: KEYFRAME_EVERY,
                mode,
            },
        })
    }

    /// The stream's size.
    pub fn size(&self) -> (u32, u32) {
        self.session.visible
    }

    /// Encodes a picture in shared memory, from a compositor that gives no
    /// DMA-BUFs: copied to the GPU once, then as [`HwEncoder::encode`].
    pub fn encode_shared(
        &mut self,
        picture: &Shared<'_>,
        keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        let upload = Upload::fit(&self.context, self.upload.take(), picture)?;
        let encoded = self.run(Source::Uploaded(&upload, picture), keyframe, out);
        self.upload = Some(upload);
        encoded
    }

    /// Lets go of the captured buffer `id`, which the capture has dropped.
    pub fn forget(&mut self, id: u64) {
        self.importer.forget(id);
    }

    /// A `size` copy of a captured buffer as RGBA, scaled on the GPU: the
    /// one picture of a stream read back to the CPU, for Discord's preview.
    pub fn snapshot(&mut self, captured: &Arc<DmabufBuffer>, size: (u32, u32)) -> Result<Vec<u8>> {
        let imported = self.importer.get(captured)?;
        let (image, view) = (imported.image, imported.view);
        let context = &*self.context;
        let device = &context.device;
        let bytes = u64::from(size.0) * u64::from(size.1) * 4;
        // SAFETY: the compute commands are idle (each frame's work is waited
        // for), and the readback buffer is destroyed after its work is done.
        unsafe {
            let out = buffer(
                context,
                bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                None,
            )?;
            let compute = &self.session.held.compute;
            let read = (|| {
                device.reset_fences(&[compute.done])?;
                begin(context, compute.buffer)?;
                record::barriers(
                    context,
                    compute.buffer,
                    &[record::source(context, image, true)],
                    &[],
                );
                self.converter.record(
                    compute.buffer,
                    Sampled::rgb(view),
                    out.buffer,
                    Output::Rgba,
                    size,
                    size,
                );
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
                record::barriers(
                    context,
                    compute.buffer,
                    &[record::source(context, image, false)],
                    &[written],
                );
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
                Ok::<_, anyhow::Error>(
                    std::slice::from_raw_parts(out.mapped, bytes as usize).to_vec(),
                )
            })();
            if read.is_err() {
                let _ = device.queue_wait_idle(context.compute_queue);
            }
            out.destroy(device);
            read.context("Vulkan didn't scale the preview")
        }
    }

    fn run(&mut self, source: Source<'_>, keyframe: bool, out: &mut Vec<u8>) -> Result<bool> {
        let key = keyframe || self.fresh || self.index >= KEYFRAME_EVERY;
        if key {
            self.index = 0;
            self.key_id = self.key_id.wrapping_add(1);
        }
        let encode = Encode {
            frame: Frame {
                key,
                key_id: self.key_id,
                index: self.index,
            },
            slot: self.slot,
            first: self.fresh,
            applied: self.applied,
            wanted: self.wanted,
        };
        // SAFETY: both queues' last work was waited for, so their command
        // buffers, the descriptor set and the pictures are free; what the
        // commands point at lives until they're done, which is waited for.
        match unsafe { self.submit(source, &encode) } {
            Ok(written) => {
                out.clear();
                if key {
                    out.extend_from_slice(&self.session.headers);
                }
                out.extend_from_slice(written);
            }
            Err(error) => {
                // Start over with a keyframe, its references laid out again.
                self.fresh = true;
                self.applied = None;
                return Err(error);
            }
        }
        self.fresh = false;
        self.applied = Some(self.wanted);
        self.slot = (self.slot + 1) % SLOTS;
        self.index += 1;
        Ok(key)
    }

    /// Converts and encodes one picture, and gives back its bitstream.
    unsafe fn submit(&self, source: Source<'_>, encode: &Encode) -> Result<&[u8]> {
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            let context = &*self.context;
            let device = &context.device;
            let held = &self.session.held;
            let (compute, coder) = (&held.compute, &held.encode);
            device.reset_fences(&[compute.done, coder.done])?;
            begin(context, compute.buffer)?;
            let (image, sampled, imported) = match source {
                Source::Imported(image, view) => (image, Sampled::rgb(view), true),
                Source::Uploaded(upload, picture) => {
                    upload.record(compute.buffer, picture)?;
                    (vk::Image::null(), upload.sampled(), false)
                }
            };
            record::convert(
                &self.session,
                &self.converter,
                compute.buffer,
                (image, sampled),
                imported,
            );
            device
                .end_command_buffer(compute.buffer)
                .context("Vulkan didn't record the convert pass")?;
            let converted = vk::SemaphoreSubmitInfo::builder()
                .semaphore(held.converted)
                .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
                .build();
            submit(
                context,
                context.compute_queue,
                compute.buffer,
                None,
                Some(converted),
                compute.done,
            )
            .context("Vulkan didn't run the convert pass")?;
            let wait = vk::SemaphoreSubmitInfo::builder()
                .semaphore(held.converted)
                .stage_mask(vk::PipelineStageFlags2::VIDEO_ENCODE_KHR)
                .build();
            let sent = (|| {
                device.reset_query_pool(held.query, 0, 1);
                begin(context, coder.buffer)?;
                record::encode(&self.session, coder.buffer, encode);
                device
                    .end_command_buffer(coder.buffer)
                    .context("Vulkan didn't record the encode")?;
                submit(
                    context,
                    context.encode_queue,
                    coder.buffer,
                    Some(wait),
                    None,
                    coder.done,
                )
                .context("Vulkan didn't run the encode")
            })();
            if sent.is_err() {
                // Take the semaphore back, so the next convert may signal it.
                let info =
                    vk::SubmitInfo2::builder().wait_semaphore_infos(std::slice::from_ref(&wait));
                let _ = device.queue_submit2(context.encode_queue, &[info], vk::Fence::null());
                let _ = device.queue_wait_idle(context.encode_queue);
            }
            device.wait_for_fences(&[compute.done], true, u64::MAX)?;
            sent?;
            device.wait_for_fences(&[coder.done], true, u64::MAX)?;
            // The feedback: where the bitstream starts in the buffer, how long
            // it is, and the query's status, negative on failure.
            let mut feedback = [0u32; 3];
            let bytes = std::slice::from_raw_parts_mut(
                feedback.as_mut_ptr().cast::<u8>(),
                size_of_val(&feedback),
            );
            device.get_query_pool_results(
                held.query,
                0,
                1,
                bytes,
                size_of_val(&feedback) as u64,
                vk::QueryResultFlags::WAIT | vk::QueryResultFlags::WITH_STATUS_KHR,
            )?;
            let [offset, length, status] = feedback;
            if (status as i32) <= 0 {
                bail!(
                    "Vulkan's encoder failed a picture, status {}",
                    status as i32
                );
            }
            let (offset, length) = (offset as usize, length as usize);
            if offset + length > held.bitstream.size as usize {
                bail!("Vulkan's encoder wrote past its buffer");
            }
            Ok(std::slice::from_raw_parts(
                held.bitstream.mapped.add(offset),
                length,
            ))
        }
    }
}

/// Where a frame's picture comes from.
enum Source<'a> {
    /// A captured DMA-BUF, imported: its image and view.
    Imported(vk::Image, vk::ImageView),
    /// A picture in shared memory, and where it.s uploaded to.
    Uploaded(&'a Upload, &'a Shared<'a>),
}

unsafe fn begin(context: &Context, command: vk::CommandBuffer) -> Result<()> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        context.device.begin_command_buffer(
            command,
            &vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        Ok(())
    }
}

/// Submits `command` to `queue`, waiting on and signalling a semaphore if
/// given, and signalling `done`.
unsafe fn submit(
    context: &Context,
    queue: vk::Queue,
    command: vk::CommandBuffer,
    wait: Option<vk::SemaphoreSubmitInfo>,
    signal: Option<vk::SemaphoreSubmitInfo>,
    done: vk::Fence,
) -> Result<()> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let commands = [vk::CommandBufferSubmitInfo::builder()
            .command_buffer(command)
            .build()];
        let waits: Vec<_> = wait.into_iter().collect();
        let signals: Vec<_> = signal.into_iter().collect();
        let info = vk::SubmitInfo2::builder()
            .command_buffer_infos(&commands)
            .wait_semaphore_infos(&waits)
            .signal_semaphore_infos(&signals);
        context.device.queue_submit2(queue, &[info], done)?;
        Ok(())
    }
}

impl HwEncoder for VulkanEncoder {
    fn codec(&self) -> VideoCodec {
        self.codec
    }

    fn engine(&self) -> &str {
        &self.engine
    }

    fn encode(&mut self, frame: &GpuFrame, keyframe: bool, out: &mut Vec<u8>) -> Result<bool> {
        let GpuFrame::Dmabuf(frame) = frame;
        let imported = self.importer.get(&frame.buffer)?;
        let source = Source::Imported(imported.image, imported.view);
        self.run(source, keyframe, out)
    }

    fn set_bitrate(&mut self, kbps: u32) {
        // The next frame's encode sets it, without a keyframe.
        self.wanted.kbps = kbps;
    }
}
