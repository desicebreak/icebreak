//! A Go Live stream's media connection, to the server Discord assigned the
//! stream: sending this account's stream, or receiving someone else's. It's
//! a voice connection of its own (`voice_connection.rs`), identifying with
//! the stream's RTC server and video. Icebreak sends H264 and receives VP8 or
//! H264.

use std::{
    collections::{HashMap, VecDeque},
    panic::AssertUnwindSafe,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc as channel,
    },
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};

use serde_json::{Value, json};

use tokio::{
    sync::{Notify, mpsc, oneshot},
    time::Instant,
};

use crate::{
    av_timing::StreamClocks,
    call_connection::{RECOVERY_WAIT, RETRIES, STEADY, closed, retryable_open, stops_recovery},
    call_stats::PING_EVERY,
    congestion::{self, Controller},
    rtp::{self, Assembler, Codec, Orientation, Packetizer},
    voice_connection::{Connection, Identity, lock, receive, send_json},
};

use icebreak_discord_proto::stream::{self, StreamServer};

mod bitrate;
mod frames;
mod receive_stream;
mod sent;
mod stream_receiver;
mod streamer;

pub use bitrate::*;
use receive_stream::*;
use sent::*;
pub(crate) use stream_receiver::*;
use streamer::*;

/// How often a stream asks for a keyframe while frames are lost, and how
/// often it makes one when asked: at most one a half second, whichever side
/// of the stream it is.
pub const KEYFRAME_REQUESTS: Duration = Duration::from_millis(500);

/// How often a streamer sends an RTCP sender report.
const SENDER_REPORTS: Duration = Duration::from_secs(1);

/// How often a viewer logs what it received while no picture comes through.
const LOG_EVERY: Duration = Duration::from_secs(5);

/// How long a withdrawn codec can leave the stream waiting for video.
const CODEC_SWITCH_TIMEOUT: Duration = Duration::from_secs(5);

/// The most packets resent for one NACK, which can name hundreds.
const RESENDS: usize = 128;

/// The most video SSRCs a watched stream puts frames together for.
const MAX_SSRCS: usize = 4;

/// Whole frames waiting for the decoder. A missing packet holds the frames
/// after it for up to [`rtp::GIVE_UP`], and once it comes they all go to the
/// decoder at once: 66 at 60 fps, 132 at 120. Only past that many is the
/// decoder behind, and then the frames after wait for a keyframe. They're
/// encoded frames, a few kilobytes each, and wait only while the decoder
/// catches up.
const DECODE_QUEUE: usize = 144;

/// A frame's packets past the first `BURST` go out paced, at
/// [`pacing_rate`]: a 1080p keyframe sent at once can overflow buffers on
/// the way, and fills the uplink's queue.
const BURST: usize = 8;

/// The sender reports the last round trips are measured against, by the
/// time in them a receiver report echoes.
const ECHOED: usize = 4;

/// The fastest a frame is hurried out to fit in two frames' time. A large
/// picture's keyframe at 60 fps would otherwise go out at hundreds of
/// megabits a second, past what buffers on the way hold. Over 2.5 times the
/// highest cap, so it never slows a frame of ordinary size.
const MOST_HURRIED: u64 = 100_000_000;

/// The bit/s to pace a frame of `bytes` at, sending `fps` frames a second
/// at `target` bit/s: `burst` hundredths of the target, which
/// [`Controller::burst`] says, but fast enough to send the frame within two
/// frames' time, up to [`MOST_HURRIED`], so a keyframe doesn't hold the frames
/// after it until the queue before the encoder is full.
fn pacing_rate(target: u64, burst: u64, bytes: usize, fps: u32) -> u64 {
    let within = bytes as u64 * 8 * u64::from(fps.max(1)) / 2;
    (target * burst / 100).max(within.min(MOST_HURRIED)).max(1)
}

/// The most of the target that resends take from the encoder, in hundredths:
/// libwebrtc's `FecControllerDefault` caps its protection overhead at half.
const MOST_RESENT: u64 = 50;

/// The bit/s the encoder gets of `target`: what the resends of the last half
/// second didn't take of what went out, as libwebrtc's FEC controller gives
/// its encoder the estimate less the share NACK resends took. Resends that
/// go out on top of a full encoder fill a path the target was set to fit.
fn encoder_rate(target: u64, resent: u64, sending: Option<u64>) -> u64 {
    let share = sending
        .filter(|&sending| sending > 0)
        .map_or(0, |sending| (resent * 100 / sending).min(MOST_RESENT));
    target * (100 - share) / 100
}

