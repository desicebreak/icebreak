//! What the account looks like now, as the service publishes it, and what a
//! call needs to open its voice connection. Plain data: the service in
//! `icebreak-discord-api` fills it in, and core reads it.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use serde_json::Value;

use crate::{
    marked::MarkedServer,
    member_list::Presence,
    message::Names,
    settings::{self, CustomStatus},
    soundboard,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Connecting,
    Online,
    /// Disconnected, with a reason a person can act on; Icebreak reconnects.
    Offline(String),
    /// Disconnected for good, as reconnecting can't help, with what to do.
    /// `relink`: Discord refused the saved login, so only linking the
    /// account again brings it back.
    Stopped {
        reason: String,
        relink: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceMember {
    pub user_id: String,
    pub name: String,
    /// The address of the avatar Discord shows for them on this server.
    pub avatar: String,
    /// Muted or deafened, by themselves or by the server.
    pub muted: bool,
    pub deafened: bool,
    /// Muted or deafened by the server, which a moderator chose, and
    /// Discord's client shows in red.
    pub server_muted: bool,
    /// The voice state's `suppress`: not allowed to speak here, from the
    /// channel's permissions, the AFK channel or a stage's audience.
    pub speaking_blocked: bool,
    pub server_deafened: bool,
    /// Sharing their screen with Go Live.
    pub streaming: bool,
    /// Their camera is on.
    pub video: bool,
    /// This account, in the call on another client, such as Discord's app
    /// on a phone, rather than on this gateway session.
    pub elsewhere: bool,
    /// When this session saw them join the channel, in Unix seconds; none
    /// for those already there when it started.
    pub joined: Option<u64>,
    /// The display name style they draw their name with in the call's
    /// server, or everywhere, and the server tag they wear by it, as their
    /// member row has them: voice states carry neither.
    pub style: Option<crate::collectibles::Style>,
    pub tag: Option<crate::message::Tag>,
}

/// The linked account, as Discord shows it outside any server.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Account {
    pub name: String,
    /// Its username, such as `derfayberr`, which the account card shows
    /// under the pointer; empty while unknown.
    #[serde(default)]
    pub username: String,
    /// The address of its avatar.
    pub avatar: String,
    /// The decoration it wears around its avatar, and its nameplate.
    #[serde(default)]
    pub decoration: Option<Arc<str>>,
    #[serde(default)]
    pub nameplate: Option<crate::collectibles::Nameplate>,
    /// Its Nitro: 0 none, 1 Nitro Classic, 2 Nitro, 3 Nitro Basic; see
    /// `icebreak_discord_api::api::upload_limit`.
    pub premium_type: u8,
    /// It has two-factor authentication on, which a server owner needs to
    /// change whether moderators do.
    #[serde(default)]
    pub mfa_enabled: bool,
    /// It has an email address, to which Discord sends the code that gives
    /// a server away when two-factor authentication is off; only whether,
    /// not the address.
    #[serde(default)]
    pub has_email: bool,
    /// Discord lets it see age-restricted content, as its `nsfw_allowed`
    /// says: an adult's, by the birthday it gave. Apps' age-restricted
    /// commands are offered to no other.
    #[serde(default)]
    pub nsfw_allowed: bool,
    /// Its settings offer apps' age-restricted commands in DMs.
    #[serde(default)]
    pub nsfw_commands_in_dms: bool,
}

/// One of the two members shown on a group DM's fallback icon when it has no
/// custom icon and more than two members.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct GroupMemberAvatar {
    pub id: String,
    pub name: String,
    pub avatar: String,
}

