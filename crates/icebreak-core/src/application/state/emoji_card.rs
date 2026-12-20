//! The cards a click on an emoji in a message's text, or on a message's
//! (the behaviour is in the conversation area; this file holds the types)

use crate::{
    application::{AppState, Application, prelude::*},
    chat::ChatServer,
};

/// The link an emoji's glyph opens, then the emoji's code points in lower-case
/// hexadecimal, such as `1f62d`, or `c/` and a custom emoji's id.
pub const LINK: &str = "icebreak:emoji/";

/// What a link in a text points at, for the card it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// An emoji of Unicode's own, by the emoji itself.
    Unicode(String),
    /// A Discord server's custom emoji, by its id.
    Custom(String),
}

impl Target {
    /// A custom emoji's id, or none for one of Unicode's own.
    pub fn custom(&self) -> Option<&str> {
        match self {
            Self::Custom(id) => Some(id),
            Self::Unicode(_) => None,
        }
    }
}

/// Reads `link` as [`unicode_link`] and [`custom_link`] write it.
pub fn target(link: &str) -> Option<Target> {
    let found = link.strip_prefix(LINK)?;
    if let Some(id) = found.strip_prefix("c/") {
        return (!id.is_empty()).then(|| Target::Custom(id.to_owned()));
    }
    let emoji: Option<String> = found
        .split('-')
        .map(|point| u32::from_str_radix(point, 16).ok().and_then(char::from_u32))
        .collect();
    emoji.filter(|emoji| !emoji.is_empty()).map(Target::Unicode)
}

/// A Unicode emoji's card says it can be used anywhere.
pub const DEFAULT_EMOJI: &str = "This is a default emoji. It can be used anywhere.";
/// A server's emoji, in the card of one whose server this account knows.
pub const SERVER_EMOJI: &str = "This emoji is from one of your servers.";
/// A server's emoji, in the card of one whose server this account can't
/// reach: one it never joined, or one that's gone. Its card says only this,
/// with no count of who's online and no separator, since Discord tells it
/// nothing.
pub const OTHER_EMOJI: &str = "Invite-Only Server";
/// A server's sticker's card, as Discord's says it: one from the server of
/// the room it shows in, with Nitro and without.
pub const HERE_STICKER: &str = "This sticker is from this server. You can use it everywhere.";
pub const HERE_STICKER_NO_NITRO: &str =
    "This sticker is from this server. Get Nitro to use it everywhere.";
/// One from another of this account's servers. Discord's adds "Type its
/// name in the chat bar to use it." with Nitro; Icebreak's composer doesn't
/// suggest stickers, so its card stops before it.
pub const SERVER_STICKER: &str = "This sticker is from one of your servers.";
pub const SERVER_STICKER_NO_NITRO: &str =
    "This sticker is from one of your servers. Get Nitro to use it everywhere.";
/// One neither in this account's servers nor in Discord's packs.
pub const OTHER_STICKER: &str =
    "This sticker is from a server that is either invite-only or unavailable.";
/// The heading over the server, on each card.
pub const EMOJI_FROM: &str = "This emoji is from";
pub const STICKER_FROM: &str = "This sticker is from";

/// What a card shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    /// Its name: an emoji's between colons (":sob:", ":pog:"), a sticker's
    /// as the message names it ("sob"); empty for a custom emoji no message
    /// on screen shows.
    pub name: String,
    pub description: String,
    /// A custom emoji's or a sticker's picture, by address.
    pub picture: Option<String>,
    /// A custom emoji whose picture moves.
    pub animated: bool,
    /// The server it is from, when it is one this account can reach.
    pub server: Option<CardServer>,
}

/// The server a card names, which opens on a click.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardServer {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    /// How many of its members are online, such as "3,999 Online", once
    /// Discord said; empty before.
    pub online: String,
    /// "Discoverable Server", or empty.
    pub note: &'static str,
}

impl CardServer {
    /// How many are online, then what the server is, on one line, as
    /// Discord's card has them.
    pub fn counts(&self) -> String {
        match (self.online.is_empty(), self.note.is_empty()) {
            (false, false) => format!("{} · {}", self.online, self.note),
            _ => format!("{}{}", self.online, self.note),
        }
    }
}

/// What Discover's note says.
pub const DISCOVERABLE: &str = "Discoverable Server";

/// `count` with its thousands marked, as Discord writes "3,999".
pub fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.char_indices() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// The card of an emoji, `server` being the one its id is listed in.
pub fn emoji(target: &Target, server: Option<&ChatServer>, state: &AppState) -> Card {
    let id = match target {
        Target::Unicode(emoji) => {
            return Card {
                name: crate::emoji::shortcode(emoji),
                description: DEFAULT_EMOJI.into(),
                ..Card::default()
            };
        }
        Target::Custom(id) => id,
    };
    // A custom emoji's name and picture come from the message that showed it:
    // its server's list of emoji may not reach here, being another server's.
    let listed = state
        .messages
        .iter()
        .chain(state.aside.iter().flat_map(|aside| aside.messages.iter()))
        .flat_map(|message| &message.emoji)
        .find(|emoji| &emoji.id == id);
    // The server its card shows: one this account is in, and can reach. One
    // it left, or that's out of reach, shows no server at all, and says why.
    let server = server.filter(|server| !server.unavailable);
    // Discover lists a server whose preview says so, and Icebreak keeps its
    // own word for a Community server either way: a preview that answers
    // without the feature would otherwise take the note away from a server
    // that has it.
    let server = server.map(|server| {
        let preview = state.server_previews.get(&server.id);
        let discoverable = server.community || preview.is_some_and(|preview| preview.discoverable);
        card_server(server, preview, discoverable)
    });
    Card {
        name: listed.map_or_else(String::new, |emoji| emoji.text.clone()),
        description: if server.is_some() {
            SERVER_EMOJI
        } else {
            OTHER_EMOJI
        }
        .into(),
        picture: listed.map(|emoji| emoji.picture.clone()),
        animated: listed.is_some_and(|emoji| emoji.animated),
        server,
    }
}

pub fn card_server(
    server: &ChatServer,
    preview: Option<&crate::chat::ServerPreview>,
    discoverable: bool,
) -> CardServer {
    CardServer {
        id: server.id.clone(),
        name: server.name.clone(),
        icon: server.icon.clone(),
        online: preview
            .and_then(|preview| preview.online)
            .map_or_else(String::new, |online| format!("{} Online", grouped(online))),
        note: if discoverable { DISCOVERABLE } else { "" },
    }
}
