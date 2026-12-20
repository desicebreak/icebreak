//! Published and subscribed audio tracks.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use str0m::media::Mid;
use tokio::sync::{Mutex, broadcast, mpsc};
use tracing::debug;

use crate::Error;
use crate::audio::{AudioCodecs, AudioDecoder, AudioEncoder, FRAME_MS, OPUS_CLOCK_HZ, audio_level};
use crate::peer::Command;
use crate::room::Shared;

/// What a track carries, as LiveKit names it to other participants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackSource {
    Microphone,
    ScreenShareAudio,
}

impl TrackSource {
    pub(crate) fn to_proto(self) -> livekit_protocol::TrackSource {
        match self {
            Self::Microphone => livekit_protocol::TrackSource::Microphone,
            Self::ScreenShareAudio => livekit_protocol::TrackSource::ScreenShareAudio,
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

struct LocalInner {
    sid: String,
    mid: Mid,
    shared: Arc<Shared>,
    frames: mpsc::Sender<Command>,
    codecs: Arc<dyn AudioCodecs>,
    muted: AtomicBool,
    unpublished: AtomicBool,
    encoding: Mutex<Encoding>,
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
        sid: String,
        mid: Mid,
        shared: Arc<Shared>,
        frames: mpsc::Sender<Command>,
        codecs: Arc<dyn AudioCodecs>,
        muted: bool,
    ) -> Self {
        Self {
            inner: Arc::new(LocalInner {
                sid,
                mid,
                shared,
                frames,
                codecs,
                muted: AtomicBool::new(muted),
                unpublished: AtomicBool::new(false),
                encoding: Mutex::default(),
            }),
        }
    }

    /// The track's sid, as the server named it.
    pub fn sid(&self) -> &str {
        &self.inner.sid
    }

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
            let command = Command::WriteAudio {
                mid: inner.mid,
                rtp_time,
                level: audio_level(frame),
                data: encoding.packet.as_slice().into(),
            };
            inner
                .frames
                .send(command)
                .await
                .map_err(|_| Error::Closed)?;
        }
        encoding.pending.drain(..start);
        Ok(())
    }

    /// Mutes or unmutes the track at the server, which tells everyone.
    pub async fn set_muted(&self, muted: bool) -> Result<(), Error> {
        self.inner.muted.store(muted, Ordering::Release);
        self.inner.shared.set_muted(&self.inner.sid, muted).await;
        Ok(())
    }

    pub fn is_muted(&self) -> bool {
        self.inner.muted.load(Ordering::Acquire)
    }

    /// Stops sending the track; everyone loses it. Already unpublished is fine.
    pub async fn unpublish(&self) -> Result<(), Error> {
        if self.inner.unpublished.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        self.inner.shared.unpublish(self.inner.mid).await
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
    frames: broadcast::Sender<PcmFrame>,
    packets: AtomicU64,
}

/// Where the room sends a remote track's encoded packets.
pub(crate) type Packets = mpsc::Sender<Arc<[u8]>>;

/// Remote frames decode to 48 kHz mono, whatever the sender encoded.
const PLAYBACK_CHANNELS: u16 = 1;
/// About a second of decoded frames per listener.
const FRAME_BACKLOG: usize = 50;

impl RemoteAudioTrack {
    /// Starts the track's decoder; the room feeds it with the returned sender.
    pub(crate) fn start(
        sid: String,
        participant: String,
        codecs: &dyn AudioCodecs,
    ) -> Result<(Self, Packets), Error> {
        let decoder = codecs.decoder(OPUS_CLOCK_HZ, PLAYBACK_CHANNELS)?;
        let (frames, _) = broadcast::channel(FRAME_BACKLOG);
        let track = Self {
            inner: Arc::new(RemoteInner {
                sid,
                participant,
                frames,
                packets: AtomicU64::new(0),
            }),
        };
        let (packets, receiver) = mpsc::channel(FRAME_BACKLOG);
        tokio::spawn(decode(Arc::clone(&track.inner), decoder, receiver));
        Ok((track, packets))
    }

    pub fn sid(&self) -> &str {
        &self.inner.sid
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

async fn decode(
    inner: Arc<RemoteInner>,
    mut decoder: Box<dyn AudioDecoder>,
    mut packets: mpsc::Receiver<Arc<[u8]>>,
) {
    let mut pcm = Vec::new();
    while let Some(packet) = packets.recv().await {
        inner.packets.fetch_add(1, Ordering::Relaxed);
        if inner.frames.receiver_count() == 0 {
            continue;
        }
        if let Err(error) = decoder.decode(&packet, &mut pcm) {
            debug!(sid = inner.sid, %error, "undecodable packet");
            continue;
        }
        let _ = inner.frames.send(PcmFrame {
            samples: pcm.as_slice().into(),
            sample_rate: OPUS_CLOCK_HZ,
            channels: PLAYBACK_CHANNELS,
        });
    }
}
