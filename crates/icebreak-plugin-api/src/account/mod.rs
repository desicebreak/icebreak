//! The payloads of the account's own calls: the activity a plugin shows, the
//! profile it writes, the reads of search, drafts and signed-in devices, the
//! linked Spotify, and the keybinds and sounds a manifest names.
//!
//! Each call has a capability of its own ([`crate::capability::Capability`]),
//! and each is carried out by the parent, which holds the token: a plugin
//! names what it wants and never reaches Discord or Spotify itself.

use serde::{Deserialize, Serialize};

mod affinity_of;

pub use affinity_of::*;

// Only the limits Discord and Spotify keep themselves are here, so a plugin
// meets what the services would refuse anyway and nothing Icebreak made up:
// how often a presence goes out is the gateway's five in twenty seconds
// (`icebreak-discord`'s gateway coalesces to the latest), and Discord's and
// Spotify's own rate limits answer 429, which the plugin is told.

/// Discord's own limits on an activity's text, in characters
/// (docs.discord.food, resources/presence, Activity Object).
pub const ACTIVITY_NAME_CHARS: usize = 128;

pub const ACTIVITY_LINE_CHARS: usize = 128;

/// Discord shows at most two buttons (the same page, `buttons`).
pub const ACTIVITY_BUTTONS: usize = 2;

/// An asset image key, as Discord takes it (`large_image`, max 313); a web
/// address goes through the media proxy first and is longer before it does.
pub const ACTIVITY_IMAGE_BYTES: usize = 2048;

/// Discord's limits on a profile (docs.discord.food, resources/user, Modify
/// User Profile): a bio of 190 characters and pronouns of 40.
pub const BIO_CHARS: usize = 190;

pub const PRONOUNS_CHARS: usize = 40;

/// A custom status line: an activity's `state`, at most 128 characters.
pub const CUSTOM_STATUS_CHARS: usize = 128;

/// The results one search answer holds, which is Discord's own page.
pub const SEARCH_PAGE: usize = 25;

/// The sound events a plugin may replace, by the names a manifest writes:
/// including push-to-talk activation and release.
pub const SOUND_EVENTS: [&str; 14] = [
    "join",
    "leave",
    "mute",
    "unmute",
    "deafen",
    "undeafen",
    "message",
    "mention",
    "viewer_join",
    "viewer_leave",
    "stream_start",
    "stream_stop",
    "ptt_activate",
    "ptt_deactivate",
];

/// Discord's own names for the sounds the app plays, each with the event of
/// [`SOUND_EVENTS`] it is: what `audio.play_builtin` and `sounds.replace`'s
/// `builtin` take beside those, so a port names a sound as its original did
/// (`SoundUtils.playSound("stream_started")`). Discord's other sounds have no
/// counterpart here, and are refused by name.
pub const DISCORD_SOUNDS: [(&str, &str); 17] = [
    ("user_join", "join"),
    ("user_leave", "leave"),
    ("disconnect", "leave"),
    ("mute", "mute"),
    ("unmute", "unmute"),
    ("deafen", "deafen"),
    ("undeafen", "undeafen"),
    ("message1", "message"),
    ("message2", "message"),
    ("message3", "message"),
    ("mention1", "mention"),
    ("mention2", "mention"),
    ("mention3", "mention"),
    ("stream_user_joined", "viewer_join"),
    ("stream_user_left", "viewer_leave"),
    ("stream_started", "stream_start"),
    ("stream_ended", "stream_stop"),
];

/// The event of [`SOUND_EVENTS`] a sound's name is: one of those names, or
/// one of Discord's ([`DISCORD_SOUNDS`]), with Discord's
/// seasonal `halloween_` and `winter_` forms read as the plain sound.
pub fn builtin_sound(name: &str) -> Option<&'static str> {
    let name = name
        .strip_prefix("halloween_")
        .or_else(|| name.strip_prefix("winter_"))
        .unwrap_or(name);
    if let Some(event) = SOUND_EVENTS.iter().find(|event| **event == name) {
        return Some(event);
    }
    DISCORD_SOUNDS
        .iter()
        .find(|(discord, _)| *discord == name)
        .map(|(_, event)| *event)
}

