//! Cameras: listing them, and capturing one for a call or a Go Live stream.
//! Linux films through PipeWire (`pipewire`): each picture comes as the
//! camera filmed it, for an encoder that converts it on the GPU, or in I420
//! for one that wants that. Windows films through libwebrtc's capture module
//! and DirectShow (`native`), in I420.
//!
//! `ICEBREAK_CAMERA_TEST_PATTERN=1` adds a camera that films moving colour bars,
//! for tests and screenshots on machines without a camera, and
//! `ICEBREAK_CAMERA_TEST_DELAY_MS` makes it as slow to open as a real one.

#[cfg(all(target_os = "linux", feature = "gpu"))]
pub mod gpu;
#[cfg(all(target_os = "linux", feature = "gpu"))]
pub mod gpu_layers;
#[cfg(windows)]
mod native;
#[cfg(target_os = "linux")]
pub(crate) mod pipewire;

use std::{
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
/// What a [`RawSink`] takes, and the fourcc of an I420 one.
#[cfg(target_os = "linux")]
pub use icebreak_media_hw::frame::{DRM_FORMAT_YUV420, Shared};

use icebreak_model::{picture::I420, voice::Device};

/// The largest picture captured, and how often: 720p at 30 a second, as
/// Discord's client films without Nitro and LiveKit's default camera does.
/// Tiles in a call show less than this; the encoder sends this much.
pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;
pub const FPS: u32 = 30;

/// The test pattern's id, its name and its size.
pub(crate) const TEST_PATTERN: &str = "test-pattern";
pub(crate) const TEST_PATTERN_NAME: &str = "Test pattern";
const TEST_PATTERN_SIZE: (u32, u32) = (640, 360);

/// What a camera's pictures go to, on the camera's own thread. The planes
/// last until it returns.
pub type Sink = Box<dyn FnMut(&I420<'_>) + Send>;

/// What a camera's pictures go to on Linux as it films them, YUY2, NV12
/// or I420 in shared memory, on its own thread. The bytes last until it
/// returns.
#[cfg(target_os = "linux")]
pub type RawSink = Box<dyn FnMut(&Shared<'_>)>;

/// What makes a [`RawSink`] on the camera's thread, so the sink may hold
/// what stays on one thread, as VA-API's encoder does.
#[cfg(target_os = "linux")]
pub type MakeRawSink = Box<dyn FnOnce() -> RawSink + Send>;

/// The largest picture a camera gives, and how many a second: width,
/// height, frames.
pub type Size = (u32, u32, u32);

fn test_pattern() -> bool {
    std::env::var_os("ICEBREAK_CAMERA_TEST_PATTERN").is_some_and(|value| value != "0")
}

/// A camera opening for a call, until its first picture: see
/// [`Camera::start`].
pub type Opening = Option<Pin<Box<dyn Future<Output = Result<Camera>> + Send>>>;

/// The camera opened, or never while none is opening.
pub async fn opened(opening: &mut Opening) -> Result<Camera> {
    match opening {
        Some(opening) => opening.await,
        None => std::future::pending().await,
    }
}

/// The cameras on this system, without opening any of them.
pub fn list() -> Vec<Device> {
    let mut devices = vec![];
    if test_pattern() {
        devices.push(Device {
            id: TEST_PATTERN.into(),
            name: TEST_PATTERN_NAME.into(),
        });
    }
    #[cfg(target_os = "linux")]
    pipewire::list(&mut devices);
    #[cfg(windows)]
    native::list(&mut devices);
    devices
}

/// The camera `id`, or the first one.
fn device(id: Option<&str>) -> Result<Device> {
    let mut devices = list();
    let found = id.and_then(|id| devices.iter().position(|device| device.id == id));
    if devices.is_empty() {
        bail!("No camera found. Connect one and try again.");
    }
    Ok(devices.swap_remove(found.unwrap_or(0)))
}

/// Waits as long as `ICEBREAK_CAMERA_TEST_DELAY_MS` says, as a real camera
/// takes to open.
fn delay_test_pattern() {
    let delay = std::env::var("ICEBREAK_CAMERA_TEST_DELAY_MS").ok();
    if let Some(delay) = delay.and_then(|delay| delay.parse().ok()) {
        std::thread::sleep(Duration::from_millis(delay));
    }
}

/// A camera filming until dropped.
#[derive(Default)]
pub struct Camera {
    /// The thread that films, told to stop through the flag: PipeWire's
    /// reader on Linux, the test pattern's, or on Windows the one holding
    /// the native camera.
    thread: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
}

impl Camera {
    /// Starts filming with the camera `id`, or the first one, sending its
    /// pictures to `sink`, at a call's size: [`WIDTH`] by [`HEIGHT`] at
    /// [`FPS`].
    pub fn open(id: Option<&str>, sink: Sink) -> Result<Self> {
        Self::open_at(id, (WIDTH, HEIGHT, FPS), sink)
    }

    /// As [`Self::open`], with pictures at most `size`: a camera filming
    /// larger is scaled down to fit. The test pattern keeps its own size.
    pub fn open_at(id: Option<&str>, size: Size, sink: Sink) -> Result<Self> {
        #[cfg(target_os = "linux")]
        return Self::open_raw(id, size, Box::new(move || pipewire::to_i420(sink)));
        #[cfg(not(target_os = "linux"))]
        {
            let device = device(id)?;
            if device.id == TEST_PATTERN {
                delay_test_pattern();
                let mut sink = sink;
                return Ok(Self::pattern(move || {
                    move |width, height, bytes: &[u8]| sink(&i420(width, height, bytes))
                }));
            }
            Self::native(&device.id, size, sink)
        }
    }

    /// As [`Self::open_at`], with each picture as the camera films it, in
    /// shared memory, for an encoder that converts it on the GPU, to the
    /// sink `make` makes on the camera's thread.
    #[cfg(target_os = "linux")]
    pub fn open_raw(id: Option<&str>, size: Size, make: MakeRawSink) -> Result<Self> {
        let device = device(id)?;
        if device.id == TEST_PATTERN {
            delay_test_pattern();
            return Ok(Self::pattern(move || {
                let mut sink = make();
                move |width, height, bytes: &[u8]| {
                    sink(&Shared {
                        fourcc: DRM_FORMAT_YUV420,
                        width,
                        height,
                        stride: width,
                        bytes,
                    });
                }
            }));
        }
        pipewire::film(&device.id, size, make)
    }

    /// Opens the camera `id`, or the first, as [`Self::open`] does, but on a
    /// blocking thread, once `replaced` has closed there. Resolves when the
    /// first picture has gone to `sink`, which can be a while after the
    /// camera opens. Dropped before that, it closes the camera.
    pub async fn start(replaced: Option<Self>, id: Option<String>, mut sink: Sink) -> Result<Self> {
        Self::filming(replaced, move |mut filmed| {
            Self::open(
                id.as_deref(),
                Box::new(move |picture| {
                    sink(picture);
                    filmed();
                }),
            )
        })
        .await
    }

    /// As [`Self::start`], at most `size`, with each picture as the camera
    /// films it, to the sink `make` makes: see [`Self::open_raw`].
    #[cfg(target_os = "linux")]
    pub async fn start_raw(
        replaced: Option<Self>,
        id: Option<String>,
        size: Size,
        make: MakeRawSink,
    ) -> Result<Self> {
        Self::filming(replaced, move |mut filmed| {
            let make: MakeRawSink = Box::new(move || {
                let mut sink = make();
                Box::new(move |picture| {
                    sink(picture);
                    filmed();
                })
            });
            Self::open_raw(id.as_deref(), size, make)
        })
        .await
    }

    /// Runs `open` on a blocking thread once `replaced` has closed there,
    /// handing it what its sink calls with each picture, and resolves once
    /// the first has come.
    async fn filming(
        replaced: Option<Self>,
        open: impl FnOnce(Box<dyn FnMut() + Send>) -> Result<Self> + Send + 'static,
    ) -> Result<Self> {
        let (first, came) = tokio::sync::oneshot::channel();
        let mut first = Some(first);
        let filmed = Box::new(move || {
            if let Some(first) = first.take() {
                let _ = first.send(());
            }
        });
        let camera = tokio::task::spawn_blocking(move || {
            drop(replaced);
            open(filmed)
        })
        .await??;
        // The sink lasts as long as the camera, so this ends with a picture.
        let _ = came.await;
        Ok(camera)
    }

    /// DirectShow's objects live in a COM apartment that the module joins
    /// on the thread opening the camera, and leaves on the one closing it.
    /// A thread of the camera's own does both, so no other thread's COM
    /// apartment is joined or left by mistake.
    #[cfg(windows)]
    fn native(id: &str, size: Size, sink: Sink) -> Result<Self> {
        let id = id.to_owned();
        let (opened, result) = std::sync::mpsc::sync_channel(1);
        let camera = Self::spawn(move |stop| {
            let camera = match native::Camera::open(&id, size, sink) {
                Ok(camera) => camera,
                Err(error) => {
                    let _ = opened.send(Err(error));
                    return;
                }
            };
            let _ = opened.send(Ok(()));
            while !stop.load(Ordering::Acquire) {
                std::thread::park();
            }
            drop(camera);
        })?;
        match result.recv() {
            Ok(Ok(())) => Ok(camera),
            Ok(Err(error)) => Err(error),
            Err(_) => bail!("Could not start your camera."),
        }
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    fn native(_: &str, _: Size, _: Sink) -> Result<Self> {
        bail!("Cameras work on Linux and Windows for now.")
    }

    /// Runs `film` on the camera's thread until it returns; it's told to
    /// stop through the flag, and woken if parked.
    fn spawn(film: impl FnOnce(&AtomicBool) + Send + 'static) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("icebreak-camera".into())
            .spawn(move || film(&stopped))?;
        Ok(Self {
            thread: Some((stop, thread)),
        })
    }

    /// Films moving colour bars at 30 frames a second, each picture I420 in
    /// one buffer: luma, then U and V at half size, to the sink `make`
    /// makes on the pattern's thread.
    fn pattern<S: FnMut(u32, u32, &[u8])>(make: impl FnOnce() -> S + Send + 'static) -> Self {
        let film = move |stopped: &AtomicBool| {
            let mut sink = make();
            let (width, height) = TEST_PATTERN_SIZE;
            let luma = (width * height) as usize;
            let mut bytes = vec![128u8; luma + luma / 2];
            let started = Instant::now();
            let mut frame = 0u32;
            while !stopped.load(Ordering::Relaxed) {
                let due = started + Duration::from_secs(u64::from(frame)) / FPS;
                if let Some(wait) = due.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                // Grey bars sliding across, with a bright block bouncing
                // over them, so a still picture shows as one.
                let rows = bytes[..luma].chunks_exact_mut(width as usize);
                for (row, line) in rows.enumerate() {
                    for (column, luma) in line.iter_mut().enumerate() {
                        *luma = 40 + (((column as u32 + frame * 4) / 80) % 6 * 30) as u8;
                        let block = (frame * 6) % (width - 80);
                        if (column as u32).wrapping_sub(block) < 80 && (row as u32) % 120 < 80 {
                            *luma = 235;
                        }
                    }
                }
                sink(width, height, &bytes);
                frame += 1;
            }
        };
        Self::spawn(film).unwrap_or_default()
    }
}

/// The planes of an I420 picture in one buffer, as the test pattern makes
/// it.
#[cfg(not(target_os = "linux"))]
fn i420(width: u32, height: u32, bytes: &[u8]) -> I420<'_> {
    let luma = (width * height) as usize;
    let (y, chroma) = bytes.split_at(luma);
    let (u, v) = chroma.split_at(luma / 4);
    I420 {
        width,
        height,
        y,
        u,
        v,
        strides: [width, width / 2, width / 2],
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        if let Some((stop, thread)) = self.thread.take() {
            stop.store(true, Ordering::Release);
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_pattern_films_until_dropped() {
        // SAFETY: tests that read this variable all set it the same way.
        unsafe { std::env::set_var("ICEBREAK_CAMERA_TEST_PATTERN", "1") };
        assert!(list().iter().any(|device| device.id == TEST_PATTERN));
        let (frames, received) = std::sync::mpsc::channel();
        let camera = Camera::open(
            Some(TEST_PATTERN),
            Box::new(move |picture| {
                let _ = frames.send((picture.width, picture.height, picture.y[0]));
            }),
        )
        .unwrap();
        let first = received.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!((first.0, first.1), TEST_PATTERN_SIZE);
        drop(camera);
        while received.try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(100));
        assert!(received.try_recv().is_err(), "stopped");
    }

    #[tokio::test]
    async fn starting_ends_with_the_first_picture() {
        // SAFETY: tests that read this variable all set it the same way.
        unsafe { std::env::set_var("ICEBREAK_CAMERA_TEST_PATTERN", "1") };
        let pictures = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = pictures.clone();
        let sink: Sink = Box::new(move |_| {
            counted.fetch_add(1, Ordering::Relaxed);
        });
        let camera = Camera::start(None, Some(TEST_PATTERN.into()), sink)
            .await
            .unwrap();
        assert!(pictures.load(Ordering::Relaxed) >= 1);
        // Another replaces it, closing it first.
        let (frames, received) = std::sync::mpsc::channel();
        let sink: Sink = Box::new(move |picture| {
            let _ = frames.send(picture.width);
        });
        let _camera = Camera::start(Some(camera), Some(TEST_PATTERN.into()), sink)
            .await
            .unwrap();
        let before = pictures.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(pictures.load(Ordering::Relaxed), before, "the first closed");
        assert_eq!(received.try_recv(), Ok(TEST_PATTERN_SIZE.0));
    }

    /// A PipeWire camera filming YUY2, NV12 or I420 reaches an I420 sink,
    /// as LiveKit takes it, in its own colours.
    #[cfg(target_os = "linux")]
    #[test]
    fn films_a_pipewire_camera_in_i420() {
        use icebreak_media_hw::{
            frame::{DRM_FORMAT_NV12, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV},
            linux::test_screen::{HEIGHT, TestCamera, WIDTH, YUV, pipewire_runs, quarter},
        };
        if !pipewire_runs() {
            eprintln!("no PipeWire: nothing filmed");
            return;
        }
        crate::pipewire::ready();
        for fourcc in [DRM_FORMAT_YUYV, DRM_FORMAT_NV12, DRM_FORMAT_YUV420] {
            let filming = TestCamera::start(fourcc, (WIDTH, HEIGHT)).unwrap();
            let (pictures, received) = std::sync::mpsc::channel();
            let camera = Camera::open(
                Some(&filming.id),
                Box::new(move |picture| {
                    let at = |x: u32, y: u32, plane: usize| {
                        let (bytes, scale) =
                            [(picture.y, 1), (picture.u, 2), (picture.v, 2)][plane];
                        bytes[((y / scale) * picture.strides[plane] + x / scale) as usize]
                    };
                    let size = (picture.width, picture.height);
                    let corners = [(40, 20), (280, 20), (280, 160), (40, 160)]
                        .map(|(x, y)| [at(x, y, 0), at(x, y, 1), at(x, y, 2)]);
                    let _ = pictures.send((size, corners));
                }),
            )
            .unwrap();
            let (size, corners) = received.recv_timeout(Duration::from_secs(5)).unwrap();
            drop(camera);
            assert_eq!(size, (WIDTH, HEIGHT), "{fourcc:#x}");
            for (corner, (x, y)) in [(40, 20), (280, 20), (280, 160), (40, 160)]
                .iter()
                .enumerate()
            {
                assert_eq!(
                    corners[corner],
                    YUV[quarter(*x, *y, WIDTH, HEIGHT)],
                    "{fourcc:#x}: corner {corner}"
                );
            }
        }
    }

    /// Films the first real camera for a second, or the first whose name
    /// holds `ICEBREAK_TEST_CAMERA`: run with a camera, or a PipeWire node
    /// such as `TestCamera` or a V4L2 loopback device something writes to.
    #[test]
    #[ignore = "needs a camera"]
    fn films_a_real_camera() {
        let devices: Vec<Device> = list()
            .into_iter()
            .filter(|device| device.id != TEST_PATTERN)
            .collect();
        println!("cameras: {devices:?}");
        let named = std::env::var("ICEBREAK_TEST_CAMERA").unwrap_or_default();
        let device = devices.iter().find(|device| device.name.contains(&named));
        let (frames, received) = std::sync::mpsc::channel();
        let camera = Camera::open(
            device.map(|device| device.id.as_str()),
            Box::new(move |picture| {
                let _ = frames.send((picture.width, picture.height));
            }),
        )
        .unwrap();
        let started = Instant::now();
        let mut count = 0;
        while started.elapsed() < Duration::from_secs(1) {
            if let Ok(size) = received.recv_timeout(Duration::from_secs(2)) {
                count += 1;
                assert!(size.0 <= WIDTH && size.1 <= HEIGHT, "{size:?}");
            }
        }
        drop(camera);
        println!("{count} frames in a second");
        assert!(count >= 10);
    }
}
