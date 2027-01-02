//! Icebreak's Discord connection: one gateway session kept open while Icebreak runs.
//! It tracks the account's servers, their channels and who is in voice,
//! passes on live message events, and hands the voice server details for a
//! join to the voice worker.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};

use serde_json::{Value, json};

use tokio::sync::{broadcast, mpsc, oneshot, watch};

use icebreak_discord_proto::{
    activity, activity_feed, forum, gift, guild, invite, limits,
    member_list::{ListedMember, Presence, Rows},
    message::{self, Message, Names, Page, Reply},
    notifications::Change,
    oauth,
    profile::{self, Badge, Profile},
    profile_effect,
    ready::{self, PRIVATE, Server},
    scheduled_event,
    search::{self, Params as _},
    server_settings,
    settings::{self, CustomStatus},
    soundboard,
    stream::StreamServer,
};

use crate::{
    api::{self, Api, PAGE, Span},
    cache, commands, interactions, mfa,
};

mod live;

mod marks;

mod member_lists;

mod member_search;

mod plugin_rest;

mod publisher;

mod read_acks;

mod session;

mod stream_openings;

mod tracker;

mod voice_join;

pub use icebreak_discord_proto::snapshot::{
    Account, BlockedUser, Conversation, Friend, FriendRequest, GroupMemberAvatar, Preview,
    SharedNames, Snapshot, Status, VoiceMember, VoiceServer, VoiceStates, now_ms,
};

use member_lists::MemberLists;

use session::Shared;

mod autocomplete;
mod change_notifications;
mod change_status_settings;
mod delete_channel;
mod download;
mod game_search;
mod integrations;
mod member_presence;
mod members_page;
mod newest;
mod own_profile;
mod reporting;
mod save_roles;
mod saved_messages;
mod send;
mod send_sound;
mod server_games;
mod server_managing;
mod server_tag;
mod signing;
mod start;
mod steady;
mod top_emojis;

pub use member_presence::*;
pub use newest::{Asked, Newest};
pub use send_sound::*;
pub use signing::SIGNED_AT_ONCE;

/// Someone this account can start a DM with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// Such as `ann`.
    pub username: Option<String>,
    pub avatar: String,
    /// A Discord friend, rather than someone known from a server or a message.
    pub friend: bool,
}

/// A page of a channel's list of threads, in the order Discord gave it:
/// each has [`ready::Channel::thread`], and its access set, and those this
/// account may not see are left out.
#[derive(Debug, Default)]
pub struct ThreadPage {
    pub threads: Vec<ready::Channel>,
    /// Discord has more after these.
    pub more: bool,
    /// In a forum, each post's first message, by post, as its card shows
    /// it; none where it was deleted.
    pub starters: Starters,
}

/// Forum posts' first messages, by post id; none for one deleted.
pub type Starters = Vec<(String, Option<forum::Starter>)>;

/// Someone who reacted to a message, as a list of them shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reactor {
    pub id: String,
    /// Their name where the message is: a server nickname, a display name
    /// or a username.
    pub name: String,
    pub username: String,
    pub avatar: String,
    /// It's this account.
    pub me: bool,
}

/// Messages a search found: one page, and how many it found in all.
#[derive(Debug, Default)]
pub struct Found {
    pub total: u32,
    pub messages: Vec<Message>,
    /// Discord is still indexing older messages, so it may find more
    /// later: its `doing_deep_historical_index`.
    pub indexing_older: bool,
    /// The words it was asked to find, its `content`.
    pub words: String,
    /// The threads its messages are in, as Discord sends them with it: each
    /// one's id, name and channel.
    pub threads: Vec<(String, String, Option<String>)>,
}

/// Which of Discord's affinity lists to read (docs.discord.food,
/// resources/user).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Affinities {
    /// `GET /users/@me/affinities/users`: `{ user_id, affinity }` each.
    Users,
    /// `GET /users/@me/affinities/v2/users`: the probabilities and ranks.
    UsersDetailed,
    /// `GET /users/@me/affinities/guilds`: `{ guild_id, affinity }` each.
    Servers,
    /// `GET /users/@me/affinities/channels`: `{ channel_id, affinity }` each.
    Channels,
}

impl Affinities {
    pub(crate) fn path(self) -> &'static str {
        match self {
            Affinities::Users => "/users/@me/affinities/users",
            Affinities::UsersDetailed => "/users/@me/affinities/v2/users",
            Affinities::Servers => "/users/@me/affinities/guilds",
            Affinities::Channels => "/users/@me/affinities/channels",
        }
    }
}

/// What a search came to: messages, or Discord still indexing what it
/// searches after the client would have stopped asking.
#[derive(Debug)]
pub enum Searched {
    Found(Found),
    Indexing,
}

