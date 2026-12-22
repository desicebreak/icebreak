use super::*;

/// Whether streams encode on the GPU where it has an encoder: Settings'
/// choice, on until the UI says.
pub(super) static HARDWARE: AtomicBool = AtomicBool::new(true);
pub(super) static ENHANCED_PREVIEW: AtomicBool = AtomicBool::new(false);
pub(super) static HIDE_CURSOR: AtomicBool = AtomicBool::new(false);

/// Applies to the next stream and every source it switches to.
pub fn set_hide_cursor(hide: bool) {
    HIDE_CURSOR.store(hide, Ordering::Relaxed);
}

/// Whether shares leave the pointer out, as Settings chose.
pub fn hides_cursor() -> bool {
    HIDE_CURSOR.load(Ordering::Relaxed)
}

pub fn set_enhanced_preview(on: bool) {
    ENHANCED_PREVIEW.store(on, Ordering::Relaxed);
}

/// Encodes streams started from now on with the GPU's encoder, or not.
pub fn set_hardware_encoding(on: bool) {
    HARDWARE.store(on, Ordering::Relaxed);
}

/// Icebreak's handle on a running worker. Dropping it stops the worker.
pub struct Worker {
    /// Shared with the thread reading its reports, which waits on it when
    /// it ends without saying so.
    child: Arc<Mutex<Child>>,
    pub(super) stdin: Option<ChildStdin>,
}

impl Worker {
    /// Starts sharing `source`, with frames for the UI in a new [`Frames`].
    pub fn share(
        source: Source,
        quality: StreamQuality,
        audio: StreamAudio,
    ) -> Result<(Self, Frames, mpsc::UnboundedReceiver<Report>)> {
        let source = picked(source);
        let enhanced_preview = ENHANCED_PREVIEW.load(Ordering::Relaxed);
        let (width, height) = quality.resolution.bounds();
        let (preview_width, preview_height) = if enhanced_preview {
            Resolution::Source.bounds()
        } else {
            (PREVIEW_WIDTH, PREVIEW_HEIGHT)
        };
        let frames = Frames::create(preview_width, preview_height)?;
        frames.set_preview_paused(true);
        let hardware = HARDWARE.load(Ordering::Relaxed);
        // The window's GPU captures and encodes a screen where it can, and
        // the window previews the same pictures.
        let display = icebreak_media_hw::display::get().filter(|display| hardware && display.gpu);
        let gpu = window_gpu(display, &frames)?;
        // The menu shows the checkbox of the encoding Settings chose, so
        // x264 standing in for a GPU without an encoder follows the GPU's.
        let high_quality = if hardware {
            quality.gpu_high_quality
        } else {
            quality.high_quality
        };
        let job = Job::Share {
            source,
            hide_cursor: HIDE_CURSOR.load(Ordering::Relaxed),
            audio,
            frames: frames.path().context("the video frames file has no name")?,
            width,
            height,
            fps: quality.fps,
            ceiling: quality.ceiling,
            effort: if high_quality {
                Effort::High
            } else {
                Effort::Light
            },
            hardware,
            gpu_effort: if quality.gpu_high_quality {
                Effort::High
            } else {
                Effort::Light
            },
            enhanced_preview,
            engines: engines::cached(gpu.as_ref().map(|(target, _)| target)),
            gpu: gpu.as_ref().map(|(target, _)| target.clone()),
        };
        let (worker, reports) = Self::start_with(&job, |command| hand_gpu(command, gpu))?;
        Ok((worker, frames, reports))
    }

    /// Starts taking pictures of `screens` for the share menu, each fitting
    /// `width` by `height`. They come as [`Report::Screen`]s, then
    /// [`Report::Ended`].
    pub fn glance(
        screens: Vec<u64>,
        windows: Vec<u64>,
        width: u32,
        height: u32,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Report>)> {
        Self::start(&Job::Glance {
            screens,
            windows,
            width,
            height,
        })
    }

