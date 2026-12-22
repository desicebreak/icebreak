//! The picture on the graphics card: NVENC's textures for the stream, and the
//! small copies read back for the previews. What goes out, and when, is
//! `outgoing`'s, as for a picture in memory.

use livekit::webrtc::{native::yuv_helper, video_frame::I420Buffer};
use windows::{
    Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D},
    core::Interface,
};

use super::convert::Converter;
use crate::{
    encode::{self, Encoder},
    stream_worker::{outgoing::Picture, *},
};

/// A converted picture, in `planes` for NVENC on `device`.
pub(super) struct OnCard<'a> {
    pub(super) planes: &'a ID3D11Texture2D,
    pub(super) device: &'a ID3D11Device,
    pub(super) size: (u32, u32),
}

impl Picture for OnCard<'_> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn open(&self, sink: &Sink, codec: Codec, kbps: u32) -> Result<Encoder> {
        let (width, height) = self.size;
        let effort = sink.hardware.unwrap_or_default();
        // SAFETY: `device` is the capture's, with multithread protection, and
        // the converter's textures are its own.
        unsafe {
            Encoder::on_device(
                codec,
                self.device.as_raw(),
                width,
                height,
                sink.fps,
                kbps,
                effort,
            )
        }
    }

    fn encode(
        &mut self,
        encoder: &mut Encoder,
        _pts: u64,
        keyframe: bool,
    ) -> Result<Option<encode::Frame>> {
        // SAFETY: the encoder was opened on `device` (the share closes it
        // before it remakes the converter), and `planes` is NV12 of its size
        // there.
        unsafe { encoder.encode_texture(self.planes.as_raw(), keyframe) }
    }
}

impl Sink {
    /// The window's preview and Discord's, read back from the card at their
    /// own small sizes, when they're due.
    pub(super) fn card_preview(&mut self, converter: &mut Converter) -> Result<()> {
        let (width, height) = converter.size();
        if self.local_preview_due(Instant::now()) {
            let size = self.preview_size(width, height);
            let mut read = Ok(());
            self.writer.write(size.0, size.1, |pixels| {
                read = converter.read(size, pixels);
            });
            read?;
        }
        if self.thumbnail_due() {
            let size = fit(width, height, (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT));
            let mut rgba = vec![0; (size.0 * size.1 * 4) as usize];
            converter.read(size, &mut rgba)?;
            self.take_thumbnail(&i420_of(&rgba, size));
        }
        Ok(())
    }
}

/// RGBA pixels of `size`, even a side, as an I420 picture.
fn i420_of(rgba: &[u8], (width, height): (u32, u32)) -> I420Buffer {
    let mut picture = I420Buffer::new(width, height);
    let (y_stride, u_stride, v_stride) = picture.strides();
    let (y, u, v) = picture.data_mut();
    // libyuv names formats by their order in a little-endian word: its ABGR
    // is R, G, B, A in memory.
    yuv_helper::abgr_to_i420(
        rgba,
        width * 4,
        y,
        y_stride,
        u,
        u_stride,
        v,
        v_stride,
        width as i32,
        height as i32,
    );
    picture
}
