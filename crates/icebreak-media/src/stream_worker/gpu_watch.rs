//! A watched stream decoded on the GPU the window draws on, each picture
//! sent to the window as a DMA-BUF over the socket it handed the worker,
//! or, for a stream a call receives itself (Matrix's on the Rust engine),
//! over a socket pair the stream's frames keep the other end of. See
//! docs/client/video.md.

use super::types::GpuTarget;

use icebreak_media_hw::{
    Capabilities, Direction, GpuFrame, HwDecoder,
    frame::Orientation as Turned,
    linux::{
        FrameSender, RenderNode,
        vaapi::{Unshowable, Unsupported, VaapiDecoder},
    },
};

use super::*;
use icebreak_discord_voice_net::rtp::Orientation;

pub struct GpuWatch {
    node: RenderNode,
    capabilities: Capabilities,
    /// The `(fourcc, modifier)` pairs the window imports.
    importable: Vec<(u32, u64)>,
    sender: FrameSender,
    decoder: Option<VaapiDecoder>,
}

impl GpuWatch {
    /// Decodes on the GPU `target` names if the window handed this worker
    /// its socket, the GPU decodes one of the codecs above, and the window
    /// imports its pictures.
    pub(super) fn open(target: Option<&GpuTarget>, _writer: &mut Writer) -> Option<Self> {
        let target = target?;
        let node = RenderNode::at(&target.node);
        Self::sending(node, &target.importable, FrameSender::from_env()?)
    }

    /// Decodes in this process on the GPU the window draws on, sending
    /// pictures to `frames`, if the window draws on a GPU that decodes one
    /// of the codecs above.
    pub fn for_window(frames: &icebreak_model::frames::Frames) -> Option<Self> {
        let display = icebreak_media_hw::display::get().filter(|display| display.gpu)?;
        let node = RenderNode::at(display.render_node.as_ref()?);
        let (receiver, ours) = icebreak_media_hw::linux::channel::pair()
            .inspect_err(|error| tracing::warn!(error = format!("{error:#}"), "no GPU pictures"))
            .ok()?;
        let watch = Self::sending(node, &display.formats, FrameSender::new(ours))?;
        frames.set_gpu(receiver);
        Some(watch)
    }

    /// As [`Self::open`], sending pictures with `sender`.
    fn sending(node: RenderNode, importable: &[(u32, u64)], sender: FrameSender) -> Option<Self> {
        let capabilities = probed(&node, importable);
        let decodes = capabilities.codecs(Direction::Decode);
        tracing::info!(
            gpu = capabilities.gpu,
            ?decodes,
            ten_bit = ?capabilities.ten_bit,
            "the GPU's video decoders"
        );
        CODECS
            .iter()
            .any(|&(_, codec)| capabilities.has(codec, Direction::Decode))
            .then_some(Self {
                node,
                capabilities,
                importable: importable.to_vec(),
                sender,
                decoder: None,
            })
    }

    /// What this viewer decodes: the GPU's codecs, most wanted first.
    pub(super) fn decodes(&self) -> Vec<Codec> {
        CODECS
            .iter()
            .filter(|&&(_, codec)| self.capabilities.has(codec, Direction::Decode))
            .map(|&(codec, _)| codec)
            .collect()
    }

    /// Whether this GPU decodes `codec`.
    pub fn takes(&self, codec: Codec) -> bool {
        hardware(codec).is_some_and(|codec| self.capabilities.has(codec, Direction::Decode))
    }

    /// Whether `error`, from [`Self::decode`], is that this GPU doesn't
    /// decode this stream's kind of video, so asking again won't help.
    pub fn unsupported(error: &anyhow::Error) -> bool {
        error.downcast_ref::<Unsupported>().is_some()
    }

    pub fn engine(&self) -> &str {
        self.decoder.as_ref().map_or("", |decoder| decoder.engine())
    }

    /// Whether the window has left its pictures untaken for a while.
    pub fn unseen(&mut self) -> bool {
        self.sender.unseen()
    }

    /// Never: a window on Linux says nothing of what it shows but by the
    /// pictures it takes.
    pub(super) fn hidden(&self) -> bool {
        false
    }

    /// The decoder stays while nothing shows the stream: it decodes nothing
    /// meanwhile.
    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the signature is android_gpu_watch.rs's, which lets its codec go"
    )]
    pub(super) fn rest(&mut self) {}

    /// Decodes `data`, and sends its picture to the window if `show`. The
    /// picture's size, if the frame made one.
    pub fn decode(
        &mut self,
        codec: Codec,
        data: &[u8],
        orientation: Orientation,
        show: bool,
    ) -> Result<Option<(u32, u32)>> {
        let hardware = hardware(codec).context("not a GPU codec")?;
        if self
            .decoder
            .as_ref()
            .is_none_or(|decoder| decoder.codec() != hardware)
        {
            self.forget_all()?;
            self.decoder = Some(VaapiDecoder::new(&self.node, hardware, &self.importable)?);
        }
        let Some(decoder) = self.decoder.as_mut() else {
            return Ok(None);
        };
        let turned = Turned {
            turns: orientation.turns,
            flip: orientation.flip,
        };
        let decoded = decoder.decode(data, turned);
        for id in decoder.take_forgotten() {
            self.sender.forget(id)?;
        }
        let decoded = match decoded {
            Ok(decoded) => decoded,
            Err(error) => {
                // A GPU whose pictures the window can't import decodes
                // nothing more, and the window says the stream can't be
                // decoded here.
                if error.downcast_ref::<Unshowable>().is_some() {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "the window can't show this GPU's pictures"
                    );
                    self.capabilities = Capabilities::default();
                }
                // Its state may be broken; the next keyframe starts afresh.
                self.forget_all()?;
                return Err(error);
            }
        };
        let Some(decoded) = decoded else {
            return Ok(None);
        };
        let size = (decoded.width, decoded.height);
        if show {
            let GpuFrame::Dmabuf(frame) = decoded.frame else {
                bail!("VA-API made a picture that isn't a DMA-BUF");
            };
            if self.sender.send(frame)? {
                icebreak_model::frames::tell();
            }
        }
        Ok(Some(size))
    }

    /// Lets the decoder go, and the window its buffers.
    fn forget_all(&mut self) -> Result<()> {
        if let Some(mut decoder) = self.decoder.take() {
            let ids = decoder
                .take_forgotten()
                .into_iter()
                .chain(decoder.buffers());
            for id in ids {
                self.sender.forget(id)?;
            }
        }
        Ok(())
    }
}