    /// Starts watching the stream at `server`, with pictures for the UI in a
    /// new [`Frames`].
    pub fn watch(
        server: &StreamServer,
        speakers: Option<String>,
        deafened: bool,
        volume: f32,
    ) -> Result<(Self, Frames, mpsc::UnboundedReceiver<Report>)> {
        let frames = Frames::create(WATCH_WIDTH, WATCH_HEIGHT)?;
        let display = icebreak_media_hw::display::get();
        // A window that said it draws on the CPU shows no video; one that
        // hasn't said, as in tests, gets the CPU's pictures.
        let sound_only = cfg!(target_os = "linux") && display.as_ref().is_some_and(|d| !d.gpu);
        let gpu = window_gpu(display.filter(|_| !sound_only), &frames)?;
        let job = Job::Watch {
            server: server.clone(),
            frames: frames.path().context("the video frames file has no name")?,
            width: WATCH_WIDTH,
            height: WATCH_HEIGHT,
            speakers,
            deafened,
            volume,
            gpu: gpu.as_ref().map(|(target, _)| target.clone()),
            sound_only,
        };
        let (worker, reports) = Self::start_with(&job, |command| hand_gpu(command, gpu))?;
        Ok((worker, frames, reports))
    }

    /// Starts playing the video file at `file`, which may still be
    /// downloading, with pictures that fit `width` by `height` for the UI in
    /// a new [`Frames`].
    pub fn play(
        file: PathBuf,
        size: Option<u64>,
        frame: Option<(u32, u32)>,
        speakers: Option<String>,
        volume: f32,
    ) -> Result<(Self, Frames, mpsc::UnboundedReceiver<Report>)> {
        // A sound file draws nothing, so its frames file holds a pixel.
        let (width, height) = frame.unwrap_or((1, 1));
        let frames = match frame {
            Some(_) => Frames::create(WATCH_WIDTH, WATCH_HEIGHT)?,
            None => Frames::create(1, 1)?,
        };
        let job = Job::Play {
            file,
            size,
            frames: frames.path().context("the video frames file has no name")?,
            width: width.min(WATCH_WIDTH),
            height: height.min(WATCH_HEIGHT),
            speakers,
            volume,
            audio: frame.is_none(),
        };
        let (worker, reports) = Self::start(&job)?;
        Ok((worker, frames, reports))
    }

    /// Tells a playing video worker what to do.
    pub fn tell(&mut self, control: &Control) -> Result<()> {
        self.control(control)
    }

    /// Tells a watching worker whether to play the stream's sound.
    pub fn hear(&mut self, hearing: bool) -> Result<()> {
        self.control(&Control::Hear(hearing))
    }

    /// Tells a watching worker how loud to play the stream's sound.
    pub fn volume(&mut self, volume: f32) -> Result<()> {
        self.control(&Control::Volume(volume))
    }

    /// Hands the worker the server Discord started the stream on.
    pub fn send(&mut self, server: &StreamServer) -> Result<()> {
        self.control(&Control::Send(server.clone()))
    }

    /// Tells a sharing worker to share `source` in place of what it shares.
    pub fn switch(&mut self, source: Source) -> Result<()> {
        self.control(&Control::Switch(picked(source)))
    }

    pub(super) fn control(&mut self, control: &Control) -> Result<()> {
        let line = serde_json::to_string(control)?;
        let stdin = self
            .stdin
            .as_mut()
            .context("the stream worker has stopped")?;
        writeln!(stdin, "{line}").context("could not reach the stream worker")?;
        Ok(())
    }

    pub(super) fn start(job: &Job) -> Result<(Self, mpsc::UnboundedReceiver<Report>)> {
        Self::start_with(job, |_| {})
    }

