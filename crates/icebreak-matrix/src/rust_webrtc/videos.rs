//! The cameras and screen shares the transport receives, for the program.
//!
//! matrix-rust-rtc's `RemoteTrackHandle::video_frames` hands out decoded
//! pictures, owned, one copy each. The program instead decodes a track's
//! encoded frames itself, with the decoder Discord's streams use, straight
//! into the feed its tile shows: the transport keeps each received track
//! here, by LiveKit identity and kind, and tells the engine as they change.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use icebreak_livekit::RemoteVideoTrack;
use matrix_rtc_media::{
    MediaStreamKind, QualityLimit, RemoteTrackHandle, ResolvedConstraints, StreamDemand,
    VideoDetail,
};
use tokio::sync::Notify;

/// The received video tracks of one call, shared by its transport and the
/// engine that shows them. Cheap to clone.
#[derive(Clone, Default)]
pub struct Videos {
    tracks: Arc<Mutex<HashMap<(String, MediaStreamKind), RemoteVideoTrack>>>,
    /// Told when a track comes or goes; one listener, which a permit waits
    /// for if it isn't listening yet.
    pub changed: Arc<Notify>,
}

impl Videos {
    /// `identity`'s track of `kind`, if one is received.
    pub fn get(&self, identity: &str, kind: MediaStreamKind) -> Option<RemoteVideoTrack> {
        self.locked().get(&(identity.to_owned(), kind)).cloned()
    }

    /// Every received track of `kind`, by identity.
    pub fn all(&self, kind: MediaStreamKind) -> Vec<(String, RemoteVideoTrack)> {
        self.locked()
            .iter()
            .filter(|((_, of), _)| *of == kind)
            .map(|((identity, _), track)| (identity.clone(), track.clone()))
            .collect()
    }

    pub(super) fn insert(&self, identity: String, kind: MediaStreamKind, track: RemoteVideoTrack) {
        self.locked().insert((identity, kind), track);
        self.changed.notify_one();
    }

    pub(super) fn remove(&self, identity: &str, kind: MediaStreamKind) {
        if self.locked().remove(&(identity.to_owned(), kind)).is_some() {
            self.changed.notify_one();
        }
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

    fn locked(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<(String, MediaStreamKind), RemoteVideoTrack>> {
        self.tracks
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
/// Its frames go through [`Videos`].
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
}
