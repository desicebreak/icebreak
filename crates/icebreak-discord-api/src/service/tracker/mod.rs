//! The account as the gateway session sees it: servers, voice, DMs, friends
//! and settings, kept current from dispatched events.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, RwLock},
};

use serde_json::Value;

use super::{
    Account, BlockedUser, Conversation, DO_NOT_DISTURB, Friend, FriendRequest, GroupMemberAvatar,
    Live, Preview, Snapshot, Status, VoiceMember, VoiceServer, VoiceStates, marks::Published,
    now_ms, server,
};

use icebreak_discord_proto::{
    activity::Activities,
    event::Event,
    marked::{MarkedServer, ServerMarks},
    member_list::{self, ListedMember, Presence},
    message::{Message, Names},
    ready::{self, PRIVATE, Private, Server},
    settings::{self, CustomStatus},
    stream::{self, StreamServer},
    unread::Unreads,
};

use icebreak_discord_voice_net::voice::VOICE_PRESENCE;

mod apply_servers;
mod conversation_inputs;
mod from_ready;
mod moved;
mod settings_2;

/// Relationship types: a friend, someone blocked, and friend requests to and
/// from this account.
const FRIEND: u64 = 1;

const BLOCKED: u64 = 2;

const INCOMING_REQUEST: u64 = 3;

const OUTGOING_REQUEST: u64 = 4;

/// The lists of people the last snapshot gave, each kept with a fingerprint
/// of what made it.
#[derive(Default)]
struct Kept {
    /// By DM id.
    conversations: HashMap<String, (u64, Arc<Conversation>)>,
    friends: Option<(u64, Arc<[String]>)>,
    friend_list: Option<(u64, Arc<[Friend]>)>,
    blocked: Option<(u64, Arc<[String]>)>,
    blocked_list: Option<(u64, Arc<[BlockedUser]>)>,
    ignored: Option<(u64, Arc<[String]>)>,
    ignored_list: Option<(u64, Arc<[BlockedUser]>)>,
    friend_requests: Option<(u64, Arc<[FriendRequest]>)>,
}

/// The lists of people in a snapshot.
struct People {
    conversations: Vec<Arc<Conversation>>,
    friends: Arc<[String]>,
    friend_list: Arc<[Friend]>,
    blocked: Arc<[String]>,
    blocked_list: Arc<[BlockedUser]>,
    ignored: Arc<[String]>,
    ignored_list: Arc<[BlockedUser]>,
    friend_requests: Arc<[FriendRequest]>,
}

/// Whether a DM is muted and unread, its mentions and the last message
/// read, as [`Unreads::private_marks`] gives them.
type Marks = (bool, bool, u64, u64);

/// The list `kept` holds when `inputs`, the fingerprint of what makes it,
/// is the same as when it was made; otherwise a new one.
fn shared<T: ?Sized>(
    kept: &mut Option<(u64, Arc<T>)>,
    inputs: u64,
    make: impl FnOnce() -> Arc<T>,
) -> Arc<T> {
    match kept {
        Some((last, list)) if *last == inputs => list.clone(),
        _ => kept.insert((inputs, make())).1.clone(),
    }
}

