//! A video file's pictures and sound on their way to the player: decoded by
//! video.c on the CPU, or, on Linux, its pictures on the window's GPU where
//! that can ([`gpu`]). A decoder taking over from the other starts again at
//! the keyframe before, and what it repeats is left out here, so the player
//! sees one unbroken run of both.

use anyhow::Result;

use super::QUEUED_PICTURES;
use crate::video::{Next, Video};

#[cfg(target_os = "linux")]
pub(super) mod gpu;

/// A picture the GPU decoded, in its memory.
#[cfg(target_os = "linux")]
pub(super) type GpuPicture = icebreak_media_hw::frame::DmabufFrame;
/// Video files decode on a GPU on Linux, and on Android in `android`.
#[cfg(not(target_os = "linux"))]
pub(super) enum GpuPicture {}

/// What [`Pictures::next`] gives.
pub(super) enum Step {
    /// A picture showing at `time`: `gpu`'s, or else [`Video::picture`]
    /// draws it.
    Picture {
        time: Option<u64>,
        gpu: Option<GpuPicture>,
    },
    /// Sound, which [`Video::sound`] gives, starting at this time.
    Sound(Option<u64>),
    /// Reading on to sound holds every picture it may: it goes on once some
    /// are taken.
    Held,
    End,
}

/// How far ahead pictures on the GPU are kept, each a surface of the
/// decoder's that nothing else may decode into meanwhile.
#[cfg(target_os = "linux")]
const QUEUED_GPU_PICTURES: usize = 4;

pub(super) struct Pictures<'a> {
    pub(super) video: Video<'a>,
    /// The time of the last picture given since the last move.
    shown: Option<u64>,
    /// Where the last move went.
    moved: u64,
    /// The start of the last sound given since the last move.
    heard: Option<u64>,
    /// Pictures and sound up to these were given already: a decoder that
    /// took over repeats them.
    repeated_pictures: Option<u64>,
    repeated_sound: Option<u64>,
    #[cfg(target_os = "linux")]
    gpu: Option<gpu::Gpu>,
    /// Buffers of the GPU's the window should forget.
    forgotten: Vec<u64>,
    /// The GPU failed at a codec nothing here decodes on the CPU.
    stranded: bool,
}

impl<'a> Pictures<'a> {
    pub(super) fn new(video: Video<'a>) -> Self {
        Self {
            video,
            shown: None,
            moved: 0,
            heard: None,
            repeated_pictures: None,
            repeated_sound: None,
            #[cfg(target_os = "linux")]
            gpu: None,
            forgotten: Vec::new(),
            stranded: false,
        }
    }

    /// Moves to the keyframe before `time_ms`; what comes before the time is
    /// the caller's to skip.
    pub(super) fn seek(&mut self, time_ms: u64) -> Result<()> {
        self.shown = None;
        self.heard = None;
        self.repeated_pictures = None;
        self.repeated_sound = None;
        self.moved = time_ms;
        self.flush();
        self.video.seek(time_ms)
    }

    /// Reads pictures again after nothing showed them, from the one at
    /// `time_ms`; the sound went on meanwhile.
    pub(super) fn resume(&mut self, time_ms: u64) -> Result<()> {
        #[cfg(target_os = "linux")]
        self.video.show_pictures(true);
        self.shown = None;
        self.moved = time_ms;
        self.flush();
        self.video.seek(time_ms)?;
        self.repeated_pictures = time_ms.checked_sub(1);
        self.repeated_sound = self.heard;
        Ok(())
    }

    /// Leaves the pictures out until [`Self::resume`].
    pub(super) fn leave_out(&mut self) {
        #[cfg(target_os = "linux")]
        self.video.show_pictures(false);
    }

    /// Whether the GPU decodes the pictures now.
    pub(super) fn on_gpu(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.gpu.as_ref().is_some_and(gpu::Gpu::decoding);
        #[cfg(not(target_os = "linux"))]
        false
    }

    /// How many decoded pictures to keep ahead of the clock.
    pub(super) fn queue(&self) -> usize {
        #[cfg(target_os = "linux")]
        if self.on_gpu() {
            return QUEUED_GPU_PICTURES;
        }
        QUEUED_PICTURES
    }

    /// Whether the GPU failed at pictures nothing else decodes.
    pub(super) fn stranded(&self) -> bool {
        self.stranded
    }

    /// The buffers of the GPU's the window should forget, since the last
    /// call.
    pub(super) fn take_forgotten(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.forgotten)
    }

    /// The next picture or sound, in the order the file has them.
    pub(super) fn next(&mut self) -> Result<Step> {
        // The caller has the first picture on its way: the driver, slow to
        // open, no longer holds it up.
        #[cfg(target_os = "linux")]
        if let Some(gpu) = self.gpu.as_mut().filter(|_| self.shown.is_some()) {
            gpu.start();
        }
        loop {
            #[cfg(target_os = "linux")]
            {
                self.choose()?;
                if self.on_gpu() {
                    match self.next_on_gpu()?.and_then(|step| self.given(step)) {
                        Some(step) => return Ok(step),
                        None => continue,
                    }
                }
            }
            let step = match self.video.decode()? {
                Next::Picture(time) => {
                    #[cfg(target_os = "linux")]
                    self.saw_picture();
                    Step::Picture { time, gpu: None }
                }
                Next::Sound(time) => Step::Sound(time),
                // The CPU's pictures are all out: the GPU takes it from here.
                Next::Packet => {
                    #[cfg(target_os = "linux")]
                    self.take_packet()?;
                    continue;
                }
                Next::End => Step::End,
            };
            if let Some(step) = self.given(step) {
                return Ok(step);
            }
        }
    }

    /// The next sound alone, reading past pictures and keeping them.
    pub(super) fn next_sound(&mut self) -> Result<Step> {
        loop {
            let Some(time) = self.video.decode_sound()? else {
                return Ok(Step::Held);
            };
            if let Some(step) = self.given(Step::Sound(time)) {
                return Ok(step);
            }
        }
    }

    /// `step`, unless a decoder that took over gave it before.
    fn given(&mut self, step: Step) -> Option<Step> {
        let (time, repeated, last) = match &step {
            Step::Picture { time, .. } => (*time, &mut self.repeated_pictures, &mut self.shown),
            Step::Sound(time) => (*time, &mut self.repeated_sound, &mut self.heard),
            Step::Held | Step::End => return Some(step),
        };
        if let Some(time) = time {
            if repeated.is_some_and(|repeated| time <= repeated) {
                return None;
            }
            *repeated = None;
            *last = Some(time);
        }
        Some(step)
    }

    /// Lets go of what a GPU holds, before a move.
    fn flush(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(gpu) = &mut self.gpu {
            gpu.flush();
        }
    }
}
