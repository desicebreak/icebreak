//! What a published snapshot marks on each server for this account (see
//! [`icebreak_discord_proto::marked`]), kept so unchanged servers and marks are shared.

use std::sync::Arc;

use icebreak_discord_proto::{marked::MarkedServer, ready::Server};

/// A server as a snapshot published it: made from `source`, for an account
/// timed out there until `timeout`.
pub(super) struct Published {
    pub(super) source: Arc<Server>,
    pub(super) timeout: Option<u64>,
    /// `source`, or while a timeout lasts a copy of it that carries the
    /// timeout, with its marks.
    pub(super) listed: MarkedServer,
}