/// What the GPU decodes, probed once for each GPU and set of importable
/// pictures: a Matrix call opens a decoder for every camera and share it
/// receives, and a probe opens the GPU's VA-API display and exports test
/// surfaces.
fn probed(node: &RenderNode, importable: &[(u32, u64)]) -> Capabilities {
    type Probed = (std::path::PathBuf, Vec<(u32, u64)>, Capabilities);
    static PROBED: std::sync::Mutex<Vec<Probed>> = std::sync::Mutex::new(Vec::new());
    let mut probed = PROBED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, _, capabilities)) = probed
        .iter()
        .find(|(path, formats, _)| *path == node.path && formats == importable)
    {
        return capabilities.clone();
    }
    let capabilities = icebreak_media_hw::probe(node, importable);
    probed.push((node.path.clone(), importable.to_vec(), capabilities.clone()));
    capabilities
}

#[cfg(test)]
mod tests {
    use icebreak_media_hw::linux::{channel, render_nodes};

    use super::*;

    /// A stream of a kind the GPU doesn't decode says so and leaves the GPU
    /// to decode others; an HDR one reaches the window with its colours.
    #[test]
    fn watches_hdr_and_refuses_high10() {
        use icebreak_media_hw::{
            VideoCodec,
            color::Transfer,
            fixtures::{ten_bit_recording, units},
        };

        let named = std::env::var("LIBVA_DRIVER_NAME").ok();
        for node in render_nodes() {
            if node.va_driver().is_none_or(|driver| driver == "nvidia")
                || node.va_driver() != named.as_deref()
            {
                continue;
            }
            let (receiver, worker_end) = channel::pair().unwrap();
            let Some(mut watch) = GpuWatch::sending(node, &[], FrameSender::new(worker_end)) else {
                continue;
            };
            if !watch.capabilities.ten_bit.contains(&VideoCodec::H265) {
                continue;
            }
            let high = ten_bit_recording("stream-h264-10bit.h264");
            let first = units(VideoCodec::H264, &high)[0];
            let error = watch
                .decode(Codec::H264, first, Orientation::default(), true)
                .unwrap_err();
            assert!(GpuWatch::unsupported(&error), "{error:#}");
            assert!(watch.takes(Codec::H264), "8-bit H264 still decodes");

            let deep = ten_bit_recording("stream-h265-pq.h265");
            let first = units(VideoCodec::H265, &deep)[0];
            watch
                .decode(Codec::H265, first, Orientation::default(), true)
                .unwrap();
            let frame = receiver.take().unwrap().expect("a picture was sent");
            assert_eq!(frame.buffer.color.transfer, Transfer::Pq);
            assert_eq!(frame.buffer.color.peak_nits, Some(1000));
        }
    }

    /// The H264 recording's frames, through the GPU and over the socket
    /// to the window's side, on each GPU whose driver `LIBVA_DRIVER_NAME`
    /// names. Passes untested on a machine without one.
    #[test]
    fn watched_frames_reach_the_window_as_dmabufs() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testing/fixtures/stream-h264.h264"
        );
        let file = std::fs::read(path).unwrap();
        // Access units, split before each delimiter NAL unit.
        let starts: Vec<_> = file
            .windows(5)
            .enumerate()
            .filter(|(_, bytes)| bytes == &[0, 0, 0, 1, 9])
            .map(|(at, _)| at)
            .chain([file.len()])
            .collect();
        let units: Vec<_> = starts
            .windows(2)
            .map(|pair| &file[pair[0]..pair[1]])
            .collect();
        let named = std::env::var("LIBVA_DRIVER_NAME").ok();
        for node in render_nodes() {
            // Not NVIDIA's: loaded beside the GPU encoders' tests in this
            // process, nvidia-vaapi-driver deadlocks them. The app never
            // loads both in one process: watching and sharing have workers
            // of their own. icebreak-media-hw's tests cover its decoding.
            if node.va_driver().is_none_or(|driver| driver == "nvidia")
                || node.va_driver() != named.as_deref()
            {
                continue;
            }
            let (receiver, worker_end) = channel::pair().unwrap();
            let Some(mut watch) = GpuWatch::sending(node, &[], FrameSender::new(worker_end)) else {
                continue;
            };
            if !watch.takes(Codec::H264) {
                continue;
            }
            let mut shown = 0;
            for unit in &units {
                let made = watch
                    .decode(Codec::H264, unit, Orientation::default(), true)
                    .unwrap();
                if made.is_some()
                    && let Some(frame) = receiver.take().unwrap()
                {
                    assert_eq!((frame.buffer.width, frame.buffer.height), (320, 180));
                    assert_eq!(frame.buffer.planes.len(), 2);
                    shown += 1;
                    // The window draws it and lets it go.
                    drop(frame);
                }
            }
            eprintln!("{}: {shown} pictures reached the window", watch.engine());
            assert_eq!(shown, units.len(), "each frame's picture is shown");
            assert!(!watch.unseen(), "the window took them all");
        }
    }
}