/// How many times a search asks again while Discord indexes what it
/// searches, as its client does, and how long it waits when Discord
/// doesn't say; and the longest it waits for one try whatever Discord says.
const SEARCH_ATTEMPTS: u32 = 5;

const SEARCH_RETRY: Duration = Duration::from_secs(5);

const SEARCH_RETRY_MOST: Duration = Duration::from_secs(60);

/// What a search's text is checked against: see [`Service::search_query`].
/// Without `people`, it notes who's named and takes them all, to look them
/// up before reading the text again.
struct Lookup {
    server: bool,
    channels: Vec<(String, String)>,
    me: Option<String>,
    people: Option<HashMap<search::Who, Option<String>>>,
    asked: std::cell::RefCell<Vec<search::Who>>,
}

impl search::Context for Lookup {
    fn has_channels(&self) -> bool {
        self.server
    }

    fn channels_named(&self, name: &str) -> Vec<String> {
        self.channels
            .iter()
            .filter(|(known, _)| known == name)
            .map(|(_, id)| id.clone())
            .collect()
    }

    fn person(&self, who: &search::Who) -> Option<String> {
        if *who == search::Who::Me {
            return self.me.clone();
        }
        match &self.people {
            Some(people) => people.get(who).cloned().flatten(),
            None => {
                let mut asked = self.asked.borrow_mut();
                if !asked.contains(who) {
                    asked.push(who.clone());
                }
                Some(String::new())
            }
        }
    }
}

/// The longest a search waits in all while Discord indexes what it
/// searches, asking again as often as Discord says.
const SEARCH_PATIENCE: Duration = Duration::from_secs(30);

/// How long to wait before searching again, as Discord's answer that it's
/// still indexing asks, or `None` once that would wait past
/// [`SEARCH_PATIENCE`] in all.
fn index_wait(answer: &Value, waited: &mut Duration) -> Option<Duration> {
    let wait = answer["retry_after"].as_f64().unwrap_or(1.0);
    let wait = icebreak_discord_proto::limits::sent_seconds(
        wait,
        Duration::from_millis(500),
        SEARCH_PATIENCE,
    );
    *waited += wait;
    (*waited <= SEARCH_PATIENCE).then_some(wait)
}

/// How many minutes of quiet archive a thread, unless its channel says.
const DEFAULT_ARCHIVE: u16 = 4320;

/// Discord's answer to a search of a DM it hasn't indexed yet.
const INDEX_NOT_READY: u64 = 110000;

