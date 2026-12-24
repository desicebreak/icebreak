//! The services an account can link to its profile, as Discord's client
//! names and colours them, for Settings' Connected Apps.

/// The services Discord's client knows: their type, their name and their
/// brand colour.
const SERVICES: &[(&str, &str, u32)] = &[
    ("amazon-music", "Amazon Music", 0x25_D1_DA),
    ("battlenet", "Battle.net", 0x14_8E_FF),
    ("bluesky", "Bluesky", 0x11_85_FE),
    ("bungie", "Bungie.net", 0x00_75_BC),
    ("crunchyroll", "Crunchyroll", 0xF4_75_21),
    ("domain", "Domain", 0x4F_54_5C),
    ("ebay", "eBay", 0xE5_32_38),
    ("epicgames", "Epic Games", 0x31_31_31),
    ("facebook", "Facebook", 0x08_66_FF),
    ("github", "GitHub", 0x18_17_17),
    ("instagram", "Instagram", 0xE1_30_6C),
    ("leagueoflegends", "League of Legends", 0xD1_36_39),
    ("letterboxd", "Letterboxd", 0x20_28_30),
    ("mastodon", "Mastodon", 0x63_64_FF),
    ("paypal", "PayPal", 0x00_30_87),
    ("playstation", "PlayStation Network", 0x00_37_91),
    ("reddit", "Reddit", 0xFF_45_00),
    ("riotgames", "Riot Games", 0xD1_36_39),
    ("roblox", "Roblox", 0x33_33_33),
    ("samsung", "Samsung Galaxy", 0x14_28_A0),
    ("skype", "Skype", 0x00_AF_F0),
    ("soundcloud", "SoundCloud", 0xFF_55_00),
    ("spotify", "Spotify", 0x1D_B9_54),
    ("steam", "Steam", 0x17_1A_21),
    ("tiktok", "TikTok", 0x00_00_00),
    ("twitch", "Twitch", 0x91_46_FF),
    ("twitter", "X", 0x00_00_00),
    ("xbox", "Xbox", 0x10_7C_10),
    ("youtube", "YouTube", 0xFF_00_00),
];

/// The services Discord's client offers to link, in the order its "Add a
/// new connection" grid shows those not linked yet: those with details for
/// the profile first, then those that can show as the status, each group by
/// name. Battle.net, Riot Games and League of Legends are left out, as the
/// client leaves out services moved to linking through their apps; so is
/// Domain, which it links in a dialog of its own.
pub const ADDABLE: &[&str] = &[
    "bluesky",
    "letterboxd",
    "paypal",
    "reddit",
    "steam",
    "twitter",
    "ebay",
    "crunchyroll",
    "playstation",
    "spotify",
    "xbox",
    "amazon-music",
    "bungie",
    "epicgames",
    "facebook",
    "github",
    "roblox",
    "twitch",
    "youtube",
];

/// A service's name as Discord's client writes it, from its type.
pub fn service_name(kind: &str) -> &str {
    SERVICES
        .iter()
        .find(|(known, _, _)| *known == kind)
        .map_or(kind, |(_, name, _)| *name)
}

/// A service's brand colour, as `0xRRGGBB`, or Discord's blurple.
pub fn service_colour(kind: &str) -> u32 {
    SERVICES
        .iter()
        .find(|(known, _, _)| *known == kind)
        .map_or(0x58_65_F2, |(_, _, colour)| *colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn services_have_names_and_the_addable_are_known() {
        assert_eq!(service_name("spotify"), "Spotify");
        assert_eq!(service_name("tiktok"), "TikTok");
        assert_eq!(service_name("new-thing"), "new-thing");
        assert!(ADDABLE.iter().all(|kind| service_name(kind) != *kind));
    }
}
