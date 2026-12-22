//! The emoji and stickers this account may use, where, and the ones it uses most.

use super::pictures::visible_range;
use crate::prelude::*;
use icebreak_app_state::state::prelude::*;
use icebreak_model::chat::{MOST_FAVORITE_EMOJIS, Permission};

/// What the window asks of this area.
pub trait EmojiQueries {
    /// Whether the Discord account has Nitro, which join sounds need.
    fn discord_nitro(&self) -> bool;
    /// The server whose emoji this is, by its server id, when it is one's this
    /// account is in; an emoji's card names it.
    fn emoji_server(&self, id: &str) -> Option<String>;
    /// The server whose sticker this is, by its server id, when it is one
    /// this account is in, as the snapshot lists every server's stickers; a
    /// sticker's card names it. Discord's packs are nobody's.
    fn sticker_server(&self, id: &str) -> Option<String>;
    /// Every custom emoji of every server the account is in, by server, the
    /// room's own server first, each saying whether this account may use it in
    /// the room it is looking at. The picker shows all of them, the ones it may
    /// not use greyed as Discord's does; everything else uses
    /// [`Application::usable_emoji`].
    fn emoji_sets(&self) -> Vec<icebreak_model::chat::EmojiSet>;
    /// Each server's custom emoji, each saying whether this account may use
    /// it in `room`.
    fn emoji_sets_for(&self, room: Option<&str>) -> Vec<icebreak_model::chat::EmojiSet>;
    /// Each server's custom emoji as the message composer offers them in
    /// `room`: as [`Self::emoji_sets_for`], and while a plugin asked for
    /// them (`ui.picker_options` `locked_emoji`, FakeNitro's), those this
    /// account can't use there offered as usable too, with those a server's
    /// boosts no longer cover, as Discord's client offers them with
    /// FakeNitro. A send then names them to the plugin
    /// ([`Self::locked_emoji_in`]). Reactions, a status and a poll keep
    /// [`Self::emoji_sets_for`].
    fn chat_emoji_sets_for(&self, room: Option<&str>) -> Vec<icebreak_model::chat::EmojiSet>;
    /// The custom emoji the composer offers in the selected room
    /// ([`Self::chat_emoji_sets_for`]) that may be sent there, which the `:`
    /// suggestions offer.
    fn chat_usable_emoji(&self) -> Vec<icebreak_model::chat::EmojiSet>;
    /// The custom emoji a message in `room` can go out with, in the order
    /// their names are numbered by (`icebreak_model::emoji::composer_name`).
    fn sendable_emoji(&self, room: Option<&str>) -> Vec<icebreak_model::chat::CustomEmoji>;
    /// What the emoji `key` puts in the open room's composer: the emoji
    /// itself, or a custom one's `:name:`, which goes out in Discord's form.
    fn composer_text(&self, key: &str) -> String;
    /// Whether a running plugin asked for the emoji this account can't use to
    /// be offered (`ui.picker_options` `locked_emoji`).
    fn unlocks_emoji(&self) -> bool;
    /// Whether a running plugin asked for the stickers this account can't
    /// send to be offered (`ui.picker_options` `locked_stickers`).
    fn unlocks_stickers(&self) -> bool;
    /// Emoji in the timeline and thread rows reported by the UI's viewports.
    /// Those reports already include their short scroll margins. Animation
    /// pins must not cover the entire loaded history: picker downloads could
    /// otherwise make off-screen message animations unevictable.
    fn visible_message_emoji(&self) -> impl Iterator<Item = &icebreak_model::chat::CustomEmoji>;
    /// The custom emoji among `ids`, as [`Application::emoji_sets`] has them,
    /// each saying whether this account may use it in the selected room, made
    /// for those alone: the picker asks for the ones near what it shows each
    /// time a row scrolls in, and making every server's emoji for that cost
    /// more than the scroll did.
    fn emoji_by_id(&self, ids: &HashSet<&str>) -> Vec<icebreak_model::chat::CustomEmoji>;
    /// The custom emoji among `ids`, each saying whether this account may use
    /// it in `room`.
    fn emoji_by_id_in(
        &self,
        room: Option<&str>,
        ids: &HashSet<&str>,
    ) -> Vec<icebreak_model::chat::CustomEmoji>;
    /// The custom emoji this account may use in the selected room, by server, the
    /// room's own server first: with Nitro every server's, and without it only
    /// that server's, none animated.
    fn usable_emoji(&self) -> Vec<icebreak_model::chat::EmojiSet>;
    /// The `count` reactions to offer first, by picker key. In a Discord
    /// room, as Discord's client offers them: the account's reaction
    /// frecency, which all its clients share (Discord seeds an account with
    /// none), then those this device adds most, which Icebreak doesn't tell
    /// Discord of, then Discord's 💯 😆 💖. Elsewhere this device's, then
    /// the defaults. Only emoji that may be used here and that Icebreak draws
    /// are offered, as Discord's client filters its own; a custom emoji
    /// from a server this account left would be an empty square.
    fn frequent_reactions(&self, count: usize) -> Vec<String>;
    /// As [`Self::frequent_reactions`], filtered for what may be used in `room`.
    fn frequent_reactions_in(&self, room: Option<&str>, count: usize) -> Vec<String>;
    /// How often this device added each reaction, for an adapter to keep across runs.
    fn reaction_uses(&self) -> &HashMap<String, u32>;
}

