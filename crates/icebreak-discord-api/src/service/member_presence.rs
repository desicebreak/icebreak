use super::*;

/// Someone's presence in a server, as [`Discord::member_presence`] asks for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemberPresence {
    pub presence: Presence,
    /// Their custom status, else what they're doing, on one line.
    pub activity: Option<String>,
    pub activities: icebreak_discord_proto::activity::Activities,
}

pub(super) struct ServerListWrite {
    pub(super) patch: String,
    pub(super) previous: Arc<settings::ServerList>,
    pub(super) shown: Arc<settings::ServerList>,
}

pub(super) enum Request {
    Reconnect,
    FileServer {
        server: String,
        source_folder: bool,
        target: String,
        folder: bool,
        before: Option<bool>,
        reply: oneshot::Sender<Option<ServerListWrite>>,
    },
    EditFolder {
        folder: String,
        name: Option<String>,
        color: Option<u32>,
        reply: oneshot::Sender<Option<ServerListWrite>>,
    },
    RestoreServerList(ServerListWrite),
    Favorites(String),
    /// A thread about to open, from its channel object, for the tracker to
    /// know and list: in place of the channel on screen, or beside it.
    OpenThread {
        guild: String,
        id: String,
        /// Its channel object; none for one the server's snapshot has.
        thread: Option<Value>,
        beside: bool,
    },
    /// Who the voice server says is connected to this account's call.
    Heard(Option<tracker::Heard>),
    /// The thread shown beside the channel on screen, or none.
    Beside {
        guild: String,
        thread: Option<String>,
    },
    Join {
        guild: String,
        channel: String,
        reply: oneshot::Sender<Result<VoiceServer>>,
    },
    Leave {
        guild: String,
    },
    SelfState {
        guild: String,
        channel: String,
        mute: bool,
        deaf: bool,
        video: bool,
    },
    /// A server with a channel loading ahead, whose messages it needs live.
    Follow(String),
    View {
        guild: String,
        channel: Option<String>,
    },
    /// The rows of the member list on screen in view.
    MemberRows {
        guild: String,
        channel: String,
        first: usize,
        last: usize,
    },
    /// Asks for someone's presence in a server; `reply` hears it, or none.
    Presence {
        guild: String,
        user: String,
        reply: oneshot::Sender<Option<Value>>,
    },
    /// Asks for these members' server profiles; with `reply`, says when
    /// they arrived.
    Members {
        guild: String,
        users: Vec<String>,
        reply: Option<oneshot::Sender<Vec<String>>>,
    },
    MemberRole {
        guild: String,
        users: Vec<String>,
        role: String,
        add: bool,
    },
    Search {
        guild: String,
        query: String,
        reply: oneshot::Sender<Vec<String>>,
    },
    MarkRead {
        guild: String,
        channel: String,
        sync: bool,
    },
    MarkUnread {
        channel: String,
        last: u64,
        mentions: u64,
        sync: bool,
    },
    GoLive {
        guild: String,
        channel: String,
        reply: oneshot::Sender<Result<StreamServer>>,
    },
    Watch {
        stream_key: String,
        reply: oneshot::Sender<Result<StreamServer>>,
    },
    EndStream {
        stream_key: String,
    },
    PauseStream {
        stream_key: String,
        paused: bool,
    },
    /// The custom status changed in the settings; this session shows it.
    CustomStatus(Option<CustomStatus>),
    /// The status changed in the settings; this session shows it.
    Status(String),
    /// Sharing the game played changed in the settings.
    ShowGame(bool),
    /// The activity a plugin shows beside the game and the song, as the
    /// gateway takes it, or none.
    PluginActivity(Option<Arc<Value>>),
    /// What the session asks before it publishes activities, or none.
    PresenceFilter(Option<crate::presence_filter::Filter>),
    /// Nobody has used Icebreak since then, in Unix milliseconds, or someone
    /// is using it again; and whether it may show idle.
    Inactive(Option<u64>, bool, Option<u64>),
    /// This gateway session's id, from READY.
    Session(oneshot::Sender<Option<String>>),
    /// Asks for these servers' soundboard sounds.
    Soundboard {
        guilds: Vec<String>,
    },
    /// Channels and categories moved, shown before Discord confirms it;
    /// `reply` gives where they were.
    Place {
        guild: String,
        placements: Vec<ready::Placement>,
        reply: Option<oneshot::Sender<Vec<ready::Placement>>>,
    },
}

