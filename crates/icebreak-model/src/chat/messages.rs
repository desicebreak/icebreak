use super::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatMessage {
    /// Stable row key across the local echo and its remote event.
    pub id: String,
    /// The timeline item that actions apply to: `e:` event ID or `t:` transaction ID.
    pub item: String,
    /// The Discord app that owns interactive components, when one is known.
    pub application_id: Option<String>,
    /// The Discord interaction it answers, by its id.
    pub interaction: Option<String>,
    /// The command whose answer it is, which shows above it as Discord's
    /// "{user} used /{name}", when it doesn't quote a message instead.
    pub used: Option<Box<UsedCommand>>,
    pub flags: u64,
    pub author: String,
    /// The author's Matrix user ID, which tells apart people sharing a display name.
    pub sender: String,
    /// Its text hides what's between `||` until clicked, as Discord's does.
    pub spoilers: bool,
    /// The address of the author's avatar; see [`MediaCommand::Pictures`].
    pub avatar: Option<String>,
    /// The address of the decoration the author wears around it, and how
    /// they draw their name.
    pub decoration: Option<Arc<str>>,
    pub style: Option<Arc<NameStyle>>,
    /// The RGB colour of the author's name, from their highest coloured
    /// Discord role.
    pub color: Option<u32>,
    /// The author's role colour's second colour, and its third for a
    /// holographic one, when it is a gradient.
    pub color_end: Option<(u32, Option<u32>)>,
    /// The author is a Discord bot or webhook.
    pub bot: bool,
    /// A Discord webhook sent it: the author is the name it gave.
    pub webhook: bool,
    /// The server tag the author wears by their name, on Discord.
    pub tag: Option<ServerTag>,
    /// Forwarded on Discord: its body, files and embeds are the original's.
    pub forwarded: bool,
    /// Where a forwarded message came from, when known, so the timeline can
    /// show its source and jump to the original.
    pub forward_origin: Option<ForwardOrigin>,
    /// The author joined the server in the last week, which Discord marks
    /// by their name as a new member.
    pub new_member: bool,
    /// When the author's Discord timeout ends, in Unix milliseconds, for an
    /// account that may time them out: Moderate Members and a higher role,
    /// as Discord's client asks before it marks their name with a clock.
    /// None for anyone else; it may have ended since.
    pub author_timed_out_until: Option<u64>,
    pub body: String,
    /// The link Discord leaves out of the text when it's all the text there
    /// is (an image linked on its own, whose picture shows instead): `body`
    /// is empty then, and this is what Discord holds.
    pub left_out: String,
    /// Each picture linked on its own, by its place in `attachments`, with
    /// the link it came from: what a plugin names to hide one, or show it as
    /// a sticker.
    pub linked: Vec<(usize, String)>,
    /// The body is Markdown source whose sender also sent formatting.
    pub formatted: bool,
    pub time: String,
    /// Seconds since the Unix epoch; zero when unknown.
    pub timestamp: u64,
    pub own: bool,
    pub edited: bool,
    pub deleted: bool,
    /// From someone this account blocked: it shows collapsed until asked for.
    pub blocked: bool,
    /// From someone this account ignored: it shows collapsed until revealed.
    pub ignored: bool,
    /// Mentions this account or a group it's in, other than as a reply to
    /// its message, or is its own naming it. The timeline highlights it.
    pub mentions_me: bool,
    /// Replies to this account's message, which the timeline highlights
    /// while it's new; see [`Self::highlighted`].
    pub replies_to_me: bool,
    pub delivery: Delivery,
    pub reply: Option<Reply>,
    pub reactions: Vec<Reaction>,
    /// Files and images, in the order the sender attached them, then the
    /// pictures of `embeds`. Matrix messages carry at most one.
    pub attachments: Vec<Attachment>,
    pub embeds: Vec<Embed>,
    /// A Discord app's buttons and menus, or for a message made of
    /// components, all it shows.
    pub cards: Vec<Card>,
    /// Who and what the body mentions, which it links to.
    pub mentions: Vec<icebreak_text::mention::Mentioned>,
    /// Where the body shows a mention, an emoji or a time in place of the tag
    /// the network wrote; see [`icebreak_text::rich::Mark`].
    pub marks: Vec<icebreak_text::rich::Mark>,
    /// The Discord custom emoji its body and reactions show.
    pub emoji: Vec<CustomEmoji>,
    pub can_reply: bool,
    pub can_edit: bool,
    pub can_delete: bool,
    pub can_react: bool,
    /// A sent message whose content can be sent again to another conversation.
    pub can_forward: bool,
    /// Among its conversation's pinned messages.
    pub pinned: bool,
    /// This account may pin it, or unpin it: [`RoomCommand::Pin`].
    pub can_pin: bool,
    /// This account may suppress every embed on this Discord message for
    /// everyone in the channel: [`RoomCommand::SuppressEmbeds`].
    pub can_suppress_embeds: bool,
    /// The Discord thread it started, or that it tells of.
    pub thread: Option<Box<ThreadLink>>,
    /// The Discord poll it asks.
    pub poll: Option<Poll>,
    /// A Discord voice message's recording, its first attachment, which
    /// plays in place of a file card: [`MediaCommand::PlayVoiceMessage`].
    pub voice: Option<VoiceMessage>,
    /// What it tells of, when it's a notice in place of a message, such as
    /// Discord's that someone pinned one; its body says it after its
    /// author's name.
    pub notice: Option<Notice>,
}

