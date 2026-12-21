//! The subscriber's m-lines: which track each carries, and where its media
//! goes, an audio track's decoder or a video track's listeners.

use std::sync::Arc;

use str0m::media::{MediaKind, Mid};
use tracing::{debug, warn};

use super::{Engine, Next};
use crate::e2ee::Verdict;
use crate::peer::{PeerEvent, Role};
use crate::room::RoomEvent;
use crate::track::{Packet, Packets, RemoteAudioTrack};
use crate::video::{Frames, Incoming, RemoteVideoTrack};

/// A subscribed m-line and the track on it.
pub(super) struct Subscribed {
    pub(super) sid: String,
    pub(super) identity: String,
    media: Media,
}

/// Where a subscribed m-line's frames go.
enum Media {
    Audio(Packets),
    Video {
        frames: Frames,
        /// The last frame didn't fit in the track's queue.
        dropped: bool,
    },
}

impl Engine {
    pub(super) fn peer(&mut self, role: Role, event: PeerEvent) -> Next {
        match (role, event) {
            (_, PeerEvent::LocalCandidate(_)) => {}
            (Role::Publisher, PeerEvent::Estimate(bitrate)) => {
                crate::local_video::estimated(&self.shared, bitrate);
            }
            (_, PeerEvent::Estimate(_)) => {}
            (role, PeerEvent::KeyframeRequested { mid, rid }) => {
                crate::local_video::keyframe_requested(&self.shared, (role, mid, rid));
            }
            (Role::Subscriber, PeerEvent::Connected) => self.emit(RoomEvent::Connected),
            (role, PeerEvent::Connected) => debug!(?role, "connected"),
            (_, PeerEvent::Disconnected) => {}
            // str0m gave up on the connection: no ICE restart brings it
            // back.
            (role, PeerEvent::Failed) => {
                return Next::Rejoin(format!("the {role:?} connection failed"));
            }
            (
                Role::Subscriber,
                PeerEvent::MediaAdded {
                    mid,
                    stream_id,
                    track_id,
                    ..
                },
            ) => {
                self.unsubscribe(mid);
                // LiveKit's msid is `PA_participant|TR_track TR_track`.
                let sid = if track_id.starts_with("TR_") {
                    track_id
                } else {
                    stream_id.rsplit('|').next().unwrap_or_default().to_owned()
                };
                self.subscribe(mid, sid);
            }
            (Role::Subscriber, PeerEvent::MediaRemoved { mid }) => self.unsubscribe(mid),
            (Role::Subscriber, PeerEvent::MediaLost { mid }) => {
                if let Some(Media::Video { dropped, .. }) = self
                    .subscribed
                    .get_mut(&mid)
                    .map(|subscribed| &mut subscribed.media)
                {
                    *dropped = true;
                }
            }
            (
                Role::Subscriber,
                PeerEvent::Media {
                    mid,
                    sequence,
                    timestamp,
                    data,
                    video,
                },
            ) => {
                // A full queue means the decoder is behind: drop, as a
                // network would.
                let media = self
                    .subscribed
                    .get_mut(&mid)
                    .map(|subscribed| &mut subscribed.media);
                match (media, video) {
                    (Some(Media::Audio(packets)), None) => {
                        let _ = packets.try_send(Packet {
                            sequence,
                            timestamp,
                            data,
                        });
                    }
                    (Some(Media::Video { frames, dropped }), Some(video)) => {
                        let incoming = Incoming {
                            codec: video.codec,
                            keyframe: video.keyframe,
                            // A dropped frame breaks the stream as a lost
                            // packet does.
                            contiguous: video.contiguous && !*dropped,
                            timestamp,
                            data,
                        };
                        *dropped = frames.try_send(incoming).is_err();
                    }
                    _ => {}
                }
            }
            (Role::Publisher, event) => debug!(?event, "publisher event"),
        }
        Next::Continue
    }

    pub(super) fn subscribe(&mut self, mid: Mid, sid: String) {
        let owner = self
            .participants
            .values()
            .find(|participant| participant.tracks.contains_key(&sid));
        let Some(owner) = owner else {
            self.unresolved.push((mid, sid));
            return;
        };
        let identity = owner.identity.clone();
        let state = owner.tracks[&sid];
        let keys = if state.encrypted {
            let verdict = || Verdict::new(identity.clone(), self.events.clone());
            self.options
                .encryption
                .clone()
                .map(|keys| (keys, verdict()))
        } else {
            None
        };
        let (media, event) = if state.kind == MediaKind::Video {
            let (track, frames) = RemoteVideoTrack::start(
                (sid.clone(), identity.clone(), state.source),
                keys,
                (self.subscriber.commands(), mid),
                Arc::clone(&self.shared.signal),
            );
            let media = Media::Video {
                frames,
                dropped: false,
            };
            (media, RoomEvent::VideoSubscribed { track })
        } else {
            match RemoteAudioTrack::start(
                sid.clone(),
                identity.clone(),
                (state.source, state.stereo),
                keys,
            ) {
                Ok((track, packets)) => {
                    (Media::Audio(packets), RoomEvent::TrackSubscribed { track })
                }
                Err(error) => {
                    warn!(%error, sid, "no decoder for a remote track");
                    return;
                }
            }
        };
        self.subscribed.insert(
            mid,
            Subscribed {
                sid,
                identity,
                media,
            },
        );
        self.emit(event);
    }

    pub(super) fn unsubscribe(&mut self, mid: Mid) {
        self.unresolved.retain(|(unresolved, _)| *unresolved != mid);
        if let Some(gone) = self.subscribed.remove(&mid) {
            self.emit(RoomEvent::TrackUnsubscribed {
                identity: gone.identity,
                sid: gone.sid,
            });
        }
    }
}