/// A message event from the gateway, for any channel.
#[derive(Clone, Debug)]
pub enum Live {
    /// INTERACTION_CREATE: Discord passed this account's interaction to its
    /// app, which gave it `id`. A message that answers it names that id in
    /// its `interaction_metadata`.
    InteractionCreated {
        nonce: String,
        id: String,
    },
    /// INTERACTION_MODAL_CREATE: an app answered with a form, as Discord
    /// sends it, with the interaction's `nonce`.
    InteractionModal(Value),
    /// INTERACTION_IFRAME_MODAL_CREATE: an app answered with a web page to
    /// show in a window, as Discord sends it. Icebreak doesn't show those.
    InteractionPage(Value),
    /// INTERACTION_FAILURE, with Discord's `reason_code`; see
    /// [`interactions::failure_reason`].
    InteractionFailure {
        nonce: String,
        reason: u64,
    },
    /// INTERACTION_SUCCESS: the app answered.
    InteractionSuccess {
        nonce: String,
    },
    /// APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE: an app's choices for the
    /// option being typed, as Discord sends them; [`Discord::autocomplete`]
    /// waits for its own.
    AutocompleteChoices {
        nonce: String,
        choices: Value,
    },
    /// Kept command indexes are out of date, which
    /// [`Discord::command_index`] then fetches again: a new gateway
    /// session's, GUILD_APPLICATION_COMMAND_INDEX_UPDATE's or
    /// USER_APPLICATION_UPDATE's.
    CommandIndexStale(commands::Stale),
    /// The Activity panel's feed has something new, to fetch after this long.
    ActivityFeedStale {
        refresh_after_ms: Option<u64>,
    },
    /// SAVED_MESSAGE_CREATE: a message was bookmarked or its reminder set.
    SavedMessage(Box<icebreak_discord_proto::saved::Saved>),
    /// SAVED_MESSAGE_DELETE.
    SavedMessageDeleted {
        message: String,
    },
    /// A new gateway session, which may have missed saved messages changing.
    SavedMessagesStale,
    Created(Message),
    /// A new message that should notify this account, by its notification settings,
    /// in a server or, with none, a DM.
    Notify {
        guild: Option<String>,
        message: Message,
    },
    Updated(Message),
    Deleted {
        channel: String,
        id: String,
    },
    Reaction {
        channel: String,
        message: String,
        key: String,
        emoji: String,
        animated: bool,
        me: bool,
        added: bool,
        /// Who reacted, or took theirs back, by id.
        user: String,
    },
    /// Someone voted for an answer of a poll, or took their vote back.
    Vote {
        channel: String,
        message: String,
        answer: u64,
        me: bool,
        added: bool,
    },
    /// Every reaction, or every one with `key`, was removed.
    ReactionsCleared {
        channel: String,
        message: String,
        key: Option<String>,
    },
    /// Someone else started typing; it lasts about ten seconds unless they type on.
    Typing {
        guild: Option<String>,
        channel: String,
        user: String,
        name: String,
    },
    /// Names were learned, so mentions and authors may render differently.
    Names,
    /// The member list of the channel last viewed, as it stands now, and
    /// for a server's, where its members fall in it, sized to its full
    /// count.
    Members {
        channel: String,
        members: Vec<ListedMember>,
        rows: Option<Rows>,
    },
    /// The account's favourite GIFs, all of them, as another client or this
    /// one changed them.
    FavoriteGifs(Vec<icebreak_discord_proto::gifs::Favorite>),
    /// The servers and channels this account used, as another client counted
    /// them; see [`icebreak_discord_proto::frecency`].
    PlacesUsed(Vec<(String, icebreak_discord_proto::frecency::Uses)>),
    /// The account's favourite emoji and the emoji it uses, as another
    /// client changed them; see [`icebreak_discord_proto::frecency::Emojis`].
    Emojis(icebreak_discord_proto::frecency::Emojis),
    /// Who watches a stream this account is in, and whether it's paused.
    StreamUpdated {
        stream_key: String,
        viewers: Vec<String>,
        paused: bool,
    },
    /// A stream this account shared or watched ended, with Discord's reason
    /// such as "user_requested" or "stream_full".
    StreamEnded {
        stream_key: String,
        reason: Option<String>,
    },
    /// Discord asked for a captcha on an API request: `Some(url)` opens the
    /// local challenge page in the browser, and `None` signals waiting ended.
    Captcha(Option<String>),
    /// This account is in `channel`, a voice channel of `guild`: where it
    /// joined, or where someone such as a bot moved it.
    VoiceChannel {
        guild: String,
        channel: String,
    },
    /// This account joined voice in `guild`, or with [`PRIVATE`] a DM call,
    /// on another client, such as Discord's app on a phone. That takes over
    /// from a call Icebreak has, which ends without leaving: leaving would end
    /// the other client's call too.
    VoiceElsewhere {
        guild: String,
    },
    /// Discord moved this account's call in `guild`, or with [`PRIVATE`] its
    /// DM call, to another voice server, which the call connects to.
    VoiceMoved {
        guild: String,
        server: VoiceServer,
    },
    /// Discord moved a stream this account shares or watches to another
    /// server.
    StreamMoved(StreamServer),
    /// Discord holds a request back until this account confirms with
    /// two-factor authentication, by one of `methods`; the prompt is
    /// answered by [`Discord::finish_mfa`] or [`Discord::cancel_mfa`] with
    /// its id.
    MfaRequired {
        id: u64,
        methods: Vec<mfa::Method>,
    },
    /// A server's settings changed, as GUILD_UPDATE gives them, for its
    /// settings' pages while they're open.
    ServerSettings {
        guild: String,
        settings: Box<server_settings::GuildSettings>,
    },
    /// A role was made or changed, as GUILD_ROLE_CREATE and
    /// GUILD_ROLE_UPDATE give it, for Roles while it's open.
    ServerRole {
        guild: String,
        role: Box<server_settings::Role>,
    },
    /// A role was deleted, by id.
    ServerRoleDeleted {
        guild: String,
        role: String,
    },
    /// Someone was banned, as GUILD_BAN_ADD gives them, without a reason,
    /// or unbanned, for Bans while it's open.
    ServerBan {
        guild: String,
        ban: Box<server_settings::Ban>,
        banned: bool,
    },
    /// A server's stickers, as GUILD_STICKERS_UPDATE gives them all, for
    /// Stickers while it's open.
    ServerStickers {
        guild: String,
        stickers: Vec<server_settings::GuildSticker>,
    },
    /// A server's soundboard sounds, all of them: Discord's answer to
    /// [`Discord::request_soundboard`], or GUILD_SOUNDBOARD_SOUNDS_UPDATE.
    SoundboardSounds {
        guild: String,
        sounds: Vec<soundboard::Sound>,
    },
    /// A server's sound was added or changed.
    SoundboardSound(soundboard::Sound),
    /// A server's sound was deleted, by id.
    SoundboardSoundDeleted {
        guild: String,
        sound: String,
    },
    /// Someone played a sound in a call this account is in, this account
    /// among them.
    SoundPlayed(soundboard::Played),
    /// The account's favourite sounds, all of them in order, as another
    /// client or this one changed them.
    FavoriteSounds(Vec<String>),
}
