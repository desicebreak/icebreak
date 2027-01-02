//! The open channel: its loaded messages, sends waiting for Discord, and
//! the messages as the timeline last showed them.

use icebreak_discord_api::api::Span;
use icebreak_discord_proto::{marked::MarkedServer, ready::Deletes};

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use icebreak_protocol::chat::SendOptions;

use super::{
    channels::SharedPreviews,
    render::{
        author_with, chat_card, chat_embed, chat_notice, chat_poll, chat_voice, custom_emoji_with,
        guild_id, message_author_with, reply_snippet, sent_id, system_body, used_command,
    },
    rendered::{Rendered, rendered_with},
    *,
};

mod ahead;
mod freshness;
mod live;
mod media;
mod paging;
mod publish;
mod reactions;
mod render;
mod sending;

/// How long after joining a server Discord marks a member as new.
const NEW_MEMBER_MS: u64 = 7 * 24 * 60 * 60 * 1000;

pub(super) struct Pending {
    pub(super) nonce: String,
    pub(super) body: String,
    pub(super) reply: Option<String>,
    pub(super) options: SendOptions,
    /// Files sent with it.
    pub(super) files: Vec<PendingFile>,
    pub(super) failed: bool,
    pub(super) upload_percent: u8,
}

pub(super) struct PendingFile {
    path: PathBuf,
    name: String,
    size: u64,
    spoiler: bool,
    description: Option<String>,
}

/// Messages loaded with no gap between them, and what's known of what's
/// before them.
#[derive(Default)]
pub(super) struct Run {
    /// By snowflake, oldest first.
    pub(super) messages: BTreeMap<u64, Message>,
    /// The channel's first message is loaded.
    pub(super) complete: bool,
    /// The oldest message Discord sent that Icebreak doesn't show, such as a
    /// boost, when it's older than every loaded message, so earlier history
    /// loads from before it.
    hidden: Option<u64>,
}

impl Run {
    /// The oldest message Discord sent, shown or not; earlier history is
    /// before it.
    fn earliest(&self) -> Option<u64> {
        let oldest = self.messages.keys().next().copied();
        self.hidden.into_iter().chain(oldest).min()
    }

    /// Notes where a page that went in started, when that's before every
    /// message, and that it reached the channel's first message when it's
    /// short. Counting only the messages shown would stop at the first page
    /// with a boost.
    fn started(&mut self, page: &Page) {
        if !page.full {
            self.complete = true;
        }
        if let Some(oldest) = page.oldest
            && self
                .messages
                .keys()
                .next()
                .is_none_or(|&first| oldest < first)
        {
            self.hidden = Some(oldest);
        }
    }

    /// Fits the latest page to what's kept: messages kept within its span
    /// that it lacks were deleted while the channel wasn't followed, and
    /// kept ones older than a full page that starts after them leave a gap,
    /// so they go.
    fn fit(&mut self, page: &Page) {
        let since = page.oldest.filter(|_| page.full).unwrap_or(0);
        if page.full
            && self
                .messages
                .keys()
                .next_back()
                .is_some_and(|&newest| newest < since)
        {
            *self = Self::default();
            return;
        }
        let Some(last) = page.messages.last() else {
            // A full page of messages Icebreak doesn't show says nothing of
            // what's kept; a short one is the whole channel.
            if !page.full {
                self.messages.clear();
                self.hidden = None;
            }
            return;
        };
        let until = last.order();
        let listed: HashSet<u64> = page.messages.iter().map(Message::order).collect();
        // Discord's history never has an answer only this account sees, so
        // one stays until it's dismissed or the app closes.
        self.messages.retain(|order, message| {
            *order < since || *order > until || listed.contains(order) || message.ephemeral
        });
    }

    /// Keeps only the newest `count`; the older ones load again.
    fn keep_newest(&mut self, count: usize) {
        while self.messages.len() > count {
            self.messages.pop_first();
            self.hidden = None;
            self.complete = false;
        }
    }
}

/// Messages an open channel keeps above the oldest in view, beside the
/// newest [`KEPT_MESSAGES`].
const KEPT_ABOVE_VIEW: usize = 50;
/// How many more messages than it keeps an open channel takes in before it
/// lets go of its oldest, so it doesn't each time one comes.
const LET_GO_AFTER: usize = 100;

/// Which page of a channel's history a load asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// The newest messages, which fit in with those kept.
    Latest,
    /// Those before the oldest shown.
    Earlier,
    /// Those after the newest of a window of older messages.
    Later,
    /// Those around a snowflake, which show as a window in place of the rest.
    Around(u64),
}

