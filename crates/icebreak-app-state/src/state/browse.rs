//! Discord's Browse Channels for a Community server: every channel this
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;

/// Browse Channels on screen, for the server navigated to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BrowseChannels {
    /// The server's id.
    pub server: String,
    /// Channels outside any category first, then each category's heading
    /// and its channels, in Discord's order.
    pub rows: Vec<BrowsedChannel>,
}

pub use icebreak_model::chat::{BrowsedChannel, BrowsedKind};

impl AppState {
    /// Whether a server's channel list opens Browse Channels: a Community
    /// server's, while Discord is connected.
    pub fn offers_browse(&self, server: &str) -> bool {
        self.discord().online
            && self
                .servers
                .iter()
                .any(|known| known.id == server && known.community)
    }
}
