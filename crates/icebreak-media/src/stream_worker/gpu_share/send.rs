//! Encoding a share's newest picture and putting it on the stream.

use super::*;

impl GpuShare {
    /// Encodes the picture at `size` and sends it, once the stream has a
    /// server: each new picture, a still one now and then, and one a viewer
    /// asks a keyframe of. While the sender is backed up it encodes nothing,
    /// and the newest picture goes once there's room.
    pub(super) fn send(&mut self, size: (u32, u32), fresh: bool) -> Result<()> {
        if let Some(server) = self.sink.server.take() {
            self.encoder = None;
            // Each codec an engine encodes; Discord picks the first every
            // viewer decodes.
            let offers: Vec<Codec> = CODECS
                .iter()
                .filter(|(_, codec)| {
                    self.engines
                        .iter()
                        .any(|engine| engine.codecs.contains(codec))
                })
                .map(|&(offer, _)| offer)
                .collect();
            let sender = StreamSender::start(
                server,
                size.0,
                size.1,
                self.sink.fps,
                offers,
                self.sink.ceiling.bits_per_pixel(),
            )?;
            let sound = self.sink.stream_sound(&sender);
            self.sink.video = Some(Video {
                sender,
                encoder: None,
                gpu_used: true,
                cpu_fallback: false,
                sound,
                measured: (Instant::now(), 0),
                skipped: 0,
                pictures: 0,
            });
        }
        let fps = self.sink.fps;
        let Some(video) = self.sink.video.as_mut() else {
            return Ok(());
        };
        let Some(codec) = video.sender.codec() else {
            return Ok(());
        };
        let Some(&(_, wanted)) = CODECS.iter().find(|(offer, _)| *offer == codec) else {
            video.sender.withdraw(codec);
            return Ok(());
        };
        let cap =
            stream_connection::max_bitrate(size.0, size.1, fps, self.sink.ceiling.bits_per_pixel());
        let kbps = (video.sender.target().min(cap.into()) / 1000) as u32;
        if self.encoder.as_ref().is_none_or(|(encoder, running, _)| {
            (encoder.codec(), *running) != (wanted, (size.0, size.1, fps))
        }) {
            self.encoder = None;
            let format = match self.last.as_ref().expect("a picture") {
                Last::Gpu(buffer, _) => Some((buffer.fourcc, buffer.modifier())),
                Last::Memory(_) => None,
            };
            let Some(encoder) = share::open(&self.engines, format, wanted, size, fps, kbps) else {
                if codec == stream_connection::SEND_CODEC {
                    bail!(NO_HARDWARE_ENCODING);
                }
                // Discord picks another, H264 at last.
                video.sender.withdraw(codec);
                return Ok(());
            };
            self.encoder = Some((encoder, (size.0, size.1, fps), kbps));
            self.vulkan = None;
        }
        let (encoder, _, aimed) = self.encoder.as_mut().expect("opened above");
        if stream_connection::follows(*aimed, kbps, cap / 1000) {
            encoder.set_bitrate(kbps);
            *aimed = kbps;
        }
        let still = self.sent.is_none_or(|sent| sent.elapsed() >= STILL_EVERY);
        // Before the keyframe request is taken, so that it waits for a
        // picture that goes.
        if video.sender.backed_up() {
            // Once for each new picture, and once for a still one due.
            if fresh || (still && !self.owed) {
                video.skipped += 1;
            }
            self.owed |= fresh || still;
            return Ok(());
        }
        let keyframe = video.sender.take_keyframe_request();
        if !(fresh || keyframe || still || self.owed) {
            return Ok(());
        }
        self.owed = false;
        let mut data = self.pool.checkout();
        let keyframe = data.write_with(|buf| match self.last.as_ref().expect("a picture") {
            Last::Gpu(buffer, _) => {
                let frame = GpuFrame::Dmabuf(DmabufFrame {
                    buffer: buffer.clone(),
                    orientation: Orientation::default(),
                    hold: Hold::none(),
                });
                encoder.encode(&frame, keyframe, buf)
            }
            Last::Memory(frame) => {
                let picture = Shared {
                    fourcc: frame.fourcc,
                    width: frame.width,
                    height: frame.height,
                    stride: frame.stride,
                    bytes: frame.bytes(),
                };
                encoder.encode_shared(&picture, keyframe, buf)
            }
        })?;
        if self.sent.is_none() {
            let after_ms = self.sink.started.elapsed().as_millis() as u64;
            tracing::info!(
                after_ms,
                bytes = data.len(),
                "the share's first frame went out"
            );
        }
        self.sent = Some(Instant::now());
        let pts = self.sink.started.elapsed().as_micros() as u64 * encode::CLOCK / 1_000_000;
        video.pictures += 1;
        video.sender.send_at(
            stream_connection::Frame {
                data,
                codec,
                timestamp: pts as u32,
                keyframe,
            },
            size.0,
            size.1,
            fps,
        );
        Ok(())
    }
}
