//! What the account offers the voice thread: its calls, which hold the
//! session's store while one runs.

use icebreak_model::network::Network;
use icebreak_protocol::backend::{CallContext, CallProvider, LocalBoxFuture};

use crate::session::SessionLease;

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