/// When each of a frame's packets is due, from `started`: the first
/// [`BURST`] at once, then the rest at `rate` bit/s.
fn schedule(
    started: Instant,
    packets: Vec<Vec<u8>>,
    rate: u64,
) -> impl Iterator<Item = (Instant, Vec<u8>)> {
    let mut paced = 0u64;
    packets.into_iter().enumerate().map(move |(index, packet)| {
        let due = if index < BURST {
            started
        } else {
            started + Duration::from_micros(paced * 8 * 1_000_000 / rate)
        };
        paced += packet.len() as u64;
        (due, packet)
    })
}

/// Op 5's speaking flags for a stream's sound: shared sound, not a
/// microphone, as Discord's client marks it.
const SOUNDSHARE: u8 = 2;

/// The codec every Icebreak sender can stream in, as every other Go Live
/// sender known to work does. A GPU that encodes AV1 or H265 offers those
/// first.
pub const SEND_CODEC: Codec = Codec::H264;

/// One encoded frame to send, in `codec`, with its time in the 90 kHz clock.
/// Its bytes are its own until it's dropped, and go back to the encoder's
/// [`Pool`](crate::pool::Pool) then, so nothing copies them between the
/// encoder and the packetizer.
pub struct Frame {
    pub data: crate::pool::Encoded,
    pub codec: Codec,
    pub timestamp: u32,
    pub keyframe: bool,
}

/// One Opus frame of the stream's sound: 20 ms of stereo at 48 kHz, with
/// `timestamp` in samples.
pub struct Sound {
    pub opus: Vec<u8>,
    pub timestamp: u32,
}

/// One Opus frame of a watched stream's sound as it came: its payload, its
/// place in the sender's numbering, and when it reached Icebreak.
#[derive(Debug)]
pub struct ReceivedSound {
    pub opus: Vec<u8>,
    pub sequence: u16,
    pub timestamp: u32,
    pub ssrc: u32,
    /// When it arrived, on the monotonic clock that runs across threads in
    /// this process, which is what the player compares against.
    pub arrived: std::time::Instant,
}

/// Queues the stream's sound, from a thread of the sender's own.
#[derive(Clone)]
pub struct SoundSender(mpsc::Sender<Sound>);

impl SoundSender {
    /// Queues a frame of sound, dropping it if the network can't keep up;
    /// whether it was queued.
    pub fn send(&self, sound: Sound) -> bool {
        self.0.try_send(sound).is_ok()
    }
}

/// One whole frame received, decrypted and ready to decode.
pub struct ReceivedFrame {
    pub codec: Codec,
    pub data: Vec<u8>,
    pub keyframe: bool,
    /// Its time on the sender's 90 kHz clock, and the SSRC that clock is,
    /// which [`StreamReceiver::clocks`] places against the sound.
    pub timestamp: u32,
    pub ssrc: u32,
    /// How to turn the decoded picture upright, as the sender last said.
    pub orientation: Orientation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Connecting,
    Connected,
    Ended(String),
}

struct Shared {
    link: Mutex<Link>,
    /// Sending: the next frame should be a keyframe. Receiving: ask the
    /// streamer for one.
    keyframe: AtomicBool,
    size: Mutex<(u32, u32)>,
    /// Sending: the bits a pixel a frame the share may take, which its cap
    /// follows as the size and rate change; see [`max_bitrate`].
    bits_per_pixel: f64,
    /// Sending: the bit/s to encode at, as [`Controller`] decides.
    target: AtomicU64,
    /// Sending: the codecs offered, most wanted first, and whether that
    /// changed since Discord was told. Receiving: the codecs decoded.
    offers: Mutex<Vec<Codec>>,
    offers_changed: Notify,
    /// Sending: the codec Discord chose, in op 4 and then op 14, once it
    /// said.
    chosen: Mutex<Option<Codec>>,
    /// Sending: the video's bytes sent so far, resent ones too, as UDP
    /// payloads; the keyframes viewers asked for; and the packets resent.
    video_bytes: AtomicU64,
    keyframe_requests: AtomicU64,
    resent: AtomicU64,
    /// Sending: the video's packets sent so far, not counting resends.
    video_packets: AtomicU64,
    /// Receiving: what came in so far, as of the last second.
    received: Mutex<ReceivedSoFar>,
    /// Receiving: the sender reports, and the sound that's audible.
    clocks: Arc<StreamClocks>,
    /// Receiving, in tests: no transport-wide feedback, as before it was sent.
    #[cfg(test)]
    no_feedback: AtomicBool,
    /// Sending, in tests: the bit/s the stream starts at, past the usual
    /// start, so a test needn't wait for the ramp. 0 for the usual.
    #[cfg(test)]
    start_at: AtomicU64,
}

