//! A person's Discord profile: who they are across Discord, and in one
//! server. See <https://docs.discord.food/resources/user#get-user-profile>.

use serde_json::Value;

use crate::{
    message::{Tag, iso_ms, snowflake_ms},
    profile_effect, ready,
};

mod parse_main;

pub use parse_main::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub user_id: String,
    /// Their nickname in the server, else their display name or username.
    pub name: String,
    pub username: String,
    /// The address of their avatar: the server's, else their own.
    pub avatar: String,
    /// The address of their banner: the server's, else their own.
    pub banner: Option<String>,
    /// The banner's colour when they have no banner picture.
    pub accent: Option<u32>,
    pub pronouns: Option<String>,
    /// Their "About me", in Discord Markdown.
    pub bio: Option<String>,
    /// Their roles' ids in the server.
    pub roles: Vec<String>,
    /// When they joined the server, in Unix milliseconds.
    pub joined: Option<u64>,
    /// When their account was made, in Unix milliseconds.
    pub created: u64,
    /// The servers this account shares with them.
    pub mutual_servers: Vec<MutualServer>,
    /// The friends this account shares with them.
    pub mutual_friends: Vec<MutualFriend>,
    /// The server tag they wear by their name.
    #[serde(default)]
    pub tag: Option<Tag>,
    /// The badges their profile shows, in Discord's order.
    #[serde(default)]
    pub badges: Vec<Badge>,
    /// The SKU of the profile effect they equip, which
    /// `icebreak_discord_api::service::Discord::profile_effect` describes.
    #[serde(default)]
    pub effect: Option<String>,
    /// The two colours of their profile's theme, a Nitro setting: the card's
    /// gradient runs from the first to the second.
    #[serde(default)]
    pub theme: Option<[u32; 2]>,
    /// Their profile is private: Discord hides some of it from non-friends.
    #[serde(default)]
    pub private: bool,
    /// The accounts on other services their profile shows.
    #[serde(default)]
    pub connections: Vec<Connection>,
    /// The widgets on their board, whose games only
    /// `Discord::name_widgets` names.
    #[serde(default)]
    pub widgets: Vec<crate::widgets::Widget>,
    /// Where their wishlist is, if they have one that's said.
    #[serde(default)]
    pub wishlist: Option<crate::wishlist::Place>,
    /// The SKU of the profile frame they equip, whose layers
    /// `icebreak_discord_api::service::Discord::profile_frame` gives.
    #[serde(default)]
    pub frame: Option<String>,
}

/// One picture of a profile frame, as the shop describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameLayer {
    /// The address of its still picture, the only one the client draws.
    pub src: String,
    /// `staple`, once past an end; `rail`, the card's height; `border`,
    /// repeated down it.
    pub kind: String,
    /// `top`, `bottom` or `center`.
    pub anchor: String,
    /// It goes over the card, not behind it.
    pub front: bool,
}

/// The SKU of the profile frame a profile's person equips: the item of
/// `collectibles` that is a frame, in the server's profile before their own.
pub fn frame_sku(value: &Value, guild: bool) -> Option<String> {
    let in_profile = |profile: &Value| {
        profile["collectibles"]
            .as_array()?
            .iter()
            // The shop's number for a frame; some answers name it.
            .find(|item| item["type"] == 3 || item["type"] == "profile_frame")?["sku_id"]
            .as_str()
            .map(str::to_owned)
    };
    guild
        .then(|| in_profile(&value["guild_member_profile"]))
        .flatten()
        .or_else(|| in_profile(&value["user_profile"]))
}

/// The layers of the profile frame a shop product holds, the back ones first:
/// its item's `layers`, `{id, type, order, anchor}`, each a still at
/// `/media/v1/collectibles-shop/{sku}/{id}/static`. None for a product
/// without one.
pub fn frame(product: &Value) -> Option<Vec<FrameLayer>> {
    let item = product["items"]
        .as_array()?
        .iter()
        .find(|item| item["layers"].is_array())?;
    let sku = text(&item["sku_id"]).or_else(|| text(&product["sku_id"]))?;
    let mut layers: Vec<FrameLayer> = item["layers"]
        .as_array()?
        .iter()
        .filter_map(|layer| {
            let id = text(&layer["id"])?;
            Some(FrameLayer {
                src: format!(
                    "{}/media/v1/collectibles-shop/{sku}/{id}/static",
                    ready::cdn()
                ),
                kind: text(&layer["type"])?.to_owned(),
                anchor: text(&layer["anchor"]).unwrap_or("center").to_owned(),
                front: layer["order"] != "back",
            })
        })
        .collect();
    layers.sort_by_key(|layer| layer.front);
    (!layers.is_empty()).then_some(layers)
}

