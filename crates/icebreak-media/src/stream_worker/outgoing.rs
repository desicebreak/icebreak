//! Putting a share's newest picture on the stream, the same for the CPU's
//! path (`cpu_share`) and the Windows graphics card's (`windows_share`):
//! offering codecs, opening the encoder, following the sender's target,
//! skipping while it's backed up, and Discord's preview.

use icebreak_discord_voice_net::congestion;

use super::{capture::i420, sink::Video, *};

/// A share's newest picture, in memory or on the graphics card.
pub(super) trait Picture {
    /// Its size, even a side, which the stream takes.
    fn size(&self) -> (u32, u32);

    /// An encoder in `codec` for pictures like this one, aimed at `kbps`.
    fn open(&self, sink: &Sink, codec: Codec, kbps: u32) -> Result<Encoder>;

    /// Encodes it. None while the encoder holds its frame back.
    fn encode(
        &mut self,
        encoder: &mut Encoder,
        pts: u64,
        keyframe: bool,
    ) -> Result<Option<encode::Frame>>;
}

/// Why a picture didn't go out.
pub(super) enum SendError {
    /// Its path's: no encoder for it, or one that failed. The card's path
    /// gives way to the CPU's.
    Path(anyhow::Error),
    /// The stream's own: the share ends.
    Stream(anyhow::Error),
}

/// The codecs only a GPU encodes, most wanted first, offered before H264
/// where the GPU's encoder for them opens.
const GPU_CODECS: [Codec; 2] = [Codec::Av1, Codec::H265];

fn log_encoder(encoder: &Encoder) {
    let (width, height) = encoder.size();
    tracing::info!(
        engine = encoder.engine(),
        codec = ?encoder.codec(),
        width,
        height,
        "encoding the stream"
    );
}

