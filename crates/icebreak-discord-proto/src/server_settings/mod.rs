//! A Discord server's settings, as its Server Settings pages show them,
//! read from Discord's answers. Each page's are fetched when it opens and
//! dropped when it closes; see "Server settings" in docs/discord/server-settings.md.

use serde_json::Value;

use crate::ready;

mod managed;
mod profile;
mod tag;

pub use managed::*;
pub use profile::*;
pub use tag::*;

/// What a server's Engagement and Boost Perks pages show, from `GET
/// /guilds/{id}` or a GUILD_UPDATE.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildSettings {
    /// The channel system messages go to, by id.
    pub system_channel: Option<String>,
    /// Which system messages Discord leaves out: Discord's
    /// `system_channel_flags`, each bit suppressing one.
    pub system_flags: u64,
    /// Whether members who set nothing are notified of every message: 0,
    /// or only of mentions: 1.
    pub default_notifications: u8,
    /// The voice channel idle members move to, by id, and after how many
    /// seconds.
    pub afk_channel: Option<String>,
    pub afk_timeout: u32,
    /// The addresses of its banner and invite background, when set.
    pub banner: Option<String>,
    pub splash: Option<String>,
    pub progress_bar: bool,
    /// Its boost level, 0 to 3, and Discord's features, which the level
    /// unlocks, such as `BANNER`.
    pub premium_tier: u8,
    pub features: Vec<String>,
    /// What Safety Setup sets: what members must have done before they
    /// may talk, 0 none to 4 a verified phone; whose images Discord
    /// filters, 0 no one, 1 those without roles, 2 everyone; and whether
    /// moderators need two-factor authentication, 1, or not, 0.
    pub verification_level: u8,
    pub explicit_content_filter: u8,
    pub mfa_level: u8,
    /// The channel Discord's safety alerts go to, by id.
    pub alerts_channel: Option<String>,
    /// When its paused invites and DMs resume, in Unix seconds, from its
    /// `incidents_data`.
    pub invites_paused_until: Option<u64>,
    pub dms_paused_until: Option<u64>,
    /// The emoji slots its boosts add to each kind's 50, from its
    /// `premium_features`, when Discord sends them.
    pub extra_emoji_slots: Option<u16>,
    /// The same for its 5 stickers and 8 sounds.
    pub extra_sticker_slots: Option<u16>,
    pub extra_sound_slots: Option<u16>,
    /// Its widget, when Discord sends it: whether it's on, and the channel
    /// its invite leads to, by id.
    pub widget: Option<(bool, Option<String>)>,
    /// Where its widget is for anyone, without the `.json` or `.png`.
    pub widget_address: String,
    /// Its vanity invite's code, when it has one.
    pub vanity: Option<String>,
}

impl GuildSettings {
    pub fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|known| known == feature)
    }
}

