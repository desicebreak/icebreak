//! A video file's pictures on the window's GPU. The CPU decodes the first
//! picture alone, so Play shows it as soon as ever; then the driver opens on
//! a thread of its own ([`warm`]). Once it has, the GPU takes over: from the
//! keyframe before where that is little to decode again, else from the next
//! keyframe. What the GPU can't decode stays on the CPU, and a GPU that
//! fails partway hands back to it from the same time.

use std::sync::mpsc;

use anyhow::{Context, Result, anyhow, bail, ensure};
use icebreak_media_hw::{
    Capabilities, Direction,
    frame::Orientation,
    linux::{
        RenderNode,
        vaapi::{FileOutput, VaapiFileDecoder, Warmed},
    },
};

use super::{Pictures, Step};
use crate::video::{Decodable, Next};

/// The most pixels, from the last keyframe to where the CPU is, that the GPU
/// decodes again to take over at once: about a tenth of a second of its
/// time, which the queued pictures cover. More waits for a keyframe.
const CATCH_UP_PIXELS: u64 = 200_000_000;
/// The most packets a GPU's decoder may take without a picture: more than
/// any reorders (16 frames and its threads).
const MOST_UNANSWERED: u32 = 64;

/// The driver as it opens.
pub(in crate::video_player) struct Warming {
    /// Has the thread of [`warm`] open it, once.
    start: Option<mpsc::Sender<()>>,
    opened: mpsc::Receiver<Result<Warmed>>,
}

impl Warming {
    fn start(&mut self) {
        if let Some(start) = self.start.take() {
            // The thread waits for this unless the job ended.
            let _ = start.send(());
        }
    }
}

/// Opens the driver of the GPU at `node`, once [`Warming`] says to, and asks
/// it what it decodes into pictures the window imports: what the returned
/// function does, on a thread of its own.
pub(in crate::video_player) fn warm(
    node: RenderNode,
    importable: Vec<(u32, u64)>,
) -> (impl FnOnce() + Send + 'static, Warming) {
    let (start, started) = mpsc::channel();
    let (opened, warming) = mpsc::channel();
    let open = move || {
        // Dropped unsent with a job that ended first.
        if started.recv().is_ok() {
            // Nobody waits any more if the job ended.
            let _ = opened.send(Warmed::open(node, importable));
        }
    };
    let warming = Warming {
        start: Some(start),
        opened: warming,
    };
    (open, warming)
}

pub(in crate::video_player) struct Gpu {
    warming: Option<Warming>,
    warmed: Option<Warmed>,
    /// Decodes the pictures, from the first packet it gets.
    decoder: Option<VaapiFileDecoder>,
    /// What the CPU's last picture said a GPU needs.
    needs: Option<Decodable>,
    /// The CPU was asked to hand over at the next keyframe.
    asked: bool,
    /// The decoder was told no packet follows.
    drained: bool,
    /// Packets taken since the last picture.
    unanswered: u32,
    /// [`CATCH_UP_PIXELS`], which a test lowers to wait for a keyframe.
    catch_up: u64,
    /// Fails after this many pictures, to test a driver failing partway.
    #[cfg(test)]
    pub(in crate::video_player) fail_after: Option<u32>,
}

impl Gpu {
    pub(in crate::video_player) fn new(warming: Warming) -> Self {
        Self {
            warming: Some(warming),
            warmed: None,
            decoder: None,
            needs: None,
            asked: false,
            drained: false,
            unanswered: 0,
            catch_up: CATCH_UP_PIXELS,
            #[cfg(test)]
            fail_after: None,
        }
    }

    /// Has the driver open, the first picture being out.
    pub(super) fn start(&mut self) {
        if let Some(warming) = &mut self.warming {
            warming.start();
        }
    }

    pub(super) fn decoding(&self) -> bool {
        self.decoder.is_some()
    }

