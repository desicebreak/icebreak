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
    /// What the share's cap follows.
    pub(super) ceiling: Ceiling,
    /// The CPU's encoder's effort: off Linux, where a share can encode on
    /// the CPU.
    #[cfg(not(target_os = "linux"))]
    pub(super) effort: Effort,
    /// Encoding on the GPU's encoder, where it has one.
    #[cfg(not(target_os = "linux"))]
    pub(super) hardware: bool,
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
    /// For the Stream tab too: why the share left the graphics card's path,
    /// how the window got the last picture of its preview, and the card
    /// named beside an encoder whose own name doesn't say.
    pub(super) left_card: Option<LeftCard>,
    pub(super) delivery: Option<Delivery>,
    pub(super) adapter: Option<String>,
}

/// The encoder a share's pictures go through now.
pub(super) struct Encoding {
    pub(super) engine: String,
    /// Whether it's the GPU's.
    pub(super) hardware: bool,
    pub(super) codec: Codec,
    pub(super) size: (u32, u32),
    pub(super) kbps: u32,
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
    /// The pictures not encoded, the sender being backed up.
    pub(super) skipped: u64,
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
        let running = Encoding {
            engine: encoder.engine().to_owned(),
            hardware: encoder.hardware(),
            codec: encoder.codec(),
            size: encoder.size(),
            kbps: encoder.bitrate(),
        };
        Some(self.stats(fps, captured, running))
    }

    /// How the stream goes out through `encoding`.
    pub(super) fn stats(
        &mut self,
        fps: u32,
        captured: Option<(&'static str, u32, u32)>,
        encoding: Encoding,
    ) -> StreamStats {
        let sent = self.sender.sent();
        let (since, before) = self.measured;
        let bits = sent.video_bytes.saturating_sub(before) * 8;
        let milliseconds = since.elapsed().as_millis().max(1) as u64;
        self.measured = (Instant::now(), sent.video_bytes);
        let (width, height) = encoding.size;
        StreamStats {
            engine: encoding.engine,
            hardware: encoding.hardware,
            codec: encoding.codec.name().to_owned(),
            captured: captured.map_or_else(String::new, |(what, width, height)| {
                format!("{width}×{height} {what}")
            }),
            width,
            height,
            fps,
            target_kbps: encoding.kbps,
            sent_kbps: (bits / milliseconds) as u32,
            keyframe_requests: sent.keyframe_requests,
            packets: sent.video_packets,
            resent: sent.resent,
            skipped: self.skipped,
            sound: self.sound.as_ref().map(stream_audio::Capture::levels),
            // The sink's own, which [`Sink::describe`] adds.
            left_card: None,
            preview: None,
        }
    }
}

impl Sink {
    /// Adds to `stats` what the share's own path says, beside its sender
    /// and encoder.
    pub(super) fn describe(&self, stats: &mut StreamStats) {
        stats.left_card = self.left_card;
        stats.preview = self.delivery;
        if let Some(adapter) = &self.adapter {
            stats.engine = format!("{} ({adapter})", stats.engine);
        }
    }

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
            && let Some(mut stats) = video.sending(self.fps, self.captured)
        {
            self.describe(&mut stats);
            report(Report::Sending(stats));
        }
        Ok(switch)
    }
}

/// How a watched stream's sound plays, and Icebreak's word on hearing it.
pub(super) struct Sound {
    pub(super) speakers: Option<String>,
    pub(super) hearing: Arc<AtomicBool>,
    pub(super) volume: Arc<stream_audio::Volume>,
    pub(super) controls: channel::Receiver<Control>,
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
