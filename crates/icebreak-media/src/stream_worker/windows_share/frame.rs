//! Each converted picture to the window's preview, Discord's and the stream:
//! what `cpu_share`'s `Sink::frame` does, with the picture on the card.

use livekit::webrtc::{native::yuv_helper, video_frame::I420Buffer};
use windows::{
    Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D},
    core::Interface,
};

use super::{convert::Converter, share::FrameError};
use crate::{
    encode::{self, Encoder},
    stream_worker::{
        cpu_share::{GPU_CODECS, is_black, log_encoder, thumbnail},
        sink::Video,
        *,
    },
};
use icebreak_discord_voice_net::congestion;

impl Sink {
    /// Takes the picture `converter` drew, in `planes` for NVENC on `device`.
    pub(super) fn card_frame(
        &mut self,
        converter: &mut Converter,
        planes: &ID3D11Texture2D,
        device: &ID3D11Device,
    ) -> Result<(), FrameError> {
        let (width, height) = converter.size();
        self.card_preview(converter).map_err(FrameError::Card)?;
        if let Some(server) = self.server.take() {
            // A stream that moved keeps its target, and closes its encoder
            // before the next opens.
            if let Some(video) = self.video.as_mut() {
                video.encoder = None;
            }
            let (offers, encoder) = match self.card_offers(device, width, height) {
                Ok(found) => found,
                // The CPU's path takes the server.
                Err(error) => {
                    self.server = Some(server);
                    return Err(FrameError::Card(error));
                }
            };
            let sender = StreamSender::start(server, width, height, self.fps, offers)
                .map_err(FrameError::Stream)?;
            let sound = self.stream_sound(&sender);
            self.video = Some(Video {
                sender,
                encoder: Some(encoder),
                gpu_used: true,
                cpu_fallback: self.video.as_ref().is_some_and(|video| video.cpu_fallback),
                sound,
                measured: (Instant::now(), 0),
            });
        }
        let Some(video) = self.video.as_ref() else {
            return Ok(());
        };
        // Discord's choice of codec changes as viewers come and go.
        let Some(codec) = video.sender.codec() else {
            return Ok(());
        };
        let running = video
            .encoder
            .as_ref()
            .map(|encoder| (encoder.codec(), encoder.size()));
        if running != Some((codec, (width, height))) {
            // The running encoder closes before the next opens.
            self.video.as_mut().expect("checked above").encoder = None;
            let opened = self.card_encoder(codec, device, width, height);
            let video = self.video.as_mut().expect("checked above");
            match opened {
                Ok(encoder) => {
                    log_encoder(&encoder);
                    video.gpu_used = true;
                    video.encoder = Some(encoder);
                }
                Err(error) if codec != stream_connection::SEND_CODEC => {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        ?codec,
                        "the GPU's encoder didn't open again"
                    );
                    video.sender.withdraw(codec);
                    return Ok(());
                }
                Err(error) => return Err(FrameError::Card(error)),
            }
        }
        let Some(video) = self.video.as_mut() else {
            return Ok(());
        };
        let Some(encoder) = video.encoder.as_mut() else {
            return Ok(());
        };
        let cap = stream_connection::max_bitrate(height);
        let wanted = (video.sender.target().min(cap.into()) / 1000) as u32;
        let aimed = encoder.bitrate();
        // Not on every wobble, which would churn the rate control.
        if wanted.abs_diff(aimed) > aimed / 10 {
            match encoder.set_bitrate(wanted) {
                Ok(()) => tracing::debug!(kbps = wanted, "the encoder follows the stream's target"),
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), "could not change the bitrate");
                }
            }
        }
        let pts = self.started.elapsed().as_micros() as u64 * encode::CLOCK / 1_000_000;
        let keyframe = video.sender.take_keyframe_request();
        // SAFETY: the encoder was opened on `device`, and the converter's
        // texture is NV12 of its size there.
        match unsafe { encoder.encode_texture(planes.as_raw(), keyframe) } {
            Ok(Some(frame)) => video.sender.send_at(
                stream_connection::Frame {
                    data: frame.data,
                    codec,
                    timestamp: pts as u32,
                    keyframe: frame.keyframe,
                },
                width,
                height,
                self.fps,
            ),
            Ok(None) => {}
            // Only the GPU encodes AV1 and H265: Discord chooses another
            // codec instead, which the next frame encodes.
            Err(error) if codec != stream_connection::SEND_CODEC => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    engine = encoder.engine(),
                    ?codec,
                    "the GPU's encoder failed"
                );
                video.sender.withdraw(codec);
            }
            Err(error) => return Err(FrameError::Card(error)),
        }
        Ok(())
    }

    /// The window's preview and Discord's, read back from the card at their
    /// own small sizes, when they're due.
    fn card_preview(&mut self, converter: &mut Converter) -> Result<()> {
        let (width, height) = converter.size();
        if self.local_preview_due(Instant::now()) {
            let size = self.preview_size(width, height);
            let mut read = Ok(());
            self.writer.write(size.0, size.1, |pixels| {
                read = converter.read(size, pixels);
            });
            read?;
        }
        if self.preview_due.is_some_and(|due| due <= Instant::now()) {
            let size = fit(width, height, (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT));
            let mut rgba = vec![0; (size.0 * size.1 * 4) as usize];
            converter.read(size, &mut rgba)?;
            let picture = i420_of(&rgba, size);
            if !is_black(&picture) {
                match thumbnail(&picture) {
                    Ok(thumbnail) => self.thumbnail = Some(thumbnail),
                    Err(error) => {
                        tracing::warn!(error = format!("{error:#}"), "could not make a preview");
                    }
                }
                self.preview_due = Some(Instant::now() + THUMBNAIL_EVERY);
            }
        }
        Ok(())
    }

    /// The codecs to offer Discord, most wanted first, and an encoder for the
    /// first, as `offers` does for the CPU's path.
    fn card_offers(
        &self,
        device: &ID3D11Device,
        width: u32,
        height: u32,
    ) -> Result<(Vec<Codec>, Encoder)> {
        let mut offers: Vec<Codec> = GPU_CODECS
            .iter()
            .copied()
            .filter(|&codec| self.card_encoder(codec, device, width, height).is_ok())
            .collect();
        offers.push(stream_connection::SEND_CODEC);
        // A codec that doesn't open a second time is no loss: H264 does.
        let encoder = self
            .card_encoder(offers[0], device, width, height)
            .or_else(|_| self.card_encoder(stream_connection::SEND_CODEC, device, width, height))?;
        log_encoder(&encoder);
        Ok((offers, encoder))
    }

    /// NVENC for the stream in `codec` on `device`, at the stream's target,
    /// or what a stream of `height` lines starts at before it has one.
    fn card_encoder(
        &self,
        codec: Codec,
        device: &ID3D11Device,
        width: u32,
        height: u32,
    ) -> Result<Encoder> {
        let cap = u64::from(stream_connection::max_bitrate(height));
        let target = self.video.as_ref().map_or_else(
            || congestion::start(cap),
            |video| video.sender.target().min(cap),
        );
        let effort = self.hardware.unwrap_or_default();
        // SAFETY: `device` is the capture's, with multithread protection, and
        // the converter's textures are its own.
        unsafe {
            Encoder::on_device(
                codec,
                device.as_raw(),
                width,
                height,
                self.fps,
                (target / 1000) as u32,
                effort,
            )
        }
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
