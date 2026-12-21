//! The parts of Discord's gateway payloads Icebreak reads. User accounts get a
//! different shape from bots, and capability bits change it further, so read
//! fields defensively.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use serde_json::Value;

use crate::{
    client,
    forum::{self, Forum, GUILD_FORUM, GUILD_MEDIA},
    notifications::{Level, Mute},
};

mod apply_partial_server;
mod parse_channel;
mod put_event;
mod recent;
mod server;

pub use apply_partial_server::*;
pub use parse_channel::*;
pub use recent::*;
pub use server::*;

/// Discord serves pictures in powers of two; this covers the 80px avatar in a
/// call. Larger ones would cost memory for every person shown.
const PICTURE_SIZE: u32 = 128;

const GUILD_TEXT: u64 = 0;

const DM: u64 = 1;

const GUILD_VOICE: u64 = 2;

const GROUP_DM: u64 = 3;

const GUILD_CATEGORY: u64 = 4;

const GUILD_ANNOUNCEMENT: u64 = 5;

/// Thread channel types.
pub const ANNOUNCEMENT_THREAD: u64 = 10;

pub const PUBLIC_THREAD: u64 = 11;

pub const PRIVATE_THREAD: u64 = 12;

const GUILD_STAGE_VOICE: u64 = 13;

/// A channel flag: this account may not view the channel, whose name and
/// topic Discord sends as [`HIDDEN_NAME`]; see
/// <https://docs.discord.food/resources/channel#channel-flags>.
const OBFUSCATED: u64 = 1 << 17;

/// What Discord sends for a hidden channel's name and topic.
const HIDDEN_NAME: &str = "___hidden___";

/// The name a hidden channel shows, as Discord's client shows it.
pub const NO_ACCESS: &str = "No Access";

/// Discord's permission bits, as roles and channel overwrites carry them;
/// see <https://docs.discord.food/topics/permissions>.
pub mod allowed;
pub mod permission;

use permission::{
    ADMINISTRATOR, CONNECT, MANAGE_THREADS, MENTION_EVERYONE, SEND_MESSAGES,
    SEND_MESSAGES_IN_THREADS, VIEW_CHANNEL,
};