/// A notice in place of a message, as Discord's client marks it: with an
/// icon, its author's name, and what it tells of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    /// What follows the author's name, such as "joined the server."
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Its author pinned a message, by item, which it links to.
    Pinned(Option<String>),
    Joined,
    ThreadStarted,
    Call,
    PollResult,
    /// Its author added `target` (`(user id, name)`) to a group DM (`group`) or thread.
    RecipientAdd {
        target: Option<(String, String)>,
        group: bool,
    },
    /// Its author left or removed `target` from a group DM (`group`) or thread.
    RecipientRemove {
        target: Option<(String, String)>,
        group: bool,
    },
    /// Its author renamed a group DM (`group`, empty when cleared), a
    /// thread, or a forum post (`post`).
    ChannelNameChange {
        name: String,
        group: bool,
        post: bool,
    },
    /// Its author changed a group DM's icon.
    ChannelIconChange,
}

/// A Discord poll as a message shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Poll {
    pub question: String,
    pub answers: Vec<PollAnswer>,
    /// When it closes, in seconds since the Unix epoch.
    pub expiry: Option<u64>,
    /// It takes votes no more: Discord counted them for the last time.
    pub finalized: bool,
    /// One may pick several answers.
    pub multiselect: bool,
    /// This account may close it now: its author.
    pub can_end: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PollAnswer {
    pub id: u64,
    pub text: String,
    /// Its emoji, as a reaction's key: the emoji itself, or `:name:` for a
    /// custom one, among the message's [`ChatMessage::emoji`].
    pub emoji: Option<String>,
    pub votes: usize,
    pub mine: bool,
}

/// A Discord poll to post.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewPoll {
    pub question: String,
    pub answers: Vec<NewPollAnswer>,
    /// How long it takes votes, in hours.
    pub hours: u32,
    pub multiselect: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewPollAnswer {
    pub text: String,
    /// The emoji itself, or a custom one's `name:id`, as a reaction takes it.
    pub emoji: Option<String>,
}

impl Poll {
    /// Whether it takes votes no more at `now`, in seconds since the Unix epoch.
    pub fn closed(&self, now: u64) -> bool {
        self.finalized || self.expiry.is_some_and(|expiry| expiry <= now)
    }

    /// This account voted.
    pub fn voted(&self) -> bool {
        self.answers.iter().any(|answer| answer.mine)
    }
}

impl ChatMessage {
    /// Whether the timeline highlights it: a mention always, as Discord's
    /// client does, and a reply to this account's message while it's `new`.
    pub fn highlighted(&self, new: bool) -> bool {
        self.mentions_me || (self.replies_to_me && new)
    }

    /// Custom emoji shown by this message's body, reactions and reply quote.
    pub fn all_emoji(&self) -> impl Iterator<Item = &CustomEmoji> {
        self.emoji
            .iter()
            .chain(self.reply.iter().flat_map(|reply| &reply.emoji))
    }
}

/// Whether `message` continues the group of the one `before` it, as
/// Discord groups them: the same person within seven minutes (timestamps
/// are seconds), not replying or answering a command, and no notice.
/// A webhook can speak for several people under one sender ID.
pub fn continues_group(before: &ChatMessage, message: &ChatMessage) -> bool {
    if before.notice.is_some() || message.notice.is_some() {
        return false;
    }
    fn sender(message: &ChatMessage) -> &str {
        if message.sender.is_empty() {
            &message.author
        } else {
            &message.sender
        }
    }
    if before.webhook != message.webhook
        || (message.webhook && (before.author != message.author || before.avatar != message.avatar))
    {
        return false;
    }
    let close = before.timestamp == 0
        || message.timestamp == 0
        || message.timestamp.abs_diff(before.timestamp) <= 7 * 60;
    message.reply.is_none() && message.used.is_none() && sender(before) == sender(message) && close
}

/// Where a timeline's new messages start: the index of the first after
/// `seen`, the message last read when it opened or its newest then. A
/// Discord message is after it by its snowflake, which holds even when
/// `seen` isn't loaded, and a Matrix one by its place. It's past the end
/// while `seen` isn't known, or the timeline doesn't have it.
pub fn first_new(messages: &[Arc<ChatMessage>], seen: Option<&str>) -> usize {
    let Some(seen) = seen else {
        return messages.len();
    };
    match crate::ids::item_order(seen) {
        Some(seen) => messages.iter().position(|message| {
            crate::ids::item_order(&message.item).is_some_and(|order| order > seen)
        }),
        None => messages
            .iter()
            .position(|message| message.item == seen)
            .map(|at| at + 1),
    }
    .unwrap_or(messages.len())
}
