//! The sticker picker, as Discord's client has it beside the GIFs and the
//! emoji: every server's stickers, Discord's default packs, and the account's
//! favorites and most sent. A click sends the sticker as a message of its own.
//!
//! Every server's stickers show, as the emoji picker shows every server's
//! emoji: the open server's list first, since they're usable there without
//! Nitro, and the rest greyed with a lock until Nitro. Discord's default packs
//! are anyone's to send, as its client has them. A server's stickers come with
//! the snapshot, as READY and GUILD_STICKERS_UPDATE give them, and one its
//! boosts no longer cover isn't listed. The default packs are kept on disk for
//! a day and the pictures are fetched ahead into the disk cache; the pictures
//! decoded for the tiles, and the lists, are held only while the picker is
//! open.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::stickers::*;
use icebreak_model::chat::{Permission, PlaceUses, Sticker, StickerCollection};

/// What the window asks of this area.
pub trait StickersQueries {
    /// The stickers this device sent, the most used first, for an adapter to
    /// keep across runs.
    fn sticker_uses(&self) -> &[StickerUse];
    /// The stickers this device keeps, for an adapter to keep across runs.
    fn sticker_favorites(&self) -> &[Sticker];
}

#[doc(hidden)]
pub trait StickersActions {
    fn open_stickers(&mut self) -> Vec<Effect>;
    /// Closes the picker, letting go of the pictures it decoded and the
    /// lists it made of the snapshot's, which its next opening makes again.
    fn close_stickers(&mut self) -> Vec<Effect>;
    /// Takes the open room's server, and the stickers the snapshot carries of
    /// every server, while the picker is open.
    fn follow_sticker_server(&mut self);
    /// Asks Discord for its default sticker packs, unless Icebreak has them
    /// for this session or is asking already.
    fn load_sticker_packs(&mut self) -> Vec<Effect>;
    /// The default packs as Discord answered them.
    fn sticker_packs_came(&mut self, result: Result<Vec<StickerCollection>, String>)
    -> Vec<Effect>;
    /// The default packs as Icebreak kept them, shown until Discord's come.
    fn kept_sticker_packs_came(&mut self, packs: Vec<StickerCollection>) -> Vec<Effect>;
    /// Takes the server's stickers as a change gave them, when the picker
    /// lists that server.
    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    /// Fetches the pictures of every sticker the picker offers into the disk
    /// cache, ahead of it showing them, once a collection: nothing is decoded
    /// or held, and a tile then reads its picture from the disk.
    fn prefetch_stickers(&mut self) -> Vec<Effect>;
    /// The pictures of the picker's tiles in sight: those are asked for and
    /// the rest let go, so a tile scrolled away or a closed picker costs no
    /// memory.
    fn stickers_shown(&mut self, shown: Vec<String>) -> Vec<Effect>;
    /// A sticker's picture came, or failed to.
    fn sticker_picture_came(&mut self, url: String, picture: Option<Arc<Picture>>);
    /// A sticker clicked: sends it as a message of its own in the open room,
    /// and the picker closes. One this account may not use goes nothing, as
    /// the picker shows it locked.
    fn pick_sticker(&mut self, id: String) -> Vec<Effect>;
    /// The search field changed.
    fn search_stickers(&mut self, query: String) -> Vec<Effect>;
    /// A sticker's star: keeps it among the favorites, or lets it go. With a
    /// Discord account the star is the account's, shared with its other
    /// clients as an emoji's is, and refused past
    /// [`icebreak_discord_proto::frecency::MOST_FAVORITE_STICKERS`] as Discord's
    /// client refuses it; without one it is this device's.
    fn favorite_sticker(&mut self, id: String) -> Vec<Effect>;
    /// A sticker was sent, or why it couldn't be.
    fn sticker_sent(&mut self, room: String, result: Result<(), String>);
    /// Restores what [`Self::sticker_uses`] kept, keeping any higher count.
    fn remember_sticker_uses(&mut self, uses: Vec<StickerUse>);
    /// Restores what [`Self::sticker_favorites`] kept.
    fn remember_sticker_favorites(&mut self, favorites: Vec<Sticker>);
}