/// A DM or group DM, as the DM list shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Conversation {
    pub id: String,
    pub name: String,
    /// The other person's avatar in a DM, or a group DM's custom icon.
    pub avatar: Option<String>,
    /// When a group DM has no custom icon and more than two members, the first
    /// two other members (sorted by user id) whose avatars layer to form its
    /// fallback icon.
    #[serde(default)]
    pub group_avatars: Option<[GroupMemberAvatar; 2]>,
    /// The decoration the other person in a DM wears around their avatar.
    #[serde(default)]
    pub decoration: Option<Arc<str>>,
    /// The nameplate the other person in a DM equips.
    #[serde(default)]
    pub nameplate: Option<crate::collectibles::Nameplate>,
    /// The display name style of the other person in a DM.
    #[serde(default)]
    pub style: Option<crate::collectibles::Style>,
    pub group: bool,
    /// A group DM given a name of its own, which `name` is; without one,
    /// `name` lists its members.
    #[serde(default)]
    pub named: bool,
    /// The server tag the other person in a DM wears by their name.
    #[serde(default)]
    pub tag: Option<crate::message::Tag>,
    /// The other person is Discord's own account, which is marked as official.
    #[serde(default)]
    pub official: bool,
    /// A one-to-one DM nobody has written in yet, where the DM list offers to
    /// wave.
    #[serde(default)]
    pub empty: bool,
    /// Everyone in it, this account included.
    pub people: usize,
    /// Everyone else in a group DM, by user id, as Discord lists them.
    #[serde(default)]
    pub members: Vec<String>,
    /// Who made a group DM; its member list crowns them.
    #[serde(default)]
    pub owner: Option<String>,
    /// A message request, waiting to be accepted or ignored. Requests count
    /// no mentions, and spam isn't unread either.
    pub request: bool,
    /// A request Discord thinks is spam.
    pub spam: bool,
    /// The other person in a DM; none in a group.
    pub person: Option<String>,
    pub unread: bool,
    /// Unread messages, as every message in a DM counts as a mention.
    pub mentions: u64,
    /// The snowflake of the last message this account read here, or 0.
    #[serde(default)]
    pub last_read: u64,
    /// Muted in this account's notification settings, for now or for good.
    #[serde(default)]
    pub muted: bool,
    /// A call is going on here. Who is in it is in [`Snapshot::voice`].
    pub call: bool,
    #[serde(skip)]
    pub call_region: Option<Arc<str>>,
    /// Whom Discord is ringing for the call, this account perhaps among them.
    #[serde(skip)]
    pub ringing: Vec<VoiceMember>,
    /// A one-to-one DM's other person: whether they're around, when Discord
    /// says so of a friend, and their custom status or what they're doing.
    /// Not saved, since it's stale by the next start.
    #[serde(skip)]
    pub presence: Option<Presence>,
    #[serde(skip)]
    pub activity: Option<String>,
    #[serde(skip)]
    pub activities: crate::activity::Activities,
    /// A message request's latest message, as the requests list shows it.
    #[serde(default)]
    pub preview: Option<Preview>,
}

/// A message request's latest message, in short.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Preview {
    /// Its snowflake, which says when it came.
    pub id: String,
    /// Discord Markdown, its mentions as names.
    pub text: String,
    /// How many files it carries, said when it has no text.
    pub files: usize,
}

/// A friend request, sent to this account or by it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FriendRequest {
    pub user_id: String,
    pub name: String,
    pub avatar: String,
    /// Sent to this account, rather than by it.
    pub incoming: bool,
    /// Discord took it for spam.
    pub spam: bool,
}

/// Someone this account blocked, as the blocked list shows them.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlockedUser {
    pub user_id: String,
    pub name: String,
    /// Their username, such as `ann`, when their name is a display name.
    pub username: Option<String>,
    pub avatar: String,
}