#[doc(hidden)]
pub trait EmojiActions {
    /// Keep Discord's usability flags even when listing unavailable emoji.
    /// Sending needs them to prefer usable emoji with the same name.
    fn emoji_sets_as(
        &self,
        room: Option<&str>,
        unlock: bool,
    ) -> Vec<icebreak_model::chat::EmojiSet>;
    /// An emoji's star: puts it among the Discord account's favourites, last,
    /// or takes it out, as Discord's client does, which keeps at most
    /// [`MOST_FAVORITE_EMOJIS`]; every client of the account shares them.
    fn favorite_emoji(&mut self, name: String) -> Vec<Effect>;
    /// Asks which emoji the open room's Discord server uses most, once a
    /// server while the account's session lasts; the picker shows them first.
    fn ask_top_emojis(&mut self) -> Vec<Effect>;
    /// [`ExpressionCommand::TopEmojis`]'s answer; without one the server
    /// keeps none.
    fn top_emojis_came(&mut self, server: String, result: Result<Vec<String>, String>);
    /// Restore counts kept from [`Self::reaction_uses`], keeping any higher count.
    fn remember_reaction_uses(&mut self, uses: HashMap<String, u32>);
}

trait EmojiHelpers {
    /// `sets` with the emoji that may be used alone, and no set left empty.
    fn only_usable(
        sets: Vec<icebreak_model::chat::EmojiSet>,
    ) -> Vec<icebreak_model::chat::EmojiSet>;
}

impl EmojiQueries for Application {
    fn discord_nitro(&self) -> bool {
        self.state.directory(Network::Discord).nitro()
    }

    fn emoji_server(&self, id: &str) -> Option<String> {
        self.state.directory(Network::Discord).emoji_server(id)
    }

    fn sticker_server(&self, id: &str) -> Option<String> {
        self.state.directory(Network::Discord).sticker_server(id)
    }

    fn emoji_sets(&self) -> Vec<icebreak_model::chat::EmojiSet> {
        self.emoji_sets_for(self.state.selected.as_deref())
    }

    fn emoji_sets_for(&self, room: Option<&str>) -> Vec<icebreak_model::chat::EmojiSet> {
        self.emoji_sets_as(room, false)
    }

    fn chat_emoji_sets_for(&self, room: Option<&str>) -> Vec<icebreak_model::chat::EmojiSet> {
        let unlock = self.unlocks_emoji();
        let mut sets = self.emoji_sets_as(room, unlock);
        if unlock {
            for emoji in sets.iter_mut().flat_map(|set| &mut set.emoji) {
                emoji.usable = true;
            }
        }
        sets
    }

    fn chat_usable_emoji(&self) -> Vec<icebreak_model::chat::EmojiSet> {
        Self::only_usable(self.chat_emoji_sets_for(self.state.selected.as_deref()))
    }

