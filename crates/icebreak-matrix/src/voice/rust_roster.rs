//! Who a call on the pure-Rust engine shows, and what each tile shows.
//!
//! MatrixRTC lists everyone with a membership, and a client that crashed
//! keeps its membership until it expires. The SFU lets a lost client go
//! within half a minute, as it would one that left, so a member who was in
//! its room and isn't any more gets no tile; one it hasn't had yet gets
//! [`ABSENT_FOR`] to connect after their membership arrives.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use icebreak_model::{
    picture::Feed,
    voice::{Participant, State},
};
use matrix_rtc_core::RtcIdentityMapper;
use matrix_rtc_livekit::compat::ElementCallCompat;
use matrix_rtc_media::MediaStreamKind;
use tokio::time::Instant;

use super::rust_video::Cameras;
use crate::rust_webrtc::Remote;

/// How long a member may take to join the SFU's room and keep a tile.
pub(super) const ABSENT_FOR: Duration = Duration::from_secs(10);

pub(super) struct Roster {
    identity: RtcIdentityMapper,
    /// Each member's LiveKit identity, by member id.
    identities: HashMap<String, String>,
    /// Since when each remote member has been missing from the SFU's room.
    absent_since: HashMap<String, Instant>,
    /// The members the SFU's room has had.
    seen: HashSet<String>,
}

impl Roster {
    pub(super) fn new() -> Self {
        Self {
            identity: matrix_rtc_livekit::identity_mapper(ElementCallCompat::default()),
            identities: HashMap::new(),
            absent_since: HashMap::new(),
            seen: HashSet::new(),
        }
    }

    /// Follows MatrixRTC's members and the SFU's room. True if a member's
    /// identity came or went.
    pub(super) fn update(
        &mut self,
        people: &[matrix_rtc_media::Participant],
        remote: &Remote,
        now: Instant,
    ) -> bool {
        let identities: HashMap<String, String> = people
            .iter()
            .filter_map(|person| {
                let device = person.device_id.as_deref()?;
                let identity = (self.identity)(&person.user_id, device, &person.member_id);
                Some((person.member_id.clone(), identity))
            })
            .collect();
        let changed = identities != self.identities;
        self.identities = identities;
        let listed = |member: &String| people.iter().any(|person| &person.member_id == member);
        self.absent_since.retain(|member, _| listed(member));
        self.seen.retain(listed);
        for person in people.iter().filter(|person| !person.is_local) {
            // Without a device, nothing names their identity: they show.
            let present = self
                .identities
                .get(&person.member_id)
                .is_none_or(|identity| remote.is_present(identity));
            if present {
                self.absent_since.remove(&person.member_id);
                self.seen.insert(person.member_id.clone());
            } else {
                self.absent_since
                    .entry(person.member_id.clone())
                    .or_insert(now);
            }
        }
        changed
    }

    /// Member ids by LiveKit identity, for the cameras' constraints.
    pub(super) fn members(&self) -> HashMap<String, String> {
        self.identities
            .iter()
            .map(|(member, identity)| (identity.clone(), member.clone()))
            .collect()
    }

    pub(super) fn identity(&self, member: &str) -> Option<&str> {
        self.identities.get(member).map(String::as_str)
    }

    /// Whether `member` keeps a tile at `now`: in the SFU's room, or not
    /// there yet for long.
    fn shows(&self, member: &str, now: Instant) -> bool {
        self.absent_since.get(member).is_none_or(|since| {
            !self.seen.contains(member) && now.duration_since(*since) < ABSENT_FOR
        })
    }

    /// When the next member still connecting loses their tile, if one will.
    pub(super) fn next_departure(&self, now: Instant) -> Option<Instant> {
        self.absent_since
            .iter()
            .filter(|(member, _)| !self.seen.contains(*member))
            .map(|(_, since)| *since + ABSENT_FOR)
            .filter(|at| *at > now)
            .min()
    }

