//! When the member list's Activity panel asks for its feed, and for who of it
//! (the behaviour is in the conversation area; this file holds the types)

use std::sync::Arc;

/// How long without input counts as idle for the feed, in milliseconds.
pub const FEED_IDLE_MS: u64 = 15 * 60 * 1000;

/// Where the feed's asking stands.
pub struct FeedAsks {
    /// The feed may have changed since it was last asked for.
    pub due: bool,
    pub fetching: bool,
    /// A feed came, even an empty one.
    pub held: bool,
    pub focused: bool,
    /// When the last input was, once there's been none for a while.
    pub quiet_since: Option<u64>,
    /// The room whose people were asked for from this feed.
    pub people_asked: Option<String>,
    /// Who may show in the conversation on its way, until it shows.
    pub ahead: Option<(String, Arc<[icebreak_model::chat::FeedPerson]>)>,
}

impl Default for FeedAsks {
    fn default() -> Self {
        Self {
            due: true,
            fetching: false,
            held: false,
            focused: true,
            quiet_since: None,
            people_asked: None,
            ahead: None,
        }
    }
}
