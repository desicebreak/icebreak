use super::*;

/// Where each frame goes: the UI's preview, then Discord once the stream
/// has a server.
pub(super) struct Sink {
    pub(super) writer: Writer,
    pub(super) controls: channel::Receiver<Control>,
    /// The server to send to from the next frame, which gives the stream its size.
    pub(super) server: Option<StreamServer>,
    /// Outgoing audio, independent of the shared video source.
    pub(super) sound: StreamAudio,
    pub(super) audio_error: Option<String>,
    pub(super) video: Option<Video>,
    pub(super) bounds: (u32, u32),
    pub(super) fps: u32,
    pub(super) effort: Effort,
    pub(super) hardware: Option<Effort>,
    pub(super) enhanced_preview: bool,
    pub(super) next_local_preview: Option<Instant>,
    pub(super) preview_scratch: Vec<u8>,
    pub(super) started: Instant,
    pub(super) streaming: bool,
    /// When the stream's next preview is due: from when it starts.
    pub(super) preview_due: Option<Instant>,
    /// A preview made but not reported yet.
    pub(super) thumbnail: Option<String>,
    /// When the stream connection ended, while Discord may still name a
    /// server it moved the stream to.
    pub(super) lost: Option<Instant>,
    /// What's shared ("screen") and its size before it's fitted to the
    /// stream, for the Stream tab.
    pub(super) captured: Option<(&'static str, u32, u32)>,
}

pub(super) struct Video {
    pub(super) sender: StreamSender,
    /// None after a codec's encoder didn't open, until Discord chooses
    /// another: the one before it is closed by then, as [`Encoder::new`]
    /// asks.
    pub(super) encoder: Option<Encoder>,
    /// Whether this share has had a GPU encoder: x264 after one is a
    /// fallback the voice panel warns about, x264 from the start is not.
    pub(super) gpu_used: bool,
    /// Whether the voice panel was last told the stream fell back to x264.
    pub(super) cpu_fallback: bool,
    /// Other applications' sound, while sharing a screen.
    pub(super) sound: Option<stream_audio::Capture>,
    /// When the stream last reported how it goes out, and the bytes it had
    /// sent then.
    pub(super) measured: (Instant, u64),
}

impl Video {
    /// How the stream goes out, with the kbit/s sent since it last said, or
    /// None while it has no encoder.
    pub(super) fn sending(
        &mut self,
        fps: u32,
        captured: Option<(&'static str, u32, u32)>,
    ) -> Option<StreamStats> {
        let encoder = self.encoder.as_ref()?;
        let running = (
            encoder.engine().to_owned(),
            encoder.codec(),
            encoder.size(),
            encoder.bitrate(),
        );
        Some(self.stats(fps, captured, running))
    }

    /// How the stream goes out from an encoder of this engine and codec,
    /// at this size and bitrate.
    pub(super) fn stats(
        &mut self,
        fps: u32,
        captured: Option<(&'static str, u32, u32)>,
        (engine, codec, (width, height), target_kbps): (String, Codec, (u32, u32), u32),
    ) -> StreamStats {
        let sent = self.sender.sent();
        let (since, before) = self.measured;
        let bits = sent.video_bytes.saturating_sub(before) * 8;
        let milliseconds = since.elapsed().as_millis().max(1) as u64;
        self.measured = (Instant::now(), sent.video_bytes);
        StreamStats {
            engine,
            codec: codec.name().to_owned(),
            captured: captured.map_or_else(String::new, |(what, width, height)| {
                format!("{width}×{height} {what}")
            }),
            width,
            height,
            fps,
            target_kbps,
            sent_kbps: (bits / milliseconds) as u32,
            keyframe_requests: sent.keyframe_requests,
            packets: sent.video_packets,
            resent: sent.resent,
        }
    }
}

/// The codecs only a GPU encodes, most wanted first, offered before H264
/// where the GPU's encoder for them opens.
pub(super) const GPU_CODECS: [Codec; 2] = [Codec::Av1, Codec::H265];

pub(super) fn log_encoder(encoder: &Encoder) {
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
    /// Other applications' sound for `sender`'s stream, as the share asks.
    pub(super) fn stream_sound(&mut self, sender: &StreamSender) -> Option<stream_audio::Capture> {
        if self.sound == StreamAudio::Off {
            return None;
        }
        stream_audio::Capture::start(sender.sound(), self.sound.clone())
            .inspect_err(|error| {
                self.audio_error = Some(format!("Could not share stream audio: {error:#}"));
                tracing::warn!(error = format!("{error:#}"), "sharing without sound");
            })
            .ok()
    }

    /// Standard previews need at most 30 frames a second, even on 60 fps streams.
    pub(super) fn local_preview_due(&mut self, now: Instant) -> bool {
        if self.writer.preview_paused() || self.writer.unseen() {
            self.preview_scratch = Vec::new();
            return false;
        }
        if self.enhanced_preview || self.fps <= 30 {
            return true;
        }
        if self.next_local_preview.is_some_and(|next| now < next) {
            return false;
        }
        let period = Duration::from_secs(1) / 30;
        let next = self.next_local_preview.unwrap_or(now) + period;
        self.next_local_preview = Some(if next > now { next } else { now + period });
        true
    }

    /// The size a `width` by `height` picture's local preview is drawn at:
    /// at most 720p, or the stream's own size for the enhanced preview.
    pub(super) fn preview_size(&self, width: u32, height: u32) -> (u32, u32) {
        match self.writer.wanted() {
            Some(wanted) if self.enhanced_preview => fit(width, height, wanted),
            None if self.enhanced_preview => (width, height),
            wanted => {
                let (wanted_width, wanted_height) =
                    wanted.unwrap_or((PREVIEW_WIDTH, PREVIEW_HEIGHT));
                fit(
                    width,
                    height,
                    (
                        wanted_width.min(PREVIEW_WIDTH),
                        wanted_height.min(PREVIEW_HEIGHT),
                    ),
                )
            }
        }
    }

    /// Shows a local preview while the window takes frames and sends the
    /// original frame to Discord once the stream has a server.
    pub(super) fn frame(&mut self, picture: &I420Buffer) -> Result<()> {
        let (width, height) = (picture.width(), picture.height());
        if self.local_preview_due(Instant::now()) {
            let (w, h) = self.preview_size(width, height);
            self.writer.write(w, h, |pixels| {
                i420(picture).to_rgba(&mut self.preview_scratch, pixels, w, h);
            });
        }
        if self.preview_due.is_some_and(|due| due <= Instant::now()) && !is_black(picture) {
            match thumbnail(picture) {
                Ok(thumbnail) => self.thumbnail = Some(thumbnail),
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), "could not make a preview");
                }
            }
            self.preview_due = Some(Instant::now() + THUMBNAIL_EVERY);
        }
        if let Some(server) = self.server.take() {
            // A stream that moved keeps its target, and closes its encoder
            // before the next opens.
            if let Some(video) = self.video.as_mut() {
                video.encoder = None;
            }
            let (offers, encoder) = self.offers(width, height)?;
            let sender = StreamSender::start(server, width, height, self.fps, offers)?;
            let sound = self.stream_sound(&sender);
            let gpu_used =
                encoder.hardware() || self.video.as_ref().is_some_and(|video| video.gpu_used);
            self.video = Some(Video {
                sender,
                encoder: Some(encoder),
                gpu_used,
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
            let opened = self.encoder(codec, width, height);
            let video = self.video.as_mut().expect("checked above");
            match opened {
                Ok(encoder) => {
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
                Err(error) => return Err(error),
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
        let codec = encoder.codec();
        match encoder.encode_i420(picture, pts, keyframe) {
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
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// The codecs to offer Discord, most wanted first, and an encoder for
    /// the first: AV1, then H265, where the GPU's encoder for each opens,
    /// then H264. Discord streams the first every viewer decodes. Each is
    /// opened to see that it opens and closed before the next, as
    /// [`Encoder::new`] asks, and the first then opened again.
    pub(super) fn offers(&self, width: u32, height: u32) -> Result<(Vec<Codec>, Encoder)> {
        let mut offers: Vec<Codec> = GPU_CODECS
            .iter()
            .copied()
            .filter(|&codec| self.hardware.is_some() && self.open(codec, width, height).is_ok())
            .collect();
        offers.push(stream_connection::SEND_CODEC);
        // A GPU codec that doesn't open a second time is no loss: H264 does.
        let encoder = self
            .open(offers[0], width, height)
            .or_else(|_| self.open(stream_connection::SEND_CODEC, width, height))?;
        log_encoder(&encoder);
        Ok((offers, encoder))
    }

    /// An encoder for the stream in `codec`, as [`Self::open`] opens it.
    pub(super) fn encoder(&self, codec: Codec, width: u32, height: u32) -> Result<Encoder> {
        let encoder = self.open(codec, width, height)?;
        log_encoder(&encoder);
        Ok(encoder)
    }

    /// An encoder in `codec`, at the stream's target, or what a stream of
    /// `height` lines starts at before it has one.
    pub(super) fn open(&self, codec: Codec, width: u32, height: u32) -> Result<Encoder> {
        let target = self.video.as_ref().map_or_else(
            || congestion::start(stream_connection::max_bitrate(height).into()),
            |video| {
                video
                    .sender
                    .target()
                    .min(stream_connection::max_bitrate(height).into())
            },
        );
        Encoder::new(
            codec,
            width,
            height,
            self.fps,
            (target / 1000) as u32,
            self.effort,
            self.hardware,
        )
    }

    /// Takes Icebreak's controls, reports the stream starting, and fails once
    /// its connection ended. Gives the source a [`Control::Switch`] asked for.
    pub(super) fn check(&mut self, report: &mut dyn FnMut(Report)) -> Result<Option<Source>> {
        let mut switch = None;
        while let Ok(control) = self.controls.try_recv() {
            match control {
                Control::Send(server) => self.server = Some(server),
                Control::Switch(source) => switch = Some(source),
                Control::Quality { resolution, fps } => {
                    self.bounds = resolution.bounds();
                    let fps = share_fps(fps);
                    if self.fps != fps {
                        self.fps = fps;
                        if let Some(video) = &mut self.video {
                            video.encoder = None;
                        }
                    }
                }
                Control::Audio(audio) => {
                    self.sound.clone_from(&audio);
                    if let Some(video) = self.video.as_mut() {
                        // Stop capture and discard its buffered samples before switching.
                        video.sound = None;
                        if audio != StreamAudio::Off {
                            video.sound = stream_audio::Capture::start(video.sender.sound(), audio)
                                .inspect_err(|error| {
                                    self.audio_error =
                                        Some(format!("Could not share stream audio: {error:#}"));
                                })
                                .ok();
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(error) = self.audio_error.take() {
            report(Report::AudioError(error));
        }
        match self.video.as_ref().map(|video| video.sender.link()) {
            Some(Link::Connected) if !self.streaming => {
                self.streaming = true;
                self.preview_due = Some(Instant::now());
                report(Report::Streaming);
            }
            // Discord ends the connection when it moves the stream to
            // another server, which then arrives as another Send.
            Some(Link::Ended(reason)) => {
                let lost = *self.lost.get_or_insert_with(Instant::now);
                if lost.elapsed() >= MOVE_GRACE {
                    bail!("Lost the stream connection: {reason}");
                }
            }
            _ => self.lost = None,
        }
        if let Some(video) = self.video.as_mut()
            && let Some(encoder) = video.encoder.as_ref()
        {
            let cpu_fallback = video.gpu_used && !encoder.hardware();
            if cpu_fallback != video.cpu_fallback {
                video.cpu_fallback = cpu_fallback;
                report(Report::GpuEncodingFallback {
                    active: cpu_fallback,
                });
            }
        }
        if let Some(thumbnail) = self.thumbnail.take() {
            report(Report::Preview { thumbnail });
        }
        if let Some(video) = self.video.as_mut()
            && self.streaming
            && video.measured.0.elapsed() >= SENDING_EVERY
            && let Some(stats) = video.sending(self.fps, self.captured)
        {
            report(Report::Sending(stats));
        }
        Ok(switch)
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
pub(super) fn thumbnail(picture: &I420Buffer) -> Result<String> {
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

/// How a watched stream's sound plays, and Icebreak's word on hearing it.
pub(super) struct Sound {
    pub(super) speakers: Option<String>,
    pub(super) hearing: Arc<AtomicBool>,
    pub(super) volume: Arc<stream_audio::Volume>,
    pub(super) controls: channel::Receiver<Control>,
}

pub(super) fn show_stream_picture(
    writer: &mut Writer,
    picture: I420<'_>,
    turn: Turn,
    maximum: (u32, u32),
    scratch: &mut Vec<u8>,
    turned: &mut Vec<u8>,
) -> (u32, u32) {
    let (width, height) = turn.upright(picture.width, picture.height);
    let size = if writer.fits(width, height) && width <= maximum.0 && height <= maximum.1 {
        (width, height)
    } else {
        fit(width, height, maximum)
    };
    writer.write(size.0, size.1, |pixels| {
        picture.to_rgba_turned(scratch, turned, pixels, size, turn);
    });
    size
}

/// How long a watched stream goes unseen before its frames are no longer
/// decoded: long enough that a tile scrolled past, or a glance at another
/// window, costs the streamer no keyframe.
pub(super) const REST_AFTER: Duration = Duration::from_secs(5);

/// The connection asks on joining. A decoder can accept frames without
/// producing a picture or reporting an error. Retry until the first picture.
pub(super) fn retry_first_picture(waiting: &mut Option<Instant>, now: Instant) -> bool {
    let Some(asked) = waiting else {
        return false;
    };
    if now.duration_since(*asked) < stream_connection::KEYFRAME_REQUESTS {
        return false;
    }
    *asked = now;
    true
}