trait StickersHelpers {
    /// Every server this account is in, its name and the stickers the
    /// snapshot gave it that its boosts cover, by id.
    #[cfg(feature = "discord")]
    fn snapshot_stickers(&self) -> Vec<(String, String, Vec<Sticker>)>;
    #[cfg(not(feature = "discord"))]
    fn snapshot_stickers(&self) -> Vec<(String, String, Vec<Sticker>)>;
    /// The servers' stickers their boosts no longer cover, by id, while a
    /// plugin has them offered; none otherwise, as none are listed.
    #[cfg(feature = "discord")]
    fn snapshot_unavailable_stickers(&self) -> HashSet<String>;
    #[cfg(not(feature = "discord"))]
    fn snapshot_unavailable_stickers(&self) -> HashSet<String>;
}

impl StickersQueries for Application {
    fn sticker_uses(&self) -> &[StickerUse] {
        &self.state.stickers.uses
    }

    fn sticker_favorites(&self) -> &[Sticker] {
        &self.state.stickers.favorites
    }
}

impl StickersActions for Application {
    fn open_stickers(&mut self) -> Vec<Effect> {
        // The stickers load even before the room says this account may write
        // in it: a channel's permissions come with its snapshot, and the
        // picker can open before it. The button that opens it is offered only
        // where it may.
        self.state.stickers.open = true;
        self.follow_sticker_server();
        self.state.stickers.asked = false;
        let mut effects = self.load_sticker_packs();
        // The account's favourite and most used stickers come with the
        // settings that hold its favourite GIFs and emoji.
        effects.extend(self.load_favorite_gifs());
        effects.extend(self.prefetch_stickers());
        effects
    }

    fn close_stickers(&mut self) -> Vec<Effect> {
        let picker = &mut self.state.stickers;
        picker.open = false;
        picker.pictures = HashMap::new();
        picker.servers = Vec::new();
        picker.unavailable = HashSet::new();
        picker.unlocked = false;
        vec![]
    }

    fn follow_sticker_server(&mut self) {
        self.state.stickers.server_for = self.state.selected.as_deref().and_then(room_server);
        self.state.stickers.external = self.may_use_external(Permission::UseExternalStickers);
        if !self.state.stickers.open {
            return;
        }
        self.state.stickers.unlocked = self.unlocks_stickers();
        self.state.stickers.unavailable = self.snapshot_unavailable_stickers();
        self.state.stickers.servers = self
            .snapshot_stickers()
            .into_iter()
            .map(|(id, name, stickers)| ServerStickers { id, name, stickers })
            .collect();
    }

