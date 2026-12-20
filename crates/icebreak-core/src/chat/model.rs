//! What the chat is about: rooms, servers, members, messages, pictures and the
//! small values around them. The protocol that carries them is `protocol`.
use std::{fmt::Write as _, num::NonZeroU64, path::PathBuf, sync::Arc};

use crate::network::{Capabilities, Network};

use super::{decode::*, protocol::*};

/// The text limit Icebreak enforces before queueing a message or an edit.
pub const MAX_MESSAGE_BYTES: usize = 16_000;
/// Larger downloads only get a file card, never an inline preview.
pub(crate) const MAX_PREVIEW_DOWNLOAD_BYTES: usize = 20 * 1024 * 1024;
pub const PREVIEW_WIDTH: u32 = 550;
pub const PREVIEW_HEIGHT: u32 = 400;
/// The pictures a pinned message's or a search result's card shows at
/// most; it names the rest.
pub const FOUND_PICTURES: usize = 4;
/// How many of a channel's newest messages peeking at it shows.
pub const PEEK_MESSAGES: usize = 6;
/// How many of a channel's unread messages the inbox's Unreads tab shows,
/// the oldest first, before its "View all unreads", as Discord's does.
pub const INBOX_UNREADS: usize = 25;
/// The image viewer shows pictures up to this size, so a full-size photo
/// costs at most about 9 MiB while it's open.
pub const VIEW_WIDTH: u32 = 1920;
pub const VIEW_HEIGHT: u32 = 1200;
pub const VIEW_AVATAR_SIDE: u32 = 512;
/// A larger avatar used only by the image viewer, like the marked profile effects.
pub const VIEW_AVATAR: &str = "#avatar-view";

/// What someone is doing on Discord: a game, music, a stream or a Hang
/// status, shared as the gateway parsed it.
#[cfg(feature = "discord")]
pub use icebreak_discord::activity::{
    Activities, Activity, ActivityButton, Kind as ActivityKind, RichButtons,
};

/// Only Discord says what people are doing.
#[cfg(not(feature = "discord"))]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Activity {}
#[cfg(not(feature = "discord"))]
pub type Activities = Arc<[Activity]>;

/// Where a member list's members fall in a list sized to its full count,
/// as Discord's client lays out a server channel's: a heading over each
/// group, then a row for each of its members, sent or not. Rows Discord
/// hasn't sent show as placeholders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemberRows {
    /// The rows in all, headings included.
    pub total: usize,
    /// Each group's heading: its row, its text with its size, such as
    /// `Online — 12`, and the address of its role's picture.
    pub headings: Vec<(usize, String, Option<Arc<str>>)>,
    /// The row of each member in the list, in its order.
    pub members: Vec<usize>,
}

/// What the member list's Activity panel shows, from Discord's feed.
#[cfg(feature = "discord")]
pub use icebreak_discord::activity_feed::{Entry as FeedEntry, Person as FeedPerson};

/// Only Discord has a feed.
#[cfg(not(feature = "discord"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedEntry {}
#[cfg(not(feature = "discord"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedPerson {}

/// The apps' commands a place offers, as Discord's command indexes list
/// them; see `icebreak_discord::commands`.
#[cfg(feature = "discord")]
pub use icebreak_discord::commands::CommandIndex;

/// Only Discord has apps' commands.
#[cfg(not(feature = "discord"))]
#[derive(Clone, Debug, PartialEq)]
pub enum CommandIndex {}

/// One of the two members shown on a group DM's fallback icon when it has no
/// custom icon and more than two members.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct GroupAvatar {
    pub id: String,
    pub name: String,
    pub avatar: String,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ChatRoom {
    pub id: String,
    /// The network it's on, which its id names too.
    pub network: Network,
    /// What its network lets Icebreak do here.
    pub capabilities: Capabilities,
    pub name: String,
    pub direct: bool,
    pub voice: bool,
    /// Maximum participants in a capped Discord voice channel.
    pub voice_limit: Option<std::num::NonZeroU8>,
    pub encrypted: bool,
    pub members: u64,
    pub unread: u64,
    pub mentions: u64,
    /// Muted in the network's notification settings: a Discord DM.
    pub muted: bool,
    /// The timeline item of the last message this account read here, which
    /// may not be loaded: a Discord `d:` item, ordered by its snowflake, or
    /// a Matrix `e:` event from its read receipt.
    pub last_read: Option<String>,
    /// Listed, but this account may not read it, such as a Discord channel
    /// its roles keep it out of.
    pub locked: bool,
    /// A voice channel this account may not join, which Discord lists with
    /// a lock; its chat may still be readable.
    pub join_locked: bool,
    /// Readable, but this account may not send here, such as a Discord
    /// announcement channel.
    pub read_only: bool,
    /// Whether this account may attach files here, which a Discord channel
    /// decides by Attach Files.
    pub can_attach: bool,
    /// What reacting this account may do here, which a Discord channel
    /// decides apart from sending: a read-only channel may still take
    /// reactions.
    pub reacts: Reacts,
    /// A Discord channel's or thread's slowmode, the seconds each member
    /// waits between messages; 0 without one.
    pub slowmode: u32,
    /// Whether this account waits out that slowmode, as those who may
    /// bypass it don't.
    pub slowed: bool,
    /// When this account's timeout in the room's Discord server ends, in
    /// Unix milliseconds, while it lasts.
    pub timed_out_until: Option<u64>,
    /// The Discord category the channel is listed under, or for a message
    /// request "Message requests" or "Spam"; empty for none.
    pub category: String,
    /// The room id of that Discord category, which tells it from others of
    /// the same name; shared by its channels.
    pub category_id: Option<Arc<str>>,
    /// A Discord message request: readable, but answered by accepting or
    /// ignoring it before replying.
    pub request: bool,
    /// The other person in a one-to-one DM: their Discord user id or Matrix ID.
    pub person: Option<String>,
    /// Who is in a Discord voice channel or DM call, known without joining it.
    pub people: Vec<VoicePerson>,
    /// Whom a Discord DM call here is ringing, other than this account.
    pub ringing: Vec<VoicePerson>,
    /// Everyone else in a Discord group DM, by user id.
    pub recipients: Vec<String>,
    /// The region of the ongoing Discord DM call.
    pub call_region: Option<Arc<str>>,
    /// A Discord DM call here is ringing this account.
    pub incoming: bool,
    /// The address of a Discord DM's picture: the other person's avatar or
    /// the group's icon. See [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// When a group DM has no custom icon and more than two members, the two
    /// members whose overlapping avatars form its fallback icon.
    pub group_avatars: Option<[GroupAvatar; 2]>,
    /// A Discord group DM given a name of its own, which `name` is;
    /// without one, `name` lists its members, as Edit Group's empty field
    /// suggests.
    pub named: bool,
    /// The address of the decoration the other person in a one-to-one DM
    /// wears around their avatar, their nameplate, and how they draw their
    /// name.
    pub decoration: Option<Arc<str>>,
    pub nameplate: Option<Arc<Nameplate>>,
    pub style: Option<Arc<NameStyle>>,
    /// The largest file a message here may carry, in bytes.
    pub upload_limit: u64,
    /// A one-to-one Discord DM's other person: whether they're around, when
    /// Discord says, and their custom status or what they're doing.
    pub presence: Option<Presence>,
    pub activity: Option<String>,
    /// What they're doing, in full, as their profile shows it.
    pub activities: Activities,
    /// A Discord thread's channel, by room id: the thread lists under it.
    pub parent: Option<String>,
    /// A Discord forum, whose posts show in place of messages.
    pub forum: bool,
    /// What a Discord channel's icon shows besides.
    pub mark: ChannelMark,
    /// A Discord server's channel its channel list leaves out unless it's
    /// open or mentions this account, as Discord's client does with Show
    /// All Channels off for one this account doesn't follow; or a thread of
    /// one. A voice channel left out lists in a section of its own after
    /// the categories instead, as `AppState::unfollowed_voice` gives them.
    pub unlisted: bool,
    /// The server tag the other person in a one-to-one DM wears by their
    /// name, as the DM list shows it.
    pub tag: Option<ServerTag>,
    /// The other person is Discord's official account, which the DM list marks.
    pub official: bool,
    /// A one-to-one DM with no messages yet, where the DM list offers to wave.
    pub empty: bool,
    /// A Discord message request's latest message, when it's known.
    pub preview: Option<Box<RequestPreview>>,
    /// When the session of a Discord voice channel with people in it
    /// started, in Unix seconds, as Discord says; its row counts from it.
    pub voice_started: Option<u64>,
}

impl ChatRoom {
    /// It has messages: every room but a Matrix voice room, as a Discord
    /// voice channel has a chat beside its call.
    pub fn has_text(&self) -> bool {
        !self.voice || self.network == Network::Discord
    }

    /// A voice channel with a chat beside its call that this account may
    /// read.
    pub fn voice_chat(&self) -> bool {
        self.voice && self.has_text() && !self.locked
    }

    /// A call here is end-to-end encrypted: Discord's always are, by DAVE,
    /// and a Matrix room's when the room is.
    pub fn call_encrypted(&self) -> bool {
        self.network == Network::Discord || self.encrypted
    }
}

