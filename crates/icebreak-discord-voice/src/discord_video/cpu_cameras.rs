//! Cameras decoded on the CPU: all of them where video doesn't decode on a
//! GPU worker (Windows, macOS, phones), and on Linux VP8 where the GPU has no
//! decoder for it.

use icebreak_media::decode::Decoder;
use icebreak_model::picture::{I420, Turn};

use super::*;

/// What writes a decoded picture into a feed.
type Sink = Box<dyn FnMut(&I420<'_>, Turn) + Send>;

/// Each camera's decoder, the feed it writes, and the sink writing it.
#[derive(Default)]
pub(super) struct Decoders(HashMap<u64, (Decoder, Feed, Sink)>);

impl Decoders {
    /// Decodes `frame` into `feed`, at the size it shows. A camera gets a
    /// decoder from a keyframe, and a new one when its feed or codec
    /// changes; one that fails goes until the next keyframe.
    pub(super) fn decode(&mut self, frame: &VideoFrame, feed: Feed) {
        let current = self
            .0
            .get(&frame.user)
            .is_some_and(|(decoder, shown, _)| decoder.codec() == frame.codec && *shown == feed);
        if !current {
            self.0.remove(&frame.user);
            if !frame.keyframe {
                return;
            }
            // One thread each: a tile is small, and every thread keeps
            // frames of its own.
            match Decoder::with_threads(frame.codec, 1) {
                Ok(decoder) => {
                    let sink = Box::new(feed.turning_sink(false));
                    self.0.insert(frame.user, (decoder, feed, sink));
                }
                Err(error) => {
                    tracing::warn!(%error, "could not decode a camera");
                    return;
                }
            }
        }
        let Some((decoder, _, sink)) = self.0.get_mut(&frame.user) else {
            return;
        };
        // A phone films on its side, and says how to turn it.
        let turn = Turn {
            turns: frame.orientation.turns,
            flip: frame.orientation.flip,
        };
        match decoder.decode(&frame.data) {
            Ok(Some(picture)) => sink(&picture.i420(), turn),
            Ok(None) => {}
            Err(error) => {
                tracing::debug!(%error, "dropped a camera's decoder");
                self.0.remove(&frame.user);
            }
        }
    }

    /// Lets `user`'s decoder go.
    pub(super) fn forget(&mut self, user: u64) {
        self.0.remove(&user);
    }

    /// Lets go of the decoders of cameras gone from sight.
    pub(super) fn prune(&mut self, feeds: &HashMap<u64, Feed>) {
        self.0.retain(|user, (_, shown, _)| {
            feeds
                .get(user)
                .is_some_and(|feed| feed == shown && feed.shown_at().is_some())
        });
    }
}

/// Decodes each shown camera's frames on the CPU until the call ends.
#[cfg(not(target_os = "linux"))]
pub(super) fn decode(frames: &Receiver<VideoFrame>, feeds: &Mutex<HashMap<u64, Feed>>) {
    let mut decoders = Decoders::default();
    let mut pruned = Instant::now();
    loop {
        match frames.recv_timeout(PRUNE) {
            Ok(frame) => {
                let feed = lock(feeds)
                    .get(&frame.user)
                    .filter(|feed| feed.shown_at().is_some())
                    .cloned();
                match feed {
                    Some(feed) => decoders.decode(&frame, feed),
                    None => decoders.forget(frame.user),
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if pruned.elapsed() >= PRUNE {
            pruned = Instant::now();
            decoders.prune(&lock(feeds));
        }
    }
}
