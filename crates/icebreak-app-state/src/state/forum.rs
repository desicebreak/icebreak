//! A Discord forum, which shows its posts in place of messages, as Discord's
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
use icebreak_model::chat::ShownEmoji;
use icebreak_model::chat::{ForumTag, ListedThread, PostStarter};
use std::collections::HashMap;
use threads::ThreadList;

/// How many cards want their first messages at first, and how many more
/// each time the list scrolls near its end: a page.
pub const CARDS: usize = 25;
/// How many posts' first messages one request asks for, as Discord's client
/// asks for them.
pub const STARTERS_PER_ASK: usize = 10;

/// The forum on screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForumView {
    /// Its archived posts and a search, as a channel's list of threads keeps
    /// them, and the tags they're filtered by.
    pub list: ThreadList,
    /// Its posts sort by when they were made, rather than by their latest
    /// message.
    pub by_creation: bool,
    /// Its posts show as a gallery, rather than a list (a media channel's
    /// always do).
    pub gallery: bool,
    /// Posts' first messages, by room id; none where it was deleted.
    pub starters: HashMap<String, Option<PostStarter>>,
    /// Posts whose first messages are on their way.
    pub asking: Vec<String>,
    /// Asking failed: it waits for the list to scroll before asking again.
    pub stalled: bool,
    /// How many cards, from the top, want their first messages.
    pub shown: usize,
    /// The last message read here when it opened, a snowflake: posts made
    /// after it, which this account never opened, are new.
    pub read: u64,
}

/// A forum's posts as it shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ForumPosts {
    /// Its active posts, pinned ones first, then by their latest message,
    /// or by when they were made, as the forum sorts them.
    pub active: Vec<ForumPost>,
    /// Older, archived ones, in the same order.
    pub older: Vec<ForumPost>,
    /// What a search of their titles found, while one shows: `None` while
    /// it's on its way, or why it failed.
    pub found: Option<Option<Result<Vec<ForumPost>, String>>>,
}

/// A post as its card shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ForumPost {
    pub thread: ListedThread,
    /// Its tags, in the forum's order.
    pub tags: Vec<ForumTag>,
    /// Its first message: `None` until it comes, `Some(None)` when it was
    /// deleted.
    pub starter: Option<Option<PostStarter>>,
    /// Made since the forum was last read, and never opened.
    pub new: bool,
}

/// What a forum says of its posts, besides them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForumInfo {
    pub tags: Vec<ForumTag>,
    pub by_creation: bool,
    /// Its posts show as a gallery by default; a media channel's always do.
    pub gallery: bool,
    /// A media channel, which has no list view.
    pub media: bool,
    /// Filtering by tags keeps the posts with all of them, not some.
    pub match_all: bool,
    /// A post must take one of its tags.
    pub require_tag: bool,
    /// The emoji a post without reactions offers.
    pub reaction: Option<ShownEmoji>,
}

impl ForumView {
    /// Search and archive pages keep their own copies of posts. A deletion
    /// must not leave a card behind when the live thread disappears.
    pub fn post_saved(&mut self, ask: &ChannelAsk) -> Vec<Effect> {
        let room = match ask {
            ChannelAsk::Delete(room) => {
                self.starters.remove(room);
                self.list.archived.retain(|post| &post.room != room);
                room
            }
            ChannelAsk::EditThread(room)
            | ChannelAsk::EditThreadTags(room)
            | ChannelAsk::ArchiveThread { room, .. } => room,
            _ => return vec![],
        };
        if let Some(search) = &self.list.search
            && let Some(Ok(found)) = &search.found
            && found.iter().any(|post| &post.room == room)
        {
            // A title or tag change can remove a post from the results.
            return self.list.search(search.query.clone());
        }
        vec![]
    }

    /// The tags its posts are filtered by, in the order picked.
    pub fn tags(&self) -> &[String] {
        &self.list.tags
    }

    /// A page of posts, or first messages, is on its way.
    pub fn loading(&self) -> bool {
        self.list.loading || !self.asking.is_empty()
    }

    /// Scrolling further wants more: of `cards`, some beyond those that
    /// have asked for their first messages, or older posts still to load.
    pub fn wants_more(&self, cards: usize) -> bool {
        self.list.search.is_none() && (self.list.more || cards > self.shown)
    }
}

impl AppState {
    /// The Discord forum on screen.
    pub fn forum(&self) -> Option<&ForumView> {
        self.forum
            .as_ref()
            .filter(|forum| self.selected.as_ref() == Some(&forum.list.room))
    }
}
