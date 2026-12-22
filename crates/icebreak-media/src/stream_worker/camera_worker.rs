//! Icebreak's side of [`Job::Cameras`]: a worker decoding a call's cameras
//! on the GPU the window draws on, while any camera shows. VA-API's driver
//! takes its memory in the worker, which goes when the worker does:
//! NVIDIA's takes over 100 MiB. See docs/client/video.md.

use std::{io::Write, os::fd::OwnedFd};

use icebreak_discord_voice_net::call_video::VideoFrame;
use icebreak_media_hw::linux::{FrameReceiver, channel};

use super::{camera_wire, worker::Transport, *};

/// How long a camera worker may take to say what it decodes.
const PROBE_WAIT: Duration = Duration::from_secs(10);

/// What the window's GPU decodes, by its render node, as the last camera
/// worker said.
static DECODES: Mutex<Option<(PathBuf, Vec<Codec>)>> = Mutex::new(None);

/// A running camera worker. Dropping it stops the worker.
pub struct CameraWorker {
    worker: Worker,
    reports: mpsc::UnboundedReceiver<Report>,
    /// The window's end of the socket the pictures come over, each camera's
    /// as the stream of its sender's user id.
    frames: FrameReceiver,
    node: PathBuf,
    decodes: Vec<Codec>,
    ended: bool,
}

impl CameraWorker {
    /// Starts a worker on the GPU the window draws on, and waits until it
    /// says what it decodes. None where the window named no GPU.
    pub fn start() -> Result<Option<Self>> {
        let Some((target, (frames, worker_end))) = gpu()? else {
            return Ok(None);
        };
        let node = target.node.clone();
        let job = Job::Cameras {
            gpu: target.clone(),
        };
        let gpu = Some((target, worker_end));
        let (worker, mut reports) = Worker::launch(Transport::here()?, job, None, gpu)?;
        let deadline = Instant::now() + PROBE_WAIT;
        let decodes = loop {
            match reports.try_recv() {
                Ok(Report::Decodes(decodes)) => break decodes,
                Ok(Report::Ended { error }) => {
                    bail!("the camera worker ended: {}", error.unwrap_or_default())
                }
                Ok(_) => {}
                Err(mpsc::error::TryRecvError::Empty) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => bail!("the camera worker didn't say what it decodes"),
            }
        };
        remember(&node, &decodes);
        Ok(Some(Self {
            worker,
            reports,
            frames,
            node,
            decodes,
            ended: false,
        }))
    }

    /// The codecs it decodes, most wanted first: none once the window
    /// can't show its pictures, or it has ended.
    pub fn decodes(&mut self) -> &[Codec] {
        while let Ok(report) = self.reports.try_recv() {
            match report {
                Report::Decodes(decodes) => {
                    remember(&self.node, &decodes);
                    self.decodes = decodes;
                }
                Report::Ended { error } => {
                    if let Some(error) = error {
                        tracing::warn!(error, "the camera worker ended");
                    }
                    self.ended = true;
                }
                _ => {}
            }
        }
        if self.ended { &[] } else { &self.decodes }
    }

    /// Whether the worker has ended, as when it crashed.
    pub fn ended(&mut self) -> bool {
        self.decodes();
        self.ended
    }

    /// Where `user`'s camera's pictures come, for its feed to take.
    pub fn pictures(&self, user: u64) -> Result<Arc<Frames>> {
        let frames = Frames::create(16, 16)?;
        // The window takes them over the socket, never by the file.
        frames.unlink();
        frames.set_gpu(self.frames.stream(user));
        Ok(Arc::new(frames))
    }

    /// Hands it a camera's frame to decode.
    pub fn decode(&mut self, frame: &VideoFrame) -> Result<()> {
        camera_wire::write_frame(self.input()?, frame)
    }

    /// Tells it to let go of `user`'s decoder, whose camera no longer
    /// shows.
    pub fn forget(&mut self, user: u64) -> Result<()> {
        camera_wire::write_forget(self.input()?, user)
    }

    fn input(&mut self) -> Result<&mut dyn Write> {
        self.worker.input()
    }
}

/// What a call offers to decode, most wanted first: the codecs the window's
/// GPU decodes, as a camera worker found (asked once, by starting one, and
/// remembered while the window draws on that GPU), and VP8 last where the
/// GPU has no decoder for it, which the CPU decodes.
pub async fn camera_decodes() -> Vec<Codec> {
    let mut decodes = match known_gpu_decodes() {
        Some(decodes) => decodes,
        None => ask().await,
    };
    if !decodes.contains(&Codec::Vp8) {
        decodes.push(Codec::Vp8);
    }
    decodes
}

/// What a camera worker says the GPU decodes, one started to ask and let go.
async fn ask() -> Vec<Codec> {
    let started = tokio::task::spawn_blocking(|| {
        Ok::<_, anyhow::Error>(CameraWorker::start()?.map(|mut worker| worker.decodes().to_vec()))
    })
    .await;
    match started {
        Ok(Ok(decodes)) => decodes.unwrap_or_default(),
        Ok(Err(error)) => {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not ask the GPU what it decodes"
            );
            Vec::new()
        }
        Err(error) => {
            tracing::warn!(%error, "could not ask the GPU what it decodes");
            Vec::new()
        }
    }
}

/// What the window's GPU decodes, if a camera worker has said.
pub fn known_gpu_decodes() -> Option<Vec<Codec>> {
    let node = icebreak_media_hw::display::get()
        .filter(|display| display.gpu)?
        .render_node?;
    lock()
        .as_ref()
        .filter(|(known, _)| *known == std::path::Path::new(&node))
        .map(|(_, decodes)| decodes.clone())
}

fn remember(node: &std::path::Path, decodes: &[Codec]) {
    *lock() = Some((node.to_path_buf(), decodes.to_vec()));
}

fn lock() -> std::sync::MutexGuard<'static, Option<(PathBuf, Vec<Codec>)>> {
    DECODES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The window's GPU, its importable formats, and a socket pair for its
/// pictures; none where the window named no GPU or draws on the CPU.
fn gpu() -> Result<Option<(GpuTarget, (FrameReceiver, OwnedFd))>> {
    let Some(display) = icebreak_media_hw::display::get().filter(|display| display.gpu) else {
        return Ok(None);
    };
    let Some(node) = display.render_node else {
        return Ok(None);
    };
    let target = GpuTarget {
        node: node.into(),
        importable: display.formats,
    };
    Ok(Some((target, channel::pair()?)))
}