/// A past thing on someone's Activity tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentEntry {
    pub title: String,
    pub subtitle: String,
    /// The address of its picture.
    pub picture: Option<String>,
    /// It's music, marked with a note.
    pub music: bool,
    /// When it ended, in milliseconds.
    pub at: Option<u64>,
    /// A game played, marked with a controller.
    pub game: bool,
    /// How many days in a row they've played a game, which Discord's
    /// client shows as "13x Streak".
    pub streak: Option<u32>,
}

/// A trait's `type` counting the days in a row of a game, with
/// `streak_count_days`, as Discord's client reads it.
const STREAK_DAYS: u64 = 8;

/// The days in a row of a game `entry` holds, as Discord's client shows them:
/// three or more, on an entry made in the last 48 hours (by its id). An
/// entry without an id counts as new, as there.
fn streak(entry: &Value, now_ms: u64) -> Option<u32> {
    const SHOWN_FOR_MS: u64 = 48 * 60 * 60 * 1000;
    let days = entry["traits"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|found| found["type"].as_u64() == Some(STREAK_DAYS))?["streak_count_days"]
        .as_u64()
        .filter(|days| *days >= 3)?;
    let made = text(&entry["id"]).map(snowflake_ms);
    if made.is_some_and(|made| now_ms.saturating_sub(made) > SHOWN_FOR_MS) {
        return None;
    }
    Some(u32::try_from(days).unwrap_or(u32::MAX))
}

/// What's in someone's outbox that this shows: music, what they watched and
/// games they played, by the client's numbers for `content_type`.
pub fn recent_entries(value: &Value) -> Vec<RecentEntry> {
    const PLAYED_GAME: u64 = 1;
    const WATCHED_MEDIA: u64 = 2;
    const TOP_GAME: u64 = 3;
    const LISTENED_SESSION: u64 = 5;
    value["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let extra = &entry["extra"];
            let at = entry["ended_at"]
                .as_str()
                .or_else(|| entry["started_at"].as_str())
                .and_then(iso_ms)
                // A session has no times of its own; its id says when it began.
                .or_else(|| text(&entry["id"]).map(snowflake_ms).filter(|ms| *ms > 0));
            match entry["content_type"].as_u64()? {
                LISTENED_SESSION => {
                    let media = &extra["entries"][0]["media"];
                    Some(RecentEntry {
                        title: text(&media["title"])?.to_owned(),
                        subtitle: text(&media["artists"][0]["name"])
                            .unwrap_or_default()
                            .to_owned(),
                        picture: text(&media["image_url"]).map(str::to_owned),
                        music: true,
                        at,
                        ..Default::default()
                    })
                }
                WATCHED_MEDIA => Some(RecentEntry {
                    title: text(&extra["media_title"])?.to_owned(),
                    at,
                    ..Default::default()
                }),
                // A game shows its application's icon, as the client's row,
                // and the streak of days they've played it.
                PLAYED_GAME | TOP_GAME => Some(RecentEntry {
                    title: text(&extra["game_name"])?.to_owned(),
                    at,
                    game: true,
                    picture: extra["application_id"]
                        .as_str()
                        .and_then(crate::activity::application_icon)
                        .map(String::from),
                    streak: streak(entry, crate::snapshot::now_ms()),
                    ..Default::default()
                }),
                _ => None,
            }
        })
        .collect()
}

/// An account on another service that a profile shows, such as Steam.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Connection {
    /// The service, as Discord names it: `steam`, `twitch`, `github`.
    pub kind: String,
    pub name: String,
    pub verified: bool,
    /// Where the account is, when Discord's client knows how to link it.
    pub url: Option<String>,
    /// When the account was made, in Unix milliseconds, when the service says.
    #[serde(default)]
    pub since: Option<u64>,
}

/// A connected account's page on its service, where Discord's client links
/// one.
fn connection_url(kind: &str, id: &str, name: &str) -> Option<String> {
    Some(match kind {
        "steam" => format!("https://steamcommunity.com/profiles/{id}"),
        "twitch" => format!("https://twitch.tv/{name}"),
        "github" => format!("https://github.com/{name}"),
        "youtube" => format!("https://www.youtube.com/channel/{id}"),
        "twitter" | "x" => format!("https://twitter.com/{name}"),
        "reddit" => format!("https://reddit.com/u/{name}"),
        "spotify" => format!("https://open.spotify.com/user/{id}"),
        "tiktok" => format!("https://tiktok.com/@{name}"),
        "bluesky" => format!("https://bsky.app/profile/{name}"),
        _ => return None,
    })
}

