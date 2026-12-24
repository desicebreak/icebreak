//! Published video: whole encoded frames from the program's encoder, one
//! stream for each simulcast layer, encrypted as LiveKit's cryptor does,
//! and what that encoder is asked in return: a keyframe for a receiver, and
//! each layer's bitrate, from which layers anyone watches and what the link
//! carries ([`bitrates`]).
//!
//! Layers go largest first, as LiveKit's clients make them: a 720p camera
//! as 1280×720, 640×360 and 320×180, each its own encode of the same
//! picture at the same RTP time, under the rids `f`, `h` and `q`. A track
//! with one layer sends one stream without a rid, announced as the high
//! quality, which is what LiveKit's server expects of one.

mod bitrates;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use livekit_protocol as proto;
use proto::signal_request::Message as Request;
use str0m::media::{Mid, Rid};
use tokio::sync::{mpsc, oneshot};
use tracing::debug;

use crate::Error;
use crate::e2ee::{FrameEncryptor, KeyRing, Verdict, encrypts};
use crate::peer::{Command, FIRST_ESTIMATE, Role};
use crate::room::{ConnectOptions, Shared, lock, within};
use crate::session::{Current, Republish, Republishing};
use crate::track::{Binding, TrackSource};
use crate::video::VideoCodec;

/// LiveKit's simulcast rids, smallest layer first, as its clients name them.
const RIDS: [&str; 3] = ["q", "h", "f"];

/// One layer of a published video track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoLayer {
    pub width: u32,
    pub height: u32,
    /// The most the layer sends, in bits per second.
    pub max_bitrate: u32,
}

/// What to publish.
#[derive(Clone, Debug)]
pub struct VideoPublishOptions {
    pub name: String,
    pub source: TrackSource,
    pub codec: VideoCodec,
    /// One to three layers, largest first.
    pub layers: Vec<VideoLayer>,
    /// Announce the track muted from the start.
    pub muted: bool,
}

pub(crate) use bitrates::estimated;

/// What a published track's encoder is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoRequest {
    /// The layer's next frame must be a keyframe: a receiver lost the
    /// picture, a new one came, or the layer is wanted again.
    Keyframe { layer: usize },
    /// Each layer's bitrate, in bits per second: `None` pauses a layer
    /// nobody watches, or that the link can't carry, until it's asked for
    /// again, with a keyframe.
    Bitrates(Vec<Option<u32>>),
}

/// A published track's [`VideoRequest`]s, for as long as it's published.
pub type VideoRequests = mpsc::UnboundedReceiver<VideoRequest>;

/// A published video track: send each layer's encoded frames into it.
#[derive(Clone)]
pub struct LocalVideoTrack {
    inner: Arc<VideoInner>,
}

type VideoEncryption = (
    Arc<KeyRing>,
    FrameEncryptor,
    Verdict,
    Mutex<(Vec<u8>, Vec<usize>)>,
);

pub(crate) struct VideoInner {
    options: VideoPublishOptions,
    /// Where frames go now; a full reconnect publishes the track again and
    /// binds it anew.
    binding: Mutex<Binding>,
    /// The room's: once closed, frames that can't be sent are an error.
    closed: Arc<AtomicBool>,
    encryption: Option<VideoEncryption>,
    requests: mpsc::UnboundedSender<VideoRequest>,
    /// Which layers anyone watches, as the server last said.
    wanted: Mutex<Vec<bool>>,
    /// Each layer's bitrate as the encoder was last asked, `None` paused.
    sending: Mutex<Vec<Option<u32>>>,
    muted: AtomicBool,
    unpublished: AtomicBool,
}

