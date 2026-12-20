//! Resuming a session after the signal connection or a peer connection
//! broke, as LiveKit's own clients do: the same participant keeps its
//! tracks and subscriptions, and only the transport is rebuilt.
//!
//! One attempt reconnects the signal WebSocket with `reconnect=1`, reports
//! the session's state (`SyncState`: the subscriber's last offer and answer,
//! the published tracks), restarts the publisher's ICE with a new offer, and
//! waits for both peer connections. The server restarts the subscriber's
//! ICE itself, with a new offer the engine answers as usual. Requests other
//! than offers, answers and candidates wait in the signal client's queue
//! until the attempt succeeds.

use std::sync::Arc;
use std::time::Duration;

use livekit_protocol as proto;
use proto::signal_request::Message as Request;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use crate::Error;
use crate::room::{Shared, lock};

/// The wait before each attempt, as LiveKit's clients back off.
const ATTEMPTS: [Duration; 5] = [
    Duration::ZERO,
    Duration::from_millis(300),
    Duration::from_millis(1200),
    Duration::from_millis(2700),
    Duration::from_millis(4800),
];

/// How long a restarted peer connection gets to connect again.
const PEER_TIMEOUT: Duration = Duration::from_secs(15);

/// A running resume, stopped when dropped.
pub(crate) struct Resuming(JoinHandle<Result<(), String>>);

impl Resuming {
    /// Starts resuming. `subscriber` follows the subscriber's ICE state.
    pub(crate) fn start(shared: Arc<Shared>, subscriber: watch::Receiver<bool>) -> Self {
        Self::spawn(resume(shared, subscriber))
    }

    /// Runs another recovery, such as publishing again after rejoining, the
    /// same way.
    pub(crate) fn spawn(
        recovery: impl Future<Output = Result<(), String>> + Send + 'static,
    ) -> Self {
        Self(tokio::spawn(recovery))
    }

    /// How it ended: `Err` with a reason when the session is lost.
    pub(crate) async fn outcome(&mut self) -> Result<(), String> {
        match (&mut self.0).await {
            Ok(outcome) => outcome,
            Err(_) => Err("the resume stopped".to_owned()),
        }
    }
}

impl Drop for Resuming {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn resume(shared: Arc<Shared>, subscriber: watch::Receiver<bool>) -> Result<(), String> {
    let mut failure = String::new();
    for (attempt, wait) in ATTEMPTS.into_iter().enumerate() {
        tokio::time::sleep(wait).await;
        if shared.closed() {
            return Err("the room closed".to_owned());
        }
        match try_resume(&shared, subscriber.clone()).await {
            Ok(()) => {
                info!(attempt, "session resumed");
                return Ok(());
            }
            // A peer connection that has stopped never comes back: only
            // joining again helps, so there's no point trying again.
            Err(Error::Closed) => {
                warn!(
                    attempt,
                    "a peer connection is gone; the session can't resume"
                );
                return Err("a peer connection is gone".to_owned());
            }
            Err(error) => {
                warn!(attempt, %error, "couldn't resume the session");
                failure = error.to_string();
            }
        }
    }
    Err(format!("couldn't resume the session: {failure}"))
}

async fn try_resume(shared: &Shared, subscriber: watch::Receiver<bool>) -> Result<(), Error> {
    let reconnected = shared.signal.restart().await?;
    debug!(?reconnected, "signal reconnected");
    shared
        .signal
        .send(Request::SyncState(sync_state(shared)))
        .await;
    let published = shared.has_published();
    if published {
        shared.restart_ice().await?;
    }
    connected(subscriber).await?;
    if published {
        connected(shared.publisher.ice()).await?;
    }
    if !shared.signal.is_connected().await {
        return Err(Error::Protocol(
            "the signal connection dropped again".to_owned(),
        ));
    }
    shared.signal.set_reconnected().await;
    Ok(())
}

/// Waits for a peer's ICE to connect.
async fn connected(mut ice: watch::Receiver<bool>) -> Result<(), Error> {
    match tokio::time::timeout(PEER_TIMEOUT, ice.wait_for(|connected| *connected)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(_)) => Err(Error::Closed),
        Err(_) => Err(Error::Protocol(
            "a peer connection didn't reconnect in time".to_owned(),
        )),
    }
}

/// The session as this side has it: the subscriber's last negotiation, the
/// published tracks, and which tracks it wants. With auto-subscribe on it
/// wants every track but those it declined, and with it off none.
fn sync_state(shared: &Shared) -> proto::SyncState {
    let description = |r#type: &str, sdp: String| proto::SessionDescription {
        r#type: r#type.to_owned(),
        sdp,
        id: 0,
        mid_to_track_id: Default::default(),
    };
    let (offer, answer) = lock(&shared.subscriber_sdp).clone().unzip();
    proto::SyncState {
        offer: offer.map(|sdp| description("offer", sdp)),
        answer: answer.map(|sdp| description("answer", sdp)),
        subscription: Some(proto::UpdateSubscription {
            track_sids: if shared.auto_subscribe {
                lock(&shared.declined).iter().cloned().collect()
            } else {
                Vec::new()
            },
            subscribe: !shared.auto_subscribe,
            participant_tracks: Vec::new(),
        }),
        publish_tracks: lock(&shared.tracks)
            .iter()
            .map(|(_, published)| published.clone())
            .collect(),
        ..Default::default()
    }
}