/// A voice server region available for manual selection.
#[derive(Clone, Debug, serde::Deserialize, PartialEq, Eq)]
pub struct VoiceRegion {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub(super) deprecated: bool,
    #[serde(default)]
    pub(super) hidden: bool,
}

/// What a channel's dialog edits; see [`Discord::channel_settings`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelSettings {
    pub name: String,
    /// A new channel's; changing one goes by [`Discord::put_overwrites`].
    pub overwrites: Vec<icebreak_discord_proto::ready::Overwrite>,
    pub topic: String,
    pub slowmode: u32,
    pub nsfw: bool,
    pub rtc_region: Option<String>,
}

impl ChannelSettings {
    pub(super) fn of(channel: &Value) -> Self {
        Self {
            name: channel["name"].as_str().unwrap_or_default().to_owned(),
            overwrites: Vec::new(),
            topic: channel["topic"].as_str().unwrap_or_default().to_owned(),
            slowmode: channel["rate_limit_per_user"]
                .as_u64()
                .and_then(|seconds| u32::try_from(seconds).ok())
                .unwrap_or_default(),
            nsfw: channel["nsfw"].as_bool().unwrap_or(false),
            rtc_region: channel["rtc_region"].as_str().map(str::to_owned),
        }
    }
}

/// A handle to the connection. It ends when every handle is dropped.
/// Where the Activity panel's feed last left off.
#[derive(Default)]
pub(super) struct FeedPlace {
    /// What the next request sends.
    pub(super) token: Option<String>,
    /// How long after Discord says it's stale to ask again.
    pub(super) stale_after_ms: Option<u64>,
}

#[derive(Clone)]
pub struct Discord {
    pub(super) requests: mpsc::UnboundedSender<Request>,
    pub(super) snapshots: watch::Receiver<Arc<Snapshot>>,
    pub(super) live: broadcast::Sender<Live>,
    pub(super) api: Arc<Api>,
    pub(super) names: Arc<RwLock<Names>>,
    /// Profiles fetched lately, oldest first.
    pub(super) profiles: Arc<Mutex<Vec<Kept>>>,
    /// Servers' profiles fetched lately for server tags' cards, oldest first.
    pub(super) tag_servers: Arc<Mutex<Vec<KeptServer>>>,
    /// Searches for a game to list on a server's profile.
    pub(super) game_search: Arc<Mutex<super::game_search::GameSearch>>,
    /// Where the Activity panel's feed last left off.
    pub(super) feed_place: Arc<Mutex<FeedPlace>>,
    /// This account's notes it has read, by user: none is an empty text. The
    /// session keeps them current; see [`session::Shared::notes`].
    pub(super) notes: Notes,
    /// Profile effects fetched lately, oldest first.
    pub(super) effects: Arc<Mutex<Vec<Arc<profile_effect::Effect>>>>,
    /// The layers of the profile frames asked for, by SKU; none for one the
    /// shop has no frame for. They're a few addresses each.
    pub(super) frames: Frames,
    /// The threads a list of a channel's threads found, by id, while it's
    /// open: one opens from what Discord gave rather than asking again.
    pub(super) listed_threads: Arc<Mutex<HashMap<String, Value>>>,
    /// New DMs started lately, which Discord limits; see [`Self::dm_with`].
    pub(super) new_dms: Arc<Mutex<limits::Window>>,
    /// The addresses of the icons of applications activities showed, by
    /// id; none for one without an icon.
    pub(super) application_icons: Arc<Mutex<HashMap<String, Option<String>>>>,
    /// Requests held back for two-factor authentication, waiting for the
    /// person; see [`Self::stepping_up`].
    pub(super) mfa: Arc<mfa::Prompts>,
    /// Discord's own soundboard sounds, once a call asked for them: Discord's
    /// client asks once a session too.
    pub(super) default_sounds: Arc<tokio::sync::Mutex<Option<Arc<[soundboard::Sound]>>>>,
    /// The command indexes fetched, until Discord says they changed; see
    /// [`Self::command_index`].
    pub(super) commands: commands::Kept,
    /// The newest autocomplete, the only one whose answer is wanted.
    pub(super) autocompletes: interactions::Autocompletes,
    /// Changes to the status settings on their way; see
    /// [`Self::change_status_settings`].
    pub(super) status_writes: Arc<StatusWrites>,
    /// A slow artwork lookup must never publish over a later change or clear.
    pub(super) activity_writes: Arc<Mutex<ActivityWrites>>,
    /// The linked Spotify's player, for a plugin's controls.
    pub(super) spotify_control: Arc<crate::spotify::Control>,
    /// The song the session shares, for a plugin's `spotify_state`.
    pub(super) shared_music: watch::Receiver<Option<Arc<Value>>>,
    pub(super) folder_writes: Arc<tokio::sync::Mutex<()>>,
    pub(super) favorite_writes: Arc<tokio::sync::Mutex<()>>,
    /// Attached files' addresses waiting to be signed again.
    pub(super) signing: Arc<signing::Signing>,
    /// The GIF picker's searches: only the last one's answer shows.
    pub gif_searches: Arc<newest::Newest>,
    /// The lists of favourite GIFs being kept on disk, one at a time.
    pub favorite_gif_lists: Arc<newest::Newest>,
}

