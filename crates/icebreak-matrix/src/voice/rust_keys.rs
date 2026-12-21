//! Why someone in a call on the pure-Rust engine may not hear this account,
//! or it them, as the libwebrtc engine tells: their device isn't trusted
//! (`connected::device_problem`), or their media key hasn't arrived once
//! the usual exchange should have brought it.

use std::collections::HashMap;

use matrix_rtc_livekit::Call;
use matrix_rtc_media::Participant as Member;
use matrix_sdk::Client;
use tokio::time::Instant;

use super::connected::{KEY_GRACE, device_problem};
use super::rust_roster::Roster;
use icebreak_model::voice::State;

#[derive(Default)]
pub(super) struct KeyProblems {
    /// When each member was first seen: keys wait out the exchange.
    seen: HashMap<String, Instant>,
    /// Each member's device trust, checked again now and then.
    devices: HashMap<String, Option<&'static str>>,
}

impl KeyProblems {
    /// Follows who is in the call, checking a newcomer's device.
    pub(super) async fn update(&mut self, client: &Client, people: &[Member], now: Instant) {
        let here = |member: &String| people.iter().any(|person| &person.member_id == member);
        self.seen.retain(|member, _| here(member));
        self.devices.retain(|member, _| here(member));
        for person in people.iter().filter(|person| !person.is_local) {
            self.seen.entry(person.member_id.clone()).or_insert(now);
            if !self.devices.contains_key(&person.member_id) {
                let problem = device_problem(client, person).await;
                self.devices.insert(person.member_id.clone(), problem);
            }
        }
    }

    /// Checks every device again, as trust can change during a call.
    pub(super) fn recheck(&mut self) {
        self.devices.clear();
    }

    /// Marks each participant's problem, and the first as the call's
    /// warning.
    pub(super) fn mark(&self, call: &Call, roster: &Roster, state: &mut State, now: Instant) {
        for person in state.participants.iter_mut().filter(|person| !person.local) {
            let settled = self
                .seen
                .get(&person.id)
                .is_some_and(|since| now.duration_since(*since) >= KEY_GRACE);
            let device = self.devices.get(&person.id).copied().flatten();
            let keyless = || {
                person.connected
                    && roster
                        .identity(&person.id)
                        .is_some_and(|identity| !call.imported_key_for(identity))
            };
            let problem = match device {
                Some(problem) if settled => Some(problem),
                _ if settled && keyless() => {
                    Some("Their audio key hasn't arrived, so you can't hear them yet.")
                }
                _ => None,
            };
            person.problem = problem.map(str::to_owned);
        }
        state.warning = state.participants.iter().find_map(|person| {
            person
                .problem
                .as_ref()
                .map(|problem| format!("{}: {problem}", person.user))
        });
    }
}