/// A server's settings from its guild object, whose fields come at its top
/// or, as READY has them, under `properties`.
pub fn parse_guild(guild: &Value) -> GuildSettings {
    let id = guild["id"].as_str().unwrap_or_default();
    let field = |key: &str| match &guild[key] {
        Value::Null => &guild["properties"][key],
        found => found,
    };
    let text = |key: &str| field(key).as_str().map(str::to_owned);
    let extra = |key: &str| {
        field("premium_features")[key]
            .as_u64()
            .map(|slots| u16::try_from(slots).unwrap_or(u16::MAX))
    };
    GuildSettings {
        system_channel: text("system_channel_id"),
        system_flags: field("system_channel_flags").as_u64().unwrap_or_default(),
        default_notifications: field("default_message_notifications")
            .as_u64()
            .unwrap_or_default() as u8,
        afk_channel: text("afk_channel_id"),
        afk_timeout: field("afk_timeout").as_u64().unwrap_or(300) as u32,
        banner: field("banner").as_str().map(|hash| ready::banner(id, hash)),
        splash: field("splash").as_str().map(|hash| ready::splash(id, hash)),
        progress_bar: field("premium_progress_bar_enabled")
            .as_bool()
            .unwrap_or_default(),
        premium_tier: field("premium_tier").as_u64().unwrap_or_default() as u8,
        features: field("features")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|feature| Some(feature.as_str()?.to_owned()))
            .collect(),
        verification_level: field("verification_level").as_u64().unwrap_or_default() as u8,
        explicit_content_filter: field("explicit_content_filter")
            .as_u64()
            .unwrap_or_default() as u8,
        mfa_level: field("mfa_level").as_u64().unwrap_or_default() as u8,
        alerts_channel: text("safety_alerts_channel_id"),
        invites_paused_until: parse_incidents(field("incidents_data")).0,
        dms_paused_until: parse_incidents(field("incidents_data")).1,
        extra_emoji_slots: extra("additional_emoji_slots"),
        extra_sticker_slots: extra("additional_sticker_slots"),
        extra_sound_slots: extra("additional_sound_slots"),
        vanity: text("vanity_url_code").filter(|code| !code.is_empty()),
        widget: field("widget_enabled")
            .as_bool()
            .map(|enabled| (enabled, text("widget_channel_id"))),
        widget_address: widget_address(id),
    }
}

/// When a server's paused invites and DMs resume, in Unix seconds, from
/// its `incidents_data`.
pub fn parse_incidents(incidents: &Value) -> (Option<u64>, Option<u64>) {
    let until = |key: &str| {
        incidents[key]
            .as_str()
            .and_then(crate::message::iso_ms)
            .map(|ms| ms / 1000)
    };
    (until("invites_disabled_until"), until("dms_disabled_until"))
}

/// An invite to a server, as Invites in its settings lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invite {
    pub code: String,
    pub inviter: Option<BannedUser>,
    /// The channel it leads to, by id and name, and whether it's a voice
    /// or stage channel.
    pub channel: Option<(String, String)>,
    pub voice: bool,
    pub uses: u64,
    /// Its limit, 0 for none.
    pub max_uses: u64,
    /// When it expires, in Unix seconds; none for never.
    pub expires: Option<u64>,
    /// The roles it gives, by id.
    pub roles: Vec<String>,
    /// It skips join applications: Discord's `IS_APPLICATION_BYPASS` flag.
    pub bypass: bool,
    /// When it was made, in Unix seconds.
    pub created: u64,
    /// Those it brings leave again once they go offline without a role.
    pub temporary: bool,
}

/// An invite from `GET /guilds/{id}/invites`.
pub fn parse_invite(invite: &Value) -> Option<Invite> {
    let created = invite["created_at"]
        .as_str()
        .and_then(crate::message::iso_ms)
        .unwrap_or_default()
        / 1000;
    let max_age = invite["max_age"].as_u64().unwrap_or_default();
    Some(Invite {
        code: invite["code"].as_str()?.to_owned(),
        inviter: parse_banned_user(&invite["inviter"]),
        channel: invite["channel"]["id"].as_str().map(|id| {
            let name = invite["channel"]["name"].as_str().unwrap_or_default();
            (id.to_owned(), name.to_owned())
        }),
        voice: matches!(invite["channel"]["type"].as_u64(), Some(2 | 13)),
        uses: invite["uses"].as_u64().unwrap_or_default(),
        max_uses: invite["max_uses"].as_u64().unwrap_or_default(),
        expires: (max_age > 0).then_some(created + max_age),
        // Ids, or role objects.
        roles: invite["roles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|role| role.as_str().or_else(|| role["id"].as_str()))
            .map(str::to_owned)
            .collect(),
        bypass: invite["flags"].as_u64().unwrap_or_default() & INVITE_BYPASS != 0,
        created,
        temporary: invite["temporary"].as_bool().unwrap_or_default(),
    })
}

/// Discord's invite flag for an invite that skips join applications.
const INVITE_BYPASS: u64 = 1 << 3;

/// A member as Members' search finds them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundMember {
    pub user: BannedUser,
    pub nick: Option<String>,
    pub roles: Vec<String>,
    /// When they joined the server, in Unix milliseconds.
    pub joined_at: u64,
    /// Until when they're timed out, and when Discord last saw them send
    /// unusual DMs, in Unix milliseconds; 0 for neither.
    pub timed_out_until: u64,
    pub unusual_dms_until: u64,
    /// Discord's member `flags`, which mark a quarantined name.
    pub flags: u64,
    /// Discord flagged the account for spam.
    pub spammer: bool,
    /// A bot's account, which can't be given a server.
    pub bot: bool,
    /// How they joined: Discord's `join_source_type`, the invite's code,
    /// and an integration's type.
    pub join_source: u8,
    pub invite_code: Option<String>,
    pub integration: Option<String>,
}