impl LocalVideoTrack {
    pub(crate) async fn publish(
        current: &Current,
        connect: &ConnectOptions,
        options: VideoPublishOptions,
    ) -> Result<(Self, VideoRequests), Error> {
        if options.layers.is_empty() || options.layers.len() > RIDS.len() {
            return Err(Error::Codec(format!(
                "a video track has one to three layers, not {}",
                options.layers.len()
            )));
        }
        if connect.encryption.is_some() && !encrypts(options.codec) {
            return Err(Error::Codec(format!(
                "{:?} isn't sent encrypted",
                options.codec
            )));
        }
        let shared = current.shared();
        let encrypted = connect.encryption.is_some();
        let (sid, mid) = shared.add_video(&options, options.muted, encrypted).await?;
        let (requests, receiver) = mpsc::unbounded_channel();
        let track = Self {
            inner: Arc::new(VideoInner {
                wanted: Mutex::new(vec![true; options.layers.len()]),
                sending: Mutex::new(vec![None; options.layers.len()]),
                muted: AtomicBool::new(options.muted),
                options,
                binding: Mutex::new(Binding::new((sid, mid, Arc::clone(&shared)))),
                closed: Arc::clone(&current.closed),
                encryption: connect.encryption.clone().map(|keys| {
                    (
                        keys,
                        FrameEncryptor::new(),
                        current.verdict(),
                        Mutex::new((Vec::new(), Vec::new())),
                    )
                }),
                requests,
                unpublished: AtomicBool::new(false),
            }),
        };
        lock(&shared.videos.tracks).insert(mid, Arc::downgrade(&track.inner));
        current.add_track(Arc::downgrade(&track.inner) as Weak<dyn Republish>);
        bitrates::reallocate(&shared);
        Ok((track, receiver))
    }

    /// The track's sid, as the server named it. A full reconnect publishes
    /// the track again, under a new one.
    pub fn sid(&self) -> String {
        lock(&self.inner.binding).sid.clone()
    }

    pub fn codec(&self) -> VideoCodec {
        self.inner.options.codec
    }

    /// The layers, largest first.
    pub fn layers(&self) -> &[VideoLayer] {
        &self.inner.options.layers
    }

