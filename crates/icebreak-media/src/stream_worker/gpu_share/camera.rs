//! Going live with a camera on Linux: its PipeWire node takes the portal's
//! place, its pictures come in shared memory, and each is uploaded once to
//! the GPU that encodes it. The window's preview and Discord's are read
//! back from that upload, scaled on the GPU.

use super::*;

/// Shares the camera `id`, encoding it with the first of `engines` that
/// opens, on `vulkan`'s instance where it's Vulkan Video.
pub(in crate::stream_worker) fn share(
    id: &str,
    gpu: Option<&GpuTarget>,
    engines: Vec<Engine>,
    vulkan: Option<vulkan::Keep>,
    sink: Sink,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let order: Vec<String> = engines.iter().map(Engine::label).collect();
    tracing::info!(?order, "encoders for the camera");
    let casting = Casting::camera(id, &sink)?;
    let preview = gpu.and_then(|gpu| Some((FrameSender::from_env()?, gpu.importable.clone())));
    let mut share = GpuShare::new(engines, sink, preview);
    share.vulkan = vulkan;
    share.run(casting, false, stop, report)
}

impl Casting {
    /// The camera `id`, filming at most the share's size and rate.
    pub(in crate::stream_worker) fn camera(id: &str, sink: &Sink) -> Result<Self> {
        let size = (sink.bounds.0, sink.bounds.1, sink.fps);
        let (capture, name) = crate::camera::pipewire::connect(id, size)?;
        Ok(Self {
            capture,
            _portal: None,
            offer: crate::camera::pipewire::offer(size),
            title: Some(name),
        })
    }
}

impl GpuShare {
    /// The picture uploaded last, scaled to the size the window draws it
    /// and read back, once it's due.
    pub(super) fn show_uploaded(&mut self) {
        let (Some((encoder, _, _)), Some(Last::Memory(frame))) = (&mut self.encoder, &self.last)
        else {
            return;
        };
        if !self.sink.local_preview_due(Instant::now()) {
            return;
        }
        let size = self.sink.preview_size(frame.width, frame.height);
        let writer = &mut self.sink.writer;
        let mut take =
            |rgba: &[u8]| writer.write(size.0, size.1, |pixels| pixels.copy_from_slice(rgba));
        if let Err(error) = encoder.preview_uploaded(size, &mut take) {
            tracing::debug!(error = format!("{error:#}"), "no preview read back");
        }
    }
}

/// The picture `encoder` uploaded last, `size` large, read back.
pub(super) fn uploaded(encoder: &mut ShareEncoder, size: (u32, u32)) -> Result<Vec<u8>> {
    let mut rgba = Vec::new();
    encoder.preview_uploaded(size, &mut |read| rgba.extend_from_slice(read))?;
    Ok(rgba)
}
