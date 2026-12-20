//! The emoji and stickers this account may use, where, and the ones it uses most.

use super::pictures::visible_range;
#[cfg(feature = "discord")]
use crate::prelude::*;
use icebreak_app_state::state::prelude::*;
#[cfg(feature = "discord")]
use icebreak_model::chat::{EMOJI_PICTURE_SIZE, Permission};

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
    /// Whether this account may use a server's custom emoji in `room`, as
    /// Discord's client has it: one its server's boosts no longer cover
    /// never; the room's own server's without Nitro if it is still; another
    /// server's with Nitro, and in a server's channel Use External Emojis
    /// too.
    #[cfg(feature = "discord")]
    fn emoji_rule(
        &self,
        room: Option<&str>,
    ) -> impl Fn(&str, &icebreak_discord_proto::ready::Emoji) -> bool;
    /// An emoji's star: puts it among the Discord account's favourites, last,
    /// or takes it out, as Discord's client does, which keeps at most
    /// [`icebreak_discord_proto::frecency::MOST_FAVORITE_EMOJIS`]; every client of the
    /// account shares them.
    #[cfg(feature = "discord")]
    fn favorite_emoji(&mut self, name: String) -> Vec<Effect>;
    #[cfg(not(feature = "discord"))]
    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    fn favorite_emoji(&mut self, _name: String) -> Vec<Effect>;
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
        #[cfg(feature = "discord")]
        if let Some(snapshot) = self.discord_snapshot() {
            return snapshot
                .account
                .as_ref()
                .is_some_and(|account| account.premium_type > 0);
        }
        false
    }

    fn emoji_server(&self, id: &str) -> Option<String> {
        #[cfg(feature = "discord")]
        if let Some(snapshot) = self.discord_snapshot() {
            return snapshot
                .servers
                .iter()
                .find(|server| server.emojis.iter().any(|emoji| emoji.id == id))
                .map(|server| discord::server_id(&server.id));
        }
        #[cfg(not(feature = "discord"))]
        let _ = id;
        None
    }

    fn sticker_server(&self, id: &str) -> Option<String> {
        #[cfg(feature = "discord")]
        if let Some(snapshot) = self.discord_snapshot() {
            return snapshot
                .servers
                .iter()
                .find(|server| server.stickers.iter().any(|sticker| sticker.id == id))
                .map(|server| discord::server_id(&server.id));
        }
        #[cfg(not(feature = "discord"))]
        let _ = id;
        None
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
        #[cfg(feature = "discord")]
        if let Some(snapshot) = self.discord_snapshot() {
            if ids.is_empty() {
                return Vec::new();
            }
            let here = room.and_then(ids::split_room).map(|(guild, _)| guild);
            let nitro = snapshot
                .account
                .as_ref()
                .is_some_and(|account| account.premium_type > 0);
            let external = nitro && self.may_use_external_in(room, Permission::UseExternalEmojis);
            return snapshot
                .servers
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
                            (emoji, usable)
                        })
                })
                .map(|(emoji, usable)| icebreak_model::chat::CustomEmoji {
                    text: format!(":{}:", emoji.name),
                    id: emoji.id.clone(),
                    animated: emoji.animated,
                    usable,
                    picture: icebreak_discord_proto::ready::custom_emoji(
                        &emoji.id,
                        emoji.animated,
                        EMOJI_PICTURE_SIZE,
                    ),
                })
                .collect();
        }
        #[cfg(not(feature = "discord"))]
        let _ = (room, ids);
        Vec::new()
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
        let synced = synced.iter().filter_map(|name| {
            icebreak_model::emoji::discord_key(name, &by_id)
                .filter(|(_, usable)| *usable)
                .map(|(key, _)| key)
        });
        let usable = |key: &String| match key.rsplit_once(':') {
            Some((_, id)) => by_id.get(id).is_some_and(|emoji| emoji.usable),
            None => {
                icebreak_model::emoji::regional_indicator(key).is_some()
                    || emojis::get(key)
                        .is_some_and(|emoji| icebreak_model::emoji::offered(emoji, |_| true))
            }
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
        #[cfg(feature = "discord")]
        if let Some(snapshot) = self.discord_snapshot() {
            let usable = self.emoji_rule(room);
            let here = room.and_then(ids::split_room).map(|(guild, _)| guild);
            let mut servers: Vec<_> = snapshot.servers.iter().collect();
            servers.sort_by_key(|server| Some(server.id.as_str()) != here);
            return servers
                .into_iter()
                .map(|server| icebreak_model::chat::EmojiSet {
                    id: server.id.clone(),
                    server: server.name.clone(),
                    icon: server.icon.clone(),
                    emoji: server
                        .emojis
                        .iter()
                        .filter(|emoji| emoji.available || unlock)
                        .map(|emoji| icebreak_model::chat::CustomEmoji {
                            text: format!(":{}:", emoji.name),
                            id: emoji.id.clone(),
                            animated: emoji.animated,
                            usable: usable(&server.id, emoji),
                            picture: icebreak_discord_proto::ready::custom_emoji(
                                &emoji.id,
                                emoji.animated,
                                EMOJI_PICTURE_SIZE,
                            ),
                        })
                        .collect(),
                })
                .filter(|set| !set.emoji.is_empty())
                .collect();
        }
        #[cfg(not(feature = "discord"))]
        let _ = (room, unlock);
        vec![]
    }

    #[cfg(feature = "discord")]
    fn emoji_rule(
        &self,
        room: Option<&str>,
    ) -> impl Fn(&str, &icebreak_discord_proto::ready::Emoji) -> bool {
        let here = room
            .and_then(ids::split_room)
            .map(|(guild, _)| guild.to_owned());
        let nitro = self.discord_nitro();
        let external = nitro && self.may_use_external_in(room, Permission::UseExternalEmojis);
        move |server: &str, emoji: &icebreak_discord_proto::ready::Emoji| {
            emoji.available
                && if here.as_deref() == Some(server) {
                    nitro || !emoji.animated
                } else {
                    external
                }
        }
    }

    #[cfg(feature = "discord")]
    fn favorite_emoji(&mut self, name: String) -> Vec<Effect> {
        if name.is_empty() || self.state.preview {
            return vec![];
        }
        let favorites = &mut self.state.discord_mut().emojis.favorites;
        match favorites.iter().position(|known| *known == name) {
            Some(index) => {
                favorites.remove(index);
            }
            None if favorites.len() >= icebreak_discord_proto::frecency::MOST_FAVORITE_EMOJIS => {
                self.state.notice = Some(format!(
                    "You can have up to {} favourite emoji.",
                    icebreak_discord_proto::frecency::MOST_FAVORITE_EMOJIS
                ));
                return vec![];
            }
            None => favorites.push(name),
        }
        vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::SetFavoriteEmojis(favorites.clone()),
        ))]
    }

    #[cfg(not(feature = "discord"))]
    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    fn favorite_emoji(&mut self, _name: String) -> Vec<Effect> {
        vec![]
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