    /// Sends one encoded frame of `layer` (0 the largest), captured at
    /// `rtp_time` on the 90 kHz clock, the same for every layer of a
    /// picture. Never waits: a frame the connection has no room for is
    /// dropped, and the layer's next must be a keyframe. While muted, or
    /// encrypted without a key yet, frames are dropped too.
    pub fn send(&self, layer: usize, frame: Arc<[u8]>, rtp_time: u32) -> Result<(), Error> {
        let inner = &self.inner;
        if inner.unpublished.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        if inner.muted.load(Ordering::Acquire) || layer >= inner.options.layers.len() {
            return Ok(());
        }
        let codec = inner.options.codec;
        let (mid, frames) = {
            let binding = lock(&inner.binding);
            (binding.mid, binding.frames.clone())
        };
        if frames.is_closed() {
            return if inner.closed.load(Ordering::Acquire) {
                Err(Error::Closed)
            } else {
                Ok(())
            };
        }
        if frames.capacity() == 0 {
            debug!(layer, "the connection is behind; frame dropped");
            let _ = inner.requests.send(VideoRequest::Keyframe { layer });
            return Ok(());
        }
        let data: Arc<[u8]> = match &inner.encryption {
            None => frame,
            Some((keys, encryptor, verdict, scratch)) => {
                let (mut sealed, mut escape_positions) = std::mem::take(&mut *lock(scratch));
                let result = encryptor.encrypt_video_into(
                    keys,
                    codec,
                    rtp_time,
                    &frame,
                    &mut sealed,
                    &mut escape_positions,
                );
                verdict.report(&result);
                let data = result.ok().map(|()| Arc::<[u8]>::from(sealed.as_slice()));
                *lock(scratch) = (sealed, escape_positions);
                match data {
                    Some(data) => data,
                    None => return Ok(()),
                }
            }
        };
        let command = Command::WriteVideo {
            mid,
            rid: rid(inner.options.layers.len(), layer),
            codec,
            rtp_time,
            data,
        };
        match frames.try_send(command) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(_)) => {
                debug!(layer, "the connection is behind; frame dropped");
                let _ = inner.requests.send(VideoRequest::Keyframe { layer });
                Ok(())
            }
            // A publisher gone while the room rejoins drops the frame; one
            // gone with the room is the end.
            Err(mpsc::error::TrySendError::Closed(_)) if inner.closed.load(Ordering::Acquire) => {
                Err(Error::Closed)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => Ok(()),
        }
    }

    /// Mutes or unmutes the track: frames stop or resume at once, starting
    /// again with keyframes, and the server, told in the background, tells
    /// everyone.
    pub fn set_muted(&self, muted: bool) {
        let inner = &self.inner;
        if inner.muted.swap(muted, Ordering::AcqRel) == muted {
            return;
        }
        if !muted {
            inner.keyframes();
        }
        let inner = Arc::clone(inner);
        tokio::spawn(async move {
            let muted = inner.muted.load(Ordering::Acquire);
            let (shared, sid) = {
                let binding = lock(&inner.binding);
                (Arc::clone(&binding.shared), binding.sid.clone())
            };
            bitrates::reallocate(&shared);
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
        lock(&shared.videos.tracks).remove(&mid);
        bitrates::reallocate(&shared);
        shared.unpublish(mid).await
    }
}

impl VideoInner {
    /// Asks for a keyframe on every layer.
    fn keyframes(&self) {
        for layer in 0..self.options.layers.len() {
            let _ = self.requests.send(VideoRequest::Keyframe { layer });
        }
    }

    /// Takes the server's word on which layers anyone watches. Unless the
    /// word only takes layers away, someone new may be watching: the
    /// wanted layers send keyframes, as the server's own request for one
    /// can wait a second behind the last it made.
    fn want(&self, update: &proto::SubscribedQualityUpdate) {
        let count = self.options.layers.len();
        let codec = codec_name(self.options.codec);
        // The server names the qualities wanted of each codec; an older one
        // names them for the track.
        let qualities = update
            .subscribed_codecs
            .iter()
            .find(|subscribed| subscribed.codec.eq_ignore_ascii_case(codec))
            .map_or_else(
                || {
                    #[expect(deprecated, reason = "older servers name only these")]
                    &update.subscribed_qualities
                },
                |subscribed| &subscribed.qualities,
            );
        let enabled = |quality: proto::VideoQuality| {
            qualities
                .iter()
                .any(|wanted| wanted.quality == quality as i32 && wanted.enabled)
        };
        let wanted: Vec<bool> = if count == 1 {
            // One layer serves whatever quality anyone asks for.
            vec![qualities.iter().any(|wanted| wanted.enabled)]
        } else {
            (0..count)
                .map(|layer| enabled(quality(count, layer)))
                .collect()
        };
        debug!(sid = update.track_sid, ?wanted, "layers wanted");
        let was = std::mem::replace(&mut *lock(&self.wanted), wanted.clone());
        if was.iter().zip(&wanted).any(|(was, is)| *was && !*is) {
            return;
        }
        for (layer, _) in wanted.iter().enumerate().filter(|(_, wanted)| **wanted) {
            let _ = self.requests.send(VideoRequest::Keyframe { layer });
        }
    }

    /// The layer a rid names, or the only one.
    fn layer(&self, rid: Option<Rid>) -> usize {
        let count = self.options.layers.len();
        rid.and_then(|rid| RIDS[..count].iter().position(|name| **name == *rid))
            .map_or(0, |at| count - 1 - at)
    }
}

impl Republish for VideoInner {
    fn unpublished(&self) -> bool {
        self.unpublished.load(Ordering::Acquire)
    }

    fn republish<'a>(self: Arc<Self>, shared: &'a Arc<Shared>) -> Republishing<'a> {
        Box::pin(async move {
            let muted = self.muted.load(Ordering::Acquire);
            let encrypted = self.encryption.is_some();
            let (sid, mid) = shared.add_video(&self.options, muted, encrypted).await?;
            debug!(sid, "published again");
            lock(&shared.videos.tracks).insert(mid, Arc::downgrade(&self));
            *lock(&self.binding) = Binding::new((sid, mid, Arc::clone(shared)));
            bitrates::reallocate(shared);
            if self.muted.load(Ordering::Acquire) != muted {
                let sid = lock(&self.binding).sid.clone();
                shared.set_muted(&sid, !muted).await;
            }
            // Everyone receives the track anew.
            self.keyframes();
            Ok(())
        })
    }
}

/// The rid of `layer` (0 the largest) of `count`: none for a single one.
fn rid(count: usize, layer: usize) -> Option<Rid> {
    (count > 1).then(|| Rid::from(RIDS[count - 1 - layer]))
}

/// The quality LiveKit knows `layer` of `count` as, by its rid; a single
/// layer is the high one.
fn quality(count: usize, layer: usize) -> proto::VideoQuality {
    match rid(count, layer).as_deref() {
        Some("q") => proto::VideoQuality::Low,
        Some("h") => proto::VideoQuality::Medium,
        _ => proto::VideoQuality::High,
    }
}

/// The codec's name as LiveKit's signalling has it.
fn codec_name(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::H264 => "h264",
        VideoCodec::H265 => "h265",
        VideoCodec::Av1 => "av1",
        VideoCodec::Vp8 => "vp8",
    }
}

