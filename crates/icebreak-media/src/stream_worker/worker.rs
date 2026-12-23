use super::{process::WindowGpu, *};

/// Whether streams encode on the GPU where it has an encoder: Settings'
/// choice, on until the UI says.
pub(super) static HARDWARE: AtomicBool = AtomicBool::new(true);
pub(super) static ENHANCED_PREVIEW: AtomicBool = AtomicBool::new(false);
pub(super) static HIDE_CURSOR: AtomicBool = AtomicBool::new(false);

/// How long a stopped worker may take to end.
pub(super) const STOP_WAIT: Duration = Duration::from_secs(2);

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

/// Where a worker runs.
pub(super) enum Transport {
    /// A process of its own, started from this program.
    Process(PathBuf),
    /// A thread of this process; see [`thread`].
    Thread,
}

impl Transport {
    /// A process, except on Android and iOS, which don't let an app start
    /// its own program again. Tests name the program to run, or `thread`.
    pub(super) fn here() -> Result<Self> {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return Ok(Self::Thread);
        }
        Ok(match std::env::var_os("ICEBREAK_STREAM_WORKER") {
            Some(program) if program == "thread" => Self::Thread,
            Some(program) => Self::Process(PathBuf::from(program)),
            None => Self::Process(process::running_icebreak()?),
        })
    }

    /// Frames up to `width` by `height` for a worker here: a process opens
    /// them by the path its job names, and a thread takes the writer.
    pub(super) fn pictures(&self, width: u32, height: u32) -> Result<Pictures> {
        Ok(match self {
            Self::Process(_) => {
                let frames = Frames::create(width, height)?;
                let path = frames.path().context("the video frames file has no name")?;
                Pictures {
                    frames,
                    path,
                    writer: None,
                }
            }
            Self::Thread => {
                let wake = icebreak_model::picture::wakes_for_frames()
                    .then_some(icebreak_model::picture::frame_made as fn());
                let (frames, writer) = Frames::shared(width, height, wake)?;
                Pictures {
                    frames,
                    path: PathBuf::new(),
                    writer: Some(writer),
                }
            }
        })
    }
}

/// The frames a job draws into.
pub(super) struct Pictures {
    pub(super) frames: Frames,
    /// What the job names them by.
    pub(super) path: PathBuf,
    /// The writing side, for a worker on a thread.
    pub(super) writer: Option<Writer>,
}

/// Icebreak's handle on a running worker. Dropping it stops the worker.
pub struct Worker(Running);

