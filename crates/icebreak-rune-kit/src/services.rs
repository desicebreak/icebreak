//! The services an account links to its profile, by their marks: the SVGs
//! under `assets/icons/connections`, white on the service's own colour.

use icebreak_protocol::chat::{service_colour, service_name};
use rune::{Color, El, Icon, el, text};

use crate::{
    icons,
    look::{rgb, type_},
};

macro_rules! service_icons {
    ($($kind:literal => $name:ident,)*) => {
        $(static $name: Icon = Icon::svg(
            concat!("connection-", $kind),
            include_str!(concat!("../../../assets/icons/connections/", $kind, ".svg")),
        );)*

        /// A service's mark, from its type; none for one Icebreak has no
        /// picture of.
        pub fn icon(kind: &str) -> Option<&'static Icon> {
            match kind {
                $($kind => Some(&$name),)*
                "github" => Some(&icons::GITHUB),
                _ => None,
            }
        }
    };
}

service_icons! {
    "amazon-music" => AMAZON_MUSIC,
    "battlenet" => BATTLENET,
    "bluesky" => BLUESKY,
    "bungie" => BUNGIE,
    "crunchyroll" => CRUNCHYROLL,
    "domain" => DOMAIN,
    "ebay" => EBAY,
    "epicgames" => EPICGAMES,
    "facebook" => FACEBOOK,
    "leagueoflegends" => LEAGUEOFLEGENDS,
    "letterboxd" => LETTERBOXD,
    "mastodon" => MASTODON,
    "paypal" => PAYPAL,
    "playstation" => PLAYSTATION,
    "reddit" => REDDIT,
    "riotgames" => RIOTGAMES,
    "roblox" => ROBLOX,
    "soundcloud" => SOUNDCLOUD,
    "spotify" => SPOTIFY,
    "steam" => STEAM,
    "tiktok" => TIKTOK,
    "twitch" => TWITCH,
    "twitter" => TWITTER,
    "xbox" => XBOX,
    "youtube" => YOUTUBE,
}

/// A service's tile, `side` points square: its mark in white on its colour,
/// or its initials when it has none.
pub fn tile(kind: &str, side: f32) -> El {
    let white = Color::srgb(0xffffff);
    let face = match icon(kind) {
        Some(icon) => icons::draw(icon, (side * 0.55).round(), white),
        None => {
            let initials: String = service_name(kind)
                .split([' ', '.'])
                .filter_map(|word| word.chars().next())
                .take(2)
                .collect();
            text(initials).font(type_::NAME).color(white)
        }
    };
    el().size(side, side)
        .radius(side * 0.25)
        .fill(rgb(service_colour(kind)))
        // The black and near-black ones stand off a dark theme's ground.
        .border(1.0, white.alpha(0.12))
        .center()
        .child(face)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_service_offered_has_a_mark_that_draws() {
        for kind in icebreak_protocol::chat::ADDABLE_SERVICES {
            let icon = icon(kind).unwrap_or_else(|| panic!("{kind} has no mark"));
            let mask = rune::text::icon::icon_coverage(icon, 24);
            assert!(mask.iter().any(|&a| a > 0), "{kind} draws nothing");
        }
    }
}