/// What reacting an account may do in a room, as Discord's client works it
/// out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reacts {
    /// None, as while timed out, or in an archived thread it may not open
    /// again.
    None,
    /// Only add to a reaction someone added already, or take its own back,
    /// as a Discord channel allows without Add Reactions.
    Existing,
    /// Add any reaction too.
    Any,
}

/// What a Discord channel's icon shows besides its being text, voice, a
/// forum or a thread, as Discord's client draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChannelMark {
    pub kind: MarkKind,
    /// @everyone may not see it, or may not connect to a voice channel,
    /// which a lock on the icon shows.
    pub private: bool,
    /// Age-restricted, which a warning sign on the icon shows.
    pub age_restricted: bool,
}

/// The kinds of Discord channel with an icon of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MarkKind {
    #[default]
    Plain,
    Announcement,
    /// A media channel, a forum of pictures and videos.
    Media,
    Stage,
    /// The server's rules channel, whatever its kind.
    Rules,
}

/// A Discord message request's latest message, as the requests list shows it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RequestPreview {
    /// Plain text on one line, or what files it carries.
    pub text: String,
    /// When it came, in Unix milliseconds.
    pub at: u64,
}

/// The most files one message carries, as Discord allows.
pub const MAX_FILES: usize = 10;

/// A Discord custom status: its text and emoji, and when it clears itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomStatus {
    pub text: String,
    /// A Unicode emoji, or a custom emoji's name.
    pub emoji: Option<String>,
    /// A custom emoji's id.
    pub emoji_id: Option<String>,
    /// Unix milliseconds when it clears itself; none when it stays.
    pub expires_at_ms: Option<u64>,
}

/// The game the Discord account shows it plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    pub name: String,
    /// When it started, in Unix milliseconds, when the game says.
    pub started_ms: Option<u64>,
}

/// A Discord friend request waiting for an answer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FriendRequest {
    /// Their Discord user id.
    pub id: String,
    pub name: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// Sent to this account, rather than by it.
    pub incoming: bool,
    /// Discord took it for spam.
    pub spam: bool,
}

/// Someone the Discord account blocked, as the blocked list shows them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Blocked {
    /// Their Discord user id.
    pub id: String,
    pub name: String,
    /// Their username, such as `ann`, when their name is a display name.
    pub username: Option<String>,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
}

/// A Discord friend, as the friends list shows them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Friend {
    /// Their Discord user id.
    pub id: String,
    /// The nickname this account gave them, else their name.
    pub name: String,
    pub nickname: Option<String>,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// The address of the decoration they wear around it.
    pub decoration: Option<Arc<str>>,
    /// Whether they're around, when Discord says, and their custom status or
    /// what they're doing.
    pub presence: Option<Presence>,
    pub activity: Option<String>,
    pub activities: Activities,
    /// When they became friends, in Unix milliseconds; written out only for
    /// the profile on screen.
    pub since: Option<u64>,
    /// How they draw their name, on Discord.
    pub style: Option<Arc<NameStyle>>,
}

/// A file waiting in the composer to go with the next message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    /// A picture the composer can preview.
    pub image: bool,
    /// Covered until clicked, where the room's network has spoilers.
    pub spoiler: bool,
}

impl Staged {
    /// The file at `path`, if it's one a message here may carry: at most
    /// `limit` bytes.
    pub fn read(path: PathBuf, limit: u64) -> Result<Self, String> {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let metadata = std::fs::metadata(&path)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .ok_or_else(|| format!("Icebreak could not read {name}."))?;
        if metadata.len() > limit {
            return Err(format!(
                "{name} is {}; files here can be up to {}.",
                file_size(metadata.len()),
                file_size(limit)
            ));
        }
        let image = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                ["png", "jpg", "jpeg", "gif", "webp"].contains(&extension.to_lowercase().as_str())
            });
        Ok(Self {
            path,
            name,
            size: metadata.len(),
            image,
            spoiler: false,
        })
    }
}

/// Why files dropped on the window can't go with the next message, in the
/// words of Discord's client, which refuses such a drop whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Something other than files, such as a folder.
    Invalid,
    /// With the files already waiting, more than [`MAX_FILES`].
    TooMany,
    /// One is larger than the conversation's limit, in bytes.
    TooLarge(u64),
}

impl Refusal {
    /// Why files dropped with `staged` waiting and a limit of `limit` bytes
    /// each can't go, if they can't.
    pub fn of(paths: &[PathBuf], staged: usize, limit: u64) -> Option<Self> {
        if paths.is_empty() || !paths.iter().all(|path| path.is_file()) {
            return Some(Self::Invalid);
        }
        if staged + paths.len() > MAX_FILES {
            return Some(Self::TooMany);
        }
        paths
            .iter()
            .any(|path| std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > limit))
            .then_some(Self::TooLarge(limit))
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Invalid => "Invalid file type",
            Self::TooMany => "Too many uploads!",
            Self::TooLarge(_) => "Your files are too powerful",
        }
    }

    pub fn help(&self) -> String {
        match self {
            Self::Invalid => "That file type is not supported.".into(),
            Self::TooMany => format!("You can only upload {MAX_FILES} files at a time!"),
            // As Discord's client writes sizes here, to two places.
            Self::TooLarge(limit) => format!(
                "Max file size is {:.2} MB please.",
                *limit as f64 / 1_048_576.
            ),
        }
    }
}

/// A file going with a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingFile {
    pub path: PathBuf,
    /// The public name, which can differ from the local scratch filename.
    pub name: String,
    /// Marked as a spoiler, which only Discord keeps.
    pub spoiler: bool,
}

impl From<&Staged> for OutgoingFile {
    fn from(file: &Staged) -> Self {
        Self {
            path: file.path.clone(),
            name: file.name.clone(),
            spoiler: file.spoiler,
        }
    }
}

impl From<PathBuf> for OutgoingFile {
    fn from(path: PathBuf) -> Self {
        Self {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path,
            spoiler: false,
        }
    }
}

/// A file size as people read it: bytes, KB, then MB.
pub fn file_size(bytes: u64) -> String {
    match bytes {
        0..1_024 => format!("{bytes} B"),
        1_024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1_024.),
        _ => {
            let megabytes = bytes as f64 / 1_048_576.;
            if megabytes.fract() == 0.0 {
                format!("{megabytes:.0} MB")
            } else {
                format!("{megabytes:.1} MB")
            }
        }
    }
}

/// Makes `list` share `items`, keeping what it held at each place where the
/// item there is the same one, or equal to it. Returns whether it changed.
pub fn sync_list<'a, T: PartialEq + 'a>(
    list: &mut Vec<Arc<T>>,
    items: impl IntoIterator<Item = &'a Arc<T>>,
) -> bool {
    sync_with(
        list,
        items,
        |held, item| Arc::ptr_eq(held, item) || **held == ***item,
        Arc::clone,
    )
}

/// [`sync_list`] for items made afresh: the list keeps what it held where
/// that's equal to the new item, so whoever shares it goes on sharing it.
pub fn share_list<T: PartialEq>(
    list: &mut Vec<Arc<T>>,
    items: impl IntoIterator<Item = T>,
) -> bool {
    sync_with(list, items, |held, item| **held == *item, Arc::new)
}