/// A friend as the friends list shows them.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Friend {
    #[serde(skip)]
    pub tag: Option<crate::message::Tag>,
    pub user_id: String,
    /// The nickname this account gave them, else their name.
    pub name: String,
    pub avatar: String,
    /// The address of the decoration they wear around their avatar.
    #[serde(default)]
    pub decoration: Option<Arc<str>>,
    /// The nickname this account gave them.
    #[serde(default)]
    pub nickname: Option<String>,
    /// When they became friends, in Unix milliseconds, from the
    /// relationship's `since`.
    #[serde(default)]
    pub since: Option<u64>,
    /// Whether they're around and their custom status or what they're doing,
    /// when Discord says. Not saved, since it's stale by the next start.
    #[serde(skip)]
    pub presence: Option<Presence>,
    #[serde(skip)]
    pub activity: Option<String>,
    #[serde(skip)]
    pub activities: crate::activity::Activities,
    /// Their display name style, as `Names` knows it.
    #[serde(skip)]
    pub style: Option<crate::collectibles::Style>,
}

/// What the account looks like now. `icebreak_discord_api::cache` keeps all but the live
/// parts, the connection and voice, to show on the next start.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    #[serde(skip)]
    pub status: Status,
    pub user_id: Option<String>,
    pub account: Option<Account>,
    /// Each server and this account's marks in it, each shared between
    /// snapshots while unchanged, so a change of the marks alone copies
    /// none of the server.
    pub servers: Vec<MarkedServer>,
    /// The folders in the account's server list. Their servers sit together
    /// in [`Self::servers`], in the folder's order.
    #[serde(default)]
    pub folders: Arc<[settings::Folder]>,
    /// Shared until the account's Favorites change, including empty updates.
    #[serde(default)]
    pub favorites: Arc<crate::favorites::Favorites>,
    /// DMs and group DMs, the latest conversation first. Each DM, and each
    /// list of people below, is shared between snapshots while it stays the
    /// same.
    pub conversations: Vec<Arc<Conversation>>,
    /// The account's friends, by user id.
    pub friends: Arc<[String]>,
    /// The same friends by name, as the friends list shows them.
    #[serde(default)]
    pub friend_list: Arc<[Friend]>,
    /// Those this account blocked, by user id. Their messages show collapsed,
    /// and they don't notify.
    pub blocked: Arc<[String]>,
    /// The same people by name, as the blocked list shows them.
    #[serde(default)]
    pub blocked_list: Arc<[BlockedUser]>,
    /// Those this account ignores, by user id.
    #[serde(default)]
    pub ignored: Arc<[String]>,
    /// The same ignored people by name, as Settings lists them.
    #[serde(default)]
    pub ignored_list: Arc<[BlockedUser]>,
    /// This account's status: `online`, `idle`, `dnd` or `invisible`.
    pub presence: String,
    /// This account's custom status, until it ends.
    pub custom_status: Option<CustomStatus>,
    /// Whether this account shares the game it plays, as its settings say:
    /// not before Discord has said.
    #[serde(default)]
    pub show_game: bool,
    /// Goes up each time Discord says this account's linked accounts
    /// changed, as linking one on Discord's site does.
    #[serde(skip)]
    pub connections_changed: u64,
    /// The settings' `status` as Discord last sent it, its protobuf bytes:
    /// what this account's next change to it starts from. Not kept, as
    /// READY sends it again.
    #[serde(skip)]
    pub status_settings: Option<Arc<[u8]>>,
    /// Per-server privacy restriction lists from `PreloadedUserSettings.privacy`.
    #[serde(default)]
    pub privacy: Arc<settings::PrivacySettings>,
    /// The game this account shows it plays now.
    #[serde(skip)]
    pub playing: Option<Arc<Playing>>,
    /// What this account shows it's doing, here and on its other devices, as
    /// its own profile shows it.
    #[serde(skip)]
    pub own_activities: crate::activity::Activities,
    /// The soundboard's volume, from 0 to 100 on the power curve of the
    /// other volumes, and the sounds that play as this account joins
    /// voice, as its settings keep them; the volume is none until they say,
    /// which is [`soundboard::DEFAULT_VOLUME`].
    #[serde(skip)]
    pub soundboard_volume: Option<f32>,
    #[serde(skip)]
    pub join_sounds: Arc<[soundboard::JoinSound]>,
    /// Friend requests waiting for an answer: those sent to this account
    /// first, then those it sent, the newest first in each.
    pub friend_requests: Arc<[FriendRequest]>,
    /// Who is in each voice channel, by channel id and then by name.
    #[serde(skip)]
    pub voice: VoiceStates,
    /// When each busy server voice channel's session started, in Unix
    /// seconds, by channel id, as Discord says: the time its first person
    /// joined, which a channel's row counts from.
    #[serde(skip)]
    pub voice_started: Arc<HashMap<String, u64>>,
    /// The channel whose member list is on screen, and how many people can
    /// read it.
    #[serde(skip)]
    pub listed: Option<(String, u64)>,
    /// The server channel or thread on screen, and a thread beside it, by
    /// id: a thread this account isn't in lists while it shows.
    #[serde(skip)]
    pub viewing: Vec<String>,
    /// Who is who, as the service knows them; see [`SharedNames`].
    #[serde(skip)]
    pub names: SharedNames,
}