    /// The tiles, local first.
    pub(super) fn participants(
        &self,
        people: &[matrix_rtc_media::Participant],
        state: &State,
        speaking: &HashSet<String>,
        (cameras, remote): (&Cameras, &Remote),
        now: Instant,
    ) -> Vec<Participant> {
        let mut participants: Vec<Participant> = people
            .iter()
            .filter(|person| person.is_local || self.shows(&person.member_id, now))
            .map(|person| Participant {
                id: person.member_id.clone(),
                user: person.user_id.clone(),
                person: person.user_id.clone(),
                local: person.is_local,
                muted: if person.is_local {
                    state.muted
                } else {
                    person
                        .streams
                        .iter()
                        .filter(|stream| stream.kind == MediaStreamKind::Microphone)
                        .all(|stream| stream.muted)
                },
                deafened: person.is_local && state.deafened,
                server_muted: false,
                speaking_blocked: false,
                server_deafened: false,
                speaking: speaking.contains(&person.member_id),
                connected: person.is_local || !self.absent_since.contains_key(&person.member_id),
                problem: None,
                avatar: None,
                // Shared, whether or not it's watched.
                streaming: !person.is_local
                    && self.identity(&person.member_id).is_some_and(|identity| {
                        remote.is_published(identity, MediaStreamKind::ScreenShare)
                    }),
                video: self.camera(person, cameras),
            })
            .collect();
        participants.sort_by(|a, b| {
            b.local
                .cmp(&a.local)
                .then_with(|| a.user.cmp(&b.user))
                .then_with(|| a.id.cmp(&b.id))
        });
        participants
    }

    /// What `person`'s tile shows: their camera, while they film. A muted
    /// camera's tile shows the avatar: its buffers go, and the server stops
    /// sending it.
    fn camera(&self, person: &matrix_rtc_media::Participant, cameras: &Cameras) -> Option<Feed> {
        if person.is_local {
            return None;
        }
        let feed = cameras.feed(self.identity(&person.member_id)?)?;
        let filmed = person
            .streams
            .iter()
            .any(|stream| stream.kind == MediaStreamKind::Camera && !stream.muted);
        if !filmed {
            feed.show_at(None);
        }
        filmed.then(|| feed.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(id: &str, local: bool) -> matrix_rtc_media::Participant {
        matrix_rtc_media::Participant {
            member_id: id.to_owned(),
            user_id: format!("@{id}:example.org"),
            device_id: Some(format!("{id}-device")),
            is_local: local,
            reachable: true,
            streams: Vec::new(),
            hand_raised_at_ms: None,
            joined_at_ms: None,
        }
    }

    #[test]
    fn a_member_the_sfu_lost_loses_their_tile() {
        let mut roster = Roster::new();
        let remote = Remote::default();
        let people = [member("alice", true), member("bob", false)];
        let start = Instant::now();
        roster.update(&people, &remote, start);
        let shown = |roster: &Roster, at| {
            roster
                .participants(
                    &people,
                    &State::default(),
                    &HashSet::new(),
                    (&Cameras::new(remote.clone()), &remote),
                    at,
                )
                .into_iter()
                .map(|participant| (participant.id, participant.connected))
                .collect::<Vec<_>>()
        };
        // Joining: shown, not connected yet.
        assert_eq!(
            shown(&roster, start),
            [("alice".to_owned(), true), ("bob".to_owned(), false)]
        );
        assert_eq!(roster.next_departure(start), Some(start + ABSENT_FOR));
        let bob = roster.identity("bob").unwrap().to_owned();
        remote.joined(&bob);
        let later = start + Duration::from_secs(5);
        roster.update(&people, &remote, later);
        assert_eq!(roster.next_departure(later), None);
        assert_eq!(
            shown(&roster, start + ABSENT_FOR * 2),
            [("alice".to_owned(), true), ("bob".to_owned(), true)]
        );
        // His client crashed: the SFU let him go, his membership stays.
        remote.left(&bob);
        let crashed = start + Duration::from_secs(30);
        roster.update(&people, &remote, crashed);
        assert_eq!(shown(&roster, crashed), [("alice".to_owned(), true)]);
        assert_eq!(roster.next_departure(crashed), None);
        // Bob's membership without his client ever connecting goes later.
        let mut roster = Roster::new();
        roster.update(&people, &Remote::default(), start);
        assert_eq!(
            shown(&roster, start + ABSENT_FOR - Duration::from_millis(1)).len(),
            2
        );
        assert_eq!(shown(&roster, start + ABSENT_FOR).len(), 1);
    }
}