fn sync_with<T, I>(
    list: &mut Vec<Arc<T>>,
    items: impl IntoIterator<Item = I>,
    same: impl Fn(&Arc<T>, &I) -> bool,
    share: impl Fn(I) -> Arc<T>,
) -> bool {
    let mut changed = false;
    let mut count = 0;
    for item in items {
        match list.get_mut(count) {
            Some(held) if same(held, &item) => {}
            Some(held) => {
                *held = share(item);
                changed = true;
            }
            None => {
                list.push(share(item));
                changed = true;
            }
        }
        count += 1;
    }
    changed |= list.len() > count;
    list.truncate(count);
    // Growing a room at a time can leave room for twice as many.
    if list.capacity() > count + count / 4 {
        list.shrink_to_fit();
    }
    changed
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct VoicePerson {
    pub id: String,
    pub name: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// Muted or deafened, by themselves or by a Discord server.
    pub muted: bool,
    pub deafened: bool,
    /// Muted or deafened by the Discord server, which shows in red.
    pub server_muted: bool,
    /// Discord won't let them speak here (`suppress`): no Speak
    /// permission, the AFK channel, a stage's audience.
    pub speaking_blocked: bool,
    pub server_deafened: bool,
    /// Sharing their screen.
    pub streaming: bool,
    /// Their camera is on.
    pub video: bool,
    /// This account, in the call on another client, as Discord shows it:
    /// dimmed, without its icons.
    pub elsewhere: bool,
    /// When Icebreak saw them join the call, in Unix seconds; none for those
    /// already in it when it started.
    pub joined: Option<u64>,
    /// How they draw their name in the call's server, or everywhere, and
    /// the server tag they wear by it, on Discord.
    pub style: Option<Arc<NameStyle>>,
    pub tag: Option<ServerTag>,
}

#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct ChatServer {
    pub id: String,
    pub name: String,
    pub channels: Vec<String>,
    /// A Discord server, reached through the linked Discord account.
    pub discord: bool,
    /// Its unread messages don't mark it in the rail; mentions still do.
    pub muted: bool,
    /// Out of reach in a Discord outage, shown as last known until it's back.
    pub unavailable: bool,
    /// The address of the server's icon; see [`DiscordCommand::Pictures`].
    pub icon: Option<String>,
    /// The tag its members can wear, if it offers one.
    pub tag: Option<ServerTag>,
    /// The folder it sits in on the rail. A folder's servers come one after
    /// another in [`RoomIndex::servers`].
    pub folder: Option<ServerFolder>,
    /// Its muted channels stay out of the channel list, as this account's
    /// Discord notification settings for it say.
    pub hide_muted: bool,
    /// A Discord Community server, whose channel list opens Browse
    /// Channels.
    pub community: bool,
    /// Server onboarding is enabled with prompts (`GUILD_ONBOARDING_HAS_PROMPTS`).
    pub onboarding: bool,
    /// This account has not yet completed the server's onboarding prompts.
    pub onboarding_needed: bool,
    /// This account is still pending membership verification (rules gate).
    pub pending_verification: bool,
    /// The room id of its inactive (AFK) voice channel, which the rail
    /// leaves out of who is in voice, as Discord's server list does.
    pub afk_channel: Option<String>,
    /// The room ids of the channels this account pinned to the top of its
    /// channel list, a Discord server's, in the order they show there.
    pub pinned: Vec<String>,
    /// The address of its banner, which tops its channel list.
    pub banner: Option<String>,
    /// Verified or partnered, which its name carries a tick for.
    pub verified: bool,
    /// When its paused invites resume, in Unix seconds ([`u64::MAX`] for
    /// no end), for an account that may Manage Server, which its rail
    /// tooltip tells while they're paused, as Discord's does. None for
    /// anyone else, or invites that aren't paused.
    pub invites_paused_until: Option<u64>,
    /// Its scheduled events that haven't ended, soonest first, which its
    /// channel list counts in an "N Events" row.
    pub events: Vec<ServerEvent>,
    /// How many boosts it has, when its owner shows the boost progress bar
    /// above its channels.
    pub boosts: Option<u32>,
    /// Its boost level, 1 to 3, which its header shows as a badge; none
    /// below level 1.
    pub premium_tier: Option<u8>,
    /// How many boosts it has, whether or not its progress bar shows,
    /// which the Server Boosts row's dialog counts.
    pub boost_count: u32,
}

/// A Discord server's scheduled event, as its events list shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ServerEvent {
    pub id: String,
    pub name: String,
    /// When it starts, in seconds since the epoch.
    pub start: i64,
    /// Where it is, if it says.
    pub location: Option<String>,
    /// Under way now.
    pub active: bool,
    pub interested: u64,
}

/// Where a Discord channel or category goes in its server's channel list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelPlacement {
    pub room: String,
    /// Its position among those it lists with.
    pub position: i64,
    /// For a channel moving to another category, that category's room id,
    /// none for none.
    pub parent: Option<Option<String>>,
}

/// A Discord server's role, as a roles menu lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerRole {
    pub id: String,
    pub name: String,
    /// Higher roles list first, and outrank lower ones.
    pub position: i64,
    /// Its RGB colour, if it has one.
    pub color: Option<u32>,
    /// An integration such as a bot or boosting gives it; nobody grants or
    /// takes it by hand.
    pub managed: bool,
}

/// What a Discord server's roles may let this account do, as Discord names
/// it: `Application::may` asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    CreateInvite,
    Kick,
    Ban,
    /// Time members out.
    Moderate,
    ManageRoles,
    ManageChannels,
    ManageServer,
    /// Change its own nickname.
    ChangeNickname,
    ManageNicknames,
    ViewChannel,
    SendMessages,
    /// Read a channel's earlier messages, which its list of threads needs
    /// for the archived ones and its search, and starting a public thread.
    ReadHistory,
    CreatePublicThreads,
    CreatePrivateThreads,
    /// Remove others' reactions, among more.
    ManageMessages,
    /// Post polls, besides sending messages.
    SendPolls,
    /// Send voice messages, besides sending messages.
    SendVoiceMessages,
    /// Manage threads and forum posts, and give posts a forum's moderated
    /// tags.
    ManageThreads,
    /// Join a voice channel.
    Connect,
    /// Any permission that opens the server's settings: Manage Server,
    /// Manage Roles, Ban Members and more, as Discord's client has them.
    Settings,
    /// Mute, deafen, and move or disconnect members in voice channels.
    MuteMembers,
    DeafenMembers,
    MoveMembers,
    ViewAuditLog,
    /// Change and delete any of a server's emoji and stickers, and add
    /// them and change one's own.
    ManageExpressions,
    CreateExpressions,
    /// Using another server's emoji here, in a message or a reaction.
    UseExternalEmojis,
    /// Sending another server's stickers here.
    UseExternalStickers,
    /// Links sent here show their previews.
    EmbedLinks,
    /// Files may go with a message here.
    AttachFiles,
    /// Create scheduled events, as Discord's client asks before showing its
    /// Events row: managing them all isn't enough on its own.
    CreateEvents,
    /// Administrator, which Discord's client asks before showing its
    /// Server Boosts row.
    Administrator,
    /// Managing a server's webhooks, which opens Integrations in Server Settings.
    ManageWebhooks,
}

/// Which messages notify, in a Discord server or channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyLevel {
    All,
    Mentions,
    Nothing,
}

/// How a Discord server, channel or category notifies this account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notifications {
    /// Muted itself, at least till `muted_until`. A channel in a muted
    /// category shows muted too ([`ChatRoom::muted`]), but isn't itself.
    pub muted: bool,
    /// When the mute ends, in Unix milliseconds; none while it lasts until
    /// unmuted.
    pub muted_until: Option<u64>,
    /// Its own level; none to follow its category, or for a server, the
    /// server's default.
    pub level: Option<NotifyLevel>,
    /// The level that applies when `level` is none, as a menu's subtitle
    /// shows it.
    pub inherited: NotifyLevel,
}

/// Effective privacy settings for one Discord server (true = allowed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerPrivacy {
    pub direct_messages: bool,
    pub message_requests: bool,
    pub activity_status: bool,
    pub activity_joining: bool,
}

impl Default for ServerPrivacy {
    fn default() -> Self {
        Self {
            direct_messages: true,
            message_requests: true,
            activity_status: true,
            activity_joining: true,
        }
    }
}

/// How a Discord server notifies this account, and its switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerNotifications {
    pub own: Notifications,
    /// @everyone and @here don't call on this account.
    pub suppress_everyone: bool,
    /// Role mentions don't call on this account.
    pub suppress_roles: bool,
    /// See [`ChatServer::hide_muted`].
    pub hide_muted: bool,
    /// Its channel list shows every channel, not only those this account
    /// follows; none where it can't choose, outside a Community server.
    pub show_all: Option<bool>,
}

/// A change to a Discord server's, channel's or category's notification
/// settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationChange {
    Mute(Muting),
    /// Which messages notify; none to follow the category's or the server's.
    Level(Option<NotifyLevel>),
    /// The rest are a server's alone.
    HideMuted(bool),
    SuppressEveryone(bool),
    SuppressRoles(bool),
}

/// A change to a Discord thread's shared metadata.
#[derive(Clone, Debug)]
pub enum ThreadEdit {
    Name(String),
    Tags(Vec<String>),
    Archived(bool),
}

/// What a Discord channel is: a text or voice channel, or a category.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChannelKind {
    #[default]
    Text,
    Voice,
    Category,
}

/// A voice datacenter Discord offers for manual selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceRegion {
    pub id: String,
    pub name: String,
}

/// What a Discord channel's dialog sets: its name, and for a text channel
/// its topic, how many seconds its slowmode makes each person wait between
/// messages, and whether it's age-restricted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelSettings {
    pub name: String,
    pub topic: String,
    pub slowmode: u32,
    pub nsfw: bool,
    pub rtc_region: Option<String>,
    pub voice_regions: Arc<[VoiceRegion]>,
    pub voice_regions_unavailable: bool,
}

/// A folder of servers on the rail, as Discord's server list keeps them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ServerFolder {
    /// Unique across networks, such as `discord-folder:7`.
    pub id: String,
    /// Its name; none when it has none, and the rail names it by its servers.
    pub name: Option<String>,
    /// Its colour as RGB; none for the default.
    pub color: Option<u32>,
}

/// A room's standing from its power levels: Matrix's admin is 100 and moderator 50.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Admin,
    Moderator,
    Member,
}

/// The server tag a Discord user wears beside their name: a few letters
/// from a server they represent, with that server's badge.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ServerTag {
    pub text: Arc<str>,
    /// The address of the badge's picture; see [`DiscordCommand::Pictures`].
    pub badge: Option<Arc<str>>,
    /// The Discord server it's from, by its guild id, whose card it opens;
    /// none when that isn't known.
    pub guild: Option<NonZeroU64>,
}

