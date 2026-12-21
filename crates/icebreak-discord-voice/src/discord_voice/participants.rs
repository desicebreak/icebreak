//! Who is in a call, as the UI lists them.

use icebreak_discord_api::service::Snapshot;

use crate::discord_video::Watching as Cameras;
use icebreak_model::voice::{Participant, SharePhase, State};

/// Everyone in the Discord voice channel, this account first, with a feed
/// for each camera on: this account's `own`, and the others' from
/// `cameras`, which keeps one for each who films.
#[allow(
    clippy::too_many_arguments,
    reason = "each says something about a different person"
)]
pub(super) fn discord_participants(
    snapshot: &Snapshot,
    channel: &str,
    me: &str,
    state: &State,
    speaking: &[u64],
    talking: bool,
    own: Option<&icebreak_model::picture::Feed>,
    cameras: &Cameras,
) -> Vec<Participant> {
    let members = snapshot.voice.get(channel).into_iter().flatten();
    let filming: Vec<u64> = members
        .clone()
        .filter(|member| member.video && member.user_id != me)
        .filter_map(|member| member.user_id.parse().ok())
        .collect();
    cameras.film(&filming);
    let mut participants: Vec<Participant> = members
        .map(|member| {
            let local = member.user_id == me;
            let video = if local {
                own.cloned()
            } else {
                member
                    .user_id
                    .parse()
                    .ok()
                    .and_then(|user| cameras.feed(user))
            };
            Participant {
                id: member.user_id.clone(),
                user: member.name.clone(),
                person: member.user_id.clone(),
                local,
                muted: if local {
                    state.muted || member.server_muted
                } else {
                    member.muted
                },
                deafened: if local {
                    state.deafened || member.server_deafened
                } else {
                    member.deafened
                },
                server_muted: member.server_muted,
                speaking_blocked: member.speaking_blocked,
                server_deafened: member.server_deafened,
                speaking: !member.speaking_blocked
                    && if local {
                        talking && !state.muted
                    } else {
                        member
                            .user_id
                            .parse()
                            .is_ok_and(|user: u64| speaking.contains(&user))
                    },
                connected: true,
                problem: None,
                avatar: Some(member.avatar.clone()),
                // This account's own stream is live once its worker reports
                // it, before Discord's voice state says so, if it does.
                streaming: member.streaming
                    || (local
                        && state
                            .sharing
                            .as_ref()
                            .is_some_and(|sharing| sharing.phase == SharePhase::Live)),
                video,
            }
        })
        .collect();
    // Those a DM call rings, until they answer or it stops ringing them.
    let ringing = snapshot
        .conversations
        .iter()
        .find(|conversation| conversation.id == channel)
        .map_or(&[][..], |conversation| conversation.ringing.as_slice());
    for member in ringing {
        if member.user_id != me
            && !participants
                .iter()
                .any(|person| person.id == member.user_id)
        {
            participants.push(Participant {
                id: member.user_id.clone(),
                user: member.name.clone(),
                person: member.user_id.clone(),
                local: false,
                muted: false,
                deafened: false,
                server_muted: false,
                speaking_blocked: false,
                server_deafened: false,
                speaking: false,
                connected: false,
                problem: Some("Calling...".into()),
                avatar: Some(member.avatar.clone()),
                streaming: false,
                video: None,
            });
        }
    }
    participants.sort_by_key(|person| std::cmp::Reverse(person.local));
    participants
}
