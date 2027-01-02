//! A server's profile, the games it may list, and its widget, from
//! Discord's answers.

use serde_json::Value;

use crate::ready;

/// How big a game's cover is asked for: shown up to 200 points wide.
pub const COVER_SIZE: u32 = 512;

/// A server's profile, as Server Profile shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerProfile {
    pub name: String,
    pub description: String,
    /// The address of its icon, when it has one.
    pub icon: Option<String>,
    /// Its `brand_color_primary`, `0xrrggbb`.
    pub banner: Option<u32>,
    /// Each trait's emoji, if any, and words, in order.
    pub traits: Vec<(Option<String>, String)>,
    /// The games it plays, by application id.
    pub games: Vec<String>,
    /// Discord's visibility: 1 public, 2 only for members and the invited,
    /// 3 public and taking applications.
    pub visibility: u8,
    pub members: u64,
    pub online: u64,
}

/// A server's profile from `GET /guilds/{id}/profile`.
pub fn parse_profile(guild: &str, profile: &Value) -> ServerProfile {
    let text = |key: &str| profile[key].as_str().unwrap_or_default().to_owned();
    let list = |key: &str| profile[key].as_array().into_iter().flatten();
    let mut traits: Vec<_> = list("traits")
        .filter_map(|known| {
            let emoji = known["emoji_name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            let position = known["position"].as_u64().unwrap_or_default();
            Some((position, (emoji, known["label"].as_str()?.to_owned())))
        })
        .collect();
    traits.sort_by_key(|(position, _)| *position);
    ServerProfile {
        name: text("name"),
        description: text("description"),
        icon: profile["icon_hash"]
            .as_str()
            .map(|hash| ready::server_icon(guild, hash)),
        banner: profile["brand_color_primary"]
            .as_str()
            .and_then(|hex| u32::from_str_radix(hex.strip_prefix('#')?, 16).ok())
            .filter(|color| *color <= 0xff_ffff),
        traits: traits.into_iter().map(|(_, known)| known).collect(),
        games: list("game_application_ids")
            .filter_map(|id| Some(id.as_str()?.to_owned()))
            .collect(),
        visibility: profile["visibility"].as_u64().unwrap_or(1) as u8,
        members: profile["member_count"].as_u64().unwrap_or_default(),
        online: profile["online_count"].as_u64().unwrap_or_default(),
    }
}

/// The games a server's members play most, by application id, from `GET
/// /guilds/{id}/top-games`, the most active first.
pub fn parse_top_games(answer: &Value) -> Vec<String> {
    let mut games: Vec<_> = answer["top_games"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|game| {
            let id = game["game_application_id"].as_str()?.to_owned();
            Some((game["activity_score"].as_i64().unwrap_or_default(), id))
        })
        .collect();
    games.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    games.into_iter().map(|(_, id)| id).collect()
}

/// A game, by its application id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerGame {
    pub id: String,
    pub name: String,
    /// The address of its cover, or of its icon without one.
    pub cover: Option<String>,
}

/// Games from `GET /games`, or `GET /games/autocomplete`, which gives only their
/// icon.
pub fn parse_games(answer: &Value) -> Vec<ServerGame> {
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|game| {
            let id = game["id"].as_str()?;
            Some(ServerGame {
                id: id.to_owned(),
                name: game["name"].as_str()?.to_owned(),
                cover: picture(id, &game["media"]["cover"], &game["cover_image_hash"])
                    .or_else(|| picture(id, &game["media"]["icon"], &game["icon_hash"]))
                    .or_else(|| picture(id, &game["icon"], &Value::Null)),
            })
        })
        .collect()
}

/// A game's cover or icon: its `media`'s, a hash or an address, as Discord's
/// client reads it, or the hash beside its name, as docs.discord.food has it.
fn picture(id: &str, media: &Value, hash: &Value) -> Option<String> {
    let found = match media["type"].as_str() {
        Some("url") => return media["value"].as_str().map(str::to_owned),
        Some("hash") => &media["value"],
        _ => hash,
    };
    let hash = found.as_str().filter(|hash| !hash.is_empty())?;
    Some(format!(
        "{}/app-icons/{id}/{hash}.png?size={COVER_SIZE}",
        ready::cdn()
    ))
}