/// A nameplate someone equips from Discord's shop: a strip of picture behind
/// their row in a member list or their account card, in a palette's colour.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Nameplate {
    /// The address of its picture; see [`DiscordCommand::Pictures`].
    pub picture: Arc<str>,
    /// The RGB colours its gradient takes from its palette, on a dark theme
    /// and on a light one; none leaves the picture bare.
    pub colors: Option<[u32; 2]>,
}

/// A Discord display name style: how someone's name is drawn, with up to
/// five colours. See `icebreak_discord::collectibles::Style` for the ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NameStyle {
    pub font: u8,
    pub effect: u8,
    len: u8,
    colors: [u32; 5],
}

impl NameStyle {
    /// A style with up to five of `colors`.
    pub fn new(font: u8, effect: u8, colors: &[u32]) -> Self {
        let len = colors.len().min(5);
        let mut kept = [0; 5];
        kept[..len].copy_from_slice(&colors[..len]);
        Self {
            font,
            effect,
            len: len as u8,
            colors: kept,
        }
    }

    /// The RGB colours it asks for.
    pub fn colors(&self) -> &[u32] {
        &self.colors[..usize::from(self.len)]
    }
}

/// One layer of a profile effect: an animated picture laid over a profile
/// card at a place, shown from a time for a duration, and again after a delay
/// when it loops. Times are milliseconds after the card opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectLayer {
    /// The address of its picture; see [`DiscordCommand::Pictures`].
    pub src: String,
    pub x: i32,
    pub y: i32,
    pub start: u32,
    pub duration: u32,
    pub looped: bool,
    pub loop_delay: u32,
}

/// A Discord profile effect, which plays over a profile card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileEffect {
    /// The SKU a profile names it by.
    pub sku: String,
    /// The picture that shows while it doesn't play.
    pub still: Option<String>,
    /// Its layers, the lowest first.
    pub layers: Vec<EffectLayer>,
}

impl ProfileEffect {
    /// The addresses of its pictures.
    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        self.still
            .as_deref()
            .into_iter()
            .chain(self.layers.iter().map(|layer| layer.src.as_str()))
    }
}

/// Whether a picture is a layer of a profile frame,
/// `/collectibles-shop/{sku}/{id}/static`, where a decoration's or
/// nameplate's still is `/collectibles-shop/{sku}/static`.
pub fn is_frame_layer(url: &str) -> bool {
    url.split_once("/collectibles-shop/")
        .is_some_and(|(_, rest)| rest.ends_with("/static") && rest.matches('/').count() == 2)
}

/// The address of a banner's moving version: Discord's moving pictures have
/// hashes that start with `a_`, and come as GIFs.
pub fn moving_banner(url: &str) -> Option<String> {
    let (start, end) = url.split_once(".png?")?;
    let hash = start.rsplit('/').next()?;
    hash.starts_with("a_").then(|| format!("{start}.gif?{end}"))
}

/// Marks the address of a profile effect's picture, which decodes at the
/// card's size rather than an avatar's.
pub const EFFECT_PICTURE: &str = "#effect";

/// A person's profile, as their profile card shows it. Matrix gives what the
/// member list knows; Discord adds the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Their Discord user id or Matrix ID, as in [`ChatMember::id`].
    pub id: String,
    pub name: String,
    /// Their Discord username or Matrix ID.
    pub handle: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// The address of the decoration they wear around it.
    pub decoration: Option<Arc<str>>,
    /// How they draw their name.
    pub style: Option<Arc<NameStyle>>,
    /// The SKU of the profile effect they equip, which
    /// [`Event::ProfileEffect`] describes.
    pub effect: Option<String>,
    /// The layers of the frame around their card, the back ones first; none
    /// without one, or until [`Event::ProfileFrame`] says what it is.
    pub frame: Arc<[ProfileFrameLayer]>,
    /// The two colours of their profile's theme, when they set one.
    pub theme: Option<[u32; 2]>,
    /// Their Discord profile is private: it hides some of what it holds
    /// from those who aren't their friends.
    pub private: bool,
    /// The address of their banner, and its colour when there's no picture.
    pub banner: Option<String>,
    pub accent: Option<u32>,
    pub pronouns: String,
    /// Their "About me", as Markdown.
    pub bio: String,
    pub presence: Option<Presence>,
    pub activity: Option<String>,
    pub activities: Activities,
    /// Their roles, highest first: Discord roles in this server, or Matrix
    /// room roles above member.
    pub roles: Vec<ProfileRole>,
    /// When they made their Discord account, as a date.
    pub created: Option<String>,
    /// When they joined this server, as a date.
    pub joined: Option<String>,
    /// The server `joined` is of, whose icon shows beside it: its name and
    /// the address of its icon.
    pub server_name: String,
    pub server_icon: Option<String>,
    /// The servers and friends this account shares with them.
    pub servers: Vec<ProfileServer>,
    pub friends: Vec<ProfileFriend>,
    /// The server tag they wear by their name, on Discord.
    pub tag: Option<ServerTag>,
    /// The badges their Discord profile shows, in Discord's order.
    pub badges: Vec<ProfileBadge>,
    /// The custom emoji in their bio, which show as their pictures once
    /// those arrive; the bio names each as `:name:`.
    pub bio_emoji: Vec<CustomEmoji>,
    /// The note this account keeps on them, as the full profile edits it.
    pub note: String,
    /// The accounts on other services their profile shows.
    pub connections: Vec<ProfileConnection>,
    /// The widgets on their Discord board.
    pub widgets: Vec<ProfileWidget>,
    /// Where their Discord wishlist is, if they have one that's said.
    pub wishlist_place: Option<WishlistPlace>,
    /// Their Discord wishlist, as far as it's been asked for.
    pub wishlist: Wishlist,
    /// Their board's games and applications were asked after, and came.
    pub board_asked: bool,
    pub board_named: bool,
    /// What they did lately, once asked for.
    pub recent: Vec<RecentActivity>,
    pub recent_asked: bool,
    /// Discord's answer to it came, even an empty or failed one.
    pub recent_came: bool,
}

/// One picture of a profile frame; see `icebreak_discord::profile::FrameLayer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileFrameLayer {
    pub src: String,
    pub kind: String,
    pub anchor: String,
    pub front: bool,
}

/// A past thing on someone's Activity tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentActivity {
    pub title: String,
    pub subtitle: String,
    pub picture: Option<String>,
    pub music: bool,
    /// When it ended, in Unix milliseconds.
    pub at: Option<u64>,
    /// A game played, and how many days in a row, "13x Streak".
    pub game: bool,
    pub streak: Option<u32>,
}

/// A widget on a Discord board.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileWidget {
    pub title: String,
    /// The application it shows, whose name is its title once it's asked.
    pub application: Option<String>,
    pub games: Vec<ProfileGame>,
    /// It lists games, rather than something shown only in Discord.
    pub lists_games: bool,
}

/// A game on a widget.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileGame {
    pub id: String,
    pub name: String,
    /// The address of its picture.
    pub icon: Option<String>,
    /// What they said about it.
    pub comment: Option<String>,
    /// How they play it, in Discord's words: `intermediate`, `obsessed`.
    pub tags: Vec<String>,
}

/// Where a Discord wishlist is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WishlistPlace {
    pub id: String,
    /// Only its owner may see it.
    pub private: bool,
}

/// An item on a Discord wishlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WishlistItem {
    pub name: String,
    /// The address of its picture, for those that have one.
    pub picture: Option<String>,
}

/// A Discord wishlist, as far as Icebreak has asked for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Wishlist {
    /// Nobody opened it yet.
    #[default]
    Unasked,
    /// Discord is being asked.
    Loading,
    Loaded(Vec<WishlistItem>),
    /// Discord won't show it to this account.
    Hidden,
    /// Discord didn't answer or wasn't understood.
    Failed,
}

/// An account on another service on a profile, such as Steam.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileConnection {
    /// The service: `steam`, `twitch`, `github`.
    pub kind: String,
    pub name: String,
    pub verified: bool,
    /// Where the account is, when it can be opened.
    pub url: Option<String>,
    /// When the account was made, as a date, when the service says.
    pub since: Option<String>,
}

/// A badge on a profile, such as HypeSquad Bravery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileBadge {
    /// What it says on hover.
    pub description: String,
    /// The address of its picture; see [`DiscordCommand::Pictures`].
    pub icon: String,
    /// Where a click on it goes, when it goes anywhere.
    pub link: Option<String>,
    /// What its tooltip shows when it levels up.
    pub level: Option<ProfileBadgeLevel>,
}

/// The level a badge has reached, as its tooltip shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileBadgeLevel {
    /// The kind of badge, above the level's name.
    pub kind: Option<String>,
    /// The level's name.
    pub title: String,
    /// How far along they are.
    pub progress: String,
    /// The address of the large picture of the level.
    pub picture: String,
}

/// A server a profile's person shares with this account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileServer {
    /// As in [`ChatServer::id`].
    pub id: String,
    pub name: String,
    /// The addresses of its icon and banner; see [`DiscordCommand::Pictures`].
    pub icon: Option<String>,
    pub banner: Option<String>,
    /// How many members it has, when known, and channels this account sees.
    pub members: Option<u64>,
    pub channels: usize,
    /// The person's nickname there, when they set one.
    pub nick: Option<String>,
}

