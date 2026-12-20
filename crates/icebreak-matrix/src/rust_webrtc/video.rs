//! What Matrix video needs from the hardware video layer (`icebreak-media`).
//!
//! The pure-Rust transport never touches pixels: a publication takes encoded
//! frames from a hardware encoder and str0m packetizes them; a subscription
//! hands depacketized, decrypted frames to a hardware decoder. These traits
//! are that boundary. The program's camera is an [`EncodedVideoSource`],
//! which it puts in [`VideoSources`] for the transport to publish; the
//! decoder's side isn't used: received video goes through
//! `icebreak-livekit`'s `RemoteVideoTrack` instead.
//!
//! Simulcast is several encodes of one capture, at 1/1, 1/2 and 1/4 of its
//! size, one per layer, each with its own bitrate; LiveKit's dynacast pauses
//! the layers no one watches. Frame encryption happens between the encoder
//! and the packetizer, on the bytes these frames carry.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use matrix_rtc_media::MediaStreamKind;
use tokio::sync::mpsc;

/// The codecs a hardware-only client may offer. H264 is the one every
/// LiveKit client decodes; VP8 is never offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoCodec {
    H264,
    H265,
    Av1,
    Vp9,
}

/// One simulcast layer of a publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoLayer {
    pub width: u32,
    pub height: u32,
    /// The ceiling the transport may set the layer's bitrate to.
    pub max_bitrate: u32,
}

/// One encoded picture of one layer.
#[derive(Clone, Debug)]
pub struct EncodedFrame {
    pub codec: VideoCodec,
    /// Annex B with start codes for H264 and H265, low-overhead OBUs for AV1,
    /// a VP9 frame for VP9. Shared: the transport keeps it for retransmits
    /// without copying.
    pub data: Arc<[u8]>,
    /// An IDR (or AV1/VP9 key frame) a receiver can start from.
    pub keyframe: bool,
    /// Index into [`EncodedVideoSource::layers`]; 0 is the largest.
    pub layer: u8,
    /// When the picture was captured, on a clock shared by every layer of
    /// the publication, for RTP timestamps and A/V sync.
    pub capture_time: Duration,
}

/// A published video track's frames: capture and a hardware encoder, one
/// encode per layer.
pub trait EncodedVideoSource: Send + Sync {
    fn codec(&self) -> VideoCodec;

    /// The layers produced, largest first; one without simulcast.
    fn layers(&self) -> Vec<VideoLayer>;

    /// Starts sending encoded frames of every running layer to `frames`.
    /// Frames are dropped, not queued, while the channel is full: a late
    /// picture is worth less than the next.
    fn start(&self, frames: mpsc::Sender<EncodedFrame>);

    /// A receiver lost the picture (PLI/FIR, or a new subscriber): the
    /// layer's next frame must be a key frame.
    fn request_keyframe(&self, layer: u8);

    /// The bitrate a layer may use, from bandwidth estimation (TWCC) and
    /// LiveKit's `SubscribedQualityUpdate`. `None` pauses the layer.
    fn set_layer_bitrate(&self, layer: u8, bits_per_second: Option<u32>);

    /// Stops capture and every encoder.
    fn stop(&self);
}

/// The program's video sources, by the kind each publishes as: publishing
/// a camera or a screen share takes the source put here for it. Clones
/// share the sources.
#[derive(Clone, Default)]
pub struct VideoSources(Arc<Mutex<HashMap<MediaStreamKind, Arc<dyn EncodedVideoSource>>>>);

impl VideoSources {
    /// What publishing `kind` sends from now on.
    pub fn set(&self, kind: MediaStreamKind, source: Arc<dyn EncodedVideoSource>) {
        self.sources().insert(kind, source);
    }

    pub fn remove(&self, kind: MediaStreamKind) {
        self.sources().remove(&kind);
    }

    pub(super) fn get(&self, kind: MediaStreamKind) -> Option<Arc<dyn EncodedVideoSource>> {
        self.sources().get(&kind).cloned()
    }

    fn sources(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<MediaStreamKind, Arc<dyn EncodedVideoSource>>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A decoder could not use a frame.
#[derive(Debug)]
pub enum DecodeError {
    /// The decoder lost its reference: the transport asks the sender for a
    /// key frame (PLI) and drops frames until one comes.
    NeedKeyframe,
    Failed(String),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NeedKeyframe => f.write_str("the decoder needs a key frame"),
            Self::Failed(message) => write!(f, "hardware decoder: {message}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// A subscribed video track's decoder. What it decodes to (a GPU frame for
/// the window) is the media layer's business.
pub trait EncodedVideoSink: Send {
    /// Takes one complete, decrypted frame in decode order.
    fn decode(&mut self, frame: EncodedFrame) -> Result<(), DecodeError>;
}

/// Which codecs this machine decodes in hardware, and decoders for them.
/// The subscriber's SDP offers only [`VideoDecoders::decodable`].
pub trait VideoDecoders: Send + Sync {
    fn decodable(&self) -> Vec<VideoCodec>;
    fn decoder(&self, codec: VideoCodec) -> Result<Box<dyn EncodedVideoSink>, DecodeError>;
}