impl Shared {
    /// Publishes a video track on this session: `AddTrack` with its layers,
    /// then an offer with its m-line. Returns the track's sid and m-line.
    async fn add_video(
        &self,
        options: &VideoPublishOptions,
        muted: bool,
        encrypted: bool,
    ) -> Result<(String, Mid), Error> {
        let cid = format!("IB_{}", uuid::Uuid::new_v4().simple());
        let count = options.layers.len();
        // Smallest first, as LiveKit's clients list them.
        let layers: Vec<proto::VideoLayer> = (0..count)
            .rev()
            .map(|layer| {
                let VideoLayer {
                    width,
                    height,
                    max_bitrate,
                } = options.layers[layer];
                proto::VideoLayer {
                    quality: quality(count, layer) as i32,
                    width,
                    height,
                    bitrate: max_bitrate,
                    rid: rid(count, layer)
                        .map(|rid| rid.to_string())
                        .unwrap_or_default(),
                    ..Default::default()
                }
            })
            .collect();
        let simulcast_codecs = if count > 1 {
            vec![proto::SimulcastCodec {
                codec: codec_name(options.codec).to_owned(),
                cid: cid.clone(),
                layers: layers.clone(),
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        let (reply, published) = oneshot::channel();
        lock(&self.published).insert(cid.clone(), reply);
        self.signal
            .send(Request::AddTrack(proto::AddTrackRequest {
                cid: cid.clone(),
                name: options.name.clone(),
                r#type: proto::TrackType::Video as i32,
                source: options.source.to_proto() as i32,
                muted,
                width: options.layers[0].width,
                height: options.layers[0].height,
                layers,
                simulcast_codecs,
                encryption: if encrypted {
                    proto::encryption::Type::Gcm as i32
                } else {
                    proto::encryption::Type::None as i32
                },
                ..Default::default()
            }))
            .await;
        let info = within(published).await?;
        let _negotiation = self.negotiation.lock().await;
        let rids = (0..count).filter_map(|layer| rid(count, layer)).collect();
        let (offer, mid) = self
            .publisher
            .ask(|reply| Command::OfferVideo {
                track_id: cid.clone(),
                rids,
                reply,
            })
            .await?;
        self.negotiate(offer).await?;
        let sid = info.sid.clone();
        let published = proto::TrackPublishedResponse {
            cid,
            track: Some(info),
        };
        lock(&self.tracks).push((mid, published));
        Ok((sid, mid))
    }
}

/// A receiver of the published m-line `mid` asked for a keyframe.
pub(crate) fn keyframe_requested(shared: &Shared, (role, mid, rid): (Role, Mid, Option<Rid>)) {
    if role != Role::Publisher {
        return;
    }
    let track = lock(&shared.videos.tracks)
        .get(&mid)
        .and_then(Weak::upgrade);
    if let Some(track) = track {
        let layer = track.layer(rid);
        debug!(%mid, ?rid, layer, "keyframe asked for");
        let _ = track.requests.send(VideoRequest::Keyframe { layer });
    }
}

/// The server says which qualities of a published track anyone watches.
pub(crate) fn qualities_wanted(shared: &Shared, update: &proto::SubscribedQualityUpdate) {
    let track = lock(&shared.videos.tracks)
        .values()
        .filter_map(Weak::upgrade)
        .find(|track| lock(&track.binding).sid == update.track_sid);
    if let Some(track) = track {
        track.want(update);
        bitrates::reallocate(shared);
    }
}

/// The video a session publishes, and what its link carries.
pub(crate) struct Videos {
    /// The published tracks, by m-line.
    tracks: Mutex<HashMap<Mid, Weak<VideoInner>>>,
    /// The publisher's estimate, in bits per second.
    estimate: AtomicU64,
    /// What the publisher sends at least, padding if need be, and what
    /// every layer anyone watches would send, which the estimate probes for.
    targets: Mutex<(u64, u64)>,
}

impl Default for Videos {
    fn default() -> Self {
        Self {
            tracks: Mutex::default(),
            estimate: AtomicU64::new(FIRST_ESTIMATE),
            targets: Mutex::new((0, 0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_take_livekits_rids_and_qualities() {
        assert_eq!(rid(1, 0), None);
        assert_eq!(quality(1, 0), proto::VideoQuality::High);
        let three: Vec<_> = (0..3)
            .map(|layer| rid(3, layer).unwrap().to_string())
            .collect();
        assert_eq!(three, ["f", "h", "q"]);
        assert_eq!(quality(3, 2), proto::VideoQuality::Low);
        // Two layers are LiveKit's low and medium, as its clients make them.
        assert_eq!(quality(2, 0), proto::VideoQuality::Medium);
        assert_eq!(quality(2, 1), proto::VideoQuality::Low);
    }
}
