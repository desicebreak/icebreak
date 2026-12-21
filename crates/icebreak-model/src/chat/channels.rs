//! What a server's channel list is made of, as the app's channel menus,
//! dragging, Browse Channels, forums and channel settings ask of it: the
//! layout of its channels and categories, what a channel is, what this
//! account may do with a thread, which channels the list follows, and the
//! overwrites a channel or category keeps.

use super::{ForumTag, ShownEmoji};

/// A server's channels and categories as dragging them sees them, borrowed
/// from the network's records for the length of one question.
#[derive(Clone, Debug, Default)]
pub struct ChannelLayout<'a> {
    /// The server's own id.
    pub server: &'a str,
    /// The list shows only the channels this account follows.
    pub follows_only: bool,
    /// Its categories, then its text channels, then its voice channels,
    /// each in the server's order.
    pub entries: Vec<LayoutEntry<'a>>,
}

/// A channel or category of a [`ChannelLayout`].
#[derive(Clone, Copy, Debug)]
pub struct LayoutEntry<'a> {
    /// The server's own id for it.
    pub id: &'a str,
    pub kind: LayoutKind,
    /// A channel's category, by the server's own id; none outside any.
    pub parent: Option<&'a str>,
    pub position: i64,
    /// This account can't see it.
    pub hidden: bool,
    /// Pinned to the top of the channel list.
    pub pinned: bool,
}

/// Which of a server's lists a channel or category sorts in. Text,
/// announcement and forum channels share one, voice and stage channels
/// another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutKind {
    Category,
    Text,
    Voice,
}

/// What a channel or thread of a server is, by its room id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelFacts {
    /// One of the server's text, announcement or forum channels: not a
    /// voice channel nor a thread.
    pub text: bool,
    pub announcement: bool,
    pub forum: bool,
    /// The room id of its category, or of the channel a thread is in.
    pub parent: Option<String>,
    /// A thread's tags; none for a channel that isn't a thread.
    pub thread_tags: Option<Vec<String>>,
}

/// What this account may do with a thread, as its menu offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThreadRights {
    /// Rename it, and change its tags when `tags` says so.
    pub edit: bool,
    /// Change the tags of a forum's post.
    pub tags: bool,
    pub close: bool,
    pub reopen: bool,
    pub delete: bool,
}

/// How the channel list, showing only the channels this account follows,
/// follows a channel or category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListFollow {
    /// Through its category, which only unfollowing the category changes.
    ByCategory,
    Followed,
    NotFollowed,
}

/// What following a channel from Browse Channels asks the network for:
/// the channel's own flags, or the server's switch with the channels it
/// follows from then on, each with its flags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowChange {
    Channel(u64),
    Server {
        flags: u64,
        follow: Vec<(String, u64)>,
    },
}

/// What this account has read of a channel or thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadMarks {
    /// It has a read state of its own there: it opened or joined it.
    pub opened: bool,
    pub unread: bool,
    /// The snowflake of the last message read there, or 0.
    pub last_read: u64,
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

/// A Discord channel's or category's change to what a role or member may
/// do there: the bits it allows and those it denies, over the server's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelOverwrite {
    /// The role's id, the server's for @everyone, or the member's user id.
    pub id: String,
    pub member: bool,
    pub allow: u64,
    pub deny: u64,
}