    /// As [`Self::start`], with `configure` adding to the worker's command.
    fn start_with(
        job: &Job,
        configure: impl FnOnce(&mut Command),
    ) -> Result<(Self, mpsc::UnboundedReceiver<Report>)> {
        // Tests run from their own binary, so they name Icebreak's.
        let program = match std::env::var_os("ICEBREAK_STREAM_WORKER") {
            Some(program) => PathBuf::from(program),
            None => running_icebreak()?,
        };
        let mut command = Command::new(program);
        command
            .arg(ARGUMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(host) = HOST.get() {
            (host.configure)(&mut command);
        }
        if icebreak_model::picture::wakes_for_frames() {
            command.env(FRAME_LINES, "1");
        }
        configure(&mut command);
        let spawned = command.spawn();
        // The worker's ends of anything handed over close here with it.
        drop(command);
        let mut child = spawned.context("could not start the stream worker")?;
        let mut stdin = child.stdin.take();
        let stdout = child.stdout.take();
        if let Some(stderr) = child.stderr.take()
            && let Some(host) = HOST.get()
        {
            (host.forward_stderr)(stderr)
                .context("could not read the stream worker's diagnostics")?;
        }
        let line = serde_json::to_string(job)?;
        if let Some(stdin) = stdin.as_mut() {
            writeln!(stdin, "{line}").context("could not reach the stream worker")?;
        }
        let (reports, receiver) = mpsc::unbounded_channel();
        let unexpected = match job {
            Job::Play { .. } => "The video stopped unexpectedly.",
            _ => "Screen sharing stopped unexpectedly.",
        };
        let child = Arc::new(Mutex::new(child));
        let mut last = Last::new(job);
        // A share keeps what encodes it for the next, or forgets it if it fails.
        let share_gpu = match job {
            Job::Share { gpu, .. } => Some(gpu.clone()),
            _ => None,
        };
        let waited = child.clone();
        // The caller's, so a test's logger hears this thread too.
        let dispatch = tracing::dispatcher::get_default(Clone::clone);
        std::thread::Builder::new()
            .name("icebreak-stream-reports".into())
            .spawn(move || {
                let _logging = tracing::dispatcher::set_default(&dispatch);
                let mut ended = false;
                for line in stdout
                    .into_iter()
                    .flat_map(|stdout| BufReader::new(stdout).lines().map_while(Result::ok))
                {
                    if line == icebreak_model::frames::FRAME_LINE {
                        icebreak_model::picture::frame_made();
                        continue;
                    }
                    match serde_json::from_str::<Report>(&line) {
                        Ok(Report::Engines(found)) => {
                            if let Some(gpu) = &share_gpu {
                                engines::remember(gpu.clone(), found);
                            }
                        }
                        Ok(report) => {
                            if share_gpu.is_some()
                                && matches!(report, Report::Ended { error: Some(_) })
                            {
                                engines::forget();
                            }
                            ended |= matches!(report, Report::Ended { .. });
                            last.saw(&report);
                            if reports.send(report).is_err() {
                                return;
                            }
                        }
                        Err(error) => tracing::warn!(%error, "unknown stream worker report"),
                    }
                }
                if !ended {
                    if share_gpu.is_some() {
                        engines::forget();
                    }
                    last.log(exited(&waited));
                    let _ = reports.send(Report::Ended {
                        error: Some(unexpected.into()),
                    });
                }
            })
            .context("could not start the stream worker")?;
        Ok((Self { child, stdin }, receiver))
    }
}

/// The Icebreak that's running, to start as the worker. On Linux that's
/// `/proc/self/exe`, which still opens after a rebuild or an update replaced
/// Icebreak's file, where its path names a deleted file; it also keeps the worker
/// the same version as the window it talks to.
pub(super) fn running_icebreak() -> Result<PathBuf> {
    if cfg!(target_os = "linux") {
        return Ok(PathBuf::from("/proc/self/exe"));
    }
    std::env::current_exe().context("could not find Icebreak to start streaming")
}

/// What a worker's reports last said about its job, to log if it ends
/// without saying why.
pub(super) struct Last {
    pub(super) job: &'static str,
    /// The encoder's engine and codec, once a share reports how it goes out.
    pub(super) encoder: Option<(String, String)>,
    /// The size reported, or the size the job fits in until one is.
    pub(super) size: (u32, u32),
    pub(super) reported: bool,
}

impl Last {
    pub(super) fn new(job: &Job) -> Self {
        Self {
            job: job.kind(),
            encoder: None,
            size: job.bounds(),
            reported: false,
        }
    }

    fn saw(&mut self, report: &Report) {
        match report {
            Report::Sharing { width, height } | Report::Opened { width, height, .. } => {
                (self.size, self.reported) = ((*width, *height), true);
            }
            Report::Sending(stats) => {
                (self.size, self.reported) = ((stats.width, stats.height), true);
                self.encoder = Some((stats.engine.clone(), stats.codec.clone()));
            }
            _ => {}
        }
    }

