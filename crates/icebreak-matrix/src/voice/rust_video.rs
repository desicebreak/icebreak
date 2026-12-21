//! Everyone else's cameras on the pure-Rust engine. Each received camera
//! decodes on a thread of its own. On Linux that's the GPU the window draws
//! on (`rust_gpu_video`), each picture handed to the window as a DMA-BUF,
//! and libvpx for a VP8 camera the GPU doesn't decode; elsewhere it's the
//! decoder Discord's streams and cameras use (`icebreak_media::decode`),
//! straight into a feed made at the size its tile shows. The server sends
//! the simulcast layer nearest that size, and nothing while the tile is out
//! of sight.

use std::collections::HashMap;
use std::sync::Arc;
use std::thread::JoinHandle;

use icebreak_discord_voice_net::rtp::Codec;
use icebreak_livekit::{EncodedFrame, RemoteVideoTrack, VideoCodec};
use icebreak_media::decode::{Decoder, Picture};
use icebreak_model::picture::Feed;
use matrix_rtc_livekit::Call;
use matrix_rtc_media::MediaStreamKind;
use tokio::sync::{
    Notify,
    broadcast::{Receiver, error::RecvError},
};

use crate::rust_webrtc::Remote;

/// The cameras shown, by LiveKit identity.
pub(super) struct Cameras {
    remote: Remote,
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
    pub(super) fn new(remote: Remote) -> Self {
        Self {
            remote,
            shown: HashMap::new(),
            sizes: Arc::default(),
        }
    }

    /// Told when the transport receives a track or stops.
    pub(super) fn changed(&self) -> Arc<Notify> {
        Arc::clone(&self.remote.changed)
    }

    /// Follows the transport: a feed and a decoder for each camera it
    /// receives, none for one it stopped receiving. True if any changed.
    pub(super) fn refresh(&mut self) -> bool {
        let received = self.remote.all(MediaStreamKind::Camera);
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
            let (feed, decoding) = start(&track, &self.sizes);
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
                super::constrain(call, member, &camera.feed);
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

/// A feed for `track`'s camera and the thread decoding into it.
fn start(track: &RemoteVideoTrack, sizes: &Arc<Notify>) -> (Feed, Option<JoinHandle<()>>) {
    #[cfg(target_os = "linux")]
    if let Ok(frames) = icebreak_model::frames::Frames::create(16, 16).map(Arc::new) {
        // The camera decoder shares this handle directly with Rune.
        frames.unlink();
        let feed = Feed::watched_on_gpu(Arc::clone(sizes), Arc::clone(&frames));
        let decoding = spawn(track, {
            let feed = feed.clone();
            move |track| {
                let mut sink = feed.sink();
                let (showing, undecodable) = Default::default();
                super::rust_gpu_video::show(
                    track,
                    &frames,
                    (&showing, &undecodable),
                    &Notify::new(),
                    (
                        |_| true,
                        |track, frames, first| {
                            decode_from(track, frames, Some(first), 1, |picture| {
                                sink(&picture.i420());
                            });
                        },
                    ),
                );
            }
        });
        return (feed, decoding);
    }
    let feed = Feed::watched(Arc::clone(sizes));
    let decoding = spawn(track, {
        let feed = feed.clone();
        move |track| {
            let mut sink = feed.sink();
            // One thread: a tile is small, and every thread keeps frames of
            // its own.
            decode(track, 1, |picture| sink(&picture.i420()));
        }
    });
    (feed, decoding)
}

fn spawn(
    track: &RemoteVideoTrack,
    run: impl FnOnce(&RemoteVideoTrack) + Send + 'static,
) -> Option<JoinHandle<()>> {
    let track = track.clone();
    std::thread::Builder::new()
        .name("matrix-camera".into())
        .spawn(move || run(&track))
        .ok()
}

/// Decodes `track` on `threads` until its frames end, handing `show` each
/// picture. A decoder starts from a keyframe; one that fails goes, and the
/// next keyframe is asked for.
pub(super) fn decode(track: &RemoteVideoTrack, threads: u32, show: impl FnMut(&Picture<'_>)) {
    decode_from(track, track.frames(), None, threads, show);
}

/// As [`decode`], on `frames` the track gave, after `first`, a frame
/// already taken from them.
pub(super) fn decode_from(
    track: &RemoteVideoTrack,
    mut frames: Receiver<EncodedFrame>,
    mut first: Option<EncodedFrame>,
    threads: u32,
    mut show: impl FnMut(&Picture<'_>),
) {
    let mut decoder: Option<Decoder> = None;
    loop {
        let frame = match first.take() {
            Some(frame) => frame,
            None => match frames.blocking_recv() {
                Ok(frame) => frame,
                // Frames went missing: the picture needs a keyframe.
                Err(RecvError::Lagged(_)) => {
                    decoder = None;
                    track.request_keyframe();
                    continue;
                }
                Err(RecvError::Closed) => return,
            },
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
            match Decoder::with_threads(codec, threads) {
                Ok(started) => decoder = Some(started),
                Err(error) => {
                    tracing::warn!(%error, "could not decode a received video");
                    return;
                }
            }
        }
        let Some(running) = decoder.as_mut() else {
            continue;
        };
        match running.decode(&frame.data) {
            Ok(Some(picture)) => show(&picture),
            Ok(None) => {}
            Err(error) => {
                tracing::debug!(%error, "dropped a received video's decoder");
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
        VideoCodec::Vp8 => Codec::Vp8,
    }
}
