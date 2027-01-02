//! What the UI asks of a room: opening it, its messages, history, polls,
//! threads, forum posts, search, pins and how it notifies.

use super::*;

/// What the UI asks of a room, which the network whose room it is carries
/// out.
#[derive(Clone)]
pub enum RoomCommand {
    /// Show a room. Every network hears it, so each closes its own open room
    /// when another network's room opens.
    Open(String),
    /// Show a Discord thread, by room id, beside the open room, as Discord
    /// opens a thread from its channel; or with none, stop. Its timeline
    /// comes as the open room's does.
    Aside(Option<String>),
    /// Close the open room, on every network.
    CloseRoom,
    /// Queue a Markdown message, optionally replying to an item, with the
    /// files at `files`. Matrix sends each file as its own message, then the
    /// text.
    Send {
        room: String,
        body: String,
        reply: Option<String>,
        options: SendOptions,
        files: Vec<OutgoingFile>,
    },
    /// Send `body` to a conversation that needn't be open, as its
    /// notification's Reply does. [`super::RoomEvent::Answered`] follows.
    Answer {
        room: String,
        body: String,
    },
    Edit {
        room: String,
        item: String,
        body: String,
    },
    /// Forward an item of the open room to `target`, then send `note` there
    /// as a message of its own, if any. On Discord, `silent` notifies
    /// nobody of either, as `@silent` does.
    Forward {
        request: u64,
        room: String,
        item: String,
        target: String,
        note: Option<String>,
        silent: bool,
    },
    React {
        room: String,
        item: String,
        key: String,
    },
    /// Who reacted to an item with `key`: up to `limit` of them, after the
    /// one with id `after`. [`RoomEvent::Reactors`] follows.
    Reactors {
        room: String,
        item: String,
        key: String,
        after: Option<String>,
        limit: u32,
    },
    /// Vote for `answers` of a Discord poll in place of this account's vote;
    /// none takes it back.
    Vote {
        room: String,
        item: String,
        answers: Vec<u64>,
    },
    /// Post a poll in a Discord conversation. [`RoomEvent::PollPosted`] follows.
    SendPoll {
        room: String,
        poll: NewPoll,
    },
    /// Close this account's Discord poll now.
    EndPoll {
        room: String,
        item: String,
    },
    /// Who voted for `answer` of a Discord poll, as [`RoomCommand::Reactors`]
    /// asks who reacted. [`RoomEvent::Reactors`] follows, with the answer's id
    /// as its key.
    Voters {
        room: String,
        item: String,
        answer: u64,
        after: Option<String>,
        limit: u32,
    },
    /// Remove someone else's reaction to an item, as a Discord moderator.
    RemoveReactor {
        room: String,
        item: String,
        key: String,
        user: String,
    },
    Delete {
        room: String,
        item: String,
    },
    /// Pin a Discord message to its channel's pinned messages, or unpin it.
    Pin {
        room: String,
        item: String,
        pinned: bool,
    },
    /// Suppresses all embeds on a Discord message for everyone in `room`.
    SuppressEmbeds {
        room: String,
        item: String,
    },
    /// Fetch Discord's menu for reporting a message of `room`, or the
    /// server `room` names;
    /// [`RoomEvent::ReportMenu`] follows.
    ReportMenu {
        request: u64,
        room: String,
    },
    /// Report a message of `room`, or that server, as its menu was walked;
    /// [`RoomEvent::Reported`] follows.
    Report {
        request: u64,
        room: String,
        report: Box<icebreak_model::report::ReportSubmission>,
    },
    Retry {
        room: String,
        item: String,
    },
    Cancel {
        room: String,
        item: String,
    },
    /// This account is typing in a room, or stopped. Backends tell others no more
    /// often than their network expects.
    Typing {
        room: String,
        typing: bool,
    },
    /// Mark a room read up to its newest message. Matrix sends a read
    /// receipt; Discord marks it read in Icebreak, and on Discord with `sync`.
    MarkRead {
        room: String,
        sync: bool,
    },
    /// Store a room's composer text in the encrypted session store; empty text clears it.
    SaveDraft {
        room: String,
        body: String,
    },
    /// Load the page of history before the room's oldest loaded message;
    /// [`RoomEvent::HistoryLoaded`] follows. A backend loads one page at a time
    /// per room, and answers at once when the first message is loaded.
    Earlier(String),
    /// Load the page after the newest message of a window of older
    /// messages, which [`RoomCommand::Around`] opened; [`RoomEvent::HistoryLoaded`]
    /// follows, and says when the window reached the newest message.
    Later(String),
    /// Show the messages around an item of the open room in place of its
    /// timeline: a window of older messages, unless it reaches the newest.
    /// [`RoomEvent::HistoryLoaded`] answers first; the timeline follows, the
    /// window or, when loading it failed, what was shown. Any page of
    /// history on its way is dropped.
    Around {
        room: String,
        item: String,
    },
    /// Show the room's newest messages again in place of a window of older
    /// ones, reusing those the backend kept where it can.
    Present(String),
    /// The timeline items in or near the viewport. Only their image previews
    /// need decoding; metadata for other loaded items stays available. While
    /// the timeline follows its newest message, `at_end`, a busy one lets go
    /// of its oldest; rows above go without moving it only then.
    VisibleMessages {
        room: String,
        items: Vec<String>,
        at_end: bool,
    },
    /// Learn of a Discord thread, by room id, so it lists while it's open,
    /// in place of the open room or `beside` it: Discord tells a user
    /// account only of the threads it's in. [`RoomEvent::ThreadOpened`] follows.
    OpenThread {
        room: String,
        beside: bool,
    },
    /// A Discord DM's or server channel's pinned messages; [`RoomEvent::Pins`]
    /// follows.
    Pins {
        room: String,
    },
    /// A Discord DM's or channel's newest [`PEEK_MESSAGES`], to peek at
    /// without opening or reading it; [`RoomEvent::Peeked`] follows. A channel
    /// kept in memory and up to date answers from there; any other is asked
    /// for that many once, and nothing of them is kept.
    Peek {
        room: String,
    },
    /// Load a Discord DM's or channel's newest page into memory, and the one
    /// around the last message `read` when it's unread from before that, as
    /// it's likely to be opened next, so it opens at once. Nothing is opened or
    /// read, and no event follows; one already in memory is left. Only a few
    /// load at once, but for one it's `sure` of, as it's being pressed.
    Prefetch {
        room: String,
        read: Option<String>,
        sure: bool,
    },
    /// The Discord conversations the sidebar shows that may open next,
    /// likeliest first, each with the last message read there when it's
    /// unread. The first few load as [`RoomCommand::Prefetch`] has them,
    /// after those pointed at, once the list stays as it is.
    PrefetchInView {
        rooms: Vec<(String, Option<String>)>,
    },
    /// A Discord DM's or channel's unread messages, for the inbox's
    /// Unreads tab: the oldest [`INBOX_UNREADS`] after `after`, the last
    /// item read there, or its newest that many without one;
    /// [`RoomEvent::Unreads`] follows. Nothing is opened, read or kept.
    Unreads {
        room: String,
        after: Option<String>,
    },
    /// This account's recent mentions, the newest first, of the kinds and
    /// from the server the query asks for: Discord's Mentions inbox;
    /// [`RoomEvent::RecentMentions`] follows.
    RecentMentions(MentionsQuery),
    /// Discord's saved messages: its bookmarks and reminders.
    Saved(SavedCommand),
    /// A page of a Discord server channel's threads, by its room id, as its
    /// list of threads or forum shows them: the archived ones from the
    /// `offset`th, or with a `query`, those of any kind whose name it finds;
    /// in a forum, those with some of its `tags`, or all with `match_all`.
    /// [`RoomEvent::Threads`] follows.
    Threads {
        room: String,
        query: Option<String>,
        tags: Vec<String>,
        match_all: bool,
        offset: u32,
    },
    /// The list of threads closed: forget what it found.
    CloseThreads,
    /// A Discord forum, by its room id, shows: hear of its posts as they
    /// come.
    ViewForum {
        room: String,
    },
    /// The first messages of a Discord forum's posts, by room id, as their
    /// cards show them, at most ten; [`RoomEvent::Posts`] follows.
    Posts {
        room: String,
        posts: Vec<String>,
    },
    /// Start a thread in a Discord server channel, by its room id: from its
    /// `message`, by item, or from none, a `private` one or not, from
    /// `location` in Discord's client, such as "Message".
    /// [`RoomEvent::ThreadStarted`] follows.
    StartThread {
        room: String,
        message: Option<String>,
        name: String,
        private: bool,
        location: &'static str,
    },
    /// Post in a Discord forum, by its room id: a post named `title` with
    /// the forum's tags by id, and a first message of `body` and `files`.
    /// [`RoomEvent::ForumPosted`] follows.
    PostInForum {
        room: String,
        title: String,
        tags: Vec<String>,
        body: String,
        files: Vec<OutgoingFile>,
    },
    /// Look for messages a search box's `query`, filters and all, finds: in
    /// a Discord DM, by its room id, or a server, by its server id; a page
    /// in `sort`'s order from the `offset`th found. [`RoomEvent::Found`]
    /// follows, more than once while Discord indexes what's searched.
    Search {
        place: String,
        query: String,
        sort: SearchSort,
        offset: u32,
    },
    /// Mark a Discord channel, by its room id, unread after the message
    /// `last`, a snowflake, with `mentions` of the messages after it calling
    /// on this account, in Icebreak and with `sync` on Discord, as Mark
    /// Unread in a message's menu does.
    MarkUnread {
        room: String,
        last: u64,
        mentions: u64,
        sync: bool,
    },
    /// Join a Discord thread, by its room id, or leave it with `join`
    /// false, from the menu Discord's client names `location`; snapshots
    /// show it once Discord confirms it, and a failure comes back as
    /// [`Event::Error`].
    JoinThread {
        room: String,
        join: bool,
        location: &'static str,
    },
    /// Change a Discord channel's or category's settings, or delete it;
    /// [`ServerEvent::ChannelSaved`] follows.
    EditThread {
        room: String,
        edit: ThreadEdit,
    },
    /// Make the same change to the notification settings of several Discord
    /// servers, by their server ids, in one request, as a rail folder's menu
    /// does for its servers. Snapshots show it once Discord confirms it; a
    /// failure comes back as [`Event::Error`].
    ThreadNotifications {
        room: String,
        change: NotificationChange,
    },
    /// Mute a Discord DM or group DM, or unmute it.
    Mute {
        room: String,
        muting: Muting,
    },
    /// Change this account's notification settings for a Discord server,
    /// by its server id, or a channel or category in it, by its room id.
    /// Snapshots show the change once Discord confirms it; a failure comes
    /// back as [`Event::Error`].
    Notifications {
        place: String,
        change: NotificationChange,
    },
    /// Load the regions offered for private calls.
    CallRegions,
    /// Change the region of an ongoing private call.
    SetCallRegion {
        room: String,
        region: String,
    },
    /// Decline a Discord DM call ringing this account.
    DeclineCall {
        room: String,
    },
    /// Set the flags of this account's override for a Discord server's
    /// channel, by its room id, which pins it to the top of the channel
    /// list or unpins it; snapshots show it once Discord confirms it, and a
    /// failure comes back as [`Event::Error`].
    PinChannel {
        room: String,
        flags: u64,
    },
    /// Set the flags of this account's override for a Discord server's
    /// channel or category, by its room id, which add it to the channel
    /// list or remove it; snapshots show it once Discord confirms it, and a
    /// failure comes back as [`Event::Error`].
    FollowChannel {
        room: String,
        flags: u64,
    },
    /// Adds a Discord channel, DM or group DM to the account's Favorites, or
    /// takes it off; [`RoomEvent::ChannelFavorited`] follows.
    FavoriteChannel {
        room: String,
        favorite: bool,
    },
}