/// A member's timeout: until it ends, Discord leaves them only viewing
/// channels and reading their history, unless they own the server or are
/// administrators.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Timeout {
    pub user: String,
    /// When it ends, in Unix milliseconds.
    pub until: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    /// The address of the server's icon, if it has one.
    pub icon: Option<String>,
    /// The address of its banner, if it has one.
    pub banner: Option<String>,
    /// The tag its members can wear, if it offers one.
    #[serde(default)]
    pub tag: Option<crate::message::Tag>,
    /// How many members it has, as of READY or GUILD_CREATE.
    pub member_count: Option<u64>,
    /// Text and announcement channels, in Discord's order.
    pub text_channels: Vec<Channel>,
    pub voice_channels: Vec<Channel>,
    /// The threads Icebreak knows of in its text and announcement channels,
    /// the newest first: those this account joined that are still active,
    /// which Discord sends, and others it opened. Each has
    /// [`Channel::thread`], and its channel for [`Channel::parent`].
    #[serde(default)]
    pub threads: Arc<Vec<Channel>>,
    // The categories, roles and emoji are shared, as the channels' overwrites
    // are: a change to the server copies it while a snapshot holds it, and
    // they're most of a large server.
    /// Categories by id, which group and order the channels in them.
    pub categories: Arc<HashMap<String, Category>>,
    pub owner_id: Option<String>,
    /// Each role's permission bits, by role id. The @everyone role has the
    /// server's id.
    pub roles: Arc<HashMap<String, u64>>,
    /// Role names by id, for mentions.
    pub role_names: Arc<HashMap<String, String>>,
    /// The position and RGB colour of each coloured role, by id.
    pub role_colors: Arc<HashMap<String, (i64, u32)>>,
    /// The second colour of each role whose name is a gradient (its
    /// `colors.secondary_color`), by id: names run from the role's colour
    /// to this one.
    #[serde(default)]
    pub role_gradients: Arc<HashMap<String, (u32, Option<u32>)>>,
    /// The address of the picture of each role that has one, which a member
    /// list draws by the role's name.
    #[serde(default)]
    pub role_icons: Arc<HashMap<String, Arc<str>>>,
    /// Each role's position, by id: higher roles list first.
    pub role_positions: Arc<HashMap<String, i64>>,
    /// Roles anyone may mention, by id.
    pub mentionable_roles: Arc<HashSet<String>>,
    /// Roles an integration such as a bot or boosting manages, by id: nobody
    /// grants or takes them by hand.
    #[serde(default)]
    pub managed_roles: Arc<HashSet<String>>,
    /// Which messages notify its members unless they choose: Discord's
    /// `default_message_notifications`.
    #[serde(default)]
    pub default_level: Level,
    /// The server turned forwarding its messages off, a feature it lists
    /// as `FORWARDING_DISABLED`.
    #[serde(default)]
    pub forwarding_disabled: bool,
    /// Verified or Partnered, which Discord's client won't give away.
    #[serde(default)]
    pub verified: bool,
    /// A Community server, where the channel list may list only the
    /// channels this account follows; see
    /// [`crate::marked::MarkedServer::follows_only`].
    #[serde(default)]
    pub community: bool,
    /// Server onboarding is active with prompts (`GUILD_ONBOARDING` and
    /// `GUILD_ONBOARDING_HAS_PROMPTS`).
    #[serde(default)]
    pub onboarding: bool,
    /// Membership verification / rules screening is enabled
    /// (`MEMBER_VERIFICATION_GATE_ENABLED`).
    #[serde(default)]
    pub member_verification: bool,
    /// Its invites are paused with no end, a feature it lists as
    /// `INVITES_DISABLED`; see [`Server::invites_paused`].
    #[serde(default)]
    pub invites_disabled: bool,
    /// When its invites resume, in Unix seconds, while its Security
    /// Actions pause them for a while: its `incidents_data`.
    #[serde(default)]
    pub invites_paused_until: Option<u64>,
    /// The channel its rules are in, from `rules_channel_id`.
    #[serde(default)]
    pub rules_channel: Option<String>,
    /// Its inactive voice channel, from `afk_channel_id`, which Discord's
    /// server list leaves out of who is in voice.
    #[serde(default)]
    pub afk_channel: Option<String>,
    /// This account's timeout here while it lasts, set on a copy of the
    /// server when the service publishes it; see [`crate::marked`] for the
    /// rest of what's this account's.
    #[serde(default)]
    pub my_timeout: Option<Timeout>,
    /// Its boost level, from 0 to 3, which raises everyone's upload limit
    /// in it; see `icebreak_discord_api::api::upload_limit`.
    pub premium_tier: u8,
    /// Marked explicit or age-restricted as a whole (`nsfw_level` 1 or 3),
    /// which lets age-restricted commands into all its channels.
    #[serde(default)]
    pub age_restricted: bool,
    /// Whether its boosts, or Discord, let its roles have icons: the
    /// `ROLE_ICONS` feature, which boost level 2 gives. Discord keeps a
    /// role's icon after a server loses it, so without this a member list
    /// would go on drawing icons the client doesn't.
    #[serde(default)]
    pub role_icons_allowed: bool,
    /// Whether its roles' names may be gradients: the
    /// `ENHANCED_ROLE_COLORS` feature, a boost perk. Discord's client draws
    /// a role's second colour only while the server has it, and keeps the
    /// colours on the role after it goes.
    #[serde(default)]
    pub role_gradients_allowed: bool,
    /// What its owner chose about the member list's Activity panel; see
    /// [`crate::activity_feed::shown_in`].
    pub activity_feed: Option<bool>,
    /// 1 when its moderators need two-factor authentication, which its
    /// owner then needs to delete it or give it away.
    #[serde(default)]
    pub mfa_level: u8,
    /// Its custom emoji, by name.
    pub emojis: Arc<Vec<Emoji>>,
    /// Its stickers, as READY or GUILD_CREATE gives them, which the sticker
    /// picker offers.
    #[serde(default)]
    pub stickers: Arc<Vec<crate::stickers::Sticker>>,
    /// Its scheduled events that haven't ended, soonest first, which its
    /// header counts; see [`ScheduledEvent`].
    #[serde(default)]
    pub events: Arc<Vec<ScheduledEvent>>,
    /// How many boosts it has, and whether its owner shows the progress bar
    /// toward the next goal at the top of its channel list.
    #[serde(default)]
    pub boosts: u32,
    #[serde(default)]
    pub boost_bar: bool,
    /// When this account joined it, as Discord's ISO 8601 time.
    pub joined_at: Option<String>,
    /// Out of reach in a Discord outage: still listed, with what was last
    /// known of it, until Discord sends it again. Not saved, since the next
    /// start learns afresh.
    #[serde(skip)]
    pub unavailable: bool,
}

