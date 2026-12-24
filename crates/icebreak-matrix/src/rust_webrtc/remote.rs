//! What the transport receives from the others, for the program: their
//! cameras and screen shares, and who is in the room.
//!
//! matrix-rust-rtc's `RemoteTrackHandle::video_frames` hands out decoded
//! pictures, owned, one copy each. The program instead decodes a track's
//! encoded frames itself, with the decoder Discord's streams use, straight
//! into the feed its tile shows: the transport keeps each received track
//! here, by LiveKit identity and kind, and tells the engine as they change.
//!
//! A MatrixRTC membership outlives a client that crashed, by up to an hour;
//! the SFU notices within seconds. So the program asks here who is in the
//! room, to show only them, and who shares a screen, which it receives only
//! while it's watched: a stream the program disables (`enabled: false`) is
//! unsubscribed, again each time the server subscribes it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use icebreak_livekit::RemoteVideoTrack;
use matrix_rtc_media::{
    MediaStreamKind, QualityLimit, RemoteTrackHandle, ResolvedConstraints, StreamDemand,
    VideoDetail,
};
use tokio::sync::Notify;

/// The received video tracks of one call and who is in its room, shared by
/// its transport and the engine that shows them. Cheap to clone.
#[derive(Clone, Default)]
pub struct Remote {
    received: Arc<Mutex<Received>>,
    /// Told when a track comes or goes, or someone joins or leaves the room;
    /// one listener, which a permit waits for if it isn't listening yet.
    pub changed: Arc<Notify>,
}

#[derive(Default)]
struct Received {
    tracks: HashMap<String, Vec<(MediaStreamKind, RemoteVideoTrack)>>,
    /// The SFU's sessions of each identity: two while one replaces another.
    present: HashMap<String, usize>,
    /// Each published track's sid, by identity and kind.
    published: HashMap<String, Vec<(MediaStreamKind, String)>>,
    /// The streams the program disabled.
    declined: HashMap<String, Vec<MediaStreamKind>>,
}

impl Remote {
    /// `identity`'s track of `kind`, if one is received.
    pub fn get(&self, identity: &str, kind: MediaStreamKind) -> Option<RemoteVideoTrack> {
        self.locked()
            .tracks
            .get(identity)?
            .iter()
            .find(|(of, _)| *of == kind)
            .map(|(_, track)| track.clone())
    }

    /// Every received track of `kind`, by identity.
    pub fn all(&self, kind: MediaStreamKind) -> Vec<(String, RemoteVideoTrack)> {
        self.locked()
            .tracks
            .iter()
            .filter_map(|(identity, tracks)| {
                tracks
                    .iter()
                    .find(|(of, _)| *of == kind)
                    .map(|(_, track)| (identity.clone(), track.clone()))
            })
            .collect()
    }

    pub(super) fn insert(&self, identity: String, kind: MediaStreamKind, track: RemoteVideoTrack) {
        let mut received = self.locked();
        let entry = received.tracks.entry(identity).or_default();
        if let Some((_, existing)) = entry.iter_mut().find(|(of, _)| *of == kind) {
            *existing = track;
        } else {
            entry.push((kind, track));
        }
        drop(received);
        self.changed.notify_one();
    }

    pub(super) fn remove(&self, identity: &str, kind: MediaStreamKind) {
        let mut received = self.locked();
        let mut removed = false;
        let mut empty = false;
        if let Some(tracks) = received.tracks.get_mut(identity)
            && let Some(pos) = tracks.iter().position(|(of, _)| *of == kind)
        {
            tracks.swap_remove(pos);
            removed = true;
            empty = tracks.is_empty();
        }
        if empty {
            received.tracks.remove(identity);
        }
        drop(received);
        if removed {
            self.changed.notify_one();
        }
    }

    /// Whether `identity` publishes a stream of `kind`, received or not.
    pub fn is_published(&self, identity: &str, kind: MediaStreamKind) -> bool {
        self.locked()
            .published
            .get(identity)
            .is_some_and(|tracks| tracks.iter().any(|(of, _)| *of == kind))
    }

    /// Records a published track. Returns whether the program disabled its
    /// stream, which then needs unsubscribing.
    pub(super) fn published(&self, identity: String, kind: MediaStreamKind, sid: String) -> bool {
        let mut received = self.locked();
        let declined = received
            .declined
            .get(&identity)
            .is_some_and(|kinds| kinds.contains(&kind));
        let entry = received.published.entry(identity).or_default();
        if let Some((_, existing)) = entry.iter_mut().find(|(of, _)| *of == kind) {
            *existing = sid;
        } else {
            entry.push((kind, sid));
        }
        drop(received);
        self.changed.notify_one();
        declined
    }

    pub(super) fn unpublished(&self, identity: &str, sid: &str) {
        let mut received = self.locked();
        let mut empty = false;
        if let Some(tracks) = received.published.get_mut(identity) {
            tracks.retain(|(_, published)| published != sid);
            empty = tracks.is_empty();
        }
        if empty {
            received.published.remove(identity);
        }
        drop(received);
        self.changed.notify_one();
    }

    /// Whether the program disabled `identity`'s stream of `kind`.
    pub(super) fn is_declined(&self, identity: &str, kind: MediaStreamKind) -> bool {
        self.locked()
            .declined
            .get(identity)
            .is_some_and(|kinds| kinds.contains(&kind))
    }