/// A hash of what makes a list, to tell whether it changed.
fn fingerprint(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Zero-allocation case-insensitive comparison matching
/// `a.to_lowercase().cmp(&b.to_lowercase())`.
pub(super) fn cmp_ignore_case(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// What Discord says of a friend or a DM's person.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
struct Known {
    presence: Presence,
    /// Their custom status, else what they're doing, on one line.
    activity: Option<String>,
    activities: Activities,
}

#[derive(PartialEq, Eq)]
struct VoiceEntry {
    channel: String,
    /// The voice session, which a stream connection reuses.
    session: Option<String>,
    /// Muted and deafened by themselves, and by the server.
    muted: bool,
    deafened: bool,
    server_muted: bool,
    speaking_blocked: bool,
    server_deafened: bool,
    streaming: bool,
    video: bool,
    /// When this session saw them join the channel, in Unix seconds; none
    /// for those already there when it learned of them.
    joined: Option<u64>,
}

/// Who the voice server of this account's call says is connected, in the
/// call's channel: there, those the gateway's voice states miss show too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Heard {
    pub guild: String,
    pub channel: String,
    pub users: Vec<String>,
}

/// The account's servers and voice channels, kept current from gateway events.
pub(super) struct Tracker {
    pub(super) me: String,
    /// This gateway session, from READY; a voice state of this account with
    /// another is on another client.
    pub(super) session: Option<String>,
    /// This account's Nitro, as [`Account::premium_type`].
    premium: u8,
    /// Whether this account has two-factor authentication on.
    mfa: bool,
    /// Whether it has an email address, as [`Account::has_email`].
    email: bool,
    /// Changed through [`Self::server_mut`], which copies one a snapshot
    /// still shares.
    pub(super) servers: Vec<Arc<Server>>,
    /// Each server as the last snapshot marked it, by id.
    published: HashMap<String, Published>,
    /// The map [`Self::published`] was before the last snapshot, emptied,
    /// for the next to fill.
    emptied: HashMap<String, Published>,
    /// The lists of people the last snapshot gave.
    kept: Kept,
    names: Arc<RwLock<Names>>,
    /// Where each user is in voice, by server then user id; DM and group DM
    /// calls go under [`PRIVATE`].
    voice: HashMap<String, HashMap<String, VoiceEntry>>,
    /// Monotonic counter bumped when `voice`, `heard`, or `session` changes.
    voice_gen: u64,
    /// Cached snapshot voice map keyed by `(voice_gen, names.version())`,
    /// stored only when every listed voice user had known names.
    voice_cache: Option<(u64, u64, VoiceStates)>,
    /// When each busy server voice channel's session started, in Unix
    /// seconds, by channel id; shared with snapshots while it stays the
    /// same.
    voice_started: Arc<HashMap<String, u64>>,
    /// Who the call's voice server says is connected, while in a call.
    heard: Option<Heard>,
    /// The ongoing calls in DMs and group DMs, by channel id.
    calls: HashMap<String, PrivateCall>,
    /// This account's roles, by server id.
    my_roles: HashMap<String, Vec<String>>,
    /// This account's `pending` flag per server (membership verification gate).
    my_pending: HashMap<String, bool>,
    /// This account's guild member `flags` per server (onboarding completion).
    my_member_flags: HashMap<String, u64>,
    pub(super) unreads: Unreads,
    /// DMs and group DMs.
    private: Vec<Private>,
    /// Maintained set of all recipient user IDs across `private`.
    private_users: HashSet<String>,
    /// What friends and DM people are doing: whether they're around, the
    /// line under their name, and their activities in full.
    presences: HashMap<String, Known>,
    /// The account's friends, by user id.
    friends: Vec<String>,
    /// Maintained set of friend user IDs for O(1) presence checks.
    friend_set: HashSet<String>,
    /// Those this account blocked, by user id.
    blocked: Vec<String>,
    /// Those this account ignores, by user id.
    ignored: Vec<String>,
    /// The nicknames this account gave its friends, by user id.
    nicknames: HashMap<String, String>,
    /// When its friendships began, in Unix milliseconds, by user id.
    friends_since: HashMap<String, u64>,
    /// The server list's order and folders, from the settings.
    server_list: Arc<settings::ServerList>,
    /// Folders from `server_list`, shared across snapshots until settings change.
    folders: Arc<[settings::Folder]>,
    favorites: Arc<icebreak_discord_proto::favorites::Favorites>,
    /// This account's status and custom status, from its settings.
    pub(super) status: String,
    pub(super) custom_status: Option<CustomStatus>,
    /// How long nobody uses Icebreak before it's away, in seconds, from the
    /// settings.
    pub(super) afk_timeout: u64,
    /// Whether the account shares the game it plays, from the settings, and
    /// the game it shows.
    pub(super) show_game: bool,
    /// How many times Discord said this account's linked accounts changed.
    connections_changed: u64,
    /// The settings' `status`, as Discord last sent it: what a change to the
    /// status, custom status or game sharing starts from.
    status_settings: Option<Arc<[u8]>>,
    /// Per-server privacy restrictions from `PreloadedUserSettings.privacy`.
    privacy: Arc<settings::PrivacySettings>,
    /// Whether Discord lets the account see age-restricted content, and
    /// whether its settings offer age-restricted commands in DMs.
    nsfw_allowed: bool,
    nsfw_commands_in_dms: bool,
    pub(super) playing: Option<Arc<crate::own_activity::Playing>>,
    /// What this session and another of this account's show it doing, and
    /// the two together as its own profile shows them.
    here: Vec<Value>,
    elsewhere: Vec<Value>,
    own_activities: icebreak_discord_proto::activity::Activities,
    /// The soundboard's volume and join sounds, from the settings.
    soundboard_volume: Option<f32>,
    join_sounds: Arc<[icebreak_discord_proto::soundboard::JoinSound]>,
    /// Friend requests by user id: whether each came to this account, whether
    /// Discord took it for spam, and when it was sent.
    requests: HashMap<String, (bool, bool, String)>,
    /// Each message request's latest message, by channel id, and the
    /// requests whose message was asked of Discord.
    previews: HashMap<String, Preview>,
    previews_asked: HashSet<String>,
    /// The RTC server of each stream this account shares or watches, by key.
    streams: HashMap<String, String>,
    /// The channel or thread on screen, and a thread beside it, each of
    /// which lists while it shows though this account isn't in it.
    viewing: Option<String>,
    beside: Option<String>,
}

/// When a voice channel's session started, in Unix seconds, as Discord
/// writes it: VOICE_CHANNEL_START_TIME_UPDATE gives seconds, and CHANNEL_INFO
/// is documented as an ISO 8601 time, so either is read; `null` is none.
fn start_time(value: &Value) -> Option<u64> {
    match value {
        Value::Number(seconds) => seconds.as_u64(),
        Value::String(text) => text
            .parse()
            .ok()
            .or_else(|| icebreak_discord_proto::message::iso_ms(text).map(|ms| ms / 1000)),
        _ => None,
    }
    .filter(|seconds| *seconds > 0)
}

/// A user's Nitro from their user object, as [`Account::premium_type`].
fn premium_type(user: &Value) -> u8 {
    user["premium_type"]
        .as_u64()
        .and_then(|premium| u8::try_from(premium).ok())
        .unwrap_or_default()
}

#[derive(Default)]
struct PrivateCall {
    region: Option<Arc<str>>,
    /// The region changed since the call began.
    region_updated: bool,
    ringing: Vec<String>,
}

impl PrivateCall {
    /// The call's region once someone chose one, as Discord's client shows it.
    fn chosen_region(&self) -> Option<&Arc<str>> {
        self.region.as_ref().filter(|_| self.region_updated)
    }
}

#[cfg(test)]
mod tests;