    /// Warns that the worker ended without a [`Report::Ended`], and how.
    /// What it wrote to standard error before that is already in the log,
    /// through the host's `forward_stderr`.
    pub(super) fn log(&self, exit: String) {
        let (width, height) = self.size;
        let (engine, codec) = self
            .encoder
            .as_ref()
            .map_or(("unknown", "unknown"), |(engine, codec)| {
                (engine.as_str(), codec.as_str())
            });
        let size = if self.reported {
            format!("{width}x{height}")
        } else {
            format!("up to {width}x{height}")
        };
        tracing::warn!(
            job = self.job,
            engine,
            codec,
            size,
            exit,
            "the stream worker ended without saying why"
        );
    }
}

/// How the worker ended, once its output closed: it has exited by then, or
/// is about to.
pub(super) fn exited(child: &Mutex<Child>) -> String {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let waited = child.lock().map(|mut child| child.try_wait());
        match waited {
            Ok(Ok(Some(status))) => return how(status),
            Ok(Ok(None)) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(Ok(None)) => return "still running".into(),
            Ok(Err(error)) => return format!("unknown ({error})"),
            Err(_) => return "unknown".into(),
        }
    }
}

/// An exit status for the log: the signal that killed it on Unix, such as
/// `signal=11 (SIGSEGV)`, or its exit code.
pub(super) fn how(status: ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            let core = if status.core_dumped() {
                ", core dumped"
            } else {
                ""
            };
            return match signal_name(signal) {
                Some(name) => format!("signal={signal} ({name}{core})"),
                None => format!("signal={signal}{core}"),
            };
        }
    }
    match status.code() {
        // Windows reports a crash as an NTSTATUS code, such as 0xC0000005
        // for an access violation.
        #[cfg(windows)]
        Some(code) if code < 0 => format!("code={code} ({:#010X})", code as u32),
        Some(code) => format!("code={code}"),
        None => status.to_string(),
    }
}

/// The name of a signal that commonly ends a process.
#[cfg(unix)]
pub(super) fn signal_name(signal: i32) -> Option<&'static str> {
    Some(match signal {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        #[cfg(target_os = "linux")]
        7 => "SIGBUS",
        #[cfg(not(target_os = "linux"))]
        10 => "SIGBUS",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        15 => "SIGTERM",
        _ => return None,
    })
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = writeln!(stdin, "stop");
        }
        let Ok(mut child) = self.child.lock() else {
            return;
        };
        // The worker checks for the stop between frames.
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        tracing::warn!("the stream worker didn't stop; ending it");
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// The window's GPU, for a worker to decode or encode on, and the end of
/// the socket the worker sends the window its pictures over; none where
/// the window hasn't named its GPU, and off Linux.
#[cfg(target_os = "linux")]
fn window_gpu(
    display: Option<icebreak_media_hw::display::Display>,
    frames: &Frames,
) -> Result<Option<(GpuTarget, std::os::fd::OwnedFd)>> {
    display
        .and_then(|display| Some((display.render_node?, display.formats)))
        .map(|(node, importable)| {
            let (receiver, worker_end) = icebreak_media_hw::linux::channel::pair()?;
            frames.set_gpu(receiver);
            let target = GpuTarget {
                node: node.into(),
                importable,
            };
            Ok((target, worker_end))
        })
        .transpose()
}

#[cfg(not(target_os = "linux"))]
fn window_gpu(
    _: Option<icebreak_media_hw::display::Display>,
    _: &Frames,
) -> Result<Option<(GpuTarget, ())>> {
    Ok(None)
}

/// Hands the worker the window's GPU [`window_gpu`] found: names its libva
/// driver, which a host may set for another GPU, and gives it its end of
/// the socket.
#[cfg(target_os = "linux")]
fn hand_gpu(command: &mut Command, gpu: Option<(GpuTarget, std::os::fd::OwnedFd)>) {
    if let Some((target, worker_end)) = gpu {
        let node = icebreak_media_hw::linux::RenderNode::at(target.node);
        if let Some(driver) = node.va_driver() {
            command.env("LIBVA_DRIVER_NAME", driver);
        }
        icebreak_media_hw::linux::channel::hand_to_child(command, worker_end);
    }
}

#[cfg(not(target_os = "linux"))]
fn hand_gpu(_: &mut Command, _: Option<(GpuTarget, ())>) {}