    fn load_sticker_packs(&mut self) -> Vec<Effect> {
        let picker = &mut self.state.stickers;
        if picker.loading || picker.asked || !picker.packs.is_empty() {
            return vec![];
        }
        picker.asked = true;
        picker.loading = true;
        picker.error = None;
        vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::StickerPacks,
        ))]
    }

    fn sticker_packs_came(
        &mut self,
        result: Result<Vec<StickerCollection>, String>,
    ) -> Vec<Effect> {
        let picker = &mut self.state.stickers;
        picker.loading = false;
        match result {
            Ok(packs) => {
                picker.packs = packs;
                picker.error = None;
            }
            // What Icebreak kept stays, if anything did.
            Err(error) => picker.error = Some(error),
        }
        self.prefetch_stickers()
    }

    fn kept_sticker_packs_came(&mut self, packs: Vec<StickerCollection>) -> Vec<Effect> {
        let picker = &mut self.state.stickers;
        picker.loading = false;
        if !picker.packs.is_empty() {
            return vec![];
        }
        picker.packs = packs;
        // A start shows these without Discord's answer, so their pictures are
        // fetched ahead here too.
        self.prefetch_stickers()
    }

    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    fn prefetch_stickers(&mut self) -> Vec<Effect> {
        #[cfg(feature = "discord")]
        let view = self.state.view(Network::Discord).cloned();
        let picker = &mut self.state.stickers;
        let mut wanted = vec![];
        for pack in &picker.packs {
            if picker.prefetched.insert(pack.id.clone()) {
                wanted.extend(pictures(pack));
            }
        }
        // Each server's list once, and again once it changed.
        #[cfg(feature = "discord")]
        for server in (view.as_deref())
            .and_then(icebreak_app_state::discord_snapshot)
            .into_iter()
            .flat_map(|snapshot| &snapshot.servers)
        {
            let fetched = picker.prefetched_servers.get(&server.id);
            if fetched.is_some_and(|fetched| Arc::ptr_eq(fetched, &server.stickers)) {
                continue;
            }
            picker
                .prefetched_servers
                .insert(server.id.clone(), server.stickers.clone());
            wanted.extend(
                server
                    .stickers
                    .iter()
                    .filter(|sticker| !sticker.unavailable)
                    .map(|sticker| {
                        icebreak_discord_proto::ready::sticker_at(
                            &sticker.id,
                            sticker.format,
                            icebreak_discord_proto::stickers::TILE_SIZE,
                        )
                    }),
            );
        }
        for sticker in &picker.favorites {
            if picker.prefetched.insert(format!("favorite:{}", sticker.id)) {
                wanted.push(sticker.picture.clone());
            }
        }
        // What the disk already holds needs no download: the check is a stat,
        // and keeps a cache that lost a picture from staying short one.
        #[cfg(feature = "discord")]
        wanted.retain(|url| !icebreak_discord_api::cache::picture_is_kept(url));
        (!wanted.is_empty())
            .then_some(Effect::Backend(Command::Media(
                MediaCommand::PrefetchPictures(wanted),
            )))
            .into_iter()
            .collect()
    }

    fn stickers_shown(&mut self, shown: Vec<String>) -> Vec<Effect> {
        let picker = &mut self.state.stickers;
        if !picker.open {
            return vec![];
        }
        let kept: HashSet<&str> = shown.iter().map(String::as_str).collect();
        picker.pictures.retain(|url, _| kept.contains(url.as_str()));
        let mut effects = vec![];
        for url in shown {
            if url.is_empty() || picker.pictures.contains_key(&url) {
                continue;
            }
            picker.pictures.insert(url.clone(), StickerPicture::Loading);
            effects.push(Effect::Backend(Command::Expressions(
                ExpressionCommand::StickerPicture { url },
            )));
        }
        effects
    }

    fn sticker_picture_came(&mut self, url: String, picture: Option<Arc<Picture>>) {
        let picker = &mut self.state.stickers;
        let Some(shown) = picker.pictures.get_mut(&url) else {
            return;
        };
        *shown = match picture {
            Some(picture) => StickerPicture::Shown(picture),
            None => StickerPicture::Failed,
        };
    }

    fn pick_sticker(&mut self, id: String) -> Vec<Effect> {
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        if !self.state.can_pick_stickers() || self.slowmode_holds(&room) {
            return vec![];
        }
        // Frequently Used counts it, by id; the server's list or a pack names
        // the one picked.
        let picked = self
            .state
            .stickers
            .listed(self.discord_nitro())
            .into_iter()
            .flat_map(|collection| collection.stickers)
            .find(|(sticker, _)| sticker.id == id)
            .filter(|(_, usable)| *usable)
            .map(|(sticker, _)| sticker.clone());
        let Some(sticker) = picked else {
            return vec![];
        };
        // One this account can't send here, offered for a plugin (FakeNitro),
        // which its send hook sends in its own way.
        let locked = self
            .state
            .stickers
            .unlocked
            .then(|| self.state.stickers.locked_server(self.discord_nitro(), &id))
            .flatten()
            .map(str::to_owned);
        #[cfg(feature = "plugins")]
        let insert = self.tap_plugin_picker().sticker_insert == Some(true);
        // A locked sticker uses the same pending send as a message or edit.
        // Leave the picker open for a retry before counting or announcing it.
        #[cfg(feature = "plugins")]
        if locked.is_some() && !insert && self.state.sending.is_some() {
            return vec![];
        }
        // The account's own count too, as Discord's client counts a send, so
        // Frequently Used lists it at once; the account's settings aren't
        // written, as an emoji's aren't.
        let now = icebreak_text::clock::now_ms();
        let used = &mut self.state.stickers.discord_used;
        let entry = match used.iter().position(|(known, _)| *known == sticker.id) {
            Some(index) => &mut used[index].1,
            None => {
                used.push((sticker.id.clone(), PlaceUses::default()));
                &mut used.last_mut().expect("just pushed").1
            }
        };
        entry.total = entry.total.saturating_add(1);
        entry.recent.push(now);
        let over = entry.recent.len().saturating_sub(10);
        entry.recent.drain(..over);
        let uses = &mut self.state.stickers.uses;
        match uses.iter_mut().find(|used| used.sticker.id == sticker.id) {
            Some(used) => used.uses = used.uses.saturating_add(1),
            None => uses.push(StickerUse {
                sticker: sticker.clone(),
                uses: 1,
            }),
        }
        // As a reply when the composer replies, as Discord's client sends
        // it; the reply bar goes once Discord took it (`sticker_sent`).
        let (reply, quiet_reply) = match self.state.compose.get(&room) {
            Some(Compose::Reply { item, ping, .. }) => (Some(item.clone()), !ping),
            _ => (None, false),
        };
        let mut effects = self.close_stickers();
        // A plugin may have a pick go into the composer as its link.
        #[cfg(feature = "plugins")]
        {
            let url = format!(
                "https://media.discordapp.net/stickers/{}.webp?size=160",
                sticker.id
            );
            self.tap_plugins_picked("sticker", &sticker.id, &sticker.name, Some(&url), insert);
            if insert {
                let draft = self.state.draft();
                let space = if draft.is_empty() || draft.ends_with(' ') {
                    ""
                } else {
                    " "
                };
                effects.extend(self.set_draft(format!("{draft}{space}{url} ")));
                return effects;
            }
            if let Some(server) = locked {
                let sticker = icebreak_plugin_api::hook::LockedSticker {
                    id: sticker.id.clone(),
                    name: sticker.name.clone(),
                    format: sticker.format,
                    server,
                };
                effects.extend(self.tap_plugins_send_sticker(room, sticker));
                return effects;
            }
        }
        #[cfg(not(feature = "plugins"))]
        let _ = locked;
        effects.push(Effect::Backend(Command::Expressions(
            ExpressionCommand::SendSticker {
                room,
                id,
                reply,
                quiet_reply,
            },
        )));
        effects
    }

    fn search_stickers(&mut self, query: String) -> Vec<Effect> {
        self.state.stickers.query = query;
        vec![]
    }

    fn favorite_sticker(&mut self, id: String) -> Vec<Effect> {
        #[cfg(feature = "discord")]
        let account = !self.state.preview && self.discord_snapshot().is_some();
        #[cfg(not(feature = "discord"))]
        let account = false;
        let picker = &mut self.state.stickers;
        if picker.is_favorite_sticker(&id) {
            picker.favorites.retain(|sticker| sticker.id != id);
            picker.discord_favorites.retain(|known| *known != id);
        } else {
            let nitro = self.discord_nitro();
            let Some(sticker) = self
                .state
                .stickers
                .listed(nitro)
                .into_iter()
                .flat_map(|collection| collection.stickers)
                .find(|(sticker, _)| sticker.id == id)
                .map(|(sticker, _)| sticker.clone())
            else {
                return vec![];
            };
            if !account {
                self.state.stickers.favorites.push(sticker);
                return vec![];
            }
            #[cfg(feature = "discord")]
            {
                let most = icebreak_discord_proto::frecency::MOST_FAVORITE_STICKERS;
                if self.state.stickers.discord_favorites.len() >= most {
                    self.state.notice =
                        Some(format!("You can have up to {most} favourite stickers."));
                    return vec![];
                }
                self.state.stickers.discord_favorites.push(id);
            }
        }
        #[cfg(feature = "discord")]
        if account {
            return vec![Effect::Backend(Command::Expressions(
                ExpressionCommand::SetFavoriteStickers(
                    self.state.stickers.discord_favorites.clone(),
                ),
            ))];
        }
        vec![]
    }

    fn sticker_sent(&mut self, room: String, result: Result<(), String>) {
        if result.is_ok() {
            self.slowmode_starts(&room);
            // Sent as the reply, as a message from the composer is.
            if matches!(self.state.compose.get(&room), Some(Compose::Reply { .. })) {
                self.state.compose.remove(&room);
            }
        }
        if self.state.selected.as_ref() != Some(&room) {
            return;
        }
        if let Err(error) = result {
            self.state.notice = Some(error);
        }
    }

    fn remember_sticker_uses(&mut self, uses: Vec<StickerUse>) {
        for used in uses {
            match self
                .state
                .stickers
                .uses
                .iter_mut()
                .find(|known| known.sticker.id == used.sticker.id)
            {
                Some(known) => known.uses = known.uses.max(used.uses),
                None => self.state.stickers.uses.push(used),
            }
        }
    }

    fn remember_sticker_favorites(&mut self, favorites: Vec<Sticker>) {
        let kept = &mut self.state.stickers.favorites;
        for sticker in favorites {
            if !kept.iter().any(|known| known.id == sticker.id) {
                kept.push(sticker);
            }
        }
    }
}