    /// Records whether the program wants `identity`'s stream of `kind`.
    /// Returns its track's sid when that changed and it's published: the
    /// track to subscribe or unsubscribe.
    pub(super) fn want(
        &self,
        identity: &str,
        kind: MediaStreamKind,
        wanted: bool,
    ) -> Option<String> {
        let mut received = self.locked();
        let changed = if wanted {
            let mut removed = false;
            let mut empty = false;
            if let Some(kinds) = received.declined.get_mut(identity)
                && let Some(pos) = kinds.iter().position(|&of| of == kind)
            {
                kinds.swap_remove(pos);
                removed = true;
                empty = kinds.is_empty();
            }
            if empty {
                received.declined.remove(identity);
            }
            removed
        } else if let Some(kinds) = received.declined.get_mut(identity) {
            if kinds.contains(&kind) {
                false
            } else {
                kinds.push(kind);
                true
            }
        } else {
            received.declined.insert(identity.to_owned(), vec![kind]);
            true
        };
        if !changed {
            return None;
        }
        received
            .published
            .get(identity)?
            .iter()
            .find(|(of, _)| *of == kind)
            .map(|(_, sid)| sid.clone())
    }

    /// Whether `identity` is in the SFU's room.
    pub fn is_present(&self, identity: &str) -> bool {
        self.locked().present.contains_key(identity)
    }

    pub(crate) fn joined(&self, identity: &str) {
        *self
            .locked()
            .present
            .entry(identity.to_owned())
            .or_default() += 1;
        self.changed.notify_one();
    }

    pub(crate) fn left(&self, identity: &str) {
        let mut received = self.locked();
        if let Some(sessions) = received.present.get_mut(identity) {
            *sessions -= 1;
            if *sessions == 0 {
                received.present.remove(identity);
            }
        }
        drop(received);
        self.changed.notify_one();
    }

    /// Asks the server for `identity`'s track at the size its constraints
    /// say, or pauses it.
    pub(super) async fn constrain(
        &self,
        identity: &str,
        kind: MediaStreamKind,
        resolved: ResolvedConstraints,
    ) {
        let Some(track) = self.get(identity, kind) else {
            return;
        };
        track.set_view(view(resolved)).await;
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, Received> {
        self.received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The size to ask the server for: a tile's, a layer's for a quality cap,
/// the best for no preference, nothing for a paused or unwanted track.
fn view(resolved: ResolvedConstraints) -> Option<(u32, u32)> {
    if resolved.demand != StreamDemand::Active {
        return None;
    }
    Some(match resolved.detail {
        VideoDetail::Dimensions(size) => (size.width, size.height),
        VideoDetail::Quality(QualityLimit::Low) => (320, 180),
        VideoDetail::Quality(QualityLimit::Medium) => (640, 360),
        VideoDetail::Quality(QualityLimit::High) | VideoDetail::Auto => (0, 0),
    })
}

/// A received video track as matrix-rust-rtc sees it: a stream that exists.
/// Its frames go through [`Remote`].
pub(super) struct RustRemoteVideo {
    pub(super) kind: MediaStreamKind,
}

#[async_trait]
impl RemoteTrackHandle for RustRemoteVideo {
    fn kind(&self) -> MediaStreamKind {
        self.kind
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use matrix_rtc_media::Dimensions;

    #[test]
    fn asks_for_the_tile_size_or_nothing() {
        let tile = ResolvedConstraints {
            demand: StreamDemand::Active,
            detail: VideoDetail::Dimensions(Dimensions {
                width: 480,
                height: 270,
            }),
        };
        assert_eq!(view(tile), Some((480, 270)));
        let paused = ResolvedConstraints {
            demand: StreamDemand::Paused,
            ..tile
        };
        assert_eq!(view(paused), None);
        let auto = ResolvedConstraints {
            demand: StreamDemand::Active,
            detail: VideoDetail::Auto,
        };
        assert_eq!(view(auto), Some((0, 0)));
    }

    #[test]
    fn someone_is_present_while_any_session_is() {
        let remote = Remote::default();
        remote.joined("bob");
        // His next session joins before the server lets the first go.
        remote.joined("bob");
        remote.left("bob");
        assert!(remote.is_present("bob"));
        remote.left("bob");
        assert!(!remote.is_present("bob"));
        remote.left("bob");
        assert!(!remote.is_present("bob"));
    }

    #[test]
    fn a_disabled_stream_is_unsubscribed_once_and_again_when_published() {
        let remote = Remote::default();
        let share = MediaStreamKind::ScreenShare;
        // Disabled before anything is published: nothing to unsubscribe yet.
        assert_eq!(remote.want("bob", share, false), None);
        assert!(remote.published("bob".into(), share, "TR_1".into()));
        assert!(remote.is_published("bob", share));
        assert_eq!(remote.want("bob", share, false), None);
        assert_eq!(remote.want("bob", share, true).as_deref(), Some("TR_1"));
        assert_eq!(remote.want("bob", share, true), None);
        assert!(!remote.is_declined("bob", share));
        remote.unpublished("bob", "TR_1");
        assert!(!remote.is_published("bob", share));
    }
}
