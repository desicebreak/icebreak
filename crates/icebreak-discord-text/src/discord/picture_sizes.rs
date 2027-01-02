//! The most a picture is decoded at, by its address: about what it's drawn
//! at, so that none holds more pixels than it shows.

use icebreak_discord_proto::game_card::ART;
use icebreak_discord_proto::server_settings::{COVER_SIZE, WIDGET_IMAGE};
use icebreak_media::decoders::ICON_SIDE;
use icebreak_model::chat::{EFFECT_PICTURE, VIEW_AVATAR, VIEW_AVATAR_SIDE};

use super::{
    BADGE_PACK_SIZE, BADGE_SIZE, BANNER_SIZE, COLLECTIBLE_SIZE, EFFECT_SIZE, FRAME_SIZE,
    STICKER_SIZE, is_frame_layer,
};

/// A server's widget image at its own size: the largest is 320 across.
const WIDGET_SIZE: (u32, u32) = (640, 640);

pub(super) fn most(url: &str) -> (u32, u32) {
    if url.ends_with(VIEW_AVATAR) {
        (VIEW_AVATAR_SIDE, VIEW_AVATAR_SIDE)
    } else if url.contains("/banners/") {
        BANNER_SIZE
    } else if url.ends_with(EFFECT_PICTURE) {
        EFFECT_SIZE
    } else if is_frame_layer(url) {
        FRAME_SIZE
    } else if url.contains("/collectibles-shop/") {
        COLLECTIBLE_SIZE
    } else if url.contains("/badge-icons/") {
        (BADGE_SIZE, BADGE_SIZE)
    } else if icebreak_discord_proto::ready::is_sticker(url) {
        STICKER_SIZE
    } else if icebreak_discord_proto::server_settings::is_badge_pack(url) {
        BADGE_PACK_SIZE
    } else if icebreak_discord_proto::game_card::is_art(url) {
        (ART, ART)
    } else if url.contains(WIDGET_IMAGE) {
        WIDGET_SIZE
    } else if url.contains("/app-icons/") && url.ends_with(&format!("?size={COVER_SIZE}")) {
        // A game's cover, on Server Profile.
        (COVER_SIZE, COVER_SIZE)
    } else {
        (ICON_SIDE, ICON_SIDE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_games_cover_and_a_widgets_image_arent_shrunk_to_an_icon() {
        let games = serde_json::json!([{"id": "7", "name": "Seven", "cover_image_hash": "co"}]);
        let games = icebreak_discord_proto::server_settings::parse_games(&games);
        assert_eq!(most(games[0].cover.as_deref().unwrap()), (512, 512));
        let widget = icebreak_discord_proto::server_settings::widget_address("1");
        assert_eq!(most(&format!("{widget}.png?style=banner4")), WIDGET_SIZE);
        let icon = "https://cdn.discordapp.com/app-icons/7/ic.png?size=128";
        assert_eq!(most(icon), (ICON_SIDE, ICON_SIDE));
    }
}
