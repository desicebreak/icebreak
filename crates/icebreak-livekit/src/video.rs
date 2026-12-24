//! Subscribed video: whole encoded frames, decrypted, for the program's own
//! decoder. str0m depacketizes H264, H265, AV1 and VP8; VP9 isn't offered,
//! so a publisher sending only that isn't received. A gap in the
//! stream drops frames until the next keyframe and asks the sender for one.
//! Until someone listens, the latest keyframe and up to a second of frames
//! after it wait for them: the server sends its first keyframe as soon as
//! it subscribes the track, and then asks the sender for the next only a
//! second later.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use livekit_api::signal_client::SignalClient;
use livekit_protocol as proto;
use str0m::media::Mid;
use tokio::sync::{broadcast, mpsc};
use tracing::debug;

use crate::e2ee::{KeyRing, Verdict, decrypt_video_into};
use crate::peer::Command;
use crate::room::lock;
use crate::track::TrackSource;

/// The codecs a remote video track arrives in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoCodec {
    H264,
    H265,
    Av1,
    /// Received only: Element Call and LiveKit's SDKs publish cameras in it
    /// unless told otherwise, and nothing here encodes it.
    Vp8,
}

impl VideoCodec {
    pub(crate) fn from_str0m(codec: str0m::format::Codec) -> Option<Self> {
        match codec {
            str0m::format::Codec::H264 => Some(Self::H264),
            str0m::format::Codec::H265 => Some(Self::H265),
            str0m::format::Codec::Av1 => Some(Self::Av1),
            str0m::format::Codec::Vp8 => Some(Self::Vp8),
            _ => None,
        }
    }
}

/// One whole encoded frame, as its publisher's encoder made it: Annex B for
/// H264 and H265, OBUs for AV1, a VP8 frame for VP8. Shared by every listener of the track.
#[derive(Clone, Debug)]
pub struct EncodedFrame {
    pub codec: VideoCodec,
    pub keyframe: bool,
    /// RTP time, 90 kHz.
    pub timestamp: u32,
    pub data: Arc<[u8]>,
}

/// A frame as the subscriber's peer hands it over.
pub(crate) struct Incoming {
    pub(crate) codec: VideoCodec,
    pub(crate) keyframe: bool,
    /// False after packets went missing: what follows needs a keyframe.
    pub(crate) contiguous: bool,
    pub(crate) timestamp: u32,
    pub(crate) data: Arc<[u8]>,
}

/// Where the room sends a remote video track's frames.
pub(crate) type Frames = mpsc::Sender<Incoming>;

/// About a second of frames per listener; one that falls further behind
/// skips ahead, and needs a keyframe.
const FRAME_BACKLOG: usize = 30;
/// Frames waiting for the track's task.
const INCOMING: usize = 64;
/// The most often a track asks its sender for a keyframe.
const KEYFRAME_EVERY: Duration = Duration::from_millis(500);

/// A remote camera or screen share being received. Cheap to clone.
#[derive(Clone)]
pub struct RemoteVideoTrack {
    inner: Arc<Inner>,
}

struct Inner {
    sid: String,
    participant: String,
    source: TrackSource,
    /// The keys frames are decrypted with, on an encrypted track, and how
    /// they fare.
    keys: Option<(Arc<KeyRing>, Verdict)>,
    /// Gone once the track is unsubscribed, which ends every listener's
    /// frames.
    frames: std::sync::Mutex<Option<Feed>>,
    received: AtomicU64,
    /// The subscriber's peer and the m-line the track arrives on, for
    /// keyframe requests.
    peer: mpsc::Sender<Command>,
    mid: Mid,
    signal: Arc<SignalClient>,
    asked: std::sync::Mutex<Option<Instant>>,
}

struct Feed {
    sender: broadcast::Sender<EncodedFrame>,
    /// While nobody listens: the latest keyframe and the frames after it,
    /// at most [`FRAME_BACKLOG`], for the next listener.
    held: Vec<EncodedFrame>,
}

impl std::fmt::Debug for RemoteVideoTrack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteVideoTrack")
            .field("sid", &self.inner.sid)
            .field("participant", &self.inner.participant)
            .field("source", &self.inner.source)
            .finish()
    }
}

impl RemoteVideoTrack {
    /// Starts the track's task; the room feeds it with the returned sender.
    pub(crate) fn start(
        (sid, participant, source): (String, String, TrackSource),
        keys: Option<(Arc<KeyRing>, Verdict)>,
        (peer, mid): (mpsc::Sender<Command>, Mid),
        signal: Arc<SignalClient>,
    ) -> (Self, Frames) {
        let (frames, _) = broadcast::channel(FRAME_BACKLOG);
        let track = Self {
            inner: Arc::new(Inner {
                sid,
                participant,
                source,
                keys,
                frames: std::sync::Mutex::new(Some(Feed {
                    sender: frames,
                    held: Vec::new(),
                })),
                received: AtomicU64::new(0),
                peer,
                mid,
                signal,
                asked: std::sync::Mutex::new(None),
            }),
        };
        let (sender, receiver) = mpsc::channel(INCOMING);
        tokio::spawn(receive(Arc::clone(&track.inner), receiver));
        (track, sender)
    }

