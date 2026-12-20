use super::*;

/// A Discord thread a message leads to: the one started from it, or that
/// its notice names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadLink {
    /// The thread's room id, which `Action::Open` opens.
    pub room: String,
    pub name: String,
    /// Its messages after the first, when Icebreak knows.
    pub messages: Option<u64>,
    pub archived: bool,
    /// Its newest message, while Icebreak knows it.
    pub recent: Option<RecentMessage>,
    /// When it was last active, in Unix milliseconds: its newest message's
    /// time, else its own start.
    pub active_ms: u64,
}

/// A Discord thread as a channel's list of its threads shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ListedThread {
    /// Its room id, which `Action::Open` opens.
    pub room: String,
    pub name: String,
    pub private: bool,
    /// This account is in it.
    pub joined: bool,
    pub archived: bool,
    /// The snowflake of its newest message, else its own: lists order by it.
    pub last: u64,
    /// When it was last active, in Unix milliseconds.
    pub active_ms: u64,
    /// Who started it, as an archived thread's row says.
    pub owner: Option<ThreadPerson>,
    /// Its newest message, as an active thread's row shows it.
    pub recent: Option<RecentMessage>,
    /// How many are in it, as Discord counts them: up to 50.
    pub members: u32,
    /// The avatars of a few of them.
    pub member_avatars: Vec<String>,
    /// A forum post's tags, by id, and whether it's pinned to the top.
    pub tags: Vec<String>,
    pub pinned: bool,
    /// Its messages after the first, as Discord counts them.
    pub replies: u64,
    /// This account opened it, and has messages there to read.
    pub opened: bool,
    pub unread: bool,
    /// When it started, in Unix milliseconds.
    pub created_ms: u64,
}

/// A forum post's first message, as its card shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PostStarter {
    pub author: ThreadPerson,
    /// Its text on one line, mentions and custom emoji as text.
    pub text: String,
    /// The reaction most given, and how many gave it.
    pub reaction: Option<(ShownEmoji, u64)>,
    /// The address of its first picture, as a thumbnail, and whether it's a
    /// spoiler.
    pub picture: Option<String>,
    pub spoiler: bool,
}

/// Forum posts' first messages, by room id; none where it was deleted.
pub type PostStarters = Vec<(String, Option<PostStarter>)>;

/// An emoji as a forum shows it on a tag or a reaction: a Unicode one's
/// text, or the address of a custom one's picture, with its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShownEmoji {
    pub text: String,
    pub picture: Option<String>,
}

/// A tag a Discord forum's posts may take.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ForumTag {
    pub id: String,
    pub name: String,
    pub emoji: Option<ShownEmoji>,
    /// Only those who manage threads may give it.
    pub moderated: bool,
}

/// Someone a thread's row names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ThreadPerson {
    pub name: String,
    pub avatar: String,
    /// Their role colour, when they have one.
    pub color: Option<u32>,
}

/// A thread's newest message, as its row shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RecentMessage {
    pub author: ThreadPerson,
    /// The server tag its author wears, which a message's thread card shows
    /// after the name.
    pub tag: Option<ServerTag>,
    /// Its text on one line, mentions and custom emoji as text.
    pub text: String,
}

/// A Discord custom emoji, which shows as `text` until its picture arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomEmoji {
    /// Its name between colons, such as `:pog:`, as message bodies and
    /// reaction keys show it.
    pub text: String,
    pub id: String,
    pub animated: bool,
    /// Whether this account may use it in the room it is looking at: Nitro
    /// reaches every server's, and animated ones; without it, only the room's
    /// own server's still ones. The emoji picker shows the others greyed, as
    /// Discord's does.
    pub usable: bool,
    /// The address of its picture; see [`DiscordCommand::Pictures`].
    pub picture: String,
}
