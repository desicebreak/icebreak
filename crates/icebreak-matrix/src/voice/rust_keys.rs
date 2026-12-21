//! Why someone in a call on the pure-Rust engine may not hear this account,
//! or it them, as the libwebrtc engine tells: their device isn't trusted
//! (`connected::device_problem`), their frames don't decrypt with the key
//! that came, or their media key hasn't arrived once the usual exchange
//! should have brought it.

use std::collections::{HashMap, HashSet};

use matrix_rtc_livekit::Call;
use matrix_rtc_media::{FrameEncryptionState, Participant as Member};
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
    /// Members whose frames the key they sent doesn't decrypt.
    undecryptable: HashSet<String>,
    /// Since when each member's frames have named a key that isn't here.
    missing: HashMap<String, Instant>,
}

impl KeyProblems {
    /// Follows who is in the call, checking a newcomer's device.
    pub(super) async fn update(&mut self, client: &Client, people: &[Member], now: Instant) {
        let here = |member: &String| people.iter().any(|person| &person.member_id == member);
        self.seen.retain(|member, _| here(member));
        self.devices.retain(|member, _| here(member));
        self.undecryptable.retain(here);
        self.missing.retain(|member, _| here(member));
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

    /// Takes how a member's frames decrypt, as the transport reports it.
    pub(super) fn verdict(&mut self, member: String, state: FrameEncryptionState, now: Instant) {
        match state {
            FrameEncryptionState::Ok => {
                self.missing.remove(&member);
                if self.undecryptable.remove(&member) {
                    tracing::info!(%member, "participant media decrypts again");
                }
            }
            FrameEncryptionState::MissingKey => {
                self.missing.entry(member).or_insert(now);
            }
            _ => {
                tracing::warn!(%member, ?state, "participant media cannot be decrypted");
                self.missing.remove(&member);
                self.undecryptable.insert(member);
            }
        }
    }

    /// Marks each participant's problem, and the first as the call's
    /// warning.
    pub(super) fn mark(&self, call: &Call, roster: &Roster, state: &mut State, now: Instant) {
        for person in state.participants.iter_mut().filter(|person| !person.local) {
            let keyless = || {
                person.connected
                    && roster
                        .identity(&person.id)
                        .is_some_and(|identity| !call.imported_key_for(identity))
            };
            person.problem = self.problem(&person.id, now, keyless).map(str::to_owned);
        }
        state.warning = state.participants.iter().find_map(|person| {
            person
                .problem
                .as_ref()
                .map(|problem| format!("{}: {problem}", person.user))
        });
    }

    /// Why `member` may not be heard, if anything is known to be wrong:
    /// their device, frames that don't decrypt, or a key that hasn't come,
    /// by their frames' word or, past the grace, `keyless`'s.
    fn problem(
        &self,
        member: &str,
        now: Instant,
        keyless: impl FnOnce() -> bool,
    ) -> Option<&'static str> {
        let past_grace = |since: Option<&Instant>| {
            since.is_some_and(|since| now.duration_since(*since) >= KEY_GRACE)
        };
        let settled = past_grace(self.seen.get(member));
        match self.devices.get(member).copied().flatten() {
            Some(problem) if settled => Some(problem),
            _ if self.undecryptable.contains(member) => {
                Some("Their audio can't be decrypted. They may need to rejoin.")
            }
            _ if past_grace(self.missing.get(member)) || (settled && keyless()) => {
                Some("Their audio key hasn't arrived, so you can't hear them yet.")
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn frames_that_dont_decrypt_warn_at_once_and_clear_when_they_do() {
        let start = Instant::now();
        let mut keys = KeyProblems::default();
        keys.seen.insert("bob".into(), start);
        let problem = |keys: &KeyProblems, at| keys.problem("bob", at, || false);
        assert_eq!(problem(&keys, start), None);

        keys.verdict("bob".into(), FrameEncryptionState::DecryptionFailed, start);
        assert_eq!(
            problem(&keys, start),
            Some("Their audio can't be decrypted. They may need to rejoin.")
        );
        keys.verdict("bob".into(), FrameEncryptionState::Ok, start);
        assert_eq!(problem(&keys, start), None);
    }

    #[test]
    fn a_missing_key_warns_once_the_exchange_had_its_time() {
        let start = Instant::now();
        let mut keys = KeyProblems::default();
        keys.seen.insert("bob".into(), start);
        keys.verdict("bob".into(), FrameEncryptionState::MissingKey, start);
        let later = start + KEY_GRACE / 2;
        keys.verdict("bob".into(), FrameEncryptionState::MissingKey, later);
        assert_eq!(keys.problem("bob", later, || false), None);
        let past = start + KEY_GRACE + Duration::from_millis(1);
        assert_eq!(
            keys.problem("bob", past, || false),
            Some("Their audio key hasn't arrived, so you can't hear them yet."),
            "the grace runs from the first missing key"
        );
        keys.verdict("bob".into(), FrameEncryptionState::Ok, past);
        assert_eq!(keys.problem("bob", past, || false), None);
    }

    #[test]
    fn an_untrusted_device_comes_first() {
        let start = Instant::now();
        let mut keys = KeyProblems::default();
        keys.seen.insert("bob".into(), start);
        keys.devices
            .insert("bob".into(), Some("Unverified device."));
        keys.verdict("bob".into(), FrameEncryptionState::DecryptionFailed, start);
        let past = start + KEY_GRACE;
        assert_eq!(
            keys.problem("bob", past, || true),
            Some("Unverified device.")
        );
    }
}