/// One of the badges a profile shows: HypeSquad, Active Developer, a
/// subscriber's Nitro tier and the like.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Badge {
    pub id: String,
    /// What it says on hover, such as "HypeSquad Bravery".
    pub description: String,
    /// The address of its picture.
    pub icon: String,
    /// Where Discord's client sends a click on it, when it does.
    pub link: Option<String>,
    /// The address of the picture Discord's profile gives it for its level,
    /// the key to its details in [`with_levels`].
    #[serde(default)]
    pub level_icon: Option<String>,
    /// What its tooltip says beyond the description, once [`with_levels`]
    /// has found it: only the badges that level up have any.
    #[serde(default)]
    pub level: Option<BadgeLevel>,
}

/// What Discord's tooltip shows for a badge that levels up, such as playing
/// time: its kind above, its level in capitals, how far along the person is,
/// and a large picture of the level.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BadgeLevel {
    /// The kind of badge ("Spielzeit"), when the level has a name of its own.
    pub kind: Option<String>,
    /// The level's name ("Eisern"), or the badge's when it has no levels.
    pub title: String,
    /// How far along they are ("1.816 Stunden gespielt").
    pub progress: String,
    /// The address of the large picture, an SVG.
    pub picture: String,
}

/// Adds the levels from `GET /users/{id}/badges`, an answer of
/// `{"badges": [{name, info_label, current_tier, tiers, ...}]}`, to the
/// badges they belong to. Discord's client matches them by the picture of
/// the level, which both lists carry.
pub fn with_levels(badges: &mut [Badge], value: &Value) {
    for entry in value["badges"].as_array().into_iter().flatten() {
        if entry["owned"].as_bool() == Some(false) {
            continue;
        }
        let (Some(name), Some(progress)) = (text(&entry["name"]), text(&entry["info_label"]))
        else {
            continue;
        };
        let tier = entry["tiers"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|tier| tier["key"].as_str() == entry["current_tier"].as_str());
        let picture = [
            tier.map(|tier| &tier["complex_icon_static_url"]),
            Some(&entry["complex_icon_static_url"]),
            Some(&entry["simple_icon_url"]),
        ]
        .into_iter()
        .flatten()
        .find_map(text);
        let Some(picture) = picture else { continue };
        let level = BadgeLevel {
            kind: tier.map(|_| name.to_owned()),
            title: tier
                .and_then(|tier| text(&tier["name"]))
                .unwrap_or(name)
                .to_owned(),
            progress: progress.to_owned(),
            picture: picture.to_owned(),
        };
        let simple = text(&entry["simple_icon_url"]);
        let raster = text(&entry["simple_icon_raster_url"]);
        let badge = badges.iter_mut().find(|badge| {
            simple.is_some() && badge.level_icon.as_deref() == simple
                || raster.is_some_and(|raster| raster == badge.icon)
        });
        if let Some(badge) = badge {
            badge.level = Some(level);
        }
    }
}

/// A server this account shares with someone.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MutualServer {
    pub id: String,
    /// Their nickname there, when they set one.
    pub nick: Option<String>,
}

/// A friend this account shares with someone.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MutualFriend {
    pub id: String,
    pub name: String,
    /// The address of their avatar.
    pub avatar: String,
}

/// This account's own profile as Discord's profile editors change it, in
/// a server or its main one: what it set, and what shows where it set
/// nothing. An empty text or no picture goes by `fallback`, as Discord's
/// client shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnProfile {
    /// The server nickname, or the display name.
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    /// The addresses of the avatar and banner, when set.
    pub avatar: Option<String>,
    pub banner: Option<String>,
    /// The main profile's banner colour.
    pub accent: Option<u32>,
    /// In a server, its profile outside any server; outside, the username
    /// and Discord's default avatar.
    pub fallback: Profile,
}

/// The largest picture Discord's client uploads as an avatar or banner.
pub const PICTURE_LIMIT: u64 = 10 * 1024 * 1024;

/// This account's profile in `guild`, from the profile endpoint's answer
/// for its own id with `guild_id`.
pub fn parse_server(value: &Value, guild: &str) -> Option<OwnProfile> {
    let main = parse(value, None)?;
    let (server, member) = (&value["guild_member_profile"], &value["guild_member"]);
    let owned = |value: &Value| text(value).map(str::to_owned).unwrap_or_default();
    Some(OwnProfile {
        name: owned(&member["nick"]),
        pronouns: owned(&server["pronouns"]),
        bio: text(&server["bio"])
            .or_else(|| text(&member["bio"]))
            .map(str::to_owned)
            .unwrap_or_default(),
        avatar: text(&member["avatar"])
            .map(|hash| ready::member_avatar(guild, &main.user_id, hash)),
        banner: text(&server["banner"])
            .or_else(|| text(&member["banner"]))
            .map(|hash| ready::member_banner(guild, &main.user_id, hash)),
        accent: None,
        fallback: main,
    })
}

#[cfg(test)]
mod tests;
