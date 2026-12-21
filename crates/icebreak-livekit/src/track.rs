//! Published and subscribed audio tracks.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use str0m::media::Mid;
use tokio::sync::{Mutex, broadcast, mpsc};
use tracing::debug;

use crate::Error;
use icebreak_opus::Playout;

use crate::audio::{AudioCodecs, AudioEncoder, FRAME_MS, OPUS_CLOCK_HZ, audio_level};
use crate::e2ee::{FrameEncryptor, KeyRing, Verdict, decrypt_audio};
use crate::peer::Command;
use crate::room::{ConnectOptions, Shared, lock};
use crate::session::{Current, Republish, Republishing};

/// What a track carries, as LiveKit names it to other participants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackSource {
    Microphone,
    Camera,
    ScreenShare,
    ScreenShareAudio,
    /// A source this client doesn't know, or none.
    Unknown,
}

impl TrackSource {
    pub(crate) fn to_proto(self) -> livekit_protocol::TrackSource {
        match self {
            Self::Microphone => livekit_protocol::TrackSource::Microphone,
            Self::Camera => livekit_protocol::TrackSource::Camera,
            Self::ScreenShare => livekit_protocol::TrackSource::ScreenShare,
            Self::ScreenShareAudio => livekit_protocol::TrackSource::ScreenShareAudio,
            Self::Unknown => livekit_protocol::TrackSource::Unknown,
        }
    }

    pub(crate) fn from_proto(source: livekit_protocol::TrackSource) -> Self {
        match source {
            livekit_protocol::TrackSource::Microphone => Self::Microphone,
            livekit_protocol::TrackSource::Camera => Self::Camera,
            livekit_protocol::TrackSource::ScreenShare => Self::ScreenShare,
            livekit_protocol::TrackSource::ScreenShareAudio => Self::ScreenShareAudio,
            _ => Self::Unknown,
        }
    }
}

/// Decoded audio from a remote track: interleaved 16-bit PCM, shared by
/// every listener of the track.
#[derive(Clone, Debug)]
pub struct PcmFrame {
    pub samples: Arc<[i16]>,
    pub sample_rate: u32,
    pub channels: u16,
}

/// A published audio track: push captured PCM into it.
#[derive(Clone)]
pub struct LocalAudioTrack {
    inner: Arc<LocalInner>,
}

pub(crate) struct LocalInner {
    name: String,
    source: TrackSource,
    /// Published as stereo Opus, for frames in two channels.
    stereo: bool,
    /// Where frames go now; a full reconnect publishes the track again
    /// and binds it anew.
    binding: std::sync::Mutex<Binding>,
    /// The room's: once closed, frames that can't be sent are an error.
    closed: Arc<AtomicBool>,
    codecs: Arc<dyn AudioCodecs>,
    /// The keys and IV state frames are encrypted with, on an encrypted
    /// publication.
    encryption: Option<(Arc<KeyRing>, FrameEncryptor, Verdict)>,
    muted: AtomicBool,
    unpublished: AtomicBool,
    encoding: Mutex<Encoding>,
}

/// A publication on one session: the track's sid there, its m-line, and the
/// publisher that sends it.
pub(crate) struct Binding {
    pub(crate) sid: String,
    pub(crate) mid: Mid,
    pub(crate) shared: Arc<Shared>,
    pub(crate) frames: mpsc::Sender<Command>,
}

impl Binding {
    pub(crate) fn new((sid, mid, shared): (String, Mid, Arc<Shared>)) -> Self {
        let frames = shared.publisher.commands();
        Self {
            sid,
            mid,
            shared,
            frames,
        }
    }
}

#[derive(Default)]
struct Encoding {
    encoder: Option<(u32, u16, Box<dyn AudioEncoder>)>,
    /// Samples waiting for a whole 20 ms frame.
    pending: Vec<i16>,
    packet: Vec<u8>,
    /// The next frame's RTP time, in 48 kHz samples.
    rtp_time: u64,
}

impl LocalAudioTrack {
    pub(crate) fn new(
        name: &str,
        (source, stereo): (TrackSource, bool),
        published: (String, Mid, Arc<Shared>),
        current: &Current,
        options: &ConnectOptions,
        muted: bool,
    ) -> Self {
        Self {
            inner: Arc::new(LocalInner {
                name: name.to_owned(),
                source,
                stereo,
                binding: std::sync::Mutex::new(Binding::new(published)),
                closed: Arc::clone(&current.closed),
                codecs: Arc::clone(&options.audio_codecs),
                encryption: options
                    .encryption
                    .clone()
                    .map(|keys| (keys, FrameEncryptor::new(), current.verdict())),
                muted: AtomicBool::new(muted),
                unpublished: AtomicBool::new(false),
                encoding: Mutex::default(),
            }),
        }
    }