pub struct OpenChannel {
    pub room: String,
    pub(super) guild: String,
    pub(super) channel: String,
    /// The channel whose member list shows here: a thread's channel, else
    /// this one.
    pub(super) members_of: String,
    /// The loaded messages the timeline shows: the channel's newest, which
    /// live messages join, or while [`Self::latest`] keeps those, a window
    /// of older ones around a message jumped to.
    pub(super) shown: Run,
    /// The channel's newest messages while a window shows in their place.
    /// They follow live events, keeping as many as a closed channel does,
    /// and show again when the window reaches them or on returning to the
    /// present, without asking Discord again.
    pub(super) latest: Option<Run>,
    /// The window is the oldest of the messages that showed, cut from those
    /// after it as it was scrolled up: it runs straight into
    /// [`Self::latest`], and goes back with them ([`Self::rejoin`]).
    cut: bool,
    pub(super) pending: Vec<Pending>,
    /// Nonces of messages sent from here, which keep their row as they arrive.
    pub(super) sent: HashSet<String>,
    /// Messages deleted while the channel is open. A page asked for before
    /// Discord deleted one can still carry it, and mustn't bring it back.
    deleted: HashSet<u64>,
    /// This account's reactions on their way to Discord, by message and
    /// emoji: another click on one waits for it, as Discord's client does,
    /// so a burst of clicks can't race.
    reacting: Arc<Mutex<HashSet<(String, String)>>>,
    /// A page of earlier history is on its way.
    pub(super) loading_earlier: bool,
    /// A page after the window is on its way.
    pub(super) loading_later: bool,
    /// The messages around one jumped to are on their way; until they come,
    /// the timeline doesn't change.
    pub(super) focusing: bool,
    /// Counts the times what shows was replaced, rather than added to, so a
    /// page asked for before is dropped when it comes.
    pub(super) generation: u64,
    /// A page of messages arrived, or was kept on disk, so there's something
    /// to show.
    pub(super) loaded: bool,
    /// Its newest messages are as Discord has them: the latest page came,
    /// and every live event since went in. Reopened while it is, it shows
    /// what it kept without asking again.
    pub(super) synced: bool,
    /// Unique across reconnects and evictions, so late replies cannot restore stale history.
    pub(super) latest_request: Option<u64>,
    pub(super) pictures: HashMap<String, Option<Arc<Picture>>>,
    pub(super) requested: HashSet<String>,
    visible: HashSet<u64>,
    warmed: HashSet<u64>,
    /// The originals of replies on screen being looked up, each asked for
    /// once; true for one Discord didn't answer for, which waits for the
    /// channel to open again. One that's answered leaves, as its replies then
    /// quote it, and a reply to it that comes later looks it up again.
    originals: HashMap<String, bool>,
    pub(super) previews: SharedPreviews,
    /// Shown messages as the timeline last showed them, by snowflake, so a
    /// change renders only the messages it changed. A message leaves when it
    /// changes, and all leave when what they were rendered with changes.
    pub(super) rendered: HashMap<u64, Arc<ChatMessage>>,
    rendered_with: Rendering,
    /// The topic last sent with [`RoomEvent::Topic`], and the version of the
    /// names it was rendered with when it mentions someone.
    pub(super) topic_sent: Option<(Option<Arc<str>>, u64)>,
    /// True while held only from hover/background prefetch and never opened.
    pub(super) prefetched: bool,
    /// The page it opens on, when that isn't its latest.
    ahead: Option<ahead::Ahead>,
    /// The last message read, where it opens, as it was guessed to be next.
    opens_at: Option<u64>,
    // Loading goes on after the channel closes, and dropping the set when
    // it leaves the recent channels cancels it. What the person did, such
    // as sending, finishes on its own.
    tasks: JoinSet<()>,
}

/// When `author`, holding their roles and timed out `until`, has their
/// timeout shown to `me`, holding its roles, which has Moderate Members in
/// the server ([`Rendering::moderates`]): only when it outranks them, as
/// Discord's client asks (canManageUser), so never on the owner, on itself
/// or on someone whose highest role is as high.
pub(super) fn shown_timeout(
    server: &icebreak_discord_proto::ready::Server,
    (me, my_roles): (&str, &[String]),
    (author, roles): (&str, &[String]),
    until: u64,
) -> Option<u64> {
    server
        .outranks(me, my_roles, author, roles)
        .then_some(until)
}

/// What rendering a message depends on besides the message and its
/// previews: the names known, who this account is and blocks, the server's
/// roles and channels, which mentions show by name, and this account's roles
/// there and the mentions it suppresses, which decide which mention it.
#[derive(Default)]
pub(super) struct Rendering {
    pub(super) names: u64,
    pub(super) me: String,
    pub(super) blocked: Arc<[String]>,
    pub(super) ignored: Arc<[String]>,
    pub(super) server: Option<MarkedServer>,
    /// This account may pin messages here: anyone may in a DM.
    pub(super) may_pin: bool,
    /// This account may forward messages from here: anyone may from a DM.
    pub(super) may_forward: bool,
    /// Whose messages this account may delete here.
    pub(super) deletes: Deletes,
    /// This account has Moderate Members in the server, so its messages
    /// show whom it outranks timed out.
    pub(super) moderates: bool,
}