impl Discord {
    /// The same account, its HTTP requests made for `asker` (a plugin): they
    /// count against the same limits, and each tells the asker how it met
    /// them. What goes through the gateway is the session's, and isn't told.
    pub fn asking_for(&self, asker: icebreak_discord_proto::limits::Asker) -> Discord {
        Discord {
            api: Arc::new(self.api.asking_for(asker)),
            ..self.clone()
        }
    }
}

/// Only the newest request may publish after resolving Discord artwork.
/// A plugin can stop while a different plugin still owns the visible activity.
#[derive(Default)]
pub(super) struct ActivityWrites {
    pub(super) pending: Option<Arc<str>>,
    pub(super) shown: Option<Arc<str>>,
}

/// This account's changes to the settings' `status` on their way.
#[derive(Default)]
pub(super) struct StatusWrites {
    pub(super) pending: std::sync::Mutex<PendingStatus>,
    /// Held through each PATCH, so they go one at a time.
    pub(super) sending: tokio::sync::Mutex<()>,
}

#[derive(Default)]
pub(super) struct PendingStatus {
    /// `status` with this session's changes, and the snapshot's it started
    /// from: once Discord sends other settings, changes start from those.
    pub(super) status: Option<Vec<u8>>,
    pub(super) seen: Option<Arc<[u8]>>,
    /// What the last PATCH that went through carried.
    pub(super) sent: Option<Vec<u8>>,
    /// Changes made and not yet sent or refused.
    pub(super) writing: usize,
}

impl StatusWrites {
    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, PendingStatus> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Discord allows starting 10 new DMs with people in 10 minutes, and treats
/// many more as spam; Icebreak keeps a margin.
pub(super) const NEW_DMS: usize = 8;

pub(super) const NEW_DM_SPAN: Duration = Duration::from_secs(10 * 60);

/// The most profile effects kept: a few cards' worth.
pub(super) const EFFECTS: usize = 8;

/// A profile fetched lately, for a user in a server.
pub(super) struct Kept {
    pub(super) user: String,
    pub(super) guild: String,
    pub(super) at: Instant,
    /// Whether [`Discord::badge_levels`] asked for its badges' levels.
    pub(super) levels_asked: bool,
    /// Their server nickname and avatar when it was fetched: once
    /// GUILD_MEMBER_UPDATE changes either, it's fetched again, with the
    /// rest of what they changed in their server profile.
    pub(super) member: (Option<String>, String),
    pub(super) profile: Profile,
}

/// A server's profile fetched lately for a server tag's card, or none for one
/// Discord keeps private.
pub(super) struct KeptServer {
    pub(super) guild: String,
    pub(super) at: Instant,
    pub(super) profile: Option<guild::Profile>,
}

pub(super) const LIVE_BACKLOG: usize = 256;

/// Profiles are fetched again after this long; Discord limits how often.
pub(super) const PROFILE_AGE: Duration = Duration::from_secs(5 * 60);

pub(super) const PROFILES: usize = 32;

/// A server tag's card asks again after this long, as Discord's client does.
pub(super) const TAG_SERVER_AGE: Duration = Duration::from_secs(60);

/// Discord's code for a server's profile it shows only to its members.
pub(super) const MISSING_ACCESS: u64 = 50001;

/// How many users' notes are kept before they're read afresh.
pub(super) const NOTES: usize = 256;

pub(super) type Notes = Arc<Mutex<HashMap<String, String>>>;

/// Profile frames' layers by SKU, as [`Discord::kept_frame`] gives them.
pub(super) type Frames = Arc<Mutex<HashMap<String, Option<Arc<[profile::FrameLayer]>>>>>;

/// Keeps a note this account has on `user`.
pub(super) fn keep_note(notes: &Notes, user: &str, note: &str) {
    let mut notes = notes
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if notes.len() >= NOTES && !notes.contains_key(user) {
        notes.clear();
    }
    notes.insert(user.to_owned(), note.to_owned());
}