/// A friend a profile's person shares with this account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileFriend {
    /// Their Discord user id.
    pub id: String,
    pub name: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileRole {
    /// Its id, which a plugin's role menu row names; the name where roles
    /// have no ids.
    pub id: String,
    pub name: String,
    /// Its RGB colour, for a coloured Discord role.
    pub color: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMember {
    pub id: String,
    /// A Discord application's account, which the list marks APP.
    pub bot: bool,
    /// The display name, or the user ID without one, as on the member's messages.
    pub name: String,
    /// Their Discord username, such as `ann`.
    pub username: Option<String>,
    pub role: Role,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// The address of the decoration they wear around it, and their
    /// nameplate, which a member list draws behind their row.
    pub decoration: Option<Arc<str>>,
    pub nameplate: Option<Nameplate>,
    /// How they draw their name.
    pub style: Option<Arc<NameStyle>>,
    /// The heading Discord lists them under, with its size, such as
    /// `Online — 12`. Matrix members are grouped by `role` instead.
    pub group: Option<String>,
    /// The address of the picture of the role their group is, and of the
    /// highest of their roles that has one, which a member list draws by
    /// the group's heading and by their name.
    pub group_icon: Option<Arc<str>>,
    pub role_icon: Option<Arc<str>>,
    /// Whether they're around; Matrix members have no presence here.
    pub presence: Option<Presence>,
    /// The RGB colour of their name, from their highest coloured Discord role,
    /// and where its gradient ends when that role's name is one.
    pub color: Option<u32>,
    pub color_end: Option<(u32, Option<u32>)>,
    /// Their custom status, else what they're doing, from Discord, and
    /// what they're doing in full.
    pub activity: Option<String>,
    pub activities: Activities,
    /// Their Discord roles' ids, as far as they're known, shared with what
    /// learned them; empty for Matrix. See `Application::server_roles`.
    pub roles: Arc<[String]>,
    /// When their Discord timeout ends, in Unix milliseconds, while they're
    /// timed out as far as Icebreak knows.
    pub timed_out_until: Option<u64>,
    /// The server tag they wear by their name, on Discord.
    pub tag: Option<ServerTag>,
    /// Since when they've boosted the Discord server, in Unix milliseconds,
    /// while they do.
    pub boosting_since: Option<u64>,
}

/// Someone to start a DM with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    /// Their Discord or Matrix user id.
    pub id: String,
    pub name: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// Who they are to this account, such as "Discord friend", or their Matrix id.
    pub detail: String,
    pub discord: bool,
}

/// A role or group a message can mention, such as a Discord role or @everyone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionGroup {
    pub name: String,
    /// How a message says it on its network, such as `<@&20>` or `@everyone`.
    pub mention: String,
    /// The RGB colour of the role.
    pub color: Option<u32>,
    /// A channel, which `#` mentions, rather than a role or group.
    pub channel: bool,
    /// A voice channel, which the suggestions mark with a speaker.
    pub voice: bool,
}

/// Whether a Discord member is around, as their status dot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Presence {
    Online,
    /// Online, and only on a phone.
    Mobile,
    Idle,
    DoNotDisturb,
    Offline,
}

/// The presence a Discord account can select.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountPresence {
    #[default]
    Online,
    Idle,
    DoNotDisturb,
    Invisible,
}

impl AccountPresence {
    pub fn from_wire(status: &str) -> Option<Self> {
        match status {
            "online" => Some(Self::Online),
            "idle" => Some(Self::Idle),
            "dnd" => Some(Self::DoNotDisturb),
            "invisible" => Some(Self::Invisible),
            _ => None,
        }
    }

    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Idle => "idle",
            Self::DoNotDisturb => "dnd",
            Self::Invisible => "invisible",
        }
    }

    pub fn indicator(self) -> Presence {
        match self {
            Self::Online => Presence::Online,
            Self::Idle => Presence::Idle,
            Self::DoNotDisturb => Presence::DoNotDisturb,
            Self::Invisible => Presence::Offline,
        }
    }
}

pub struct RoomIndex {
    pub rooms: Vec<ChatRoom>,
    pub servers: Vec<ChatServer>,
}

/// Where a message is in the SDK's persistent send queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delivery {
    #[default]
    Sent,
    Sending,
    /// Percentage of attachment bytes supplied to the upload requests.
    Uploading(u8),
    /// A connection problem paused the queue; Icebreak sends it when the connection returns.
    Waiting,
    /// The server refused it; it stays until the user retries or cancels it.
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub author: String,
    /// The address of the author's avatar, where the network gives one; see
    /// [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    pub body: String,
    /// The original includes an image attachment, with or without a caption.
    pub has_image: bool,
    /// The Discord custom emoji in `body`, which show as pictures once their
    /// pictures arrive.
    pub emoji: Vec<CustomEmoji>,
    /// The original message's item, to jump to it; none when it's gone.
    pub item: Option<String>,
    /// The author's role colour, where the network gives one.
    pub color: Option<u32>,
    /// The author's server tag, which Discord's quote shows after the name.
    pub tag: Option<ServerTag>,
}

/// Who used which Discord app command a message answers, as the line
/// above it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsedCommand {
    /// Who used it, by name in the conversation, and Matrix-style user id,
    /// which opens their card.
    pub user: String,
    pub sender: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// Their role colour, where the network gives one.
    pub color: Option<u32>,
    /// The command as the line names it: `/name sub` for a slash command,
    /// its name for one used from a person's or message's menu.
    pub name: String,
    /// A slash command, which clicking puts in the composer for its picker
    /// to find: its name without the `/` or its subcommands.
    pub slash: Option<String>,
    /// The person a command from their menu was used on, by name.
    pub target: Option<String>,
}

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

/// A message a search found, and the room it's in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchHit {
    pub room: String,
    pub message: ChatMessage,
    /// A thread it's in that isn't listed, as Discord sent it with the
    /// results: its name, and its channel's room id.
    pub thread: Option<(String, Option<String>)>,
}

/// A room's unread messages, as the inbox's Unreads tab shows them: the
/// oldest first, and whether more came after them than it shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnreadPage {
    pub messages: Vec<ChatMessage>,
    pub more: bool,
}

/// What a request for this account's recent mentions asks Discord for, as
/// its Mentions inbox's filter menu sets it: whether @everyone and @here
/// mentions count (`everyone`), whether role mentions do (`roles`), and
/// with a server's id, only that server's (`guild_id`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionsQuery {
    pub everyone: bool,
    pub roles: bool,
    pub server: Option<String>,
}

impl Default for MentionsQuery {
    /// As Discord's client asks before its filter changes: every kind,
    /// from every server.
    fn default() -> Self {
        Self {
            everyone: true,
            roles: true,
            server: None,
        }
    }
}

impl MentionsQuery {
    /// Whether it may list a mention `before` didn't: a kind turned back on,
    /// or a server's limit lifted or moved.
    pub fn widens(&self, before: &MentionsQuery) -> bool {
        (self.everyone && !before.everyone)
            || (self.roles && !before.roles)
            || (before.server.is_some() && self.server != before.server)
    }
}

/// The order a search's results come in, as its Sort menu offers them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchSort {
    #[default]
    Newest,
    Oldest,
    Relevant,
}

/// What a search came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Searched {
    /// A page of the messages found, and how many in all, which may grow
    /// while Discord is still `indexing_older` messages; `words` are what
    /// Discord was asked to find, without the filters.
    Page {
        total: u32,
        hits: Vec<SearchHit>,
        words: String,
        indexing_older: bool,
    },
    /// Discord is indexing what's searched: it'll be asked `again`, or it
    /// was asked as often as its client asks.
    Indexing { again: bool },
}

/// A Discord channel's topic, as its header shows it: Markdown with
/// mentions by name, as a message's body is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Topic {
    pub body: String,
    pub mentions: Vec<crate::mention::Mentioned>,
    /// Where the body shows mentions, emoji and times in place of tags.
    pub marks: Vec<crate::rich::Mark>,
    pub emoji: Vec<CustomEmoji>,
}

/// The size custom emoji pictures are downloaded at: enough for text's emoji on
/// a doubled display, and for a message of nothing but emoji.
pub const EMOJI_PICTURE_SIZE: u32 = 64;

/// A server's custom emoji that this account may use where it's writing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmojiSet {
    /// The server, by its server id.
    pub id: String,
    pub server: String,
    /// The address of the server's icon; see [`ChatServer::icon`].
    pub icon: Option<String>,
    pub emoji: Vec<CustomEmoji>,
}

/// `text` with each `:name:` of a usable custom emoji, outside code, in Discord's
/// form, `<:name:id>`. The first emoji of a name wins.
pub fn wire_emoji(text: &str, usable: &[CustomEmoji]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut code = false;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        if next == '`' {
            code = !code;
        }
        if !code
            && next == ':'
            && !out.ends_with('<')
            && !out.ends_with("<a")
            && let Some(end) = rest[1..].find(':')
            && let name = &rest[1..1 + end]
            && name.len() >= 2
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && let Some(emoji) = usable
                .iter()
                .find(|emoji| emoji.text[1..emoji.text.len() - 1] == *name)
        {
            let animated = if emoji.animated { "a" } else { "" };
            let _ = write!(out, "<{animated}:{name}:{}>", emoji.id);
            rest = &rest[end + 2..];
            continue;
        }
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub key: String,
    pub count: usize,
    pub mine: bool,
}

