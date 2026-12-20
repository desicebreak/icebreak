//! The cards a click on an emoji in a message's text, or on a message's
//! sticker, opens, as Discord's client shows them: what it is, and, for one
//! of a server's, the server it is from with how many are online there. Both
//! clients draw these; what they say is worked out here once.
//!
//! An emoji in a text is a link ([`unicode_link`], [`custom_link`]) that
//! [`target`] reads back.

use crate::prelude::*;
use icebreak_app_state::Application;
#[cfg(test)]
use icebreak_app_state::state::emoji_card::CardServer;
#[cfg(test)]
use icebreak_app_state::state::emoji_card::DISCOVERABLE;
use icebreak_app_state::state::emoji_card::LINK;
pub use icebreak_app_state::state::emoji_card::grouped;
#[cfg(test)]
use icebreak_app_state::state::emoji_card::target;
use icebreak_app_state::state::emoji_card::{
    Card, HERE_STICKER, HERE_STICKER_NO_NITRO, OTHER_STICKER, SERVER_STICKER,
    SERVER_STICKER_NO_NITRO, Target, card_server, emoji,
};

/// The link that opens the card of the emoji with these code points.
pub fn unicode_link(emoji: &str) -> String {
    let points: Vec<String> = emoji
        .chars()
        .map(|character| format!("{:x}", character as u32))
        .collect();
    format!("{LINK}{}", points.join("-"))
}

/// The link that opens the card of the custom emoji with this id.
pub fn custom_link(id: &str) -> String {
    format!("{LINK}c/{id}")
}

/// The card an emoji opens, with the server the app knows it from: a custom
/// emoji's is the one that lists it.
pub fn emoji_for(app: &Application, target: &Target) -> Card {
    let server = target
        .custom()
        .and_then(|id| app.emoji_server(id))
        .and_then(|server| app.state.servers.iter().find(|known| known.id == server));
    emoji(target, server.map(|server| &**server), &app.state)
}

/// The id of the sticker a message's attachment is, from its picture's
/// address: `/stickers/{id}.png?size=160`, `.gif` or `.json`.
fn sticker_id(url: &str) -> Option<&str> {
    let name = url.rsplit('/').next()?;
    name.split(['.', '?']).next().filter(|id| !id.is_empty())
}

/// What a default sticker's card says, naming its pack as Discord's does.
pub fn pack_sticker(pack: &str) -> String {
    format!("This is a {pack} sticker.")
}

/// The card of message `item`'s attachment `index`, a sticker: its name as
/// the message names it, and what it is as Discord's card says. A message's
/// sticker names no server, so it's looked for among this account's
/// servers, then in Discord's packs; one in neither is from a server out of
/// reach. None when the message or attachment is gone.
pub fn sticker(app: &Application, item: &str, index: usize) -> Option<Card> {
    let state = &app.state;
    let attachment = state.message(item)?.attachments.get(index)?;
    let url = attachment.url.as_deref().unwrap_or_default();
    let id = sticker_id(url);
    let server = id
        .and_then(|id| app.sticker_server(id))
        .and_then(|server| state.servers.iter().find(|known| known.id == server))
        .filter(|server| !server.unavailable);
    let description = match server {
        Some(server) => {
            let here = state
                .selected
                .as_deref()
                .and_then(icebreak_app_state::ids::parse_room)
                .is_some_and(|(guild, _)| icebreak_app_state::ids::server_id(guild) == server.id);
            match (here, app.discord_nitro()) {
                (true, true) => HERE_STICKER,
                (true, false) => HERE_STICKER_NO_NITRO,
                (false, true) => SERVER_STICKER,
                (false, false) => SERVER_STICKER_NO_NITRO,
            }
            .to_owned()
        }
        None => id
            .and_then(|id| {
                state
                    .stickers
                    .packs
                    .iter()
                    .find(|pack| pack.stickers.iter().any(|sticker| sticker.id == id))
            })
            .map_or_else(|| OTHER_STICKER.to_owned(), |pack| pack_sticker(&pack.name)),
    };
    let server = server.map(|server| {
        let preview = state.server_previews.get(&server.id);
        let discoverable = preview.map_or(server.community, |preview| preview.discoverable);
        card_server(server, preview, discoverable)
    });
    Some(Card {
        name: attachment.name.clone(),
        description,
        picture: (!url.is_empty()).then(|| url.to_owned()),
        animated: false,
        server,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_read_back_as_they_were_written() {
        assert_eq!(unicode_link("😭"), "icebreak:emoji/1f62d");
        assert_eq!(
            target(&unicode_link("👍🏽")),
            Some(Target::Unicode("👍🏽".into()))
        );
        assert_eq!(
            target(&custom_link("42")),
            Some(Target::Custom("42".into()))
        );
        assert_eq!(target("icebreak:emoji/c/"), None);
        assert_eq!(target("https://example.com"), None);
    }

    #[test]
    fn counts_join_with_a_dot_only_when_both_are_there() {
        let mut server = CardServer {
            online: "12 Online".into(),
            note: DISCOVERABLE,
            ..CardServer::default()
        };
        assert_eq!(server.counts(), "12 Online · Discoverable Server");
        server.note = "";
        assert_eq!(server.counts(), "12 Online");
        server.online.clear();
        assert_eq!(server.counts(), "");
        assert_eq!(grouped(3999), "3,999");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }
}