    fn sendable_emoji(&self, room: Option<&str>) -> Vec<icebreak_model::chat::CustomEmoji> {
        let unlock = self.unlocks_emoji();
        let mut sendable: Vec<_> = self
            .emoji_sets_as(room, unlock)
            .into_iter()
            .flat_map(|set| set.emoji)
            .filter(|emoji| unlock || emoji.usable)
            .collect();
        // The first of a name has it plain. Keep the picker's order within
        // each group.
        if unlock {
            sendable.sort_by_key(|emoji| !emoji.usable);
        }
        sendable
    }

    fn composer_text(&self, key: &str) -> String {
        let Some((name, id)) = key.split_once(':') else {
            return key.to_owned();
        };
        let sendable = self.sendable_emoji(self.state.selected.as_deref());
        icebreak_model::emoji::composer_name(id, &sendable).unwrap_or_else(|| format!(":{name}:"))
    }

    fn unlocks_emoji(&self) -> bool {
        #[cfg(feature = "plugins")]
        return self.tap_plugin_picker().locked_emoji == Some(true);
        #[cfg(not(feature = "plugins"))]
        false
    }

    fn unlocks_stickers(&self) -> bool {
        #[cfg(feature = "plugins")]
        return self.tap_plugin_picker().locked_stickers == Some(true);
        #[cfg(not(feature = "plugins"))]
        false
    }

    fn visible_message_emoji(&self) -> impl Iterator<Item = &icebreak_model::chat::CustomEmoji> {
        fn shown<'a>(messages: &'a [Arc<ChatMessage>], ids: &[String]) -> &'a [Arc<ChatMessage>] {
            visible_range(messages, ids).map_or(&[], |range| &messages[range])
        }
        let timeline = shown(&self.state.messages, &self.visible_messages);
        let aside = self
            .state
            .aside
            .as_ref()
            .map_or(&[][..], |aside| shown(&aside.messages, &self.aside_visible));
        timeline
            .iter()
            .chain(aside)
            .flat_map(|message| message.all_emoji())
    }

    fn emoji_by_id(&self, ids: &HashSet<&str>) -> Vec<icebreak_model::chat::CustomEmoji> {
        self.emoji_by_id_in(self.state.selected.as_deref(), ids)
    }

    fn emoji_by_id_in(
        &self,
        room: Option<&str>,
        ids: &HashSet<&str>,
    ) -> Vec<icebreak_model::chat::CustomEmoji> {
        if ids.is_empty() {
            return Vec::new();
        }
        let directory = self.state.directory(Network::Discord);
        let external =
            directory.nitro() && self.may_use_external_in(room, Permission::UseExternalEmojis);
        directory.emoji_by_id(room, external, ids)
    }

    fn usable_emoji(&self) -> Vec<icebreak_model::chat::EmojiSet> {
        Self::only_usable(self.emoji_sets())
    }

    fn frequent_reactions(&self, count: usize) -> Vec<String> {
        self.frequent_reactions_in(self.state.selected.as_deref(), count)
    }

    fn frequent_reactions_in(&self, room: Option<&str>, count: usize) -> Vec<String> {
        let mut used: Vec<_> = self.reaction_uses.iter().collect();
        used.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let local = used.into_iter().map(|(key, _)| key.clone());
        let on_discord = room.and_then(ids::split_room).is_some();
        let (synced, fallback): (Vec<String>, &[&str]) = if on_discord {
            let names = &self.state.discord().emojis.reactions;
            let names: Vec<String> = if names.is_empty() {
                DISCORD_SEEDED_REACTIONS.map(str::to_owned).to_vec()
            } else {
                names.clone()
            };
            (names, &DISCORD_FALLBACK_REACTIONS)
        } else {
            (Vec::new(), &DEFAULT_REACTIONS)
        };
        // Custom emoji by id, as they may be used in `room`.
        let custom_ids: HashSet<&str> = synced
            .iter()
            .filter(|name| name.bytes().all(|byte| byte.is_ascii_digit()))
            .map(String::as_str)
            .chain(
                self.reaction_uses
                    .keys()
                    .filter_map(|key| key.rsplit_once(':').map(|(_, id)| id)),
            )
            .collect();
        let custom = self.emoji_by_id_in(room, &custom_ids);
        let by_id: HashMap<&str, &icebreak_model::chat::CustomEmoji> = custom
            .iter()
            .map(|emoji| (emoji.id.as_str(), emoji))
            .collect();
        let drawn = |key: &String| self.emoji_drawn.is_none_or(|drawn| drawn(key));
        let synced = synced.iter().filter_map(|name| {
            icebreak_model::emoji::discord_key(name, &by_id)
                .filter(|(key, usable)| *usable && drawn(key))
                .map(|(key, _)| key)
        });
        let usable = |key: &String| match key.rsplit_once(':') {
            Some((_, id)) => by_id.get(id).is_some_and(|emoji| emoji.usable),
            None => icebreak_model::emoji::unicode_glyph(key).is_some() && drawn(key),
        };
        let mut frequent: Vec<String> = Vec::with_capacity(count);
        for key in synced
            .chain(local.filter(usable))
            .chain(fallback.iter().map(|key| (*key).to_owned()))
        {
            if frequent.len() == count {
                break;
            }
            if !frequent.contains(&key) {
                frequent.push(key);
            }
        }
        frequent
    }

    fn reaction_uses(&self) -> &HashMap<String, u32> {
        &self.reaction_uses
    }
}