/// What a widget image's address has between its server and its style.
pub const WIDGET_IMAGE: &str = "/widget.png?style=";

/// Where a server's widget is for anyone, without the `.json` or `.png`.
pub fn widget_address(guild: &str) -> String {
    let site = crate::client::test_server().unwrap_or("https://discord.com");
    format!("{site}/api/guilds/{guild}/widget")
}

/// Whether `url` is a server's widget image on Discord's site.
pub fn is_widget_image(url: &str) -> bool {
    url.strip_prefix("https://discord.com/api/guilds/")
        .and_then(|rest| rest.split_once(WIDGET_IMAGE))
        .is_some_and(|(guild, style)| {
            !guild.is_empty()
                && guild.bytes().all(|byte| byte.is_ascii_digit())
                && style.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_profile_reads_as_server_profile_shows_it() {
        let profile = parse_profile(
            "1",
            &json!({"id": "1", "name": "Crew", "icon_hash": "abc", "description": null,
            "brand_color_primary": "#ff1c90", "member_count": 22, "online_count": 2,
            "game_application_ids": ["7"], "visibility": 2, "traits": [
                {"emoji_id": null, "emoji_name": null, "label": "Late", "position": 1},
                {"emoji_id": null, "emoji_name": "🐛", "label": "Bugs", "position": 0},
            ]}),
        );
        assert_eq!(profile.name, "Crew");
        assert_eq!(profile.description, "");
        assert!(profile.icon.unwrap().ends_with("/icons/1/abc.png?size=128"));
        assert_eq!(profile.banner, Some(0xff1c90));
        assert_eq!(
            profile.traits,
            [(Some("🐛".into()), "Bugs".into()), (None, "Late".into())]
        );
        assert_eq!((profile.games, profile.visibility), (vec!["7".into()], 2));
        assert_eq!((profile.members, profile.online), (22, 2));
        assert_eq!(parse_profile("1", &json!({"name": "Crew"})).banner, None);
    }

    #[test]
    fn only_a_servers_widget_image_is_one() {
        let image = |rest: &str| is_widget_image(&format!("https://discord.com/api/guilds/{rest}"));
        assert!(image("81/widget.png?style=banner2"));
        assert!(!image("81/widget.json?style=shield"));
        assert!(!image("81/../../users/@me/widget.png?style=shield"));
        assert!(!image("81/widget.png?style=shield&to=https://example.com"));
        assert!(!is_widget_image(
            "https://discord.com.example/api/guilds/81/widget.png?style=a"
        ));
    }

    #[test]
    fn games_read_by_activity_and_with_their_covers() {
        let top = json!({"top_games": [
            {"game_application_id": "7", "activity_level": 1, "activity_score": 4},
            {"game_application_id": "8", "activity_level": 3, "activity_score": 90},
        ]});
        assert_eq!(parse_top_games(&top), ["8", "7"]);
        let games = parse_games(&json!([
            {"id": "7", "name": "Seven", "icon_hash": "ic", "cover_image_hash": "co"},
            {"id": "8", "name": "Eight", "icon_hash": "ic", "cover_image_hash": null},
            {"id": "9", "name": "Nine"},
            {"id": "10", "name": "Ten", "media": {"cover": {"type": "hash", "value": "mc"}}},
        ]));
        let covers: Vec<_> = games.iter().map(|game| game.cover.as_deref()).collect();
        assert!(covers[0].unwrap().contains("/app-icons/7/co.png"));
        assert!(covers[1].unwrap().contains("/app-icons/8/ic.png"));
        assert_eq!(covers[2], None);
        assert!(covers[3].unwrap().contains("/app-icons/10/mc.png"));
        let found = parse_games(&json!([
            {"id": "7", "name": "Seven", "icon": {"type": "hash", "value": "ic"},
             "platform_availability": []},
            {"id": "8", "name": "Eight", "icon": null},
        ]));
        assert!(
            found[0]
                .cover
                .as_deref()
                .unwrap()
                .contains("/app-icons/7/ic.png")
        );
        assert_eq!(found[1].cover, None);
    }
}
