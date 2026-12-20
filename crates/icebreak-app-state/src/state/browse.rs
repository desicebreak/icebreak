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

/// A channel or a category's heading in Browse Channels.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BrowsedChannel {
    /// Its room id.
    pub id: String,
    pub name: String,
    /// What the channel is for, its first line as plain text, with whom and
    /// what it mentions by name.
    pub topic: String,
    pub kind: BrowsedKind,
    /// Its box is ticked, or a category's switch on.
    pub followed: bool,
    /// Followed through its category, which only unfollowing the category
    /// changes.
    pub by_category: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BrowsedKind {
    Category,
    #[default]
    Text,
    Announcement,
    Forum,
    Voice,
}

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