impl Shared {
    fn new(size: (u32, u32), bits_per_pixel: f64) -> Arc<Self> {
        Arc::new(Self {
            link: Mutex::new(Link::Connecting),
            keyframe: AtomicBool::new(true),
            size: Mutex::new(size),
            bits_per_pixel,
            target: AtomicU64::new(congestion::start(MOST_BITRATE.into())),
            offers: Mutex::new(vec![SEND_CODEC]),
            offers_changed: Notify::new(),
            chosen: Mutex::new(None),
            video_bytes: AtomicU64::new(0),
            keyframe_requests: AtomicU64::new(0),
            resent: AtomicU64::new(0),
            video_packets: AtomicU64::new(0),
            received: Mutex::default(),
            clocks: Arc::default(),
            #[cfg(test)]
            no_feedback: AtomicBool::new(false),
            #[cfg(test)]
            start_at: AtomicU64::new(0),
        })
    }
}

/// Runs a connection on a thread of its own until it ends, recording why.
fn spawn(
    name: &str,
    shared: Arc<Shared>,
    run: impl FnOnce(Arc<Shared>) -> std::pin::Pin<Box<dyn Future<Output = Result<()>>>>
    + Send
    + 'static,
) -> Result<()> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            // A panic ends the connection, as an error does: a worker on a
            // thread of the app must hear of it.
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(anyhow::Error::from)
                    .and_then(|runtime| runtime.block_on(run(shared.clone())))
            }))
            .unwrap_or_else(|_| Err(anyhow!("the stream connection stopped unexpectedly")));
            let reason = match result {
                Ok(()) => "stopped".to_owned(),
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), "the stream connection ended");
                    format!("{error:#}")
                }
            };
            *lock(&shared.link) = Link::Ended(reason);
        })
        .context("could not start the stream connection")?;
    Ok(())
}

/// The user and channel ids a stream key names, as numbers.
fn ids(server: &StreamServer) -> Result<(u64, u64, u64)> {
    let (_, channel, streamer) = stream::parse(&server.stream_key).context("not a stream key")?;
    Ok((
        server.user_id.parse().context("not a user id")?,
        channel.parse().context("not a channel id")?,
        streamer.parse().context("not a user id")?,
    ))
}

/// Sends frames on a thread of its own; dropping it ends the connection.
pub struct StreamSender {
    frames: mpsc::Sender<(Frame, (u32, u32), u32)>,
    initial: ((u32, u32), u32),
    sounds: mpsc::Sender<Sound>,
    shared: Arc<Shared>,
}

impl StreamSender {
    /// Connects to `server` and announces `width` by `height` video,
    /// offering to send in `offers`, most wanted first, and to take at most
    /// [`max_bitrate`] of `bits_per_pixel`. Discord picks the first codec
    /// every viewer can decode; see [`Self::codec`].
    pub fn start(
        server: StreamServer,
        width: u32,
        height: u32,
        fps: u32,
        offers: Vec<Codec>,
        bits_per_pixel: f64,
    ) -> Result<Self> {
        let shared = Shared::new((width, height), bits_per_pixel);
        let cap = max_bitrate(width, height, fps, bits_per_pixel);
        shared
            .target
            .store(congestion::start(cap.into()), Ordering::Relaxed);
        *lock(&shared.offers) = offers;
        Self::connect(server, (width, height), fps, shared)
    }

    fn connect(
        server: StreamServer,
        (width, height): (u32, u32),
        fps: u32,
        shared: Arc<Shared>,
    ) -> Result<Self> {
        let (user, channel, _) = ids(&server)?;
        // A few frames of slack; beyond that the network can't keep up.
        let (frames, receiver) = mpsc::channel(4);
        // 160 ms of sound.
        let (sounds, heard) = mpsc::channel(8);
        spawn("icebreak-stream-send", shared.clone(), move |shared| {
            Box::pin(
                async move { send(&server, user, channel, fps, &shared, receiver, heard).await },
            )
        })?;
        Ok(Self {
            frames,
            initial: ((width, height), fps),
            sounds,
            shared,
        })
    }