    /// The track's sid, as the server named it. A full reconnect publishes
    /// the track again, under a new one.
    pub fn sid(&self) -> String {
        lock(&self.inner.binding).sid.clone()
    }

    pub(crate) fn downgrade(&self) -> std::sync::Weak<dyn Republish> {
        Arc::downgrade(&self.inner) as std::sync::Weak<dyn Republish>
    }
}

impl Republish for LocalInner {
    fn unpublished(&self) -> bool {
        self.unpublished.load(Ordering::Acquire)
    }

    fn republish<'a>(self: Arc<Self>, shared: &'a Arc<Shared>) -> Republishing<'a> {
        Box::pin(async move { republish_audio(&self, shared).await })
    }
}

/// Publishes an audio track on a rejoined session, as it is now (muted or
/// not), and sends its frames there from then on.
async fn republish_audio(inner: &LocalInner, shared: &Arc<Shared>) -> Result<(), Error> {
    let muted = inner.muted.load(Ordering::Acquire);
    let encrypted = inner.encryption.is_some();
    let (sid, mid) = shared
        .add_audio(&inner.name, inner.source, muted, inner.stereo, encrypted)
        .await?;
    debug!(sid, "published again");
    *lock(&inner.binding) = Binding::new((sid, mid, Arc::clone(shared)));
    // A mute that raced the publication reaches the new session too.
    if inner.muted.load(Ordering::Acquire) != muted {
        let sid = lock(&inner.binding).sid.clone();
        shared.set_muted(&sid, !muted).await;
    }
    Ok(())
}

impl LocalAudioTrack {
    /// Encodes captured interleaved PCM and sends it, 20 ms at a time.
    /// Waits while the connection's send queue is full, so a capture loop
    /// runs at the network's pace. While muted, frames are dropped and only
    /// the RTP clock advances.
    pub async fn capture(
        &self,
        samples: &[i16],
        sample_rate: u32,
        channels: u16,
    ) -> Result<(), Error> {
        let inner = &self.inner;
        if inner.unpublished.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        let mut encoding = inner.encoding.lock().await;
        let encoding = &mut *encoding;
        if !matches!(&encoding.encoder, Some((rate, count, _)) if *rate == sample_rate && *count == channels)
        {
            let encoder = inner.codecs.encoder(sample_rate, channels)?;
            encoding.encoder = Some((sample_rate, channels, encoder));
            encoding.pending.clear();
        }
        let Some((_, _, encoder)) = encoding.encoder.as_mut() else {
            return Ok(());
        };
        let frame_len = (sample_rate * FRAME_MS / 1000) as usize * usize::from(channels);
        encoding.pending.extend_from_slice(samples);
        let mut start = 0;
        while encoding.pending.len() - start >= frame_len {
            let frame = &encoding.pending[start..start + frame_len];
            start += frame_len;
            let rtp_time = encoding.rtp_time;
            encoding.rtp_time += u64::from(OPUS_CLOCK_HZ * FRAME_MS / 1000);
            if inner.muted.load(Ordering::Acquire) {
                continue;
            }
            encoder.encode(frame, &mut encoding.packet)?;
            let data: Arc<[u8]> = match &inner.encryption {
                None => encoding.packet.as_slice().into(),
                // The RTP time in the IV wraps as RTP's does.
                Some((keys, encryptor, verdict)) => {
                    let sealed = encryptor.encrypt_audio(keys, rtp_time as u32, &encoding.packet);
                    verdict.report(&sealed);
                    match sealed {
                        Ok(sealed) => sealed.into(),
                        // No key to send with yet: drop the frame.
                        Err(_) => continue,
                    }
                }
            };
            let (mid, frames) = {
                let binding = lock(&inner.binding);
                (binding.mid, binding.frames.clone())
            };
            let command = Command::WriteAudio {
                mid,
                rtp_time,
                level: audio_level(frame),
                data,
            };
            // A publisher gone while the room rejoins drops the frame; one
            // gone with the room is the end.
            if frames.send(command).await.is_err() && inner.closed.load(Ordering::Acquire) {
                return Err(Error::Closed);
            }
        }
        encoding.pending.drain(..start);
        Ok(())
    }

    /// Mutes or unmutes the track: frames stop or resume at once, and the
    /// server, told in the background, tells everyone.
    pub fn set_muted(&self, muted: bool) {
        if self.inner.muted.swap(muted, Ordering::AcqRel) == muted {
            return;
        }
        let inner = Arc::clone(&self.inner);
        // Sends the state when it runs, so quick toggles that race still
        // leave the server with the last one.
        tokio::spawn(async move {
            let muted = inner.muted.load(Ordering::Acquire);
            let (shared, sid) = {
                let binding = lock(&inner.binding);
                (Arc::clone(&binding.shared), binding.sid.clone())
            };
            shared.set_muted(&sid, muted).await;
        });
    }

