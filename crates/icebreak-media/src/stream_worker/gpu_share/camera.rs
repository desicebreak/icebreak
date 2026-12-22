//! Going live from shared memory on Linux: a camera's PipeWire node, an X11
//! server or the test pattern gives each picture there, and it's uploaded
//! once to the GPU that encodes it. The window's preview and Discord's are
//! read back from that upload, scaled on the GPU.

use super::*;

impl Casting {
    /// The camera `id`, filming at most the share's size and rate, or the
    /// test pattern camera's bars.
    pub(in crate::stream_worker) fn camera(id: &str, sink: &Sink) -> Result<Self> {
        if id == crate::camera::TEST_PATTERN {
            return Ok(Self {
                capture: Capture::Pattern(super::casting::Pattern::default()),
                _portal: None,
                what: "camera",
                title: Some(crate::camera::TEST_PATTERN_NAME.into()),
            });
        }
        let size = (sink.bounds.0, sink.bounds.1, sink.fps);
        let (capture, name) = crate::camera::pipewire::connect(id, size)?;
        Ok(Self {
            capture: Capture::PipeWire(capture),
            _portal: None,
            what: "camera",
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
        match encoder.preview_uploaded(size, &mut take) {
            Ok(()) => self.sink.delivery = Some(Delivery::Copies),
            Err(error) => {
                tracing::debug!(error = format!("{error:#}"), "no preview read back");
            }
        }
    }
}

/// The picture `encoder` uploaded last, `size` large, read back.
pub(super) fn uploaded(encoder: &mut ShareEncoder, size: (u32, u32)) -> Result<Vec<u8>> {
    let mut rgba = Vec::new();
    encoder.preview_uploaded(size, &mut |read| rgba.extend_from_slice(read))?;
    Ok(rgba)
}
