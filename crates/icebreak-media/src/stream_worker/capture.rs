use super::*;

pub(super) fn i420(picture: &I420Buffer) -> I420<'_> {
    let (y, u, v) = picture.data();
    let (y_stride, u_stride, v_stride) = picture.strides();
    I420 {
        width: picture.width(),
        height: picture.height(),
        y,
        u,
        v,
        strides: [y_stride, u_stride, v_stride],
    }
}

// libwebrtc asks the screen sharing portal over D-Bus through GIO, but
// webrtc-sys only compiles against its headers.
#[cfg(target_os = "linux")]
#[link(name = "gio-2.0")]
#[link(name = "gobject-2.0")]
#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_main_context_iteration(
        context: *mut std::ffi::c_void,
        may_block: std::ffi::c_int,
    ) -> std::ffi::c_int;
}

/// Runs what's due on GLib's main context. The portal's D-Bus replies arrive
/// there, and nothing else runs it in this process: without this the
/// dialog never opens.
pub(super) fn run_glib() {
    #[cfg(target_os = "linux")]
    // SAFETY: the default context; only the capture thread iterates it.
    while unsafe { g_main_context_iteration(std::ptr::null_mut(), 0) } != 0 {}
}

#[derive(Default)]
pub(super) struct Captured {
    // Update both sizes together after a successful frame. A camera
    // can deliver its next frame while the worker is reading reports.
    pub(super) size: Option<(u32, u32)>,
    pub(super) source_size: Option<(u32, u32)>,
    /// Capture stopped for good, or a frame couldn't be sent.
    pub(super) failed: Option<String>,
}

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
        run_glib();
        capture.capture_frame();
        if let Some(next) = &mut switching {
            next.capture_frame();
        }
        let seen = capture.seen();
        if let Some(failure) = &seen.failed {
            bail!(if reported.is_none() && portal_picks() {
                "Screen sharing was cancelled, or this desktop has no screen sharing dialog."
                    .to_owned()
            } else {
                failure.clone()
            });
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
    /// Starts capturing `source`, or the screen or window chosen in the
    /// system's dialog where [`portal_picks`].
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

/// Takes one thumbnail per display or window. Unavailable sources are skipped
/// so a closed or minimized window does not prevent the remaining previews.
pub(super) fn glance(
    screens: &[u64],
    windows: &[u64],
    max_width: u32,
    max_height: u32,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) {
    let mut scratch = Vec::new();
    for (id, window) in screens
        .iter()
        .map(|&id| (id, false))
        .chain(windows.iter().map(|&id| (id, true)))
    {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match desktop_capture::glance_at(id, window, stop) {
            Ok(Some(picture)) => {
                let (source_width, source_height) = (picture.width(), picture.height());
                let (width, height) = fit(source_width, source_height, (max_width, max_height));
                let mut rgba = vec![0; (width * height * 4) as usize];
                i420(&picture).to_rgba(&mut scratch, &mut rgba, width, height);
                report(Report::Screen {
                    id,
                    source_width,
                    source_height,
                    window,
                    width,
                    height,
                    rgba,
                });
            }
            Ok(None) => tracing::info!(id, "no picture of the screen came"),
            Err(error) => tracing::warn!(id, "no picture of the screen: {error:#}"),
        }
    }
}
