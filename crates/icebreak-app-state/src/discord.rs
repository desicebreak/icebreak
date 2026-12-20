//! Discord's lists in Icebreak: the rooms, servers and pictures its account
//! shows, which `icebreak-discord-text` builds. A build without `discord` has
//! the ids and the settings' calls, which do nothing there.

#[cfg(feature = "discord")]
pub use icebreak_discord_text::discord::*;

#[cfg(not(feature = "discord"))]
pub use icebreak_model::ids::{
    DM_GUILD, PREFIX, item_order, parse_folder, parse_room, parse_server, room_id, sender_id,
    sender_user, server_id,
};

#[cfg(not(feature = "discord"))]
pub use without::*;

#[cfg(not(feature = "discord"))]
mod without {
    /// Discord channels kept after closing, and of each, the newest messages kept.
    pub const KEPT_CHANNELS: usize = 40;
    pub const KEPT_MESSAGES: usize = 200;

    /// The categories message requests are listed under in the DM list.
    pub const REQUESTS: &str = "Message requests";
    pub const SPAM: &str = "Spam";

    /// The games this device names itself; only Discord shows them.
    pub fn set_custom_games(games: &[(String, String)]) {
        let _ = games;
    }

    /// The games this device never shows; only Discord shows them.
    pub fn set_blocked_games(blocked: &[String]) {
        let _ = blocked;
    }

    /// The games the running programs are taken for; none without Discord.
    pub fn detected_games() -> Vec<String> {
        Vec::new()
    }

    /// The invite codes linked in a message; none without Discord.
    pub fn invite_codes(body: &str) -> Vec<String> {
        let _ = body;
        Vec::new()
    }

    /// A custom status as it shows: no emoji, and its words.
    pub fn status_parts(status: &str) -> (Option<String>, &str) {
        (None, status)
    }

    /// `text` as it was, with no custom emoji.
    pub fn emoji_markup(text: &str) -> (String, Vec<icebreak_model::chat::CustomEmoji>) {
        (text.to_owned(), Vec::new())
    }

    /// The address of a custom emoji's picture; none without Discord.
    pub fn emoji_picture(id: &str) -> Option<String> {
        let _ = id;
        None
    }
}