    /// Where the stream's sound goes.
    pub fn sound(&self) -> SoundSender {
        SoundSender(self.sounds.clone())
    }

    /// Whether a frame queued now would be dropped: the queue is full while
    /// frames are made faster than they go out. An encoder asks before it
    /// encodes and skips the picture, so what a viewer gets has nothing
    /// missing from it and needs no keyframe.
    pub fn backed_up(&self) -> bool {
        self.frames.capacity() == 0
    }

    /// Queues a frame. A full queue drops it, which leaves the frames after
    /// it referring to one nobody got, so it asks for a keyframe: ask
    /// [`Self::backed_up`] before encoding rather than come to that.
    pub fn send(&self, frame: Frame) {
        let ((width, height), fps) = self.initial;
        self.send_at(frame, width, height, fps);
    }

    /// Queues the frame with its format so older queued frames keep theirs.
    pub fn send_at(&self, frame: Frame, width: u32, height: u32, fps: u32) {
        if self.frames.try_send((frame, (width, height), fps)).is_err() {
            self.shared.keyframe.store(true, Ordering::Relaxed);
        }
    }

    /// Whether the next frame should be a keyframe: at the start, after
    /// dropped frames, or when a viewer asked for one.
    pub fn take_keyframe_request(&self) -> bool {
        self.shared.keyframe.swap(false, Ordering::Relaxed)
    }

    /// The bit/s to encode at: what keeps the uplink's queue short, within
    /// Discord's cap and its server's estimate. See [`congestion`].
    pub fn target(&self) -> u64 {
        self.shared.target.load(Ordering::Relaxed)
    }

    pub fn link(&self) -> Link {
        lock(&self.shared.link).clone()
    }

    /// Discord's choice while it is still offered. After a withdrawal,
    /// wait for the new choice before producing frames again.
    pub fn codec(&self) -> Option<Codec> {
        let chosen = (*lock(&self.shared.chosen))?;
        lock(&self.shared.offers)
            .contains(&chosen)
            .then_some(chosen)
    }

    /// What the stream sent so far, and what viewers asked of it.
    pub fn sent(&self) -> SentSoFar {
        let load = |count: &AtomicU64| count.load(Ordering::Relaxed);
        SentSoFar {
            video_bytes: load(&self.shared.video_bytes),
            video_packets: load(&self.shared.video_packets),
            keyframe_requests: load(&self.shared.keyframe_requests),
            resent: load(&self.shared.resent),
        }
    }

    /// Falls back past a failed GPU codec for the rest of this stream.
    /// Offers are in preference order, with H264 last.
    pub fn withdraw(&self, codec: Codec) {
        let mut offers = lock(&self.shared.offers);
        if let Some(index) = offers.iter().position(|&offered| offered == codec)
            && index + 1 < offers.len()
        {
            offers.drain(..=index);
            self.shared.offers_changed.notify_one();
        }
    }
}

/// A stream's video sent since it started, as [`StreamSender::sent`] says:
/// bytes as UDP payloads, resent ones too; keyframes viewers asked for; and
/// packets resent when a viewer reported them lost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SentSoFar {
    pub video_bytes: u64,
    /// The video's packets, sent once each: resends are in `resent`.
    pub video_packets: u64,
    pub keyframe_requests: u64,
    pub resent: u64,
}

/// What a watched stream's connection received since it started, as of the
/// last second, as [`StreamReceiver::received`] says: the picture's packets
/// and their bytes as RTP payloads, resends included; the packets never seen
/// even after asking again; those a resend brought back; the keyframes asked
/// for; frames that wouldn't decrypt; and frames dropped because the decoder
/// was behind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReceivedSoFar {
    pub video_packets: u64,
    pub video_bytes: u64,
    pub lost: u64,
    pub repaired: u64,
    pub keyframe_requests: u64,
    pub unreadable: u64,
    pub behind: u64,
}

/// Receives someone's stream on a thread of its own; dropping it ends the
/// connection.
pub struct StreamReceiver {
    frames: frames::Frames<ReceivedFrame>,
    sounds: Option<channel::Receiver<ReceivedSound>>,
    shared: Arc<Shared>,
    _stop: oneshot::Sender<()>,
}

#[cfg(test)]
mod loss_tests;

#[cfg(test)]
mod tests;
