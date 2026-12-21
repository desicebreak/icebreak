//! Pictures a test films, I420 in one buffer, encoded as the program's
//! camera encodes them: on Linux into its layers on a GPU, elsewhere on the
//! CPU.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use icebreak_media::camera::{DRM_FORMAT_YUV420, Shared};
#[cfg(not(target_os = "linux"))]
use icebreak_model::picture::I420;

#[cfg(not(target_os = "linux"))]
use crate::voice::rust_cpu_simulcast::Simulcast;
use crate::voice::rust_filming::Filming;
use crate::voice::rust_simulcast::Layered;
#[cfg(target_os = "linux")]
use crate::voice::{rust_filming::find_encoders, rust_gpu_simulcast::GpuSimulcast};

/// Where a test's camera thread films `width` by `height` I420 pictures.
pub(super) type Sink = Box<dyn FnMut(u32, u32, &[u8])>;

/// Makes a [`Sink`] on the camera's thread, as a GPU's encoder stays on the
/// thread that made it.
pub(super) type MakeSink = Box<dyn FnOnce() -> Sink + Send>;

/// A test's camera, filming on a thread of its own 30 pictures a second
/// until it's dropped, which waits for the thread, so no encoder is in the
/// middle of a picture when the test's process exits.
pub(super) struct Camera {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Camera {
    /// Films into the sink `make` makes on the camera's thread: `paint`
    /// draws the picture of each count into the buffer, as I420, and says
    /// its size.
    pub(super) fn start(
        make: MakeSink,
        mut paint: impl FnMut(usize, &mut Vec<u8>) -> (u32, u32) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let mut sink = make();
            let mut planes = Vec::new();
            let mut count = 0;
            while !stopping.load(Ordering::Relaxed) {
                let (width, height) = paint(count, &mut planes);
                sink(width, height, &planes);
                count += 1;
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Encodes into `source`'s layers.
pub(super) fn into_layers(source: Arc<Layered>) -> MakeSink {
    #[cfg(target_os = "linux")]
    {
        let encoders = find_encoders().expect("a GPU encodes H264");
        Box::new(move || {
            let mut simulcast = GpuSimulcast::new(encoders, Instant::now());
            Box::new(move |width, height, bytes| {
                simulcast.encode(Some(&source), &i420(width, height, bytes));
            })
        })
    }
    #[cfg(not(target_os = "linux"))]
    Box::new(move || {
        let mut simulcast = Simulcast::new(source, 30, Instant::now());
        Box::new(move |width, height, bytes| simulcast.encode(&i420(width, height, bytes)))
    })
}

/// Films into the camera `filming`, as its own camera would.
pub(super) fn into_camera(filming: &Filming) -> MakeSink {
    #[cfg(target_os = "linux")]
    {
        let encoders = find_encoders().expect("a GPU encodes H264");
        let make = filming.destination().raw_sink(encoders);
        Box::new(move || {
            let mut sink = make();
            Box::new(move |width, height, bytes| sink(&i420(width, height, bytes)))
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut sink = filming.sink();
        Box::new(move || Box::new(move |width, height, bytes| sink(&i420(width, height, bytes))))
    }
}

#[cfg(target_os = "linux")]
fn i420(width: u32, height: u32, bytes: &[u8]) -> Shared<'_> {
    Shared {
        fourcc: DRM_FORMAT_YUV420,
        width,
        height,
        stride: width,
        bytes,
    }
}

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