enum Running {
    Process(process::Process),
    Thread(thread::Thread),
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
        let transport = Transport::here()?;
        let Pictures {
            frames,
            path,
            writer,
        } = transport.pictures(preview_width, preview_height)?;
        frames.set_preview_paused(true);
        let hardware = HARDWARE.load(Ordering::Relaxed);
        // The window's GPU captures and encodes a screen where it can, and
        // the window previews the same pictures.
        let display = icebreak_media_hw::display::get().filter(|display| hardware && display.gpu);
        let gpu = window_gpu(&transport, display, &frames)?;
        // "Higher quality" is the CPU's encoder's, offered when Settings
        // chose it: x264 standing in for a GPU without an encoder runs at
        // its usual effort.
        let high_quality = quality.high_quality && !hardware;
        let job = Job::Share {
            source,
            hide_cursor: HIDE_CURSOR.load(Ordering::Relaxed),
            audio,
            frames: path,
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
            enhanced_preview,
            engines: engines::cached(gpu.as_ref().map(|(target, _)| target)),
            gpu: gpu.as_ref().map(|(target, _)| target.clone()),
        };
        let (worker, reports) = Self::launch(transport, job, writer, gpu)?;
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
        Self::start(Job::Glance {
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
        let transport = Transport::here()?;
        let Pictures {
            frames,
            path,
            writer,
        } = transport.pictures(WATCH_WIDTH, WATCH_HEIGHT)?;
        let display = icebreak_media_hw::display::get();
        // A window that said it draws on the CPU shows no video; one that
        // hasn't said, as in tests, gets the CPU's pictures.
        let sound_only = cfg!(target_os = "linux") && display.as_ref().is_some_and(|d| !d.gpu);
        let gpu = watching_gpu(&transport, display.filter(|_| !sound_only), &frames)?;
        let job = Job::Watch {
            server: server.clone(),
            frames: path,
            width: WATCH_WIDTH,
            height: WATCH_HEIGHT,
            speakers,
            deafened,
            volume,
            gpu: gpu.as_ref().map(|(target, _)| target.clone()),
            sound_only,
        };
        let (worker, reports) = Self::launch(transport, job, writer, gpu)?;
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
        let transport = Transport::here()?;
        Self::play_on(transport, file, size, frame, speakers, volume)
    }

    /// [`Self::play`] on a worker that runs where `transport` says.
    pub(super) fn play_on(
        transport: Transport,
        file: PathBuf,
        size: Option<u64>,
        frame: Option<(u32, u32)>,
        speakers: Option<String>,
        volume: f32,
    ) -> Result<(Self, Frames, mpsc::UnboundedReceiver<Report>)> {
        // A sound file draws nothing, so its frames file holds a pixel.
        let (width, height) = frame.unwrap_or((1, 1));
        let held = match frame {
            Some(_) => (WATCH_WIDTH, WATCH_HEIGHT),
            None => (1, 1),
        };
        let Pictures {
            frames,
            path,
            writer,
        } = transport.pictures(held.0, held.1)?;
        // Its pictures decode on the GPU the window draws on where they can.
        let display = icebreak_media_hw::display::get().filter(|d| d.gpu && frame.is_some());
        let gpu = window_gpu(&transport, display, &frames)?;
        let job = Job::Play {
            file,
            size,
            frames: path,
            width: width.min(WATCH_WIDTH),
            height: height.min(WATCH_HEIGHT),
            speakers,
            volume,
            audio: frame.is_none(),
            gpu: gpu.as_ref().map(|(target, _)| target.clone()),
        };
        let (worker, reports) = Self::launch(transport, job, writer, gpu)?;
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

    /// A worker process's standard input, for a job that takes more than
    /// lines.
    #[cfg(target_os = "linux")]
    pub(super) fn input(&mut self) -> Result<&mut dyn std::io::Write> {
        match &mut self.0 {
            Running::Process(process) => Ok(process.input()?),
            Running::Thread(_) => bail!("this worker runs on a thread"),
        }
    }

    pub(super) fn control(&mut self, control: &Control) -> Result<()> {
        match &mut self.0 {
            Running::Process(process) => process.tell(control),
            Running::Thread(thread) => thread.tell(control),
        }
    }

    /// Starts a worker for `job` where this system runs one.
    pub(super) fn start(job: Job) -> Result<(Self, mpsc::UnboundedReceiver<Report>)> {
        Self::launch(Transport::here()?, job, None, None)
    }

    /// Starts a worker for `job` where `transport` says, with the `writer`
    /// of its frames where it runs on a thread, and the window's `gpu`
    /// where it's a process.
    pub(super) fn launch(
        transport: Transport,
        job: Job,
        writer: Option<Writer>,
        gpu: WindowGpu,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Report>)> {
        let (relay, reports) = Relay::new(&job);
        let running = match transport {
            Transport::Process(program) => {
                Running::Process(process::start(program, &job, gpu, relay)?)
            }
            Transport::Thread => Running::Thread(thread::start(job, writer, relay)?),
        };
        Ok((Self(running), reports))
    }

    /// A worker that runs `body` on a thread, for tests of how one ends.
    #[cfg(test)]
    pub(super) fn running(
        job: &Job,
        body: impl FnOnce(channel::Receiver<Control>, &AtomicBool, &mut dyn FnMut(Report))
        + Send
        + 'static,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Report>)> {
        let (relay, reports) = Relay::new(job);
        let thread = thread::run(relay, body)?;
        Ok((Self(Running::Thread(thread)), reports))
    }
}

#[cfg(not(d3d11va))]
use window_gpu as watching_gpu;

/// The window's GPU, for a worker process to decode or encode on, and the
/// end of the socket the worker sends the window its pictures over; none
/// where the window hasn't named its GPU, off Linux, and on a thread, which
/// only systems without GPU video use.
#[cfg(target_os = "linux")]
fn window_gpu(
    transport: &Transport,
    display: Option<icebreak_media_hw::display::Display>,
    frames: &Frames,
) -> Result<WindowGpu> {
    display
        .filter(|_| matches!(transport, Transport::Process(_)))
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
    _: &Transport,
    _: Option<icebreak_media_hw::display::Display>,
    _: &Frames,
) -> Result<WindowGpu> {
    Ok(None)
}

/// As [`window_gpu`], for a watched stream on Windows: the shared memory the
/// window takes its pictures from, which names its adapter.
#[cfg(d3d11va)]
fn watching_gpu(
    transport: &Transport,
    display: Option<icebreak_media_hw::display::Display>,
    frames: &Frames,
) -> Result<WindowGpu> {
    display
        .filter(|display| display.gpu && matches!(transport, Transport::Process(_)))
        .and_then(|display| display.adapter)
        .map(|adapter| {
            let receiver = icebreak_media_hw::win::Receiver::new()?;
            receiver.set_adapter(adapter);
            let target = GpuTarget {
                node: PathBuf::new(),
                importable: Vec::new(),
                pictures: receiver.name().to_owned(),
            };
            frames.set_gpu(receiver);
            Ok((target, ()))
        })
        .transpose()
}
