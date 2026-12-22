//! Sharing on the CPU, off Linux: a screen's, window's or camera's
//! pictures, or the test pattern, captured in memory, previewed, and
//! encoded with libvpx, x264 or FFmpeg's GPU encoders. Linux shares on a GPU
//! only (`gpu_share`).

use icebreak_discord_voice_net::congestion;
use livekit::webrtc::native::yuv_helper;

use super::{capture::i420, sink::Video, watch::bars, *};

#[derive(Default)]
pub(super) struct Captured {
    // Update both sizes together after a successful frame. A camera
    // can deliver its next frame while the worker is reading reports.
    pub(super) size: Option<(u32, u32)>,
    pub(super) source_size: Option<(u32, u32)>,
    /// Capture stopped for good, or a frame couldn't be sent.
    pub(super) failed: Option<String>,
}

/// Captures `source` on the CPU until stopped, off Linux.
pub(super) fn capture_screen(
    source: Source,
    sink: Sink,
    hide_cursor: bool,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let mut fps = sink.fps;
    let sink = Arc::new(Mutex::new(sink));
    let start = |source| Capture::start(source, &sink, !hide_cursor);
    let mut capture = start(source)?;
    // A screen, window or camera to share in its place, until it gives a
    // picture.
    let mut switching: Option<Capture> = None;
    let mut due = Instant::now();
    let mut reported = None;
    let mut reported_source = None;
    while next_frame(&mut due, fps, stop) {
        capture.capture_frame();
        if let Some(next) = &mut switching {
            next.capture_frame();
        }
        let seen = capture.seen();
        if let Some(failure) = &seen.failed {
            bail!(failure.clone());
        }
        if seen.size != reported
            && let Some((width, height)) = seen.size
        {
            reported = seen.size;
            report(Report::Sharing { width, height });
        }
        let source_size = seen.source_size;
        drop(seen);
        if reported.is_some()
            && let Some(title) = capture.title.take()
        {
            report(Report::SourceTitle(title));
        }
        if source_size != reported_source
            && let Some((width, height)) = source_size
        {
            reported_source = source_size;
            report(Report::SourceSize { width, height });
        }
        if let Some(next) = &switching {
            let seen = next.seen();
            if let Some(failure) = &seen.failed {
                tracing::info!(failure, "sharing the same screen or window");
                drop(seen);
                switching = None;
            } else if seen.size.is_some() {
                drop(seen);
                capture = switching.take().expect("switching");
                // Discord shows what's shared now.
                let mut sink = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if sink.streaming {
                    sink.preview_due = Some(Instant::now());
                }
            }
        }
        let switch = {
            let mut sink = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let switch = sink.check(report)?;
            if fps != sink.fps {
                fps = sink.fps;
                due = Instant::now() + Duration::from_secs(1) / fps;
            }
            switch
        };
        if let Some(source) = switch {
            // A switch asked for while another waits replaces it.
            switching = None;
            match start(source) {
                Ok(next) => switching = Some(next),
                Err(error) => tracing::warn!(
                    error = format!("{error:#}"),
                    "sharing the same screen or window"
                ),
            }
        }
    }
    Ok(())
}

/// A capturer sending a screen's, window's or camera's frames to the sink.
pub(super) struct Capture {
    /// A screen's or window's, which gives a frame when asked.
    pub(super) capturer: Option<desktop_capture::Capturer>,
    /// A camera's, which sends its frames from its own thread.
    _camera: Option<crate::camera::Camera>,
    pub(super) title: Option<String>,
    pub(super) captured: Arc<Mutex<Captured>>,
}

impl Capture {
    /// Starts capturing `source`: a screen, window or camera.
    pub(super) fn start(
        source: Source,
        sink: &Arc<Mutex<Sink>>,
        include_cursor: bool,
    ) -> Result<Self> {
        if let Source::Camera(id) = &source {
            return Self::camera(id, sink);
        }
        let (capturer, title, captured) = desktop_capture::start(source, sink, include_cursor)?;
        Ok(Self {
            capturer: Some(capturer),
            _camera: None,
            title: Some(title),
            captured,
        })
    }