    pub fn is_muted(&self) -> bool {
        self.inner.muted.load(Ordering::Acquire)
    }

    /// Stops sending the track; everyone loses it. Already unpublished is fine.
    pub async fn unpublish(&self) -> Result<(), Error> {
        if self.inner.unpublished.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let (shared, mid) = {
            let binding = lock(&self.inner.binding);
            (Arc::clone(&binding.shared), binding.mid)
        };
        shared.unpublish(mid).await
    }
}

/// A subscribed audio track. Clones share the track.
#[derive(Clone)]
pub struct RemoteAudioTrack {
    inner: Arc<RemoteInner>,
}

struct RemoteInner {
    sid: String,
    participant: String,
    source: TrackSource,
    /// The keys frames are decrypted with, on an encrypted track, and how
    /// they fare.
    keys: Option<(Arc<KeyRing>, Verdict)>,
    frames: broadcast::Sender<PcmFrame>,
    packets: AtomicU64,
}

/// One received RTP packet's payload, still encoded (and encrypted).
pub(crate) struct Packet {
    pub(crate) sequence: u16,
    /// The RTP timestamp: 48 kHz samples.
    pub(crate) timestamp: u32,
    pub(crate) data: Arc<[u8]>,
}

/// Where the room sends a remote track's packets.
pub(crate) type Packets = mpsc::Sender<Packet>;

/// About a second of decoded frames per listener.
const FRAME_BACKLOG: usize = 50;

impl RemoteAudioTrack {
    /// Starts the track's decoder; the room feeds it with the returned sender.
    pub(crate) fn start(
        sid: String,
        participant: String,
        (source, stereo): (TrackSource, bool),
        keys: Option<(Arc<KeyRing>, Verdict)>,
    ) -> Result<(Self, Packets), Error> {
        // 48 kHz, in two channels for a stereo track and one otherwise.
        let channels = if stereo { 2 } else { 1 };
        let playout = Playout::new(channels).map_err(|error| Error::Codec(error.to_string()))?;
        let (frames, _) = broadcast::channel(FRAME_BACKLOG);
        let track = Self {
            inner: Arc::new(RemoteInner {
                sid,
                participant,
                source,
                keys,
                frames,
                packets: AtomicU64::new(0),
            }),
        };
        let (packets, receiver) = mpsc::channel(FRAME_BACKLOG);
        tokio::spawn(play(
            Arc::clone(&track.inner),
            (playout, channels),
            receiver,
        ));
        Ok((track, packets))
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

    /// Decoded frames from now on. Nothing is decoded while no one listens.
    pub fn frames(&self) -> broadcast::Receiver<PcmFrame> {
        self.inner.frames.subscribe()
    }

    /// Packets received so far, listened to or not: tells a dead network
    /// path from a silent sender.
    pub fn packets_received(&self) -> u64 {
        self.inner.packets.load(Ordering::Relaxed)
    }
}

/// Plays a remote track out: each packet goes into the jitter buffer as it
/// comes, in whatever order, and every 20 ms the next frame comes out,
/// decoded, recovered from the next packet's FEC or concealed. The clock
/// stops while nothing waits or plays.
async fn play(
    inner: Arc<RemoteInner>,
    (mut playout, channels): (Playout, u16),
    mut packets: mpsc::Receiver<Packet>,
) {
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(FRAME_MS.into()));
    let mut playing = false;
    loop {
        tokio::select! {
            packet = packets.recv() => {
                let Some(packet) = packet else { break };
                inner.packets.fetch_add(1, Ordering::Relaxed);
                if inner.frames.receiver_count() == 0 {
                    continue;
                }
                receive(&inner, &mut playout, &packet);
                if !playing {
                    playing = true;
                    tick.reset();
                }
            }
            _ = tick.tick(), if playing => {
                match playout.play() {
                    Some(pcm) => {
                        let _ = inner.frames.send(PcmFrame {
                            samples: pcm.into(),
                            sample_rate: OPUS_CLOCK_HZ,
                            channels,
                        });
                    }
                    None => playing = playout.queued() > 0,
                }
            }
        }
    }
}

/// Queues one packet, decrypted. A frame that doesn't decrypt is skipped:
/// it plays as nothing rather than as a lost frame, as Discord's calls
/// play frames end-to-end encryption drops.
fn receive(inner: &RemoteInner, playout: &mut Playout, packet: &Packet) {
    let opus = match &inner.keys {
        None => packet.data.to_vec(),
        Some((keys, verdict)) => {
            let opened = decrypt_audio(keys, &inner.participant, &packet.data);
            verdict.report(&opened);
            match opened {
                Ok(frame) => frame,
                Err(state) => {
                    debug!(sid = inner.sid, ?state, "undecryptable frame");
                    playout.skip(packet.sequence, packet.timestamp);
                    return;
                }
            }
        }
    };
    playout.push(packet.sequence, packet.timestamp, opus);
}