/// Discord's user flag for an account it suspects of spam.
const SPAMMER: u64 = 1 << 20;

/// The members of a `members-search` answer, and how many match in all.
pub fn parse_members_search(found: &Value) -> (Vec<FoundMember>, Option<u64>) {
    let time = |value: &Value| {
        value
            .as_str()
            .and_then(crate::message::iso_ms)
            .unwrap_or_default()
    };
    let members = found["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|found| {
            let member = &found["member"];
            let user = &member["user"];
            let user_flags = user["public_flags"]
                .as_u64()
                .or_else(|| user["flags"].as_u64())
                .unwrap_or_default();
            Some(FoundMember {
                user: parse_banned_user(user)?,
                nick: member["nick"]
                    .as_str()
                    .filter(|nick| !nick.is_empty())
                    .map(str::to_owned),
                roles: member["roles"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|role| Some(role.as_str()?.to_owned()))
                    .collect(),
                joined_at: time(&member["joined_at"]),
                timed_out_until: time(&member["communication_disabled_until"]),
                unusual_dms_until: time(&member["unusual_dm_activity_until"]),
                flags: member["flags"].as_u64().unwrap_or_default(),
                spammer: user_flags & SPAMMER != 0,
                bot: user["bot"].as_bool().unwrap_or_default(),
                join_source: found["join_source_type"].as_u64().unwrap_or_default() as u8,
                invite_code: found["source_invite_code"].as_str().map(str::to_owned),
                integration: found["integration_type"].as_str().map(str::to_owned),
            })
        })
        .collect();
    (members, found["total_result_count"].as_u64())
}

/// Someone banned from a server, as Bans lists them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ban {
    pub user: BannedUser,
    /// Why, as the moderator gave it; none from a GUILD_BAN_ADD.
    pub reason: Option<String>,
}

/// A banned user, as the ban gives them: banned users may share no server
/// with this account, so their names aren't learned.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BannedUser {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    /// The address of their avatar, or Discord's default one.
    pub avatar: String,
}

/// A ban from `GET /guilds/{id}/bans`, its search, or a GUILD_BAN_ADD,
/// whose `user` Discord's client needs; one without is skipped.
pub fn parse_ban(ban: &Value) -> Option<Ban> {
    Some(Ban {
        user: parse_banned_user(&ban["user"])?,
        reason: ban["reason"]
            .as_str()
            .filter(|reason| !reason.is_empty())
            .map(str::to_owned),
    })
}

/// A user object, as a ban carries it.
pub fn parse_banned_user(user: &Value) -> Option<BannedUser> {
    let id = user["id"].as_str()?;
    Some(BannedUser {
        id: id.to_owned(),
        username: user["username"].as_str().unwrap_or_default().to_owned(),
        global_name: user["global_name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        avatar: ready::avatar(id, user["avatar"].as_str()),
    })
}

/// A server's custom emoji, as Emoji in its settings lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildEmoji {
    pub id: String,
    pub name: String,
    pub animated: bool,
    /// A server that lost boosts keeps emoji it no longer has room for,
    /// unavailable.
    pub available: bool,
    /// Who uploaded it, which `GET /guilds/{id}/emojis` says and the
    /// gateway doesn't.
    pub user: Option<BannedUser>,
}