/// `activity.set`: what the account shows it is doing, beside the game and the
/// music Icebreak already shares.
///
/// `name` is the activity's own; with `application_id`, the Discord
/// application of the plugin's author, its pictures can be web addresses,
/// which Discord's media proxy takes through that application as the Rich
/// Presence bridge does, or the application's own asset keys. Without one an
/// activity has no pictures.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivitySet {
    /// `playing`, `streaming`, `listening`, `watching` or `competing`;
    /// `playing` when left out. `streaming` needs `url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Unix milliseconds: since when, and until when, it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<ActivityButton>,
    /// The stream a `streaming` activity's Watch button opens: a Twitch or
    /// YouTube address, the two Discord shows as streaming.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The party it shows: `1 of 4`, and an id other activities can join on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<ActivityParty>,
}

/// An activity's party (docs.discord.food, resources/presence, Activity Party
/// Object).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityParty {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// How many are in it now, and how many it takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<(u32, u32)>,
}

/// A button under an activity: its words and the page it opens.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityButton {
    pub label: String,
    pub url: String,
}

impl ActivitySet {
    /// Discord's activity type for `kind`: 0 playing, 2 listening, 3 watching,
    /// 5 competing (docs.discord.food, Activity Type). Streaming and custom
    /// are Discord's own and not a plugin's.
    pub fn activity_type(&self) -> Result<u8, String> {
        match self.kind.as_deref().unwrap_or("playing") {
            "playing" => Ok(0),
            "streaming" => Ok(1),
            "listening" => Ok(2),
            "watching" => Ok(3),
            "competing" => Ok(5),
            other => Err(format!(
                "`{other}` isn't an activity a plugin shows: `playing`, `streaming`, \
                 `listening`, `watching` or `competing`"
            )),
        }
    }

    /// Everything wrong with it, as the plugin is told.
    pub fn problems(&self) -> Result<(), String> {
        let kind = self.activity_type()?;
        // Discord shows an activity as streaming only for a Twitch or YouTube
        // address (docs.discord.food, Activity Object's `url`).
        let streams = |url: &str| {
            [
                "https://twitch.tv/",
                "https://www.twitch.tv/",
                "https://youtube.com/",
                "https://www.youtube.com/",
            ]
            .iter()
            .any(|start| url.starts_with(start))
        };
        match (&self.url, kind) {
            (Some(url), 1) if !streams(url) => {
                return Err(
                    "a streaming activity's `url` is a Twitch or YouTube address".to_owned(),
                );
            }
            (None, 1) => {
                return Err("a streaming activity needs the `url` of its stream".to_owned());
            }
            (Some(_), _) if kind != 1 => {
                return Err("`url` is for a `streaming` activity".to_owned());
            }
            _ => {}
        }
        if let Some(party) = &self.party {
            if let Some((now, most)) = party.size
                && (now > most || most == 0)
            {
                return Err("a party's size is how many are in it of how many it takes".to_owned());
            }
            if party
                .id
                .as_ref()
                .is_some_and(|id| id.is_empty() || id.len() > 128)
            {
                return Err("a party's id is 1 to 128 characters".to_owned());
            }
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > ACTIVITY_NAME_CHARS {
            return Err(format!(
                "an activity's name is 1 to {ACTIVITY_NAME_CHARS} characters"
            ));
        }
        crate::text::check(name).map_err(|why| format!("its name: {why}"))?;
        for (field, text) in [
            ("details", &self.details),
            ("state", &self.state),
            ("large_text", &self.large_text),
            ("small_text", &self.small_text),
        ] {
            if let Some(text) = text {
                if text.chars().count() > ACTIVITY_LINE_CHARS {
                    return Err(format!(
                        "an activity's `{field}` is at most {ACTIVITY_LINE_CHARS} characters"
                    ));
                }
                crate::text::check(text).map_err(|why| format!("its `{field}`: {why}"))?;
            }
        }
        if let (Some(start), Some(end)) = (self.start_ms, self.end_ms)
            && end < start
        {
            return Err("an activity can't end before it starts".to_owned());
        }
        if let Some(id) = &self.application_id
            && !(id.len() <= 20 && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err("`application_id` is a Discord application's id, a number".to_owned());
        }
        if (self.large_image.is_some() || self.small_image.is_some())
            && self.application_id.is_none()
        {
            return Err(
                "an activity's pictures go through a Discord application: name yours in \
                 `application_id`"
                    .to_owned(),
            );
        }
        for image in [&self.large_image, &self.small_image].into_iter().flatten() {
            if image.len() > ACTIVITY_IMAGE_BYTES || image.starts_with("http://") {
                return Err(
                    "an activity's picture is an `https` address or the application's asset key"
                        .to_owned(),
                );
            }
        }
        if self.buttons.len() > ACTIVITY_BUTTONS {
            return Err(format!(
                "an activity has at most {ACTIVITY_BUTTONS} buttons"
            ));
        }
        for button in &self.buttons {
            let label = button.label.trim();
            if label.is_empty() {
                return Err("a button needs a label".to_owned());
            }
            crate::text::check(label).map_err(|why| format!("a button's label: {why}"))?;
            if !button.url.starts_with("https://") {
                return Err("a button opens an `https` address".to_owned());
            }
        }
        Ok(())
    }
}

/// `profile.set`: what the plugin changes on the account's profile. A field
/// left out stays as it is; an empty one clears it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<CustomStatusSet>,
}

