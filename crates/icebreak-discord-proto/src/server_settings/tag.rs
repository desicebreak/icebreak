//! A server's tag, as Server Tag in its settings shows and saves it.

use serde_json::Value;

use crate::ready;

/// A server's tag, which its profile holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagProfile {
    /// Empty without one.
    pub tag: String,
    /// Discord's badge type, such as 0 for the sword.
    pub badge: u8,
    /// The badge's colours, as `0xrrggbb`.
    pub primary: u32,
    pub secondary: u32,
    /// The address of the badge's picture, in those colours.
    pub picture: Option<String>,
    /// The profile is shown only to members: Discord's `RESTRICTED`.
    pub private: bool,
}

/// A profile only members may see.
const RESTRICTED: u64 = 2;

/// A server's tag from `GET /guilds/{id}/profile`.
pub fn parse_tag(guild: &str, profile: &Value) -> TagProfile {
    let color = |key: &str| {
        profile[key]
            .as_str()
            .and_then(|hex| u32::from_str_radix(hex.trim_start_matches('#'), 16).ok())
            .unwrap_or_default()
    };
    TagProfile {
        tag: profile["tag"].as_str().unwrap_or_default().to_owned(),
        badge: profile["badge"]
            .as_u64()
            .and_then(|badge| u8::try_from(badge).ok())
            .unwrap_or_default(),
        primary: color("badge_color_primary"),
        secondary: color("badge_color_secondary"),
        picture: profile["badge_hash"]
            .as_str()
            .filter(|hash| !hash.is_empty())
            .map(|hash| ready::guild_tag_badge(guild, hash)),
        private: profile["visibility"].as_u64() == Some(RESTRICTED),
    }
}

/// The pictures of Discord's badge packs, five badges on each: Pets, Flex,
/// Plant and Creepy Crawlies, as its guild features document them.
const PACKS: [&str; 4] = [
    "a42569e97ea3ec4ce43009ea59cb9514080bc1a7191bd6db2eb4a2076964107d",
    "4e745042a2d8bfd0006d1040fc5a266bfb31ec9bbda28bd1651c2a48fb627642",
    "a586e274a51442be7a6088580bf17a03e681120c57830b702c71024535ec3163",
    "c174a191a551f359311ac49f7c3c344e7349ff82dd4f6f64ed5fbd355ff2a04f",
];

/// The addresses of the badge packs' pictures, in the badges' order.
pub fn badge_packs() -> [String; 4] {
    PACKS.map(|hash| format!("{}/assets/content/{hash}.png", ready::cdn()))
}

/// Whether an address is a badge pack's picture.
pub fn is_badge_pack(url: &str) -> bool {
    url.strip_prefix(ready::cdn())
        .and_then(|path| path.strip_prefix("/assets/content/"))
        .and_then(|name| name.strip_suffix(".png"))
        .is_some_and(|hash| PACKS.contains(&hash))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tag_is_read_from_the_servers_profile() {
        let tag = parse_tag(
            "10",
            &json!({"tag": "BUG", "badge": 6, "badge_color_primary": "#32a070",
                "badge_color_secondary": "#57b59e", "badge_hash": "60f", "visibility": 2}),
        );
        assert_eq!((tag.tag.as_str(), tag.badge), ("BUG", 6));
        assert_eq!((tag.primary, tag.secondary), (0x32a070, 0x57b59e));
        assert!(tag.picture.is_some_and(|url| url.contains("/10/60f.png")));
        assert!(tag.private);
        let none = parse_tag(
            "10",
            &json!({"tag": null, "badge_hash": null, "visibility": 1}),
        );
        assert_eq!(none, TagProfile::default());
    }

    #[test]
    fn only_the_packs_are_packs() {
        assert!(badge_packs().iter().all(|url| is_badge_pack(url)));
        assert!(!is_badge_pack("https://example.com/assets/content/1.png"));
    }
}