/// A server's custom emoji.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Emoji {
    pub id: String,
    pub name: String,
    pub animated: bool,
    /// Usable: a server that loses boosts keeps emoji it no longer has room for,
    /// unavailable.
    pub available: bool,
}

/// A server's scheduled event, which the header's "N Events" row counts and
/// lists; see <https://docs.discord.food/resources/guild-scheduled-event>.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScheduledEvent {
    pub id: String,
    pub name: String,
    /// When it starts, as Discord's ISO 8601 time.
    pub start: String,
    /// When it ends, for one with an end.
    pub end: Option<String>,
    /// 1 scheduled, 2 active, 3 completed, 4 canceled.
    pub status: u8,
    /// Where it is, for one outside Discord, or the name of its channel.
    pub location: Option<String>,
    /// The channel of one in a voice or stage channel.
    pub channel: Option<String>,
    /// How many are interested.
    pub interested: u64,
}

impl ScheduledEvent {
    /// A guild scheduled event object, from a guild object, the REST API or
    /// a GUILD_SCHEDULED_EVENT_* dispatch.
    pub fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            id: value["id"].as_str()?.to_owned(),
            name: value["name"].as_str()?.to_owned(),
            start: value["scheduled_start_time"].as_str()?.to_owned(),
            end: value["scheduled_end_time"].as_str().map(str::to_owned),
            status: value["status"]
                .as_u64()
                .map_or(1, |status| u8::try_from(status).unwrap_or(1)),
            location: value["entity_metadata"]["location"]
                .as_str()
                .map(str::to_owned),
            channel: value["channel_id"].as_str().map(str::to_owned),
            interested: value["user_count"].as_u64().unwrap_or(0),
        })
    }

    /// Scheduled or under way: the events Discord counts.
    pub fn counts(&self) -> bool {
        matches!(self.status, 1 | 2)
    }
}

/// A server's scheduled events that count, soonest first, from a guild
/// object's `guild_scheduled_events`.
pub fn scheduled_events(list: &Value) -> Vec<ScheduledEvent> {
    let mut events: Vec<ScheduledEvent> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(ScheduledEvent::parse)
        .filter(ScheduledEvent::counts)
        .collect();
    events.sort_by(|a, b| a.start.cmp(&b.start));
    events
}

