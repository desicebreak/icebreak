//! Whether each track's frames encrypt or decrypt, told to the room when it
//! changes, as LiveKit's frame cryptor tells: per participant, `Ok` once
//! frames go through again.

use std::sync::atomic::{AtomicU8, Ordering};

use tokio::sync::mpsc;

use crate::room::RoomEvent;

/// How a track's frames fare with its participant's keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncryptionState {
    /// Frames encrypt, or decrypt.
    Ok,
    /// Frames name a key index there is no key for: the participant's key
    /// hasn't arrived, or for our own, isn't set yet.
    MissingKey,
    /// The key at the index frames name doesn't decrypt them.
    DecryptionFailed,
    /// Our own frames didn't encrypt, so nothing of them is sent.
    EncryptionFailed,
}

/// One track's cryptor, which reports its state when it changes.
pub(crate) struct Verdict {
    identity: String,
    /// The last state reported, as `EncryptionState as u8 + 1`; 0 for none.
    last: AtomicU8,
    events: mpsc::UnboundedSender<RoomEvent>,
}

impl Verdict {
    pub(crate) fn new(identity: String, events: mpsc::UnboundedSender<RoomEvent>) -> Self {
        Self {
            identity,
            last: AtomicU8::new(0),
            events,
        }
    }

    /// Reports how a frame fared, if not as the last did.
    pub(crate) fn report<T>(&self, result: &Result<T, EncryptionState>) {
        let state = match result {
            Ok(_) => EncryptionState::Ok,
            Err(state) => *state,
        };
        let code = state as u8 + 1;
        if self.last.swap(code, Ordering::Relaxed) != code {
            let _ = self.events.send(RoomEvent::EncryptionState {
                identity: self.identity.clone(),
                state,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_only_changes() {
        let (events, mut received) = mpsc::unbounded_channel();
        let verdict = Verdict::new("alice".into(), events);
        let results: [Result<(), EncryptionState>; 5] = [
            Err(EncryptionState::MissingKey),
            Err(EncryptionState::MissingKey),
            Ok(()),
            Ok(()),
            Err(EncryptionState::DecryptionFailed),
        ];
        for result in &results {
            verdict.report(result);
        }
        let mut states = Vec::new();
        while let Ok(RoomEvent::EncryptionState { identity, state }) = received.try_recv() {
            assert_eq!(identity, "alice");
            states.push(state);
        }
        assert_eq!(
            states,
            [
                EncryptionState::MissingKey,
                EncryptionState::Ok,
                EncryptionState::DecryptionFailed
            ]
        );
    }
}