impl RoomCommand {
    /// Which network carries it out: the room's, every network's for one
    /// that changes which room is open, and Discord's for the rest.
    pub(super) fn route(&self) -> Route {
        match self {
            Self::Open(_) | Self::CloseRoom => Route::Every,
            Self::Send { room, .. }
            | Self::Answer { room, .. }
            | Self::Edit { room, .. }
            | Self::React { room, .. }
            | Self::Reactors { room, .. }
            | Self::Vote { room, .. }
            | Self::SendPoll { room, .. }
            | Self::EndPoll { room, .. }
            | Self::Voters { room, .. }
            | Self::RemoveReactor { room, .. }
            | Self::Delete { room, .. }
            | Self::Pin { room, .. }
            | Self::SuppressEmbeds { room, .. }
            | Self::Retry { room, .. }
            | Self::Cancel { room, .. }
            | Self::Typing { room, .. }
            | Self::MarkRead { room, .. }
            | Self::SaveDraft { room, .. }
            | Self::VisibleMessages { room, .. }
            | Self::Earlier(room)
            | Self::Later(room)
            | Self::Around { room, .. }
            | Self::Present(room) => Route::of(room),
            // Forwarding doesn't cross networks; Discord says so.
            Self::Forward { room, target, .. } => match Route::of(room) {
                Route::Matrix => Route::of(target),
                route => route,
            },
            _ => Route::Discord,
        }
    }
}