    pub(super) fn flush(&mut self) {
        if let Some(decoder) = &mut self.decoder {
            decoder.flush();
        }
        self.drained = false;
        self.unanswered = 0;
    }

    /// The driver, waiting for it to open if it hasn't; none where it won't.
    fn warmed(&mut self, wait: bool) -> Option<&Warmed> {
        if self.warmed.is_none() {
            let warming = self.warming.as_mut()?;
            let opened = if wait {
                // Nothing else decodes this: there is no picture to wait for.
                warming.start();
                warming.opened.recv().ok()
            } else {
                match warming.opened.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => return None,
                    opened => opened.ok(),
                }
            };
            self.warming = None;
            match opened? {
                Ok(warmed) => self.warmed = Some(warmed),
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), "no video decoding on the GPU");
                }
            }
        }
        self.warmed.as_ref()
    }
}

/// Whether a GPU that does `capabilities` decodes what `needs` names.
fn takes(capabilities: &Capabilities, needs: Decodable) -> bool {
    capabilities.has(needs.codec, Direction::Decode)
        && (needs.depth <= 8 || capabilities.ten_bit.contains(&needs.codec))
}

impl Pictures<'_> {
    /// Decodes on the GPU that opens as `gpu` where it can.
    pub(in crate::video_player) fn use_gpu(&mut self, gpu: Gpu) {
        self.gpu = Some(gpu);
    }

    pub(super) fn saw_picture(&mut self) {
        if let Some(gpu) = &mut self.gpu {
            gpu.needs = self.video.gpu();
            if gpu.needs.is_none() {
                self.gpu = None;
            }
        }
    }

    /// Has the GPU take over from the CPU once its driver has opened and if
    /// it decodes what the CPU showed this to be.
    pub(super) fn choose(&mut self) -> Result<()> {
        let Some(gpu) = &mut self.gpu else {
            return Ok(());
        };
        let Some(needs) = gpu.needs.filter(|_| gpu.decoder.is_none() && !gpu.asked) else {
            return Ok(());
        };
        let Some(warmed) = gpu.warmed(false) else {
            if gpu.warming.is_none() {
                self.gpu = None;
            }
            return Ok(());
        };
        if !takes(warmed.capabilities(), needs) {
            tracing::info!(?needs, "the GPU doesn't decode this video");
            self.gpu = None;
            return Ok(());
        }
        gpu.asked = true;
        let catch_up = gpu.catch_up;
        let pixels = u64::from(self.video.since_key())
            * u64::from(self.video.width)
            * u64::from(self.video.height);
        // Back to the keyframe before the last picture, the GPU decoding what
        // the CPU showed again; or, after a long way from one, on from the
        // next.
        let back = self.shown.filter(|_| pixels <= catch_up);
        match back.map(|shown| self.video.seek(shown)) {
            Some(Ok(())) => {
                self.video.hardware(true);
                self.repeated_pictures = self.shown;
                self.repeated_sound = self.heard;
            }
            Some(Err(error)) => {
                tracing::debug!(error = format!("{error:#}"), "could not move in the video");
                self.video.hardware(false);
            }
            None => self.video.hardware(false),
        }
        Ok(())
    }

    /// The first packet for the GPU, or the next: opens its decoder, and
    /// gives it the packet.
    pub(super) fn take_packet(&mut self) -> Result<()> {
        if let Err(error) = self.send_packet() {
            self.fall_back(error)?;
        }
        Ok(())
    }

    fn send_packet(&mut self) -> Result<()> {
        let gpu = self.gpu.as_mut().context("no GPU to decode on")?;
        if gpu.decoder.is_none() {
            // Only a codec nothing here decodes on the CPU waits.
            let needs = self.video.gpu().context("not a video a GPU decodes")?;
            let needs = gpu.needs.unwrap_or(needs);
            let warmed = gpu.warmed(true).context("the GPU didn't open")?;
            ensure!(
                takes(warmed.capabilities(), needs),
                "this GPU doesn't decode the video's {:?}",
                needs.codec
            );
            // SAFETY: the video's parameters live as long as it, and FFmpeg
            // here is the one video.c links.
            let decoder = unsafe { warmed.decoder(needs.codec, self.video.parameters())? };
            tracing::info!(engine = decoder.engine(), "decoding a video on the GPU");
            gpu.decoder = Some(decoder);
        }
        let decoder = gpu.decoder.as_mut().context("no decoder")?;
        // SAFETY: the packet is the video's, unread since, of the FFmpeg
        // video.c links.
        unsafe { decoder.send(self.video.packet())? };
        gpu.unanswered += 1;
        ensure!(
            gpu.unanswered <= MOST_UNANSWERED,
            "the GPU made no picture of {MOST_UNANSWERED} packets"
        );
        Ok(())
    }

    /// The next thing from a GPU that decodes, or none after a step that
    /// gave nothing.
    pub(super) fn next_on_gpu(&mut self) -> Result<Option<Step>> {
        let orientation = self.video.orientation();
        let output = match self.receive(orientation) {
            Ok(output) => output,
            Err(error) => {
                self.fall_back(error)?;
                return Ok(None);
            }
        };
        match output {
            FileOutput::Picture { frame, pts } => Ok(Some(Step::Picture {
                time: self.video.time(pts),
                gpu: Some(frame),
            })),
            FileOutput::Drained => Ok(Some(Step::End)),
            FileOutput::NeedsPacket => match self.video.decode()? {
                Next::Packet => {
                    self.take_packet()?;
                    Ok(None)
                }
                Next::Sound(time) => Ok(Some(Step::Sound(time))),
                Next::End => {
                    let Some(gpu) = &mut self.gpu else {
                        return Ok(None);
                    };
                    let decoder = gpu.decoder.as_mut().context("no decoder")?;
                    if std::mem::replace(&mut gpu.drained, true) {
                        return Ok(Some(Step::End));
                    }
                    if let Err(error) = decoder.drain() {
                        self.fall_back(error)?;
                    }
                    Ok(None)
                }
                Next::Picture(_) => bail!("the video decoder gave a picture for the GPU"),
            },
        }
    }

    fn receive(&mut self, orientation: Orientation) -> Result<FileOutput> {
        let gpu = self.gpu.as_mut().context("no GPU to decode on")?;
        let decoder = gpu.decoder.as_mut().context("no decoder")?;
        let output = decoder.receive(orientation);
        self.forgotten.extend(decoder.take_forgotten());
        let output = output?;
        if matches!(output, FileOutput::Picture { .. }) {
            gpu.unanswered = 0;
            #[cfg(test)]
            if let Some(left) = &mut gpu.fail_after {
                *left = left
                    .checked_sub(1)
                    .ok_or_else(|| anyhow!("the test's GPU failed"))?;
            }
        }
        // A file whose every packet made no picture failed too.
        if matches!(output, FileOutput::Drained) && gpu.unanswered > 0 && self.shown.is_none() {
            return Err(anyhow!("the GPU made no picture of the file"));
        }
        Ok(output)
    }

    /// The GPU can't go on: the CPU does, from where it was. Fails with the
    /// GPU's `error` for a codec nothing here decodes on the CPU.
    fn fall_back(&mut self, error: anyhow::Error) -> Result<()> {
        tracing::warn!(
            error = format!("{error:#}"),
            "the GPU stopped decoding the video; decoding it on the CPU"
        );
        if let Some(mut decoder) = self.gpu.take().and_then(|gpu| gpu.decoder) {
            self.forgotten.extend(decoder.take_forgotten());
            self.forgotten.extend(decoder.buffers());
        }
        if self.video.software().is_err() {
            self.stranded = true;
            return Err(error);
        }
        self.video.seek(self.shown.unwrap_or(self.moved))?;
        self.repeated_pictures = self.shown;
        self.repeated_sound = self.heard;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