/// Someone who reacted to a message, as a list of them shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reactor {
    /// Their user id.
    pub id: String,
    /// Their name where the message is.
    pub name: String,
    /// Their username, or Matrix id; empty when it's their name.
    pub username: String,
    /// Their avatar's address; empty for none.
    pub avatar: String,
    /// It's this account.
    pub me: bool,
}

/// A decoded, size-limited preview. Icebreak never hands undecoded media to the UI.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// The picture, or an animation's first frame.
    pub rgba: Pixels,
    /// What moves; none for a still.
    pub animation: Option<Animation>,
}

/// A picture's pixels. Once the UI has said how to make its own buffers
/// ([`set_pixel_buffers`]), they're made in one, in its format, which it shows
/// without a copy; until then, and without a UI, they're a plain vector of
/// straight RGBA. Anything leaving Icebreak takes [`Pixels::straight_rgba`].
pub struct Pixels(pub(super) Storage);

pub(super) enum Storage {
    Ready(Box<dyn PixelBuffer>),
    #[cfg(feature = "discord")]
    Icon(Box<Icon>),
}

/// A small icon usually needs just one fitted copy in the window. Give
/// its first fit the decoded pixels. A second size, a profile colour or
/// a full-size view promotes it to a permanent full-size buffer instead.
#[cfg(feature = "discord")]
pub(super) struct Icon {
    pub(super) source: std::sync::Mutex<IconSource>,
    pub(super) full: std::sync::OnceLock<Pixels>,
}

#[cfg(feature = "discord")]
pub(super) struct IconSource {
    pub(super) first: Option<Pixels>,
    pub(super) png: Box<[u8]>,
}

#[cfg(feature = "discord")]
impl Icon {
    fn full(&self) -> &Pixels {
        self.full.get_or_init(|| {
            let mut source = self.source.lock().unwrap();
            let png = std::mem::take(&mut source.png);
            source.first.take().unwrap_or_else(|| {
                // The very same immutable, size-checked 128 px PNG already
                // decoded on the worker. No disk or network access here.
                decode_picture(&png, ICON_SIDE, ICON_SIDE)
                    .expect("previously decoded icon")
                    .rgba
            })
        })
    }
}

/// Memory a picture's pixels live in.
pub trait PixelBuffer: std::any::Any + Send + Sync {
    fn bytes(&self) -> &[u8];

    /// The pixels as straight RGBA, whatever format the buffer keeps.
    fn straight_rgba(&self) -> Vec<u8> {
        self.bytes().to_vec()
    }
}

impl PixelBuffer for Vec<u8> {
    fn bytes(&self) -> &[u8] {
        self
    }
}

/// Makes a buffer for a `width` by `height` picture holding `rgba`.
pub type MakePixels = fn(u32, u32, Vec<u8>) -> Box<dyn PixelBuffer>;

static MAKE_PIXELS: std::sync::OnceLock<MakePixels> = std::sync::OnceLock::new();

/// Makes every picture's pixels with `make` from now on.
pub fn set_pixel_buffers(make: MakePixels) {
    let _ = MAKE_PIXELS.set(make);
}

impl Pixels {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self(Storage::Ready(match MAKE_PIXELS.get() {
            Some(make) => make(width, height, rgba),
            None => Box::new(rgba),
        }))
    }

    fn inner(&self) -> &dyn PixelBuffer {
        match &self.0 {
            Storage::Ready(pixels) => pixels.as_ref(),
            #[cfg(feature = "discord")]
            Storage::Icon(icon) => icon.full().inner(),
        }
    }

    /// The decoded source of a scaled copy. Call only on a cache miss.
    pub fn take_for_fit(&self) -> Option<Self> {
        #[cfg(feature = "discord")]
        if let Storage::Icon(icon) = &self.0 {
            return icon.source.lock().unwrap().first.take();
        }
        None
    }

    /// The buffer the pixels are in, when it's a `T`.
    pub fn buffer<T: PixelBuffer>(&self) -> Option<&T> {
        (self.inner() as &dyn std::any::Any).downcast_ref()
    }

    /// A copy as straight RGBA, as files, the clipboard and notifications
    /// take pictures: the UI's own buffers may keep another byte order.
    pub fn straight_rgba(&self) -> Vec<u8> {
        self.inner().straight_rgba()
    }
}

impl Default for Pixels {
    fn default() -> Self {
        Self(Storage::Ready(Box::new(Vec::new())))
    }
}

impl std::ops::Deref for Pixels {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.inner().bytes()
    }
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Pixels({} bytes)", self.len())
    }
}

impl PartialEq for Pixels {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Pixels {}

/// An animation, kept as its file and decoded a frame at a time as it shows:
/// decoded whole, a few seconds of a GIF take tens of megabytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Animation {
    /// How long each frame shows, in milliseconds.
    pub delays: Vec<u32>,
    /// How many times its file says it plays, before holding its last frame;
    /// 0 for ever.
    pub plays: u32,
    pub(super) file: AnimationFile,
    pub(super) format: AnimationFormat,
}

/// Where an animation's file is: in memory, or on disk, where Icebreak keeps
/// the pictures it downloaded, and where it takes no memory.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AnimationFile {
    Memory(Arc<[u8]>),
    Disk(PathBuf),
    /// As Discord's cache keeps it, perhaps encrypted.
    #[cfg(feature = "discord")]
    Kept(icebreak_discord::cache::KeptPicture),
}

impl AnimationFile {
    /// `data`, or `kept` when that's its file.
    pub(super) fn of(data: &[u8], kept: Option<&std::path::Path>) -> Self {
        kept.map_or_else(
            || Self::Memory(Arc::from(data)),
            |file| Self::Disk(file.to_owned()),
        )
    }

    fn open(&self) -> Option<AnimationReader> {
        match self {
            Self::Memory(data) => Some(AnimationReader::Memory(std::io::Cursor::new(data.clone()))),
            Self::Disk(path) => std::fs::File::open(path)
                .inspect_err(|error| tracing::debug!(%error, "could not read an animation"))
                .ok()
                .map(|file| AnimationReader::Disk(std::io::BufReader::new(file))),
            #[cfg(feature = "discord")]
            Self::Kept(kept) => kept
                .open()
                .inspect_err(|error| tracing::debug!(%error, "could not read an animation"))
                .ok()
                .map(|file| AnimationReader::Kept(std::io::BufReader::new(file))),
        }
    }
}

/// An animation's file, read from the start.
pub(crate) enum AnimationReader {
    Memory(std::io::Cursor<Arc<[u8]>>),
    Disk(std::io::BufReader<std::fs::File>),
    #[cfg(feature = "discord")]
    Kept(std::io::BufReader<icebreak_discord::cache::KeptReader>),
}

impl std::io::Read for AnimationReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Memory(reader) => reader.read(buffer),
            Self::Disk(reader) => reader.read(buffer),
            #[cfg(feature = "discord")]
            Self::Kept(reader) => reader.read(buffer),
        }
    }
}

impl std::io::BufRead for AnimationReader {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        match self {
            Self::Memory(reader) => reader.fill_buf(),
            Self::Disk(reader) => reader.fill_buf(),
            #[cfg(feature = "discord")]
            Self::Kept(reader) => reader.fill_buf(),
        }
    }

    fn consume(&mut self, amount: usize) {
        match self {
            Self::Memory(reader) => reader.consume(amount),
            Self::Disk(reader) => reader.consume(amount),
            #[cfg(feature = "discord")]
            Self::Kept(reader) => reader.consume(amount),
        }
    }
}

impl std::io::Seek for AnimationReader {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::Memory(reader) => reader.seek(to),
            Self::Disk(reader) => reader.seek(to),
            #[cfg(feature = "discord")]
            Self::Kept(reader) => reader.seek(to),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AnimationFormat {
    Gif,
    Png,
    WebP,
    #[cfg(feature = "discord")]
    Video,
    #[cfg(feature = "discord")]
    Lottie,
}

impl Picture {
    /// An animation's frames from the first, as RGBA at the picture's size,
    /// each decoded as it's taken; none for a still.
    pub fn frames(&self) -> Box<dyn Iterator<Item = Vec<u8>>> {
        let Some(animation) = &self.animation else {
            return Box::new(std::iter::empty());
        };
        let (width, height) = (self.width, self.height);
        let Some(file) = animation.file.open() else {
            return Box::new(std::iter::empty());
        };
        let frames: Box<dyn Iterator<Item = Vec<u8>>> = match animation.format {
            #[cfg(feature = "discord")]
            AnimationFormat::Lottie => {
                let frames = match file {
                    // The JSON held already, rather than a copy of it.
                    AnimationReader::Memory(data) => {
                        crate::lottie::Frames::new(data.get_ref(), width, height)
                    }
                    file => {
                        use std::io::Read;
                        let mut data = Vec::new();
                        file.take(crate::lottie::MAX_BYTES as u64 + 1)
                            .read_to_end(&mut data)
                            .ok()
                            .and_then(|_| crate::lottie::Frames::new(&data, width, height))
                    }
                };
                match frames {
                    Some(frames) => Box::new(frames),
                    None => Box::new(std::iter::empty()),
                }
            }
            #[cfg(feature = "discord")]
            AnimationFormat::Video => crate::video::frames(file, width, height),
            format => match image_frames(file, format) {
                Some((_, frames)) => Box::new(
                    frames
                        .map_while(Result::ok)
                        .map(move |frame| shrink(frame.into_buffer(), width, height)),
                ),
                None => Box::new(std::iter::empty()),
            },
        };
        Box::new(frames.take(animation.delays.len()))
    }