impl Sink {
    /// Sends `picture` once the stream has a server, in the codec Discord
    /// chose.
    pub(super) fn send_picture(&mut self, picture: &mut impl Picture) -> Result<(), SendError> {
        let (width, height) = picture.size();
        if let Some(server) = self.server.take() {
            self.start_stream(server, picture)?;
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
            let opened = self.open(picture, codec);
            let video = self.video.as_mut().expect("checked above");
            match opened {
                Ok(encoder) => {
                    log_encoder(&encoder);
                    video.gpu_used |= encoder.hardware();
                    video.encoder = Some(encoder);
                }
                // A GPU codec that opened at the start may not open again,
                // or at another size: Discord then chooses another, which
                // the next frame opens.
                Err(error) if codec != stream_connection::SEND_CODEC => {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        ?codec,
                        "the GPU's encoder didn't open again"
                    );
                    video.sender.withdraw(codec);
                    return Ok(());
                }
                Err(error) => return Err(SendError::Path(error)),
            }
        }
        let cap = self.cap(width, height);
        let Some(video) = self.video.as_mut() else {
            return Ok(());
        };
        let Some(encoder) = video.encoder.as_mut() else {
            return Ok(());
        };
        let wanted = (video.sender.target().min(cap.into()) / 1000) as u32;
        let aimed = encoder.bitrate();
        // Not on every wobble, which would churn the rate control.
        if stream_connection::follows(aimed, wanted, cap / 1000) {
            match encoder.set_bitrate(wanted) {
                Ok(()) => tracing::debug!(kbps = wanted, "the encoder follows the stream's target"),
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), "could not change the bitrate");
                }
            }
        }
        // Before the keyframe request is taken, so that it waits for a
        // picture that goes.
        if video.sender.backed_up() {
            video.skipped += 1;
            return Ok(());
        }
        let pts = self.started.elapsed().as_micros() as u64 * encode::CLOCK / 1_000_000;
        let keyframe = video.sender.take_keyframe_request();
        let codec = encoder.codec();
        match picture.encode(encoder, pts, keyframe) {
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
            Err(error) => return Err(SendError::Path(error)),
        }
        Ok(())
    }

    /// Connects to `server`, for a stream of pictures like `picture`.
    fn start_stream(
        &mut self,
        server: StreamServer,
        picture: &impl Picture,
    ) -> Result<(), SendError> {
        let (width, height) = picture.size();
        // A stream that moved keeps its target, and closes its encoder
        // before the next opens.
        if let Some(video) = self.video.as_mut() {
            video.encoder = None;
        }
        let (offers, encoder) = match self.offers(picture) {
            Ok(found) => found,
            // Left for the path that takes over.
            Err(error) => {
                self.server = Some(server);
                return Err(SendError::Path(error));
            }
        };
        let bits_per_pixel = self.ceiling.bits_per_pixel();
        let sender = StreamSender::start(server, width, height, self.fps, offers, bits_per_pixel)
            .map_err(SendError::Stream)?;
        let sound = self.stream_sound(&sender);
        let previous = self.video.as_ref();
        self.video = Some(Video {
            gpu_used: encoder.hardware() || previous.is_some_and(|video| video.gpu_used),
            cpu_fallback: previous.is_some_and(|video| video.cpu_fallback),
            sender,
            encoder: Some(encoder),
            sound,
            measured: (Instant::now(), 0),
            skipped: 0,
        });
        Ok(())
    }

    /// The codecs to offer Discord, most wanted first, and an encoder for
    /// the first: AV1, then H265, where the GPU's encoder for each opens,
    /// then H264. Discord streams the first every viewer decodes. Each is
    /// opened to see that it opens and closed before the next, as
    /// [`Encoder::new`] asks, and the first then opened again.
    pub(super) fn offers(&self, picture: &impl Picture) -> Result<(Vec<Codec>, Encoder)> {
        let mut offers: Vec<Codec> = GPU_CODECS
            .iter()
            .copied()
            .filter(|&codec| self.hardware.is_some() && self.open(picture, codec).is_ok())
            .collect();
        offers.push(stream_connection::SEND_CODEC);
        // A GPU codec that doesn't open a second time is no loss: H264 does.
        let encoder = self
            .open(picture, offers[0])
            .or_else(|_| self.open(picture, stream_connection::SEND_CODEC))?;
        log_encoder(&encoder);
        Ok((offers, encoder))
    }

    /// The most bit/s the share may take at `width` by `height`.
    fn cap(&self, width: u32, height: u32) -> u32 {
        stream_connection::max_bitrate(width, height, self.fps, self.ceiling.bits_per_pixel())
    }

    /// An encoder in `codec`, at the stream's target, or what a stream of
    /// this size starts at before it has one.
    fn open(&self, picture: &impl Picture, codec: Codec) -> Result<Encoder> {
        let (width, height) = picture.size();
        let cap = self.cap(width, height).into();
        let target = self.video.as_ref().map_or_else(
            || congestion::start(cap),
            |video| video.sender.target().min(cap),
        );
        picture.open(self, codec, (target / 1000) as u32)
    }

    /// Whether Discord's next preview of the stream is due.
    pub(super) fn thumbnail_due(&self) -> bool {
        self.preview_due.is_some_and(|due| due <= Instant::now())
    }

    /// Makes Discord's preview of `picture`, unless it's black.
    pub(super) fn take_thumbnail(&mut self, picture: &I420Buffer) {
        if is_black(picture) {
            return;
        }
        match thumbnail(picture) {
            Ok(thumbnail) => self.thumbnail = Some(thumbnail),
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "could not make a preview");
            }
        }
        self.preview_due = Some(Instant::now() + THUMBNAIL_EVERY);
    }
}

/// Whether a picture is black, as a screen is before what's shared draws:
/// Discord's client waits for one that isn't before sending a preview.
pub(super) fn is_black(picture: &I420Buffer) -> bool {
    let (y, _, _) = picture.data();
    // Black's luma is 16; some of a picture of anything is brighter.
    y.iter().step_by(7).all(|&luma| luma <= 24)
}

/// A preview of a picture as Discord's client makes one: scaled down to fit
/// 512 by 288, a JPEG as a data URI.
fn thumbnail(picture: &I420Buffer) -> Result<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use image::{RgbaImage, codecs::jpeg::JpegEncoder};
    let (width, height) = fit(
        picture.width(),
        picture.height(),
        (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT),
    );
    let mut rgba = RgbaImage::new(width, height);
    i420(picture).to_rgba(&mut Vec::new(), rgba.as_mut(), width, height);
    let mut jpeg = vec![];
    JpegEncoder::new_with_quality(&mut jpeg, 92).encode_image(&rgba)?;
    let mut url = String::from("data:image/jpeg;base64,");
    STANDARD.encode_string(jpeg, &mut url);
    Ok(url)
}
