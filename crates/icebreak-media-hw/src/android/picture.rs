//! The pictures a decoder renders: images of an `AImageReader`, each an
//! AHardwareBuffer the window samples where it is. An image goes back to the
//! decoder once whoever shows it lets go.

use std::{
    collections::HashMap,
    os::fd::OwnedFd,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use ndk::{
    hardware_buffer::{HardwareBufferRef, HardwareBufferUsage},
    hardware_buffer_format::HardwareBufferFormat,
    media::image_reader::{AcquireResult, Image, ImageFormat, ImageReader},
    native_window::NativeWindow,
};

use crate::{
    color::Color,
    frame::{Hold, Orientation},
};

/// The most images out at once: a few a file's player queues ahead of their
/// time, one shown, one waiting and one the GPU is reading.
const IMAGES: i32 = 8;
/// How long a rendered picture may take to reach the reader, or a shown one
/// to come back when all are out.
const WAIT: Duration = Duration::from_millis(500);

/// A decoded picture in GPU memory.
#[derive(Debug)]
pub struct HardwareBufferFrame {
    /// The buffer, with a reference of its own: it lives while this does.
    pub buffer: HardwareBufferRef,
    /// Signals once the decoder has finished writing the picture.
    pub fence: Option<OwnedFd>,
    /// The part of the buffer that is the picture: left, top, width and
    /// height, in pixels. A decoder's buffers may be larger than its video.
    pub crop: [u32; 4],
    /// The buffer's own size.
    pub coded: [u32; 2],
    pub color: Color,
    pub orientation: Orientation,
    /// Dropping it gives the picture back to the decoder.
    pub hold: Hold,
}

// SAFETY: an AHardwareBuffer is reference-counted and may be used and
// released from any thread; the reference here is this frame's own, and the
// rest is owned data.
unsafe impl Send for HardwareBufferFrame {}

/// The reader a codec renders into, and the images taken from it that are
/// still out.
pub(super) struct Images {
    held: HashMap<u64, Image>,
    /// Signals each picture the reader got.
    arrived: Receiver<()>,
    released: Receiver<u64>,
    release: Sender<u64>,
    next: u64,
    // Dropped after `held`: its images go first.
    reader: ImageReader,
}

impl Images {
    pub(super) fn new(width: u32, height: u32) -> Result<Self> {
        let mut reader = ImageReader::new_with_usage(
            i32::try_from(width)?,
            i32::try_from(height)?,
            // The decoder's own layout, which the GPU samples.
            ImageFormat::PRIVATE,
            HardwareBufferUsage::GPU_SAMPLED_IMAGE,
            IMAGES,
        )
        .context("could not make an image reader")?;
        let (tell, arrived) = mpsc::channel();
        reader
            .set_image_listener(Box::new(move |_| {
                let _ = tell.send(());
            }))
            .context("could not listen for pictures")?;
        let (release, released) = mpsc::channel();
        Ok(Self {
            held: HashMap::new(),
            arrived,
            released,
            release,
            next: 0,
            reader,
        })
    }

    /// The surface a codec renders into.
    pub(super) fn window(&self) -> Result<NativeWindow> {
        self.reader
            .window()
            .context("the image reader has no surface")
    }

    /// Takes back the images let go of.
    fn collect(&mut self) {
        while let Ok(id) = self.released.try_recv() {
            self.held.remove(&id);
        }
    }

    /// Room for one more image, waiting for one to come back if all are out.
    pub(super) fn make_room(&mut self) -> Result<()> {
        self.collect();
        while self.held.len() >= IMAGES as usize - 1 {
            match self.released.recv_timeout(WAIT) {
                Ok(id) => drop(self.held.remove(&id)),
                Err(RecvTimeoutError::Timeout) => bail!("no picture was let go of"),
                Err(RecvTimeoutError::Disconnected) => bail!("the pictures are gone"),
            }
        }
        // Signals left from before this picture.
        while self.arrived.try_recv().is_ok() {}
        Ok(())
    }

    /// The picture just rendered, once it reaches the reader.
    pub(super) fn take(
        &mut self,
        color: impl FnOnce(bool, u32) -> Color,
        orientation: Orientation,
    ) -> Result<HardwareBufferFrame> {
        let deadline = Instant::now() + WAIT;
        let (image, fence) = loop {
            self.arrived
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .context("the decoder's picture didn't arrive")?;
            // SAFETY: the image's buffer is read only by the window, which
            // waits for the fence returned with it.
            match unsafe { self.reader.acquire_next_image_async() }? {
                AcquireResult::Image(image) => break image,
                AcquireResult::NoBufferAvailable => {}
                AcquireResult::MaxImagesAcquired => bail!("too many pictures are held"),
            }
        };
        let buffer = image.hardware_buffer()?;
        let desc = buffer.describe();
        let buffer = buffer.acquire();
        let rect = image.crop_rect()?;
        let crop = crop(
            [rect.left, rect.top, rect.right, rect.bottom],
            desc.width,
            desc.height,
        );
        let ten_bit = desc.format == HardwareBufferFormat::YCbCr_P010;
        let id = self.next;
        self.next += 1;
        self.held.insert(id, image);
        let release = self.release.clone();
        Ok(HardwareBufferFrame {
            buffer,
            fence,
            crop,
            coded: [desc.width, desc.height],
            color: color(ten_bit, crop[3]),
            orientation,
            hold: Hold::new(move || {
                let _ = release.send(id);
            }),
        })
    }
}

/// The picture's part of a buffer of `width` by `height`, from the
/// `[left, top, right, bottom]` an image says; the whole buffer where it says
/// nothing sensible.
fn crop(rect: [i32; 4], width: u32, height: u32) -> [u32; 4] {
    let [left, top, right, bottom] = rect.map(|edge| u32::try_from(edge).unwrap_or(0));
    let (right, bottom) = (right.min(width), bottom.min(height));
    if right <= left || bottom <= top {
        return [0, 0, width, height];
    }
    [left, top, right - left, bottom - top]
}