    /// Reads an animation's frames from `kept` from now on, rather than
    /// keeping its bytes in memory: `kept` is the picture it was decoded
    /// from, kept on disk. One of another size isn't, and is left alone.
    #[cfg(feature = "discord")]
    pub fn read_from(&mut self, kept: icebreak_discord::cache::KeptPicture) {
        let Some(animation) = &mut self.animation else {
            return;
        };
        let AnimationFile::Memory(data) = &animation.file else {
            return;
        };
        if kept.length() == Some(data.len() as u64) {
            animation.file = AnimationFile::Kept(kept);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub name: String,
    pub size: Option<u64>,
    pub image: bool,
    /// The full image's width and height, when the sender said.
    pub dimensions: Option<(u32, u32)>,
    pub preview: Option<Arc<Picture>>,
    /// The preview could not be downloaded or decoded; the file can still be saved.
    pub preview_failed: bool,
    pub placement: Placement,
    /// Came from one of the message's embeds (such as a linked image or GIF),
    /// rather than an uploaded file, so suppressing embeds removes it.
    pub from_embed: bool,
    /// Marked as a spoiler: its picture is covered until clicked.
    pub spoiler: bool,
    /// A video that plays in place of its picture, which is its poster:
    /// [`Command::PlayVideo`].
    pub video: bool,
    /// A sound file, such as an MP3 or a WAV, that plays in its card as a
    /// video without pictures: [`Command::PlayVideo`].
    pub audio: bool,
    /// A GIF that can be a favourite: a linked one, or an attached `.gif`.
    pub gif: Option<Gif>,
    /// Its address on the web, which Copy Link and Open Link give, and from
    /// which [`Command::CopyAttachment`] copies its picture. Only Discord's
    /// attachments have one.
    pub url: Option<Arc<str>>,
    /// Its alt text, which a screen reader reads in place of the picture.
    pub description: Option<String>,
}

/// What [`Command::Video`] tells the video playing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VideoCommand {
    /// Play, from the start once it ended.
    Play,
    Pause,
    /// Move to this many milliseconds in.
    Seek(u64),
    /// Draw it to fit this many pixels, as when the window grows.
    Size {
        width: u32,
        height: u32,
    },
    Mute(bool),
    /// Play it this loud, from 0 to 1 as the slider stands, unmuted; 0
    /// mutes it, keeping the level it had.
    Volume(f32),
    Stop,
}

/// The video playing in the conversation view.
#[derive(Clone, Debug)]
pub struct Video {
    pub room: String,
    pub item: String,
    /// Its attachment's index in the item's attachments.
    pub index: usize,
    /// A sound file, which has no pictures: its time comes as `played_ms`
    /// rather than with its frames.
    pub audio: bool,
    /// Its pictures, while it plays.
    pub frames: Option<Arc<crate::frames::Frames>>,
    /// How far a sound file has played, in milliseconds, as its worker
    /// says a few times a second.
    pub played_ms: Option<u64>,
    /// How long it plays, once the file says.
    pub duration_ms: Option<u64>,
    /// Its pictures' full width and height, once its file opens.
    pub size: Option<(u32, u32)>,
    /// Until its file opens.
    pub loading: bool,
    pub playing: bool,
    /// It played to its end.
    pub ended: bool,
    /// It has sound that plays.
    pub sound: bool,
    pub muted: bool,
    /// How loud it plays unmuted, from 0 to 1 as the slider stands.
    pub volume: f32,
    /// Why it stopped, for the person.
    pub error: Option<String>,
}

/// A voice message's recording as its sender's client described it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceMessage {
    /// How long it plays, in milliseconds.
    pub duration_ms: u64,
    /// How loud it is along its length, from 0 to 255.
    pub waveform: Arc<[u8]>,
}

/// The voice message playing, or paused, in the conversation view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoicePlayback {
    pub room: String,
    pub item: String,
    /// Until its file downloads.
    pub loading: bool,
    pub playing: bool,
    /// How far it has played, in milliseconds.
    pub position_ms: u64,
    /// Why it stopped, for the person.
    pub error: Option<String>,
}

/// How fast and loud voice messages play, as the person last chose while
/// Icebreak runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceTuning {
    /// 1, 1.5 or 2 times as fast, at the same pitch.
    pub speed: f32,
    /// From 0 to 1 as the slider stands, kept while muted.
    pub volume: f32,
    pub muted: bool,
}

impl Default for VoiceTuning {
    fn default() -> Self {
        Self {
            speed: 1.0,
            volume: 1.0,
            muted: false,
        }
    }
}

/// Where an attachment's picture shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// With the message's files and images.
    #[default]
    Message,
    /// Large, in the message's embed at this index.
    Embed(usize),
    /// Small, beside the text of the embed at this index.
    Thumbnail(usize),
    /// On its own, without a frame: a Discord sticker.
    Sticker,
    /// In the Discord component row with this slot: [`CardRow::Media`], or
    /// beside a section's text, [`Beside::Thumbnail`].
    Component(usize),
}

/// A Discord link preview or bot card. Empty texts are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Embed {
    /// The RGB colour of the bar down its side.
    pub color: Option<u32>,
    /// The site, such as "YouTube".
    pub provider: String,
    pub author: String,
    pub title: String,
    /// Where the title leads.
    pub url: String,
    /// Markdown.
    pub description: String,
    pub fields: Vec<EmbedField>,
    pub footer: String,
    /// Its large picture is a video's poster, which opens `url`.
    pub video: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbedField {
    pub name: String,
    /// Markdown.
    pub value: String,
    /// Shares a row with the inline fields beside it.
    pub inline: bool,
}

/// A Discord message's container of components, or a run of components
/// outside one, which shows without a frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub framed: bool,
    /// The RGB colour of a container's accent bar.
    pub color: Option<u32>,
    pub rows: Vec<CardRow>,
    /// Came from a `type: "components"` link-preview embed rather than top-level
    /// message components.
    pub from_embed: bool,
    /// The link was inside a spoiler, which covers the entire card.
    pub spoiler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardRow {
    /// Markdown, and what a section shows beside it.
    Text {
        text: String,
        beside: Option<Beside>,
    },
    /// The attachments placed [`Placement::Component`] with this slot: a
    /// gallery's pictures, or a file.
    Media(usize),
    /// A gap, and with `divider` a line across it.
    Separator {
        divider: bool,
        large: bool,
    },
    Buttons(Vec<CardButton>),
    /// A menu, by what it shows before it's opened.
    Select {
        text: String,
        disabled: bool,
        kind: u64,
        custom_id: String,
        options: Vec<CardOption>,
        defaults: Vec<String>,
        channel_types: Vec<u64>,
        min_values: u64,
        max_values: u64,
    },
    /// Components of a kind Icebreak can't show.
    Unknown,
}

/// What a section shows beside its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    /// The picture placed [`Placement::Component`] with this slot.
    Thumbnail(usize),
    Button(CardButton),
}

/// An app's button. Only a link's does anything in Icebreak: the others
/// would ask the app, which Icebreak can't yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardButton {
    /// Its emoji, a custom one by `:name:`, then its label.
    pub label: String,
    pub style: ButtonStyle,
    /// Where a link button leads.
    pub url: Option<String>,
    /// What its app knows it by, when using it asks the app.
    pub custom_id: Option<String>,
    /// What a premium button offers in its app's store.
    pub sku_id: Option<String>,
    pub disabled: bool,
}

/// An option of a select menu in an app's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardOption {
    pub label: String,
    pub value: String,
    pub description: Option<String>,
    pub default: bool,
    /// Shown before its label: the emoji itself, or a custom one by
    /// `:name:`.
    pub emoji: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Success,
    Danger,
    Link,
    Premium,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForwardOrigin {
    /// The conversation the original message was sent in (its room id).
    pub room: String,
    /// The original message's timeline item (`d:{id}` on Discord).
    pub item: String,
    /// When the original message was sent, in seconds since the Unix epoch;
    /// zero when unknown.
    pub timestamp: u64,
}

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
    /// The address of the author's avatar; see [`DiscordCommand::Pictures`].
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
    pub mentions: Vec<crate::mention::Mentioned>,
    /// Where the body shows a mention, an emoji or a time in place of the tag
    /// the network wrote; see [`crate::rich::Mark`].
    pub marks: Vec<crate::rich::Mark>,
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
    /// This account may pin it, or unpin it: [`Command::Pin`].
    pub can_pin: bool,
    /// This account may suppress every embed on this Discord message for
    /// everyone in the channel: [`Command::SuppressEmbeds`].
    pub can_suppress_embeds: bool,
    /// The Discord thread it started, or that it tells of.
    pub thread: Option<Box<ThreadLink>>,
    /// The Discord poll it asks.
    pub poll: Option<Poll>,
    /// A Discord voice message's recording, its first attachment, which
    /// plays in place of a file card: [`Command::PlayVoiceMessage`].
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

