//! Everyone else's cameras on the pure-Rust engine. Each received camera
//! decodes on a thread of its own, with the decoder Discord's streams and
//! cameras use (`icebreak_media::decode`), straight into a feed made at the
//! size its tile shows; the server sends the simulcast layer nearest that
//! size, and nothing while the tile is out of sight.

use std::collections::HashMap;
use std::sync::Arc;
use std::thread::JoinHandle;

use icebreak_discord_voice_net::rtp::Codec;
use icebreak_livekit::{RemoteVideoTrack, VideoCodec};
use icebreak_media::decode::Decoder;
use icebreak_model::picture::Feed;
use matrix_rtc_livekit::Call;
use matrix_rtc_media::MediaStreamKind;
use tokio::sync::{Notify, broadcast::error::RecvError};

use crate::rust_webrtc::Videos;

/// The cameras shown, by LiveKit identity.
pub(super) struct Cameras {
    videos: Videos,
    shown: HashMap<String, Camera>,
    /// Told when any of their tiles comes into sight, goes, or changes size.
    pub(super) sizes: Arc<Notify>,
}

struct Camera {
    feed: Feed,
    sid: String,
    /// Ends with the track's frames: when it's unsubscribed, or the call
    /// ends.
    _decoding: Option<JoinHandle<()>>,
}

impl Cameras {
    pub(super) fn new(videos: Videos) -> Self {
        Self {
            videos,
            shown: HashMap::new(),
            sizes: Arc::default(),
        }
    }

    /// Told when the transport receives a track or stops.
    pub(super) fn changed(&self) -> Arc<Notify> {
        Arc::clone(&self.videos.changed)
    }

    /// Follows the transport: a feed and a decoder for each camera it
    /// receives, none for one it stopped receiving. True if any changed.
    pub(super) fn refresh(&mut self) -> bool {
        let received = self.videos.all(MediaStreamKind::Camera);
        let before = self.shown.len();
        self.shown.retain(|identity, camera| {
            let kept = received
                .iter()
                .any(|(who, track)| who == identity && track.sid() == camera.sid);
            if !kept {
                camera.feed.release();
            }
            kept
        });
        let mut changed = self.shown.len() != before;
        for (identity, track) in received {
            if self.shown.contains_key(&identity) {
                continue;
            }
            let feed = Feed::watched(Arc::clone(&self.sizes));
            let decoding = {
                let (feed, track) = (feed.clone(), track.clone());
                std::thread::Builder::new()
                    .name("matrix-camera".into())
                    .spawn(move || decode(&track, &feed))
                    .ok()
            };
            let sid = track.sid().to_owned();
            self.shown.insert(
                identity,
                Camera {
                    feed,
                    sid,
                    _decoding: decoding,
                },
            );
            changed = true;
        }
        changed
    }

    pub(super) fn feed(&self, identity: &str) -> Option<&Feed> {
        self.shown.get(identity).map(|camera| &camera.feed)
    }

    /// Asks the server for each camera at the size its tile shows, and
    /// pauses those out of sight. `members` maps identities to member ids.
    pub(super) fn constrain_all(&self, call: &Call, members: &HashMap<String, String>) {
        for (identity, camera) in &self.shown {
            if let Some(member) = members.get(identity) {
                crate::video::constrain(call, member, &camera.feed);
            }
        }
    }
}

impl Drop for Cameras {
    fn drop(&mut self) {
        for camera in self.shown.values() {
            camera.feed.release();
        }
    }
}

/// Decodes `track` into `feed` until its frames end. A decoder starts from
/// a keyframe; one that fails goes, and the next keyframe is asked for.
fn decode(track: &RemoteVideoTrack, feed: &Feed) {
    let mut frames = track.frames();
    let mut sink = feed.sink();
    let mut decoder: Option<Decoder> = None;
    loop {
        let frame = match frames.blocking_recv() {
            Ok(frame) => frame,
            // Frames went missing: the picture needs a keyframe.
            Err(RecvError::Lagged(_)) => {
                decoder = None;
                track.request_keyframe();
                continue;
            }
            Err(RecvError::Closed) => return,
        };
        let codec = codec(frame.codec);
        if decoder
            .as_ref()
            .is_none_or(|decoder| decoder.codec() != codec)
        {
            decoder = None;
            if !frame.keyframe {
                track.request_keyframe();
                continue;
            }
            // One thread: a tile is small, and every thread keeps frames
            // of its own.
            match Decoder::with_threads(codec, 1) {
                Ok(started) => decoder = Some(started),
                Err(error) => {
                    tracing::warn!(%error, "could not decode a camera");
                    return;
                }
            }
        }
        let Some(running) = decoder.as_mut() else {
            continue;
        };
        match running.decode(&frame.data) {
            Ok(Some(picture)) => sink(&picture.i420()),
            Ok(None) => {}
            Err(error) => {
                tracing::debug!(%error, "dropped a camera's decoder");
                decoder = None;
                track.request_keyframe();
            }
        }
    }
}

fn codec(codec: VideoCodec) -> Codec {
    match codec {
        VideoCodec::H264 => Codec::H264,
        VideoCodec::H265 => Codec::H265,
        VideoCodec::Av1 => Codec::Av1,
    }
}
