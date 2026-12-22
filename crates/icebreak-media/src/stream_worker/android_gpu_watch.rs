//! A watched stream decoded by the phone's hardware, each picture left for
//! the window as an AHardwareBuffer in the mailbox its frames keep. See
//! docs/client/video.md.

use super::types::GpuTarget;

use icebreak_media_hw::{
    Capabilities, Direction, GpuFrame, HwDecoder,
    android::{self, Choice, FrameSender, VideoDecoder, VideoSetup},
    frame::Orientation as Turned,
};

use super::*;
use crate::decode::DECODES;
use icebreak_discord_voice_net::rtp::Orientation;

pub(super) struct GpuWatch {
    choice: Choice,
    capabilities: Capabilities,
    sender: FrameSender,
    decoder: Option<VideoDecoder>,
}

impl GpuWatch {
    /// Decodes with the phone's hardware, where the window draws on the GPU
    /// and the phone has a hardware decoder for some codec.
    pub(super) fn open(_target: Option<&GpuTarget>, writer: &mut Writer) -> Option<Self> {
        icebreak_media_hw::display::get().filter(|display| display.gpu)?;
        let choice = Choice::from_env();
        let capabilities = android::capabilities(choice);
        let decodes = capabilities.codecs(Direction::Decode);
        tracing::info!(?decodes, "the phone's video decoders");
        if decodes.is_empty() {
            return None;
        }
        Some(Self {
            choice,
            capabilities,
            sender: writer.take_gpu()?,
            decoder: None,
        })
    }

    /// What this viewer decodes: the phone's codecs, most wanted first, then
    /// what the CPU decodes where the phone has no hardware for it.
    pub(super) fn decodes(&self) -> Vec<Codec> {
        let hardware = CODECS
            .iter()
            .filter(|&&(_, codec)| self.capabilities.has(codec, Direction::Decode))
            .map(|&(codec, _)| codec);
        let cpu = DECODES.iter().copied().filter(|&codec| !self.takes(codec));
        hardware.chain(cpu).collect()
    }

    pub(super) fn takes(&self, codec: Codec) -> bool {
        hardware(codec).is_some_and(|codec| self.capabilities.has(codec, Direction::Decode))
    }

    /// A phone's codecs are all it decodes, and it was asked for no other.
    pub(super) fn unsupported(_error: &anyhow::Error) -> bool {
        false
    }

    pub(super) fn engine(&self) -> &str {
        self.decoder.as_ref().map_or("", |decoder| decoder.engine())
    }

    /// Whether nothing shows the pictures.
    pub(super) fn unseen(&mut self) -> bool {
        self.sender.unseen()
    }

    /// Whether the window says nothing shows them: the decoder needn't wait
    /// to see that none are taken.
    pub(super) fn hidden(&self) -> bool {
        self.sender.hidden()
    }

    /// Lets the codec go, until there's something to decode for.
    pub(super) fn rest(&mut self) {
        self.decoder = None;
    }

    /// Decodes `data`, and leaves its picture for the window if `show`. The
    /// picture's size, if the frame made one.
    pub(super) fn decode(
        &mut self,
        codec: Codec,
        data: &[u8],
        orientation: Orientation,
        show: bool,
    ) -> Result<Option<(u32, u32)>> {
        let hardware = hardware(codec).context("not a phone's codec")?;
        if self
            .decoder
            .as_ref()
            .is_none_or(|decoder| decoder.codec() != hardware)
        {
            // The old one goes first: a phone has few codecs at a time.
            self.decoder = None;
            self.decoder = Some(VideoDecoder::new(&VideoSetup {
                codec: hardware,
                // A guess: the decoder takes the stream's own size.
                width: 1280,
                height: 720,
                config: vec![],
                largest: None,
                color: Default::default(),
                live: true,
                choice: self.choice,
            })?);
        }
        let Some(decoder) = self.decoder.as_mut() else {
            return Ok(None);
        };
        let turned = Turned {
            turns: orientation.turns,
            flip: orientation.flip,
        };
        let decoded = decoder.decode(data, turned).inspect_err(|_| {
            // Its state may be broken; the next keyframe starts afresh.
            self.decoder = None;
        })?;
        let Some(decoded) = decoded else {
            return Ok(None);
        };
        let size = (decoded.width, decoded.height);
        if show {
            let GpuFrame::HardwareBuffer(picture) = decoded.frame else {
                bail!("MediaCodec made a picture that isn't an AHardwareBuffer");
            };
            self.sender.send(picture);
        }
        Ok(Some(size))
    }
}

#[cfg(test)]
mod tests {
    use icebreak_media_hw::{
        VideoCodec,
        android::SOFTWARE,
        color::Color,
        display::{self, Display},
        fixtures::units,
    };
    use icebreak_model::frames::Frames;

    use super::*;

    /// A watched H264 recording through the phone's decoder to the window's
    /// end. An emulator has software decoders alone, allowed here.
    #[test]
    fn watched_frames_reach_the_window_as_hardware_buffers() {
        // SAFETY: the device tests run on one thread.
        unsafe { std::env::set_var(SOFTWARE, "1") };
        display::set(Display {
            gpu: true,
            ..Display::default()
        });
        let (frames, mut writer) = Frames::shared(1280, 720, None).unwrap();
        let mut watch = GpuWatch::open(None, &mut writer).expect("a decoder");
        assert!(watch.takes(Codec::H264));
        assert_eq!(watch.decodes().last(), Some(&Codec::Vp8));
        let recording = include_bytes!("../../../../testing/fixtures/stream-h264-greys.h264");
        let mut pictures = 0;
        // Over again, for a decoder that holds some pictures back.
        for unit in units(VideoCodec::H264, recording)
            .into_iter()
            .cycle()
            .take(60)
        {
            watch
                .decode(Codec::H264, unit, Orientation::default(), true)
                .unwrap();
            if let Some(picture) = frames.take_gpu() {
                // 8-bit SDR, whatever the stream says.
                assert_eq!(picture.color, Color::BT601);
                pictures += 1;
            }
        }
        assert!(pictures > 0, "no picture reached the window");
        frames.set_hidden(true);
        assert!(watch.hidden() && watch.unseen());
        watch.rest();
        assert_eq!(watch.engine(), "");
    }
}