/// The custom status a `profile.set` writes: a line and an emoji, both
/// optional; neither clears it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomStatusSet {
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
}

impl ProfileSet {
    /// Everything wrong with it, as the plugin is told.
    pub fn problems(&self) -> Result<(), String> {
        if self.bio.is_none() && self.pronouns.is_none() && self.custom_status.is_none() {
            return Err(
                "`profile.set` changes `bio`, `pronouns` or `custom_status`, and names none"
                    .to_owned(),
            );
        }
        if let Some(bio) = &self.bio
            && bio.chars().count() > BIO_CHARS
        {
            return Err(format!("a bio is at most {BIO_CHARS} characters"));
        }
        if let Some(pronouns) = &self.pronouns {
            if pronouns.chars().count() > PRONOUNS_CHARS {
                return Err(format!("pronouns are at most {PRONOUNS_CHARS} characters"));
            }
            crate::text::check(pronouns).map_err(|why| format!("its pronouns: {why}"))?;
        }
        if let Some(status) = &self.custom_status {
            if status.text.chars().count() > CUSTOM_STATUS_CHARS {
                return Err(format!(
                    "a custom status is at most {CUSTOM_STATUS_CHARS} characters"
                ));
            }
            crate::text::check(&status.text).map_err(|why| format!("its status: {why}"))?;
        }
        Ok(())
    }
}

/// `messages.search`: what to look for, in one conversation or one server, as
/// the search box asks it, and from which result.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchRequest {
    /// A room id, or a server's.
    pub place: String,
    /// The words, with the search box's own filters (`from:`, `has:` …).
    pub query: String,
    #[serde(default)]
    pub offset: u32,
}

/// `messages.search`'s answer: how many Discord found, and a page of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchPage {
    pub total: u32,
    pub hits: Vec<SearchHit>,
    /// Discord is still indexing older messages, so `total` may grow.
    #[serde(default)]
    pub indexing: bool,
}

/// One message a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub room: String,
    pub message: String,
    pub author: String,
    pub body: String,
    /// Unix milliseconds.
    pub at: u64,
}

/// One of `drafts.list`'s answers: a draft the person left in a conversation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftView {
    pub room: String,
    pub body: String,
}

/// One of `account.sessions`' answers: a device signed in to the account, as
/// Discord's Devices page lists it (docs.discord.food, authentication, Auth
/// Session Object). Read-only: nothing here signs anything out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionView {
    /// Discord's hash of the session's id, which names it and nothing more.
    pub id_hash: String,
    /// When it was last used, as Discord writes it (ISO 8601).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

/// `relationships.affinities`' payload: whose affinities, and how much of
/// Discord's answer.
///
/// Discord's own scores (docs.discord.food, resources/user, Get User
/// Affinities): `GET /users/@me/affinities/users`, `.../v2/users` for the
/// detailed form, and `.../guilds`. Read-only, and needs `relationships.read`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AffinitiesRequest {
    /// `users`, the default, or `servers`.
    pub of: AffinityOf,
    /// For `users`: Discord's v2 answer, with its probabilities and ranks for
    /// DMs, calls, server messages and talking at all.
    pub detailed: bool,
}

#[cfg(test)]
mod tests;
