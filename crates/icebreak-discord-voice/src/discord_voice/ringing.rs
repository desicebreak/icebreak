//! Ringing the others for a DM call this account starts, and the ringback
//! heard while they haven't come.

use std::{future::Future, pin::Pin, time::Duration};

use anyhow::Result;

use super::{LOG, alone, session::CallSession};
use icebreak_audio::ring::{Ringer, Tone};

/// Ringing the others for a DM call this account started: whether Discord
/// let it ring them.
pub(super) type Ringing = Option<Pin<Box<dyn Future<Output = Result<bool>> + Send>>>;

/// Whether ringing worked, or never while nothing is being rung.
pub(super) async fn rung(ringing: &mut Ringing) -> Result<bool> {
    match ringing {
        Some(ringing) => ringing.await,
        None => std::future::pending().await,
    }
}

impl CallSession<'_> {
    /// Starting a DM call, rather than joining one, rings the others, once
    /// Discord has the call: it rings only in one.
    pub(super) fn ring_others(&mut self) {
        if self.in_dm() && alone(&self.discord_states.borrow(), &self.channel, &self.me) {
            let (discord, channel) = (self.discord.clone(), self.channel.clone());
            self.ringing = Some(Box::pin(async move {
                let mut states = discord.snapshots();
                let started = states.wait_for(|snapshot| {
                    snapshot
                        .conversations
                        .iter()
                        .any(|found| found.id == channel && found.call)
                });
                if tokio::time::timeout(Duration::from_secs(5), started)
                    .await
                    .is_err()
                {
                    tracing::warn!(target: LOG, "Discord hasn't reported the DM call; ringing anyway");
                }
                discord.ring(&channel).await
            }));
        }
    }

    /// Whether Discord rang them: the call says so while nobody came.
    pub(super) fn on_rung(&mut self, result: Result<bool>) {
        self.ringing = None;
        let warning = match result {
            Ok(true) => None,
            Ok(false) => Some(format!(
                "Discord doesn't let you ring {}. They'll see the call when they open the DM.",
                self.state.name
            )),
            Err(error) => {
                tracing::warn!(target: LOG, error = format!("{error:#}"), "could not ring the DM call");
                Some(format!("Discord didn't ring them: {error}"))
            }
        };
        if warning.is_some() && alone(&self.discord_states.borrow(), &self.channel, &self.me) {
            self.unrung = true;
            self.state.warning = warning;
            self.send_state();
        }
    }

    /// Clears the warning that Discord didn't ring them once someone came,
    /// and plays the ringback while those rung haven't.
    pub(super) fn ring_back(&mut self) {
        if self.unrung && !alone(&self.discord_states.borrow(), &self.channel, &self.me) {
            self.unrung = false;
            self.state.warning = None;
            self.send_state();
        }
        let calling = self.in_dm()
            && !self.state.deafened
            && alone(&self.discord_states.borrow(), &self.channel, &self.me)
            && self
                .state
                .participants
                .iter()
                .any(|person| !person.connected);
        if calling != self.ringback.is_some() {
            self.ringback = calling
                .then(|| Ringer::start(Tone::Outgoing, self.state.speaker.as_deref()))
                .and_then(|started| {
                    started
                        .inspect_err(|error| tracing::warn!(target: LOG, %error, "could not play the ringback"))
                        .ok()
                });
        }
    }
}