/// A server's emoji list, from a guild object or GUILD_EMOJIS_UPDATE.
pub fn emojis(list: &Value) -> Vec<Emoji> {
    let mut emojis: Vec<Emoji> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|emoji| {
            Some(Emoji {
                id: emoji["id"].as_str()?.to_owned(),
                name: emoji["name"].as_str()?.to_owned(),
                animated: emoji["animated"].as_bool().unwrap_or(false),
                available: emoji["available"].as_bool().unwrap_or(true),
            })
        })
        .collect();
    emojis.sort_by_cached_key(|emoji| emoji.name.to_lowercase());
    emojis
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Channel {
    /// Discord's channel type, which an app's channel menu filters by.
    #[serde(default)]
    pub channel_type: Option<u8>,
    pub id: String,
    pub name: String,
    pub position: i64,
    /// The category the channel sits in.
    pub parent: Option<String>,
    /// What the channel is for, in Discord's markup, as its header shows
    /// it; shared by the server's copies.
    #[serde(default)]
    pub topic: Option<Arc<str>>,
    pub overwrites: Arc<Vec<Overwrite>>,
    /// What a thread has besides; none for a channel.
    #[serde(default)]
    pub thread: Option<Box<Thread>>,
    /// An announcement channel, whose threads are announcement threads and
    /// never private.
    #[serde(default)]
    pub announcement: bool,
    /// How many minutes of quiet archive a thread started here, as the
    /// channel's `default_auto_archive_duration` says; 0 when it doesn't.
    #[serde(default)]
    pub archive_after: u16,
    /// What a forum has besides, whose messages are its posts' own; none
    /// for another channel.
    #[serde(default)]
    pub forum: Option<Box<Forum>>,
    /// How many seconds each member waits between messages here, as
    /// `rate_limit_per_user` says; 0 without slowmode.
    #[serde(default)]
    pub slowmode: u32,
    /// A stage channel, among the voice channels, where no join sound plays.
    #[serde(default)]
    pub stage: bool,
    /// The participant limit of a regular voice channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_limit: Option<std::num::NonZeroU8>,
    /// A media channel: a forum whose posts lead with pictures and videos.
    #[serde(default)]
    pub media: bool,
    /// Age-restricted, as its `nsfw` says.
    #[serde(default)]
    pub nsfw: bool,
    /// Hidden from this account, as Discord marks it with the
    /// `OBFUSCATED` flag; its name is [`NO_ACCESS`] and it has no topic.
    #[serde(default)]
    pub obfuscated: bool,
}

/// What a thread has that a channel doesn't; see
/// <https://docs.discord.food/topics/threads>.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Thread {
    /// Who started it.
    pub owner: Option<String>,
    /// Only those in it, and those who may manage threads, see it.
    pub private: bool,
    /// Closed for inactivity or by hand: Discord stops listing it until a
    /// message opens it again.
    pub archived: bool,
    /// Only those who may manage threads write in it or open it again.
    pub locked: bool,
    /// This account is a member, so it lists under its channel.
    pub joined: bool,
    /// This account's mute in it, from its thread member.
    pub mute: Mute,
    /// Which of its messages notify this account, from its thread member's
    /// flags; none for its channel's.
    pub level: Option<Level>,
    /// Its messages after the first, as Discord counts them.
    pub messages: u64,
    /// The snowflake of its newest message, or 0 before it has one.
    #[serde(default)]
    pub last_message: u64,
    /// How many minutes of quiet archive it, from its `auto_archive_duration`;
    /// 0 when Discord didn't say.
    #[serde(default)]
    pub archive_after: u16,
    /// When it was last archived or opened again, in Unix milliseconds, from
    /// its `archive_timestamp`; 0 when Discord didn't say.
    #[serde(default)]
    pub archive_changed: u64,
    /// How many are in it, as Discord counts them: up to 50.
    #[serde(default)]
    pub members: u32,
    /// A few of those in it, by user id, as Discord picks them: the first
    /// [`MEMBER_PREVIEW`], which a list of threads shows.
    #[serde(default)]
    pub member_preview: Vec<String>,
    /// A forum post's tags, by id, and whether it's pinned to the top.
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    /// Its newest message, as a list of threads shows it, while Icebreak knows
    /// it: Discord sends it with a server's active threads, and Icebreak follows
    /// the messages that come after.
    #[serde(skip)]
    pub recent: Option<Arc<Recent>>,
}

/// A thread's newest message, as a list of threads shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    /// Its snowflake.
    pub id: u64,
    /// Its author, by user id.
    pub author: String,
    /// Its text in Discord's markup, cut to [`RECENT_TEXT`] bytes.
    pub content: String,
}

/// How much of a thread's newest message Icebreak keeps: more than a list's
/// row shows on one line.
pub const RECENT_TEXT: usize = 200;

/// How many of a thread's members Icebreak keeps, as a list of threads shows
/// their avatars.
pub const MEMBER_PREVIEW: usize = 3;

#[cfg(test)]
mod tests;
