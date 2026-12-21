//! What the account offers the voice thread: its calls, which hold the
//! session's store while one runs, and the thread as the account drives it
//! while it signs in and out.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use icebreak_model::{network::Network, voice};
use icebreak_protocol::backend::{
    CallContext, CallProvider, CallRegistry, LocalBoxFuture, VoiceHandle,
};

use crate::session::SessionLease;

/// What the account asks of the voice thread while it signs in and out,
/// recovers its keys and checks its trust.
pub trait VoiceControl {
    /// Sends `command` to the thread, which says whether it is still running.
    fn command(&self, command: voice::Command) -> bool;
    /// Whether a call is joined or joining.
    fn active(&self) -> bool;
    /// Stops offering the account's calls: leaves the one it's in, and
    /// waits until the thread lets go of the session's store.
    fn stop(&mut self) -> impl Future<Output = ()>;
    /// Offers the account's calls again after `stop`, as after a failed
    /// sign-out.
    fn restart(&mut self, session: SessionLease);
}

/// The account's Matrix calls, joined with its session.
pub struct MatrixCalls(pub SessionLease);

impl CallProvider for MatrixCalls {
    fn owns(&self, room: &str) -> bool {
        Network::of(room) == Network::Matrix
    }

    fn call<'a>(
        &'a self,
        room: &'a str,
        context: CallContext<'a>,
    ) -> LocalBoxFuture<'a, anyhow::Result<()>> {
        Box::pin(crate::voice::call(
            &self.0,
            room.to_owned(),
            context.state,
            context.commands,
            context.snapshots,
            context.remembered,
        ))
    }

    fn leave_stale(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(crate::voice::leave_stale(&self.0))
    }
}

/// The voice thread as the account drives it, with its calls offered in
/// the registry until it stops; dropped, it withdraws them.
pub struct MatrixVoice {
    voice: VoiceHandle,
    calls: CallRegistry,
    offered: Option<Arc<dyn CallProvider>>,
}

/// How long a sign-out waits for the thread to let go of the session's
/// store after its call ended: the call's departure is bounded well below.
const RELEASE: Duration = Duration::from_secs(10);

impl MatrixVoice {
    pub fn new(voice: VoiceHandle, calls: CallRegistry, session: SessionLease) -> Self {
        let mut control = Self {
            voice,
            calls,
            offered: None,
        };
        control.restart(session);
        control
    }
}

impl VoiceControl for MatrixVoice {
    fn command(&self, command: voice::Command) -> bool {
        self.voice.command(command)
    }

    fn active(&self) -> bool {
        self.voice.active()
    }

    async fn stop(&mut self) {
        let Some(offered) = self.offered.take() else {
            return;
        };
        self.calls.remove(&offered);
        if self.voice.room().is_some_and(|room| offered.owns(&room)) {
            self.voice.command(voice::Command::Leave);
            self.voice.idle().await;
        }
        // A stale-call sweep may still hold it a moment.
        let deadline = Instant::now() + RELEASE;
        while Arc::strong_count(&offered) > 1 && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn restart(&mut self, session: SessionLease) {
        let offered: Arc<dyn CallProvider> = Arc::new(MatrixCalls(session));
        self.calls.add(offered.clone());
        self.offered = Some(offered);
    }
}

impl Drop for MatrixVoice {
    fn drop(&mut self) {
        if let Some(offered) = self.offered.take() {
            self.calls.remove(&offered);
        }
    }
}
