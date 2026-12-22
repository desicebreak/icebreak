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
    convert::{Converter, Sampled, Tone},
    import::Importer,
    preview::Readback,
    record::{self, Encode, Rate},
    session::{SLOTS, Session},
    settings::Settings,
    upload::Upload,
};
use crate::{GpuFrame, HwEncoder, VideoCodec, frame::Shared, linux::nodes::RenderNode};

/// The seconds after which the encoder makes a keyframe of its own. Whoever
/// receives the stream asks for one when a viewer joins or loses a picture;
/// this is for a request that got lost.
const KEYFRAME_SECONDS: u32 = 30;

/// Encodes one codec through Vulkan Video on one GPU, from DMA-BUFs of any
/// size to pictures of the stream's.
pub struct VulkanEncoder {
    codec: VideoCodec,
    engine: String,
    // Dropped before the context they were made on.
    pub(super) importer: Importer,
    pub(super) upload: Option<Upload>,
    /// Where previews are read back to, kept while their size stays.
    pub(super) readback: Option<Readback>,
    pub(super) converter: Converter,
    pub(super) session: Session,
    pub(super) context: Arc<Context>,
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
    /// When the last picture's convert pass was done, to time its encode
    /// apart from it.
    #[cfg(feature = "fixtures")]
    pub(super) converted: std::cell::Cell<Option<std::time::Instant>>,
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
        let name = node
            .path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let engine = format!("Vulkan Video ({name}, {})", context.name);
        Self::on(context, engine, codec, size, fps, kbps, Settings::STREAM)
    }

    /// Another encoder on this one's device, of `size` pictures at `fps`
    /// and `kbps`: a simulcast layer, which encodes what this one uploads
    /// ([`super::VulkanLayers`]).
    pub(super) fn beside(&self, size: (u32, u32), fps: u32, kbps: u32) -> Result<Self> {
        Self::on(
            self.context.clone(),
            self.engine.clone(),
            self.codec,
            size,
            fps,
            kbps,
            self.session.settings,
        )
    }

    pub(super) fn on(
        context: Arc<Context>,
        engine: String,
        codec: VideoCodec,
        size: (u32, u32),
        fps: u32,
        kbps: u32,
        settings: Settings,
    ) -> Result<Self> {
        let session = Session::new(context.clone(), codec, size, settings)?;
        let converter = Converter::new(context.clone())?;
        Ok(Self {
            codec,
            engine,
            importer: Importer::new(context.clone()),
            upload: None,
            readback: None,
            converter,
            session,
            context,
            index: 0,
            key_id: 0,
            slot: 0,
            fresh: true,
            applied: None,
            #[cfg(feature = "fixtures")]
            converted: Default::default(),
            wanted: Rate {
                kbps,
                fps: fps.max(1),
                gop: fps.max(1) * KEYFRAME_SECONDS,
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
        let encoded = self.run(Source::Uploaded(&upload, Some(picture)), keyframe, out);
        self.upload = Some(upload);
        encoded
    }

    /// Copies `picture` to the GPU into this encoder's upload, encoding
    /// nothing, for [`Self::encode_uploaded`] and the self-view.
    pub(super) fn upload(&mut self, picture: &Shared<'_>) -> Result<()> {
        let upload = Upload::fit(&self.context, self.upload.take(), picture)?;
        let context = &*self.context;
        let compute = &self.session.held.compute;
        // SAFETY: the compute commands are idle, as each frame's work is
        // waited for, and the upload outlives this work, which is waited
        // for.
        let copied = unsafe {
            (|| {
                context.device.reset_fences(&[compute.done])?;
                begin(context, compute.buffer)?;
                upload.record(compute.buffer, picture)?;
                context.device.end_command_buffer(compute.buffer)?;
                submit(
                    context,
                    context.compute_queue,
                    compute.buffer,
                    None,
                    None,
                    compute.done,
                )?;
                context
                    .device
                    .wait_for_fences(&[compute.done], true, u64::MAX)?;
                Ok::<_, anyhow::Error>(())
            })()
        };
        if copied.is_err() {
            // SAFETY: waits for the queue; nothing else is asked of it.
            let _ = unsafe { context.device.queue_wait_idle(context.compute_queue) };
        }
        self.upload = Some(upload);
        copied.context("Vulkan didn't upload the picture")
    }

    /// Encodes what `upload` holds, uploaded by an encoder on this one's
    /// device: as [`Self::encode_shared`], without copying it again. The
    /// upload's images were left for the compute queue every encoder on
    /// the device submits to, behind a barrier later submissions there
    /// wait on.
    pub(super) fn encode_uploaded(
        &mut self,
        upload: &Upload,
        keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        self.run(Source::Uploaded(upload, None), keyframe, out)
    }

    /// What [`Self::upload`] or [`Self::encode_shared`] left, taken out to
    /// be shared, and given back.
    pub(super) fn take_upload(&mut self) -> Option<Upload> {
        self.upload.take()
    }

    pub(super) fn give_upload(&mut self, upload: Option<Upload>) {
        self.upload = upload;
    }

    /// Lets go of the captured buffer `id`, which the capture has dropped.
    pub fn forget(&mut self, id: u64) {
        self.importer.forget(id);
    }

    fn run(&mut self, source: Source<'_>, keyframe: bool, out: &mut Vec<u8>) -> Result<bool> {
        let key = keyframe || self.fresh || self.index >= self.wanted.gop;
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
                out.extend_from_slice(self.codec.unpadded(written));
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
                Source::Imported(image, view, tone) => (image, Sampled::rgb(view, tone), true),
                Source::Uploaded(upload, picture) => {
                    if let Some(picture) = picture {
                        upload.record(compute.buffer, picture)?;
                    }
                    (vk::Image::null(), upload.sampled(), false)
                }
            };
            record::convert(
                &self.session,
                &self.converter,
                compute.buffer,
                (image, sampled),
                imported,
            )?;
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
            #[cfg(feature = "fixtures")]
            self.converted.set(Some(std::time::Instant::now()));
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
    /// A captured DMA-BUF, imported: its image, view and tone mapping.
    Imported(vk::Image, vk::ImageView, Option<Tone>),
    /// Where a picture in shared memory is uploaded to, and the picture
    /// when it's still to be copied there.
    Uploaded(&'a Upload, Option<&'a Shared<'a>>),
}

pub(super) unsafe fn begin(context: &Context, command: vk::CommandBuffer) -> Result<()> {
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
pub(super) unsafe fn submit(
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
        let source = Source::Imported(imported.image, imported.view, imported.tone);
        self.run(source, keyframe, out)
    }

    fn set_bitrate(&mut self, kbps: u32) {
        // The next frame's encode sets it, without a keyframe.
        self.wanted.kbps = kbps;
    }
}