/// An emoji from `GET /guilds/{id}/emojis` or its `POST`.
pub fn parse_emoji(emoji: &Value) -> Option<GuildEmoji> {
    Some(GuildEmoji {
        id: emoji["id"].as_str()?.to_owned(),
        name: emoji["name"].as_str()?.to_owned(),
        animated: emoji["animated"].as_bool().unwrap_or_default(),
        available: emoji["available"].as_bool().unwrap_or(true),
        user: parse_banned_user(&emoji["user"]),
    })
}

/// A server's sticker, as Stickers in its settings lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildSticker {
    pub id: String,
    pub name: String,
    /// Its related emoji: a Unicode emoji, or a custom emoji's id.
    pub tags: String,
    pub description: String,
    /// Discord's `format_type`: 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    pub format: u8,
    pub available: bool,
    /// Who uploaded it: a user, or, as the gateway has it, only an id.
    pub user: Option<BannedUser>,
    pub user_id: Option<String>,
}

/// A sticker from `GET /guilds/{id}/stickers`, its `POST` or `PATCH`, or
/// GUILD_STICKERS_UPDATE.
pub fn parse_sticker(sticker: &Value) -> Option<GuildSticker> {
    let user = parse_banned_user(&sticker["user"]);
    Some(GuildSticker {
        id: sticker["id"].as_str()?.to_owned(),
        name: sticker["name"].as_str()?.to_owned(),
        tags: sticker["tags"].as_str().unwrap_or_default().to_owned(),
        description: sticker["description"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        format: sticker["format_type"].as_u64().unwrap_or(1) as u8,
        available: sticker["available"].as_bool().unwrap_or(true),
        user_id: user
            .as_ref()
            .map(|user| user.id.clone())
            .or_else(|| sticker["user_id"].as_str().map(str::to_owned)),
        user,
    })
}

/// A server's soundboard sound, as Soundboard in its settings lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuildSoundboardSound {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub emoji_id: Option<String>,
    pub emoji_name: Option<String>,
    pub available: bool,
    /// Who uploaded it: a user, or only an id from the gateway.
    pub user: Option<BannedUser>,
    pub user_id: Option<String>,
}

/// A soundboard sound from `GET /guilds/{id}/soundboard-sounds`, `POST`, or `PATCH`.
pub fn parse_soundboard_sound(sound: &Value) -> Option<GuildSoundboardSound> {
    let text = |key: &str| {
        sound[key]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let user = parse_banned_user(&sound["user"]);
    Some(GuildSoundboardSound {
        id: text("sound_id")?,
        name: text("name")?,
        volume: sound["volume"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) as f32,
        emoji_id: text("emoji_id"),
        emoji_name: text("emoji_name"),
        available: sound["available"].as_bool().unwrap_or(true),
        user_id: user
            .as_ref()
            .map(|user| user.id.clone())
            .or_else(|| text("user_id")),
        user,
    })
}

/// A role in full, as Roles in a server's settings shows and edits it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub permissions: u64,
    /// Higher roles list first; @everyone is 0.
    pub position: i64,
    /// Its colour, 0 for none, and a gradient's second and third, which
    /// Icebreak keeps as they are.
    pub color: u32,
    pub secondary_color: Option<u32>,
    pub tertiary_color: Option<u32>,
    /// Listed apart from online members.
    pub hoist: bool,
    pub mentionable: bool,
    /// What gives the role, when not people: a bot, an integration or
    /// boosting. Nobody grants it by hand.
    pub managed: Option<Managed>,
    /// Its icon's address, or a Unicode emoji in its place.
    pub icon: Option<String>,
    pub unicode_emoji: Option<String>,
}

#[cfg(test)]
mod tests;
