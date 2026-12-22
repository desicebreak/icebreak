//! How a call's connection, and the streams it sends and watches, are doing.

use std::sync::Arc;

/// How the call's connection is doing, as Discord's client shows it: the
/// pings over the last few minutes, oldest first, in milliseconds; the
/// percentage of this account's packets lost on the way; and the voice
/// privacy code, 30 digits, while the call is end-to-end encrypted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkStats {
    pub pings: Vec<u16>,
    pub loss: Option<f32>,
    pub privacy_code: Option<String>,
    /// The screen this account shares, while it's live.
    pub stream: Option<StreamStats>,
    /// The stream this account watches, while it shows.
    pub watching: Option<WatchStats>,
}

/// How this account's shared screen goes out, as its stream worker reports
/// it each second: the encoder ("h264_nvenc", "x264"), the codec Discord
/// chose ("H264"), the size and frame rate sent, the kbit/s aimed for and
/// sent in the last second, and the keyframes viewers asked for and the
/// packets resent to them since the stream started.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct StreamStats {
    pub engine: String,
    /// Whether that encoder is the GPU's.
    pub hardware: bool,
    pub codec: String,
    /// What's shared and its size before it's scaled to fit the stream:
    /// "2560×1440 screen".
    pub captured: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub target_kbps: u32,
    pub sent_kbps: u32,
    pub keyframe_requests: u64,
    /// The picture's packets sent since the stream started, not counting
    /// those sent again: what `resent` is a share of.
    pub packets: u64,
    pub resent: u64,
    /// The pictures not encoded since the stream started, the queue of
    /// those waiting to go out being full.
    #[serde(default)]
    pub skipped: u64,
}

/// How a stream this account watches comes in and shows, as its worker
/// reports it each second: the decoder ("FFmpeg's H264 decoder"), the codec,
/// the size and the pictures shown in the last second, the kbit/s received
/// in it, and since watching began, the picture's packets received, those
/// never seen even after asking again, those a resend brought back, the
/// keyframes asked for, and the frames dropped because they wouldn't decrypt
/// or decode or the decoder was behind.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct WatchStats {
    pub decoder: String,
    /// Whether that decoder is the GPU's.
    pub hardware: bool,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub received_kbps: u32,
    pub packets: u64,
    pub lost: u64,
    pub repaired: u64,
    pub keyframe_requests: u64,
    pub dropped: u64,
}

/// Reads the call's [`LinkStats`], which the call measures all along and
/// the UI copies out only while it shows them.
#[derive(Clone)]
pub struct Link(Arc<dyn Fn() -> LinkStats + Send + Sync>);

impl Link {
    pub fn new(read: impl Fn() -> LinkStats + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }

    pub fn read(&self) -> LinkStats {
        (self.0)()
    }
}

impl std::fmt::Debug for Link {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Link")
    }
}

/// How good the call's connection is, as Discord's client grades it for its
/// signal icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    #[default]
    Unknown,
    Fine,
    Average,
    Bad,
}

impl Quality {
    /// Bad past 500 ms or 10% of packets lost, average past 250 ms or 5%.
    pub fn of(ping: Option<u16>, loss: Option<f32>) -> Self {
        let loss = loss.unwrap_or(0.0);
        match ping {
            None => Self::Unknown,
            Some(ping) if ping > 500 || loss > 10.0 => Self::Bad,
            Some(ping) if ping > 250 || loss > 5.0 => Self::Average,
            Some(_) => Self::Fine,
        }
    }
}