impl StickersHelpers for Application {
    #[cfg(feature = "discord")]
    fn snapshot_stickers(&self) -> Vec<(String, String, Vec<Sticker>)> {
        let Some(snapshot) = self.discord_snapshot() else {
            return vec![];
        };
        snapshot
            .servers
            .iter()
            .map(|server| {
                let stickers = server
                    .stickers
                    .iter()
                    .filter(|sticker| !sticker.unavailable || self.state.stickers.unlocked)
                    .map(|sticker| Sticker {
                        picture: icebreak_discord_proto::ready::sticker_at(
                            &sticker.id,
                            sticker.format,
                            icebreak_discord_proto::stickers::TILE_SIZE,
                        ),
                        id: sticker.id.clone(),
                        name: sticker.name.clone(),
                        format: sticker.format,
                        usable: true,
                        tags: sticker.tags.clone(),
                    })
                    .collect();
                (server.id.clone(), server.name.clone(), stickers)
            })
            .collect()
    }

    #[cfg(not(feature = "discord"))]
    fn snapshot_stickers(&self) -> Vec<(String, String, Vec<Sticker>)> {
        vec![]
    }

    #[cfg(feature = "discord")]
    fn snapshot_unavailable_stickers(&self) -> HashSet<String> {
        match self.discord_snapshot() {
            Some(snapshot) if self.state.stickers.unlocked => snapshot
                .servers
                .iter()
                .flat_map(|server| server.stickers.iter())
                .filter(|sticker| sticker.unavailable)
                .map(|sticker| sticker.id.clone())
                .collect(),
            _ => HashSet::new(),
        }
    }

    #[cfg(not(feature = "discord"))]
    fn snapshot_unavailable_stickers(&self) -> HashSet<String> {
        HashSet::new()
    }
}

/// The server the room `id` names, if it is in one: a DM's room names `@me`
/// where a server's names its id, and a DM has no server stickers.
pub(crate) fn room_server(id: &str) -> Option<String> {
    let (guild, _) = ids::split_room(id)?;
    guild
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| guild.to_owned())
}

#[cfg(test)]
mod tests;