impl Rendering {
    /// Whether messages render the same with either. A server's marks change
    /// with its channels' unread state, which messages don't show.
    #[cfg(test)]
    pub(super) fn alike(&self, other: &Self) -> bool {
        self.names == other.names && self.alike_except_names(other)
    }

    /// Whether everything except [`Self::names`] matches `other`.
    pub(super) fn alike_except_names(&self, other: &Self) -> bool {
        fn channels(
            server: &icebreak_discord_proto::ready::Server,
        ) -> impl Iterator<Item = (&String, &String)> {
            server
                .text_channels
                .iter()
                .chain(&server.voice_channels)
                .map(|channel| (&channel.id, &channel.name))
        }
        let server = match (&self.server, &other.server) {
            (Some(one), Some(other)) => {
                let (marks, others) = (&one.marks, &other.marks);
                (Arc::ptr_eq(&one.server, &other.server)
                    || (one.role_names == other.role_names
                        && one.role_colors == other.role_colors
                        && channels(one).eq(channels(other))))
                    // Whom this account outranks, for the timeout clock.
                    && (Arc::ptr_eq(&one.server, &other.server)
                        || (one.role_positions == other.role_positions
                            && one.owner_id == other.owner_id))
                    && (Arc::ptr_eq(marks, others)
                        || (marks.roles == others.roles
                            && marks.suppress_everyone == others.suppress_everyone
                            && marks.suppress_roles == others.suppress_roles))
            }
            (one, other) => one.is_none() && other.is_none(),
        };
        self.me == other.me
            && self.blocked == other.blocked
            && self.ignored == other.ignored
            && self.may_pin == other.may_pin
            && self.may_forward == other.may_forward
            && self.deletes == other.deletes
            && self.moderates == other.moderates
            && server
    }
}

/// The name a file goes to Discord under. Discord marks a spoiler by its name
/// starting `SPOILER_`, as its own client sends one.
pub(super) fn upload_name(name: &str, spoiler: bool) -> String {
    if spoiler && !name.starts_with(SPOILER) {
        format!("{SPOILER}{name}")
    } else {
        name.to_owned()
    }
}

const SPOILER: &str = "SPOILER_";

/// Applies an edit, a deletion or a reaction in `channel` to the messages
/// it changes; the snowflake of the one it changed, if any.
fn change(messages: &mut BTreeMap<u64, Message>, channel: &str, event: &Live) -> Option<u64> {
    match event {
        Live::Updated(message) if message.channel_id == channel => {
            let known = messages.get_mut(&message.order())?;
            // Updates don't always carry reactions; keep the counted ones,
            // and a poll's votes unless it carries them, and the original a
            // reply answers unless it says what became of it.
            let reactions = std::mem::take(&mut known.reactions);
            let reply = match &message.reply {
                Some(DiscordReply::Unknown { .. }) => known.reply.take(),
                reply => reply.clone(),
            };
            let poll = match &message.poll {
                Some(poll) if !poll.counted => known.poll.take(),
                Some(poll) => {
                    let mut poll = poll.clone();
                    if let Some(before) = &known.poll {
                        poll.keep_votes(before);
                    }
                    Some(poll)
                }
                None => None,
            };
            *known = Message {
                reactions,
                poll,
                reply,
                ..message.clone()
            };
            Some(message.order())
        }
        Live::Vote {
            channel: id,
            message,
            answer,
            me,
            added,
        } if id == channel => {
            let order = message.parse().unwrap_or_default();
            messages.get_mut(&order)?.vote(*answer, *me, *added);
            Some(order)
        }
        Live::Deleted {
            channel: id,
            id: message,
        } if id == channel => {
            let order = message.parse().unwrap_or_default();
            messages.remove(&order).map(|_| order)
        }
        Live::Reaction {
            channel: id,
            message,
            key,
            emoji,
            animated,
            me,
            added,
            ..
        } if id == channel => {
            let order = message.parse().unwrap_or_default();
            messages
                .get_mut(&order)?
                .react(key, emoji, *animated, *me, *added);
            Some(order)
        }
        Live::ReactionsCleared {
            channel: id,
            message,
            key,
        } if id == channel => {
            let order = message.parse().unwrap_or_default();
            messages
                .get_mut(&order)?
                .reactions
                .retain(|reaction| key.as_ref().is_some_and(|key| &reaction.key != key));
            Some(order)
        }
        _ => None,
    }
}