    pub fn sid(&self) -> &str {
        &self.inner.sid
    }

    /// What the publisher says the track carries.
    pub fn source(&self) -> TrackSource {
        self.inner.source
    }

    /// The publishing participant's identity.
    pub fn participant(&self) -> &str {
        &self.inner.participant
    }

    /// Frames from a keyframe on until the track is unsubscribed: the
    /// latest, if it came while nobody listened and less than a second ago,
    /// or else the next, which this asks the sender for. A listener that
    /// lags skips what it missed and should ask again.
    pub fn frames(&self) -> broadcast::Receiver<EncodedFrame> {
        let frames = {
            let mut feed = lock(&self.inner.frames);
            let Some(feed) = feed.as_mut() else {
                return broadcast::channel(1).1;
            };
            let frames = feed.sender.subscribe();
            if !feed.held.is_empty() {
                for frame in std::mem::take(&mut feed.held) {
                    let _ = feed.sender.send(frame);
                }
                return frames;
            }
            frames
        };
        self.request_keyframe();
        frames
    }

    /// Asks the sender for a keyframe (PLI, or FIR if the server takes only
    /// that), at most twice a second.
    pub fn request_keyframe(&self) {
        request_keyframe(&self.inner);
    }

    /// Frames received so far, listened to or not.
    pub fn frames_received(&self) -> u64 {
        self.inner.received.load(Ordering::Relaxed)
    }

    /// Asks the server for the track at `size` pixels, which picks the
    /// simulcast layer nearest it, the best it has at `(0, 0)`, or, with
    /// `None`, to stop sending it.
    pub async fn set_view(&self, size: Option<(u32, u32)>) {
        let (width, height) = size.unwrap_or_default();
        self.inner
            .signal
            .send(proto::signal_request::Message::TrackSetting(
                proto::UpdateTrackSettings {
                    track_sids: vec![self.inner.sid.clone()],
                    disabled: size.is_none(),
                    width,
                    height,
                    // Without a size the server goes by quality, low by
                    // default, which a one-layer track like a screen
                    // share doesn't have: it would send nothing.
                    quality: if (width, height) == (0, 0) {
                        proto::VideoQuality::High as i32
                    } else {
                        proto::VideoQuality::Low as i32
                    },
                    ..Default::default()
                },
            ))
            .await;
        if size.is_some() {
            self.request_keyframe();
        }
    }
}

fn request_keyframe(inner: &Inner) {
    let now = Instant::now();
    {
        let mut asked = lock(&inner.asked);
        if asked.is_some_and(|asked| now.duration_since(asked) < KEYFRAME_EVERY) {
            return;
        }
        *asked = Some(now);
    }
    let _ = inner
        .peer
        .try_send(Command::RequestKeyframe { mid: inner.mid });
}

/// Whether anyone listens to the track's frames.
fn listened(inner: &Inner) -> bool {
    lock(&inner.frames)
        .as_ref()
        .is_some_and(|feed| feed.sender.receiver_count() > 0)
}

/// Passes a frame to the listeners or, with none, holds it for the next.
/// False when the held frames are full, which drops them: the next
/// listener waits for a keyframe.
fn deliver(inner: &Inner, frame: EncodedFrame) -> bool {
    let mut feed = lock(&inner.frames);
    let Some(feed) = feed.as_mut() else {
        return true;
    };
    if feed.sender.receiver_count() > 0 {
        let _ = feed.sender.send(frame);
        return true;
    }
    if frame.keyframe {
        feed.held.clear();
    }
    if feed.held.len() == FRAME_BACKLOG {
        feed.held = Vec::new();
        return false;
    }
    feed.held.push(frame);
    true
}

/// Decrypts and passes on each frame. After a gap, or a frame that doesn't
/// decrypt, frames wait for the next keyframe, which it asks for while
/// someone listens.
async fn receive(inner: Arc<Inner>, mut incoming: mpsc::Receiver<Incoming>) {
    let mut broken = true;
    let mut decrypted = Vec::new();
    while let Some(frame) = incoming.recv().await {
        inner.received.fetch_add(1, Ordering::Relaxed);
        broken |= !frame.contiguous;
        if broken && !frame.keyframe {
            if listened(&inner) {
                request_keyframe(&inner);
            }
            continue;
        }
        let data = match &inner.keys {
            None => frame.data,
            Some((keys, verdict)) => {
                let opened = decrypt_video_into(
                    keys,
                    &inner.participant,
                    frame.codec,
                    frame.keyframe,
                    &frame.data,
                    &mut decrypted,
                );
                verdict.report(&opened);
                match opened {
                    Ok(()) => Arc::<[u8]>::from(decrypted.as_slice()),
                    Err(state) => {
                        debug!(sid = inner.sid, ?state, "undecryptable video frame");
                        broken = true;
                        if listened(&inner) {
                            request_keyframe(&inner);
                        }
                        continue;
                    }
                }
            }
        };
        broken = !deliver(
            &inner,
            EncodedFrame {
                codec: frame.codec,
                keyframe: frame.keyframe,
                timestamp: frame.timestamp,
                data,
            },
        );
    }
    lock(&inner.frames).take();
}
