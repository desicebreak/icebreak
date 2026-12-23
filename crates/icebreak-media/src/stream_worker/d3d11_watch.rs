//! A watched stream decoded on the GPU the window draws on, through
//! Direct3D 11 on Windows, each picture handed to the window in a shared
//! texture. A device the driver reset, or a window that moved to another
//! adapter, starts over at the next keyframe. See docs/client/video.md.

use super::types::GpuTarget;

use icebreak_media_hw::{
    Capabilities, Direction, GpuFrame, HwDecoder, VideoCodec,
    frame::Orientation as Turned,
    win::{D3d11Decoder, Device, Sender, Unsupported, probe},
};

use super::*;
use icebreak_discord_voice_net::rtp::Orientation;

/// The codecs the GPU may decode, most wanted first.
const CODECS: [(Codec, VideoCodec); 3] = [
    (Codec::Av1, VideoCodec::Av1),
    (Codec::H265, VideoCodec::H265),
    (Codec::H264, VideoCodec::H264),
];

pub(super) struct GpuWatch {
    sender: Sender,
    /// What the adapter the window drew on at the start decodes, which is
    /// what Discord was told.
    capabilities: Capabilities,
    device: Option<Device>,
    decoder: Option<D3d11Decoder>,
}

impl GpuWatch {
    /// Decodes on the adapter the window says it draws on, handing pictures
    /// over in the memory `target` names, if that adapter decodes one of the
    /// codecs above.
    pub(super) fn open(target: Option<&GpuTarget>, _writer: &mut Writer) -> Option<Self> {
        let target = target?;
        let opened = (|| {
            let sender = Sender::open(&target.pictures)?;
            let adapter = sender.adapter().context("the window names no adapter")?;
            let device = Device::on(adapter)?;
            let capabilities = probe(&device)?;
            Ok::<_, anyhow::Error>((sender, device, capabilities))
        })();
        let (sender, device, capabilities) = opened
            .inspect_err(|error| {
                tracing::warn!(error = format!("{error:#}"), "no video decoding on the GPU")
            })
            .ok()?;
        let decodes = capabilities.codecs(Direction::Decode);
        tracing::info!(
            gpu = capabilities.gpu,
            ?decodes,
            ten_bit = ?capabilities.ten_bit,
            "the GPU's video decoders"
        );
        (!decodes.is_empty()).then_some(Self {
            sender,
            capabilities,
            device: Some(device),
            decoder: None,
        })
    }

    /// What this viewer decodes on the GPU, most wanted first.
    pub(super) fn decodes(&self) -> Vec<Codec> {
        CODECS
            .iter()
            .filter(|&&(_, codec)| self.capabilities.has(codec, Direction::Decode))
            .map(|&(codec, _)| codec)
            .collect()
    }

    /// Whether this GPU decodes `codec`.
    pub(super) fn takes(&self, codec: Codec) -> bool {
        hardware(codec).is_some_and(|codec| self.capabilities.has(codec, Direction::Decode))
    }

    /// Whether `error`, from [`Self::decode`], is that this GPU doesn't
    /// decode this stream's kind of video, so asking again won't help.
    pub(super) fn unsupported(error: &anyhow::Error) -> bool {
        error.downcast_ref::<Unsupported>().is_some()
    }

    pub(super) fn engine(&self) -> &str {
        self.decoder.as_ref().map_or("", |decoder| decoder.engine())
    }

    /// Whether the window has left its pictures untaken for a while.
    pub(super) fn unseen(&mut self) -> bool {
        self.sender.unseen()
    }

    /// Never: a window on Windows says nothing of what it shows but by the
    /// pictures it leaves untaken.
    pub(super) fn hidden(&self) -> bool {
        false
    }

    /// The decoder stays while nothing shows the stream: it decodes nothing
    /// then.
    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the signature is android_gpu_watch.rs's, whose codec is let go of"
    )]
    pub(super) fn rest(&mut self) {}

    /// Decodes `data`, and hands its picture to the window if `show`. The
    /// picture's size, if the frame made one.
    pub(super) fn decode(
        &mut self,
        codec: Codec,
        data: &[u8],
        orientation: Orientation,
        show: bool,
    ) -> Result<Option<(u32, u32)>> {
        let codec = hardware(codec).context("not a GPU codec")?;
        let made = self.decode_and_send(codec, data, orientation, show);
        if made.is_err() {
            // Its state may be broken: the next keyframe starts afresh, on a
            // new device if this one is gone.
            self.decoder = None;
            if self.device.as_ref().is_some_and(Device::lost) {
                tracing::warn!("the graphics driver reset; starting the decoder again");
                self.device = None;
            }
        }
        made
    }

    fn decode_and_send(
        &mut self,
        codec: VideoCodec,
        data: &[u8],
        orientation: Orientation,
        show: bool,
    ) -> Result<Option<(u32, u32)>> {
        let adapter = self
            .sender
            .adapter()
            .context("the window names no adapter")?;
        // The window draws on another adapter now, after a reset or a move.
        if self
            .device
            .as_ref()
            .is_some_and(|device| device.luid() != adapter)
        {
            (self.decoder, self.device) = (None, None);
        }
        let device = match &mut self.device {
            Some(device) => device,
            empty => empty.insert(Device::on(adapter)?),
        };
        let decoder = match &mut self.decoder {
            Some(decoder) if decoder.codec() == codec => decoder,
            other => other.insert(D3d11Decoder::new(device, codec)?),
        };
        let turned = Turned {
            turns: orientation.turns,
            flip: orientation.flip,
        };
        let Some(decoded) = decoder.decode(data, turned)? else {
            return Ok(None);
        };
        let size = (decoded.width, decoded.height);
        if show {
            let GpuFrame::D3d11(frame) = decoded.frame else {
                bail!("Direct3D made a picture that isn't a texture");
            };
            if self.sender.send(device, &frame)? {
                icebreak_model::frames::tell();
            }
        }
        Ok(Some(size))
    }
}

fn hardware(codec: Codec) -> Option<VideoCodec> {
    CODECS
        .iter()
        .find(|&&(rtp, _)| rtp == codec)
        .map(|&(_, codec)| codec)
}