/// A GIF Discord's picker found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gif {
    /// The provider's id, which a pick is reported by.
    pub id: Option<String>,
    /// Its page, which a message sends and favourites are kept by.
    pub url: String,
    /// Its picture.
    pub src: String,
    /// The same picture as a `.gif`.
    pub gif_src: String,
    pub width: u32,
    pub height: u32,
}

/// A trending search term in the GIF picker, with a GIF of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GifCategory {
    pub name: String,
    pub src: String,
}

/// A sticker the sticker picker offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sticker {
    pub id: String,
    pub name: String,
    /// Discord's `format_type`: 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    pub format: u64,
    /// Its picture's address, at the size the picker's tiles show it.
    pub picture: String,
    /// This account may use it where it is looking: another server's sticker
    /// or Discord's own needs Nitro, which the picker marks with a lock.
    pub usable: bool,
    /// What its search matches besides the name: a server sticker's related
    /// emoji's name. A pack sticker's keywords are kept too, which Discord's
    /// search doesn't match.
    pub tags: String,
}

/// Stickers the picker lists under one heading: a server's own, or one of
/// Discord's default packs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickerCollection {
    /// The pack's id, or a server's for its own stickers.
    pub id: String,
    pub name: String,
    pub stickers: Vec<Sticker>,
    /// A pack's cover sticker's id, whose picture is the pack's on the rail.
    pub cover: String,
}

/// How often a Discord server or channel was used: in all, and when lately,
/// in Unix milliseconds, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceUses {
    pub total: u32,
    pub recent: Vec<u64>,
}

/// The Discord account's favourite emoji and the emoji it uses, as all its
/// clients share them: each a custom emoji's id or a Unicode emoji's Discord
/// name, such as `skull_crossbones`; `None` for one not known, or in an update,
/// not changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscordEmojis {
    /// In the order the account favourited them.
    pub favorites: Option<Vec<String>>,
    pub used: Option<Vec<(String, PlaceUses)>>,
    /// Those it reacts with, which its clients count apart.
    pub reactions: Option<Vec<(String, PlaceUses)>>,
    /// The favourite stickers' ids, in the order the account favourited them.
    pub sticker_favorites: Option<Vec<String>>,
    /// The stickers it uses, by id.
    pub stickers_used: Option<Vec<(String, PlaceUses)>>,
}

/// A favourite GIF, as Discord's settings keep it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FavoriteGif {
    /// Its page, by which it's kept.
    pub url: String,
    /// The picture shown for it.
    pub src: String,
    /// The picture is a video rather than an image.
    pub video: bool,
    pub width: u32,
    pub height: u32,
    /// When it was added: one more than the newest before it.
    pub order: u32,
}

impl FavoriteGif {
    /// `gif` as a favourite after those `kept`, as Discord's client adds
    /// one: a video keeps its `.gif` instead, which every client shows.
    pub fn of(gif: &Gif, kept: &[Self]) -> Self {
        let video_src = gif.src.ends_with(".mp4") || gif.src.ends_with(".webm");
        let src = if video_src && !gif.gif_src.is_empty() && gif.gif_src != gif.src {
            gif.gif_src.clone()
        } else {
            gif.src.clone()
        };
        let image = [".webp", ".avif", ".gif"]
            .iter()
            .any(|extension| src.ends_with(extension));
        Self {
            url: gif.url.clone(),
            video: !image && video_src,
            src,
            width: gif.width,
            height: gif.height,
            order: kept.iter().map(|kept| kept.order).max().unwrap_or(0) + 1,
        }
    }
}

/// A public server shown on Discord's Server Discovery screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoverableServer {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub splash: Option<String>,
    pub members: u64,
    pub online: u64,
    pub vanity_url: Option<String>,
    pub verified: bool,
    pub partnered: bool,
}

/// One page of Server Discovery results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryPage {
    pub guilds: Vec<DiscoverableServer>,
    pub total: u64,
}

/// What an invite to a Discord server shows before joining by it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvitePreview {
    pub code: String,
    /// The server, by its server id, its name and the address of its icon.
    pub server: String,
    pub name: String,
    pub icon: Option<String>,
    /// The channel joining lands in, by its room id, its name, Discord's
    /// type of it, which joining names, and whether it's a voice channel.
    pub room: String,
    pub channel: String,
    pub channel_type: u64,
    pub voice: bool,
    /// How many members the server has, and how many are online, when
    /// Discord counts them.
    pub members: Option<u64>,
    pub online: Option<u64>,
}

/// What the card of a Discord server's emoji shows of it beyond the name and
/// icon Icebreak already has, as `GET /guilds/{guild.id}/preview` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerPreview {
    /// How many of its members are online, when Discord counts them.
    pub online: Option<u64>,
    /// Discover lists it, as the features it lists say.
    pub discoverable: bool,
}

/// What a server tag's card shows of the server it's from, as `GET
/// /guilds/{guild.id}/profile` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagServer {
    pub name: String,
    /// The address of its icon, when it has one.
    pub icon: Option<String>,
    /// What it says of itself; empty without it.
    pub description: String,
    /// How many members it has, and how many are online, when Discord
    /// counts them.
    pub members: Option<u64>,
    pub online: Option<u64>,
    /// When it was made, from its id, in Unix milliseconds.
    pub created_ms: u64,
    /// The picture across its card's top, when it has one, and its accent
    /// colour, which fills the top without one.
    pub banner: Option<String>,
    pub color: Option<u32>,
    /// The words it describes itself with, each with its emoji, if any.
    pub traits: Vec<(String, String)>,
}

/// What Discord answered for a server tag's card: the server's profile, none
/// for a server that shows it only to its members, or why it failed.
pub type TagServerAnswer = Result<Option<TagServer>, String>;

/// A Discord server joined by an invite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedServer {
    /// The server, by its server id, and the channel the invite lands in,
    /// by its room id.
    pub server: String,
    pub room: String,
    /// Whether the server asks new members to fill in its form, such as
    /// accepting its rules, before they may talk.
    pub form: bool,
}

pub fn sort_members(members: &mut [ChatMember]) {
    members.sort_by(|a, b| {
        a.role
            .cmp(&b.role)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(feature = "discord")]
impl Animation {
    /// A video's, whose frames show for `delays`: `data`, read from `kept`
    /// when that's its file.
    pub(crate) fn video(data: &[u8], kept: Option<&std::path::Path>, delays: Vec<u32>) -> Self {
        Self {
            delays,
            plays: 0,
            file: AnimationFile::of(data, kept),
            format: AnimationFormat::Video,
        }
    }
}

/// The first line of a Markdown body as plain text, for reply quotes.
pub fn plain_snippet(markdown: &str) -> String {
    let mut text = String::new();
    first_line(markdown, |part, _| text.push_str(part));
    text
}

/// A reply quote's first line as plain text, as [`plain_snippet`] has it,
/// and those of `emoji` its text shows: each whose `:name:` is in the line
/// out of code, which shows a name as text.
pub fn reply_snippet(markdown: &str, mut emoji: Vec<CustomEmoji>) -> (String, Vec<CustomEmoji>) {
    let mut text = String::new();
    // The line's text with each piece of code as a mark no name holds.
    let mut prose = String::new();
    first_line(markdown, |part, code| {
        text.push_str(part);
        prose.push_str(if code { "\0" } else { part });
    });
    emoji.retain(|each| prose.contains(&each.text));
    (text, emoji)
}

/// Hands `each` the text of a Markdown body's first line, piece by piece,
/// and whether the piece is code.
fn first_line(markdown: &str, mut each: impl FnMut(&str, bool)) {
    use pulldown_cmark::{Event, Parser, TagEnd};
    let mut any = false;
    for event in Parser::new(markdown) {
        match event {
            Event::Text(part) => {
                any |= !part.is_empty();
                each(&part, false);
            }
            Event::Code(part) => {
                any |= !part.is_empty();
                each(&part, true);
            }
            Event::SoftBreak | Event::HardBreak | Event::End(TagEnd::Paragraph) if any => break,
            _ => {}
        }
    }
}

/// A Markdown body as plain text for a notification: its paragraphs and list items on
/// lines of their own, cut at about 300 characters.
pub fn notification_text(markdown: &str) -> String {
    use pulldown_cmark::{Event, Parser, TagEnd};
    const LIMIT: usize = 300;
    let mut text = String::new();
    for event in Parser::new(markdown) {
        match event {
            Event::Text(part) | Event::Code(part) => text.push_str(&part),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::Heading(_))
                if !text.is_empty() && !text.ends_with('\n') =>
            {
                text.push('\n');
            }
            _ => {}
        }
    }
    let text = text.trim_end();
    match text.char_indices().nth(LIMIT) {
        Some((cut, _)) => format!("{}…", text[..cut].trim_end()),
        None => text.to_owned(),
    }
}