/// Who is in each voice channel, by channel id and then by name, shared
/// across snapshots via [`Arc`] while voice membership is unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceStates(Arc<HashMap<String, Vec<VoiceMember>>>);

impl VoiceStates {
    /// Wraps a voice-channel map for shared ownership across snapshots.
    pub fn new(states: HashMap<String, Vec<VoiceMember>>) -> Self {
        Self(Arc::new(states))
    }

    /// Whether two voice maps share the exact same underlying allocation.
    pub fn ptr_eq(this: &Self, other: &Self) -> bool {
        Arc::ptr_eq(&this.0, &other.0)
    }
}

impl std::ops::Deref for VoiceStates {
    type Target = HashMap<String, Vec<VoiceMember>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for VoiceStates {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

impl From<HashMap<String, Vec<VoiceMember>>> for VoiceStates {
    fn from(states: HashMap<String, Vec<VoiceMember>>) -> Self {
        Self(Arc::new(states))
    }
}

impl From<Arc<HashMap<String, Vec<VoiceMember>>>> for VoiceStates {
    fn from(states: Arc<HashMap<String, Vec<VoiceMember>>>) -> Self {
        Self(states)
    }
}

impl<const N: usize> From<[(String, Vec<VoiceMember>); N]> for VoiceStates {
    fn from(entries: [(String, Vec<VoiceMember>); N]) -> Self {
        Self(Arc::new(HashMap::from(entries)))
    }
}

/// The service's [`Names`], shared with each snapshot rather than copied
/// into it, so a menu can read a member's roles and timeout when it opens.
#[derive(Clone, Default)]
pub struct SharedNames(Arc<RwLock<Names>>);

impl SharedNames {
    pub fn new(names: Arc<RwLock<Names>>) -> Self {
        Self(names)
    }

    pub fn read(&self) -> std::sync::RwLockReadGuard<'_, Names> {
        self.0
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl std::fmt::Debug for SharedNames {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SharedNames")
    }
}

/// What a call needs to open the voice connection Discord assigned.
#[derive(Clone)]
pub struct VoiceServer {
    pub user_id: String,
    pub session_id: String,
    pub token: String,
    pub endpoint: String,
}

/// Leaves out the token, which no log should show.
impl std::fmt::Debug for VoiceServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceServer")
            .field("user_id", &self.user_id)
            .field("session_id", &self.session_id)
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

/// The game the account shows it plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    pub name: String,
    /// When it started, in Unix milliseconds, when the game says.
    pub started_ms: Option<u64>,
}

impl Playing {
    /// The game an activity names, if it names one.
    pub fn of(activity: &Value) -> Option<Self> {
        if activity["type"] != 0 {
            return None;
        }
        let name = activity["name"].as_str()?.trim();
        (!name.is_empty()).then(|| Self {
            name: name.to_owned(),
            started_ms: activity
                .pointer("/timestamps/start")
                .and_then(Value::as_u64),
        })
    }
}

/// Unix milliseconds now.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