    /// Films with the camera `id` into the sink, at the stream's size and
    /// frame rate at most. Each picture goes into a buffer kept for the next.
    pub(super) fn camera(id: &str, sink: &Arc<Mutex<Sink>>) -> Result<Self> {
        let ((width, height), fps) = {
            let sink = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            (sink.bounds, sink.fps)
        };
        let mut next = Instant::now();
        let captured = Arc::new(Mutex::new(Captured::default()));
        let (into, seen) = (sink.clone(), captured.clone());
        let mut kept: Option<I420Buffer> = None;
        let camera = crate::camera::Camera::open_at(
            Some(id),
            (width, height, fps),
            Box::new(move |frame| {
                let mut sink = into.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let now = Instant::now();
                if now < next {
                    return;
                }
                let period = Duration::from_secs(1) / sink.fps;
                next = (next + period).max(now + period / 2);
                let size = (frame.width, frame.height);
                if kept
                    .as_ref()
                    .is_none_or(|picture| (picture.width(), picture.height()) != size)
                {
                    kept = Some(I420Buffer::new(frame.width, frame.height));
                }
                let picture = kept.as_mut().expect("made above");
                copy_planes(frame, picture);
                // The camera fits the stream already; an odd size, which
                // codecs can't take, loses a row or a column.
                let fitted = fit(size.0, size.1, sink.bounds);
                let scaled =
                    (fitted != size).then(|| picture.scale(fitted.0 as i32, fitted.1 as i32));
                sink.captured = Some(("camera", size.0, size.1));
                let taken = sink.frame(scaled.as_ref().unwrap_or(picture));
                drop(sink);
                let mut seen = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                match taken {
                    Ok(()) => {
                        seen.size = Some(fitted);
                        seen.source_size = Some(size);
                    }
                    Err(error) => seen.failed = Some(format!("{error:#}")),
                }
            }),
        )?;
        Ok(Self {
            capturer: None,
            _camera: Some(camera),
            title: Some("Camera".to_owned()),
            captured,
        })
    }

    /// Asks a screen's or window's capturer for a frame; a camera sends its
    /// own.
    pub(super) fn capture_frame(&mut self) {
        if let Some(capturer) = &mut self.capturer {
            capturer.capture_frame();
        }
    }

    pub(super) fn seen(&self) -> std::sync::MutexGuard<'_, Captured> {
        self.captured
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Copies a camera's picture into `picture`, of the same size.
pub(super) fn copy_planes(frame: &icebreak_model::picture::I420<'_>, picture: &mut I420Buffer) {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    let (y_stride, u_stride, v_stride) = picture.strides();
    let into_strides = [y_stride, u_stride, v_stride];
    let (y, u, v) = picture.data_mut();
    for (plane, (from, into)) in [(frame.y, y), (frame.u, u), (frame.v, v)]
        .into_iter()
        .enumerate()
    {
        let (width, height) = if plane == 0 {
            (width, height)
        } else {
            (chroma_width, chroma_height)
        };
        let rows = from
            .chunks(frame.strides[plane] as usize)
            .zip(into.chunks_mut(into_strides[plane] as usize));
        for (from, into) in rows.take(height) {
            into[..width].copy_from_slice(&from[..width]);
        }
    }
}

/// The test pattern, encoded on the CPU: where no GPU encodes a share.
pub(super) fn test_pattern(
    mut sink: Sink,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let (width, height) = (640, 360);
    let mut reported = None;
    let mut due = Instant::now();
    let mut frame = 0u64;
    let mut rgba = vec![0; (width * height * 4) as usize];
    let mut picture = I420Buffer::new(width, height);
    while next_frame(&mut due, sink.fps, stop) {
        for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index as u32 % width, index as u32 / width);
            let [red, green, blue] = bars(x, y, frame, (width, height));
            *pixel = [red, green, blue, 255];
        }
        let (y_stride, u_stride, v_stride) = picture.strides();
        let (y, u, v) = picture.data_mut();
        // libyuv names formats by their order in a little-endian word: its
        // ABGR is R, G, B, A in memory.
        yuv_helper::abgr_to_i420(
            &rgba,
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
        sink.captured = Some(("test pattern", width, height));
        let (w, h) = fit(width, height, sink.bounds);
        if reported != Some((w, h)) {
            report(Report::Sharing {
                width: w,
                height: h,
            });
            if reported.is_none() {
                report(Report::SourceSize { width, height });
            }
            reported = Some((w, h));
        }
        let scaled = ((w, h) != (width, height)).then(|| picture.scale(w as i32, h as i32));
        sink.frame(scaled.as_ref().unwrap_or(&picture))?;
        // Colour bars are all it shares.
        let previous_fps = sink.fps;
        let _switch = sink.check(report)?;
        if previous_fps != sink.fps {
            due = Instant::now() + Duration::from_secs(1) / sink.fps;
        }
        frame += 1;
    }
    Ok(())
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
            let bits_per_pixel = self.ceiling.bits_per_pixel();
            let sender =
                StreamSender::start(server, width, height, self.fps, offers, bits_per_pixel)?;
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
                skipped: 0,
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

    /// The most bit/s the share may take at `width` by `height`.
    fn cap(&self, width: u32, height: u32) -> u32 {
        stream_connection::max_bitrate(width, height, self.fps, self.ceiling.bits_per_pixel())
    }

    /// An encoder in `codec`, at the stream's target, or what a stream of
    /// this size starts at before it has one.
    pub(super) fn open(&self, codec: Codec, width: u32, height: u32) -> Result<Encoder> {
        let cap = self.cap(width, height).into();
        let target = self.video.as_ref().map_or_else(
            || congestion::start(cap),
            |video| video.sender.target().min(cap),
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
