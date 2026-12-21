//! The servers' custom emoji and stickers, read from the snapshot's servers,
//! with the pictures Discord's CDN serves them at.

use std::collections::HashSet;

use icebreak_model::{
    chat::{CustomEmoji, EMOJI_PICTURE_SIZE, EmojiSet, ServerStickers, Sticker},
    directory::{Expressions, ListToken},
    ids,
};

use crate::{
    ready::{self, sticker_at},
    snapshot::Snapshot,
    stickers::TILE_SIZE,
};

/// An emoji as the app lists it, saying whether this account may use it.
fn listed(emoji: &ready::Emoji, usable: bool) -> CustomEmoji {
    CustomEmoji {
        text: format!(":{}:", emoji.name),
        id: emoji.id.clone(),
        animated: emoji.animated,
        usable,
        picture: ready::custom_emoji(&emoji.id, emoji.animated, EMOJI_PICTURE_SIZE),
    }
}

impl Snapshot {
    /// Whether this account may use a server's custom emoji in the room
    /// whose server is `here`; see [`Expressions::emoji_sets`].
    fn emoji_rule<'a>(
        &self,
        here: Option<&'a str>,
        external: bool,
    ) -> impl Fn(&str, &ready::Emoji) -> bool + 'a {
        let nitro = self.nitro();
        let external = nitro && external;
        move |server: &str, emoji: &ready::Emoji| {
            emoji.available
                && if here == Some(server) {
                    nitro || !emoji.animated
                } else {
                    external
                }
        }
    }
}

/// The guild of the room `room` names, if it names one.
fn here(room: Option<&str>) -> Option<&str> {
    room.and_then(ids::split_room).map(|(guild, _)| guild)
}

impl Expressions for Snapshot {
    fn nitro(&self) -> bool {
        self.account
            .as_ref()
            .is_some_and(|account| account.premium_type > 0)
    }

    fn emoji_sets(&self, room: Option<&str>, external: bool, unlock: bool) -> Vec<EmojiSet> {
        let here = here(room);
        let usable = self.emoji_rule(here, external);
        let mut servers: Vec<_> = self.servers.iter().collect();
        servers.sort_by_key(|server| Some(server.id.as_str()) != here);
        servers
            .into_iter()
            .map(|server| EmojiSet {
                id: server.id.clone(),
                server: server.name.clone(),
                icon: server.icon.clone(),
                emoji: server
                    .emojis
                    .iter()
                    .filter(|emoji| emoji.available || unlock)
                    .map(|emoji| listed(emoji, usable(&server.id, emoji)))
                    .collect(),
            })
            .filter(|set| !set.emoji.is_empty())
            .collect()
    }

    fn emoji_by_id(
        &self,
        room: Option<&str>,
        external: bool,
        ids: &HashSet<&str>,
    ) -> Vec<CustomEmoji> {
        if ids.is_empty() {
            return Vec::new();
        }
        let here = here(room);
        let nitro = self.nitro();
        let external = nitro && external;
        self.servers
            .iter()
            .flat_map(|server| {
                let ours = Some(server.id.as_str()) == here;
                server
                    .emojis
                    .iter()
                    .filter(|emoji| emoji.available && ids.contains(emoji.id.as_str()))
                    .map(move |emoji| {
                        let usable = if ours {
                            nitro || !emoji.animated
                        } else {
                            external
                        };
                        listed(emoji, usable)
                    })
            })
            .collect()
    }

    fn status_emoji(&self, name: &str) -> Option<CustomEmoji> {
        self.servers
            .iter()
            .flat_map(|server| server.emojis.iter())
            .find(|emoji| {
                emoji.available
                    && (format!(":{}:", emoji.name) == name
                        || format!("{}:{}", emoji.name, emoji.id) == name)
            })
            .map(|emoji| listed(emoji, true))
    }

    fn emoji_server(&self, emoji: &str) -> Option<String> {
        self.servers
            .iter()
            .find(|server| server.emojis.iter().any(|known| known.id == emoji))
            .map(|server| crate::ids::server_id(&server.id))
    }

    fn sticker_server(&self, sticker: &str) -> Option<String> {
        self.servers
            .iter()
            .find(|server| server.stickers.iter().any(|known| known.id == sticker))
            .map(|server| crate::ids::server_id(&server.id))
    }

    fn emoji_list(&self, server: &str) -> Option<ListToken> {
        let (known, _, _) = self.place(server)?;
        Some(ListToken::new(known.emojis.clone()))
    }

    fn server_stickers(&self, unlocked: bool) -> Vec<ServerStickers> {
        self.servers
            .iter()
            .map(|server| ServerStickers {
                id: server.id.clone(),
                name: server.name.clone(),
                stickers: server
                    .stickers
                    .iter()
                    .filter(|sticker| !sticker.unavailable || unlocked)
                    .map(|sticker| Sticker {
                        picture: sticker_at(&sticker.id, sticker.format, TILE_SIZE),
                        id: sticker.id.clone(),
                        name: sticker.name.clone(),
                        format: sticker.format,
                        usable: true,
                        tags: sticker.tags.clone(),
                    })
                    .collect(),
            })
            .collect()
    }

    fn unavailable_stickers(&self) -> HashSet<String> {
        self.servers
            .iter()
            .flat_map(|server| server.stickers.iter())
            .filter(|sticker| sticker.unavailable)
            .map(|sticker| sticker.id.clone())
            .collect()
    }

    fn sticker_lists(&self) -> Vec<(String, ListToken)> {
        self.servers
            .iter()
            .map(|server| (server.id.clone(), ListToken::new(server.stickers.clone())))
            .collect()
    }

    fn sticker_pictures(&self, server: &str) -> Vec<String> {
        self.servers
            .iter()
            .find(|known| known.id == server)
            .into_iter()
            .flat_map(|server| server.stickers.iter())
            .filter(|sticker| !sticker.unavailable)
            .map(|sticker| sticker_at(&sticker.id, sticker.format, TILE_SIZE))
            .collect()
    }

    fn sticker_picture(&self, id: &str, format: u64) -> Option<String> {
        Some(sticker_at(id, format, TILE_SIZE))
    }
}