impl EmojiActions for Application {
    fn emoji_sets_as(
        &self,
        room: Option<&str>,
        unlock: bool,
    ) -> Vec<icebreak_model::chat::EmojiSet> {
        let directory = self.state.directory(Network::Discord);
        let external =
            directory.nitro() && self.may_use_external_in(room, Permission::UseExternalEmojis);
        directory.emoji_sets(room, external, unlock)
    }

    fn favorite_emoji(&mut self, name: String) -> Vec<Effect> {
        if name.is_empty() || self.state.preview {
            return vec![];
        }
        let favorites = &mut self.state.discord_mut().emojis.favorites;
        match favorites.iter().position(|known| *known == name) {
            Some(index) => {
                favorites.remove(index);
            }
            None if favorites.len() >= MOST_FAVORITE_EMOJIS => {
                self.state.notice = Some(format!(
                    "You can have up to {MOST_FAVORITE_EMOJIS} favourite emoji."
                ));
                return vec![];
            }
            None => favorites.push(name),
        }
        vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::SetFavoriteEmojis(favorites.clone()),
        ))]
    }

    fn ask_top_emojis(&mut self) -> Vec<Effect> {
        let Some(server) = self.state.selected.as_deref().and_then(ids::server_of) else {
            return vec![];
        };
        if self.state.preview
            || Network::of(server) != Network::Discord
            || !self.state.discord().online
        {
            return vec![];
        }
        let server = server.to_owned();
        let asked = &mut self.state.discord_mut().top_emojis;
        if asked.contains_key(&server) {
            return vec![];
        }
        asked.insert(server.clone(), Vec::new());
        vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::TopEmojis { server },
        ))]
    }

    fn top_emojis_came(&mut self, server: String, result: Result<Vec<String>, String>) {
        // One not asked about is from a session since forgotten.
        if let Some(kept) = self.state.discord_mut().top_emojis.get_mut(&server)
            && let Ok(emojis) = result
        {
            *kept = emojis;
        }
    }

    fn remember_reaction_uses(&mut self, uses: HashMap<String, u32>) {
        for (key, count) in uses {
            let known = self.reaction_uses.entry(key).or_default();
            *known = (*known).max(count);
        }
    }
}

impl EmojiHelpers for Application {
    fn only_usable(
        sets: Vec<icebreak_model::chat::EmojiSet>,
    ) -> Vec<icebreak_model::chat::EmojiSet> {
        sets.into_iter()
            .map(|set| icebreak_model::chat::EmojiSet {
                emoji: set.emoji.into_iter().filter(|emoji| emoji.usable).collect(),
                ..set
            })
            .filter(|set| !set.emoji.is_empty())
            .collect()
    }
}
