//! What a network says of a room: its timeline and history, what was
//! sent, typing, threads, forum posts, pins, search and reactions.

use super::*;

/// What a network says of a room, in answer to a [`RoomCommand`] or as it
/// changes.
pub enum RoomEvent {
    /// Whether [`RoomCommand::OpenThread`] learned of the thread, which
    /// lists once the next snapshot comes, or why not.
    ThreadOpened {
        room: String,
        result: Result<(), String>,
    },
    /// Whether [`RoomCommand::FavoriteChannel`] was saved, or why not.
    ChannelFavorited(Result<(), String>),
    /// [`RoomCommand::Peek`]'s messages, oldest first, or why they didn't
    /// come.
    Peeked {
        room: String,
        result: Result<Vec<ChatMessage>, String>,
    },
    /// [`RoomCommand::Unreads`]'s messages, or why they didn't come.
    Unreads {
        room: String,
        result: Result<UnreadPage, String>,
    },
    /// [`RoomCommand::Pins`]'s messages, the latest pinned first, or why
    /// they didn't come.
    Pins {
        room: String,
        result: Result<Vec<ChatMessage>, String>,
    },
    /// [`RoomCommand::RecentMentions`]'s messages for `query`, each with
    /// its room, the newest first, or why they didn't come.
    RecentMentions {
        query: MentionsQuery,
        result: Result<Vec<(String, ChatMessage)>, String>,
    },
    /// The saved messages came, changed, or are to be listed again.
    Saved(SavedEvent),
    /// [`RoomCommand::StartThread`]'s thread, by room id, in the channel
    /// `room`, or why it didn't start.
    ThreadStarted {
        room: String,
        result: Result<String, String>,
    },
    /// [`RoomCommand::PostInForum`]'s post, by room id, in the forum
    /// `room`, or why it wasn't made.
    ForumPosted {
        room: String,
        result: Result<String, String>,
    },
    /// [`RoomCommand::Threads`]'s page, and whether Discord has more
    /// after it, or why it didn't come.
    Threads {
        room: String,
        query: Option<String>,
        tags: Vec<String>,
        offset: u32,
        result: Result<(Vec<ListedThread>, bool), String>,
        /// In a forum, its posts' first messages.
        starters: PostStarters,
    },
    /// [`RoomCommand::Posts`]'s first messages in the forum `room`, or
    /// why they didn't come.
    Posts {
        room: String,
        result: Result<PostStarters, String>,
    },
    /// What [`RoomCommand::Search`] came to, or why it couldn't search.
    Found {
        place: String,
        query: String,
        sort: SearchSort,
        offset: u32,
        result: Result<Searched, String>,
    },
    /// The open Discord channel's topic, when it opens and when it changes;
    /// none when it has none.
    Topic {
        room: String,
        topic: Option<Arc<Topic>>,
    },
    CallRegions(Result<Vec<VoiceRegion>, String>),
    /// The roles and groups a message in a room may mention.
    MentionGroups {
        room: String,
        groups: Vec<MentionGroup>,
    },
    /// Who else is typing in a room now, by name.
    Typing {
        room: String,
        names: Vec<String>,
    },
    Timeline {
        room: String,
        /// Shared, so a backend can send rows that didn't change again
        /// without copying them.
        messages: Vec<Arc<ChatMessage>>,
    },
    RoomError {
        room: String,
        message: String,
    },
    /// A page of history [`RoomCommand::Earlier`], [`RoomCommand::Later`] or
    /// [`RoomCommand::Around`] asked for, or a Discord channel's newest, is in
    /// the room's timeline, or why there's none.
    HistoryLoaded {
        room: String,
        direction: Direction,
        history: History,
    },
    /// The send queue accepted or refused a message; delivery shows on its timeline item.
    SendResult {
        room: String,
        body: String,
        result: Result<(), &'static str>,
    },
    EditResult {
        room: String,
        item: String,
        result: Result<(), String>,
    },
    /// [`RoomCommand::Reactors`]'s page, or [`RoomCommand::Voters`]', or why it
    /// didn't come.
    Reactors {
        room: String,
        item: String,
        key: String,
        after: Option<String>,
        limit: u32,
        result: Result<Vec<Reactor>, String>,
    },
    /// [`RoomCommand::SendPoll`]'s poll went up in `room`, or why it didn't.
    PollPosted {
        room: String,
        result: Result<(), String>,
    },
    /// [`RoomCommand::Answer`]'s message went, or why it didn't, with what it
    /// said.
    Answered {
        room: String,
        body: String,
        result: Result<(), String>,
    },
    /// A message was forwarded to `room`, with the message added to it, or
    /// what fell short.
    Forwarded {
        request: u64,
        room: String,
        result: Result<(), ForwardFailure>,
    },
    /// [`RoomCommand::ReportMenu`]'s menu, or why Discord gave none.
    ReportMenu {
        request: u64,
        result: Result<Arc<icebreak_model::report::ReportMenu>, String>,
    },
    /// [`RoomCommand::Report`]'s report went in, or why it didn't.
    Reported {
        request: u64,
        result: Result<(), String>,
    },
    /// A draft saved by an earlier run.
    Draft {
        room: String,
        body: String,
    },
}
