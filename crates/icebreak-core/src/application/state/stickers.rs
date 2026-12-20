//! The sticker picker, as Discord's client has it beside the GIFs and the
//! (the behaviour is in the expressions area; this file holds the types)

use super::place_search;
use super::*;
use crate::chat::{Permission, PlaceUses, Sticker, StickerCollection};

/// A picture the picker shows, by its address.
#[derive(Clone, Debug)]
pub enum StickerPicture {
    Loading,
    Shown(Arc<Picture>),
    Failed,
}

/// A sticker this device sent, and how often, which Frequently Used lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickerUse {
    pub sticker: Sticker,
    pub uses: u32,
}

/// How many stickers Frequently Used offers: Discord's client keeps twenty.
pub const FREQUENT_STICKERS: usize = 20;

/// The id of the one collection a search lists, the stickers matching ranked
/// as Discord's client ranks them, under no heading.
pub const SEARCH_RESULTS: &str = "results";

/// A server's own stickers, by its id.
#[derive(Clone, Debug, Default)]
pub struct ServerStickers {
    pub id: String,
    pub name: String,
    pub stickers: Vec<Sticker>,
}

#[derive(Clone, Debug, Default)]
pub struct StickerPicker {
    pub open: bool,
    /// The open room's server: its stickers are usable without Nitro and list
    /// first. A DM has none.
    pub server_for: Option<String>,
    /// The open room lets this account send another server's stickers, with
    /// Nitro: a DM does, and a server's channel with Use External Stickers.
    pub external: bool,
    /// Every server's own stickers that came, as the snapshot or Discord gave
    /// them.
    pub servers: Vec<ServerStickers>,
    /// What the search field says: the stickers whose names hold it list.
    pub query: String,
    /// The stickers this device sent, the most used first: Frequently Used.
    pub uses: Vec<StickerUse>,
    /// The stickers this device keeps, which Favorites lists after the
    /// account's.
    pub favorites: Vec<Sticker>,
    /// The Discord account's favourite stickers, by id, in the order it
    /// favourited them: every client of the account shares them.
    pub discord_favorites: Vec<String>,
    /// The stickers the Discord account uses, by id, which Frequently Used
    /// ranks as its clients do.
    pub discord_used: Vec<(String, PlaceUses)>,
    /// Discord's default packs: those kept on disk until its answer comes.
    pub packs: Vec<StickerCollection>,
    /// Discord is being asked for the packs.
    pub loading: bool,
    /// Why the packs couldn't be fetched.
    pub error: Option<String>,
    /// The pictures of the tiles shown, and how to show them.
    pub pictures: HashMap<String, StickerPicture>,
    /// The packs and favourites whose pictures were fetched ahead, by id.
    pub prefetched: HashSet<String>,
    /// Each server's list of stickers whose pictures were fetched ahead, by
    /// its id: the snapshot shares a list until it changes.
    #[cfg(feature = "discord")]
    pub prefetched_servers: HashMap<String, Arc<Vec<icebreak_discord::stickers::Sticker>>>,
    /// Discord was asked for the packs, so a snapshot doesn't ask again;
    /// opening the picker does, which retries what failed.
    pub asked: bool,
    /// A plugin asked for the stickers this account can't send here to be
    /// offered (`ui.picker_options` `locked_stickers`, FakeNitro's): every
    /// sticker lists as usable, those a server's boosts no longer cover too,
    /// and one picked goes through the plugin's send hook.
    pub unlocked: bool,
    /// The servers' stickers their boosts no longer cover, by id, listed
    /// only while `unlocked`.
    pub unavailable: HashSet<String>,
}

/// A collection the picker lists, its stickers borrowed: what the grid lays
/// out from, so a refresh with nothing new copies no sticker.
pub struct ListedCollection<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// A pack's cover sticker's id; empty for any other collection.
    pub cover: &'a str,
    /// Each sticker it lists, and whether this account may use it where the
    /// picker is looking.
    pub stickers: Vec<(&'a Sticker, bool)>,
}

impl<'a> ListedCollection<'a> {
    /// The collection, or none when it has no sticker.
    pub fn of(
        id: &'a str,
        name: &'a str,
        cover: &'a str,
        stickers: impl Iterator<Item = &'a Sticker>,
        usable: impl Fn(&Sticker) -> bool,
    ) -> Option<Self> {
        let stickers: Vec<(&'a Sticker, bool)> =
            stickers.map(|sticker| (sticker, usable(sticker))).collect();
        (!stickers.is_empty()).then_some(Self {
            id,
            name,
            cover,
            stickers,
        })
    }
}

/// How well a sticker matches `query`, as Discord's client scores one: its
/// name, its collection's name and a server sticker's tags (its related
/// emoji, `tags` set for a server's only), each the whole of it, its start,
/// or (names only) within it, weighted by which it is. Zero is no match.
/// Discord's client matches a pack's stickers by their names and the pack's
/// alone.
pub fn search_score(sticker: &Sticker, collection: &str, tags: bool, query: &str) -> u32 {
    fn field(value: &str, query: &str, weight: u32, within: bool) -> u32 {
        let value = value.trim().to_lowercase();
        if value == query {
            10 * weight
        } else if value.starts_with(query) {
            7 * weight
        } else if within && value.contains(query) {
            5 * weight
        } else {
            0
        }
    }
    let tags = if tags && !sticker.tags.is_empty() {
        field(&sticker.tags, query, 1, false)
    } else {
        0
    };
    field(&sticker.name, query, 11, true)
        .max(field(collection, query, 8, true))
        .max(tags)
}

impl StickerPicker {
    /// The collections the picker lists: Favorites, Frequently Used, then
    /// every server's own stickers — the open server's first — and Discord's
    /// default packs. A search lists the stickers matching it alone, ranked
    /// as Discord's client ranks them. A sticker this account may not use
    /// where it is looking is `usable` false, which the picker shows greyed
    /// with a lock.
    pub fn collections(&self, nitro: bool) -> Vec<StickerCollection> {
        self.listed(nitro)
            .into_iter()
            .map(|listed| StickerCollection {
                id: listed.id.to_owned(),
                name: listed.name.to_owned(),
                cover: listed.cover.to_owned(),
                stickers: listed
                    .stickers
                    .into_iter()
                    .map(|(sticker, usable)| Sticker {
                        usable,
                        ..sticker.clone()
                    })
                    .collect(),
            })
            .collect()
    }

    /// The same collections, their stickers borrowed: what the picker's grid
    /// lays out from, so a scroll or a refresh that brings nothing new copies
    /// no sticker.
    pub fn listed(&self, nitro: bool) -> Vec<ListedCollection<'_>> {
        let search = self.query.trim().to_lowercase();
        let here = self.server_for.as_deref();
        // Where each sticker is from, by id: Discord's packs are anyone's, the
        // open server's are usable here without Nitro, and another server's
        // with it, as Discord's client has them. One from nowhere this account
        // is, as a favourite of a server it left, is no one's.
        let mut from: HashMap<&str, Option<&str>> = HashMap::new();
        let mut known: HashMap<&str, &Sticker> = HashMap::new();
        for server in &self.servers {
            for sticker in &server.stickers {
                from.insert(sticker.id.as_str(), Some(server.id.as_str()));
                known.insert(sticker.id.as_str(), sticker);
            }
        }
        for pack in &self.packs {
            for sticker in &pack.stickers {
                from.insert(sticker.id.as_str(), None);
                known.insert(sticker.id.as_str(), sticker);
            }
        }
        let unlocked = self.unlocked;
        let usable = |sticker: &Sticker| match from.get(sticker.id.as_str()) {
            Some(None) => true,
            Some(Some(server)) => unlocked || here == Some(*server) || (nitro && self.external),
            None => false,
        };
        // The open server's first, then the rest in the order of the server
        // list, as Discord's client and the emoji picker have them.
        let mut servers: Vec<&ServerStickers> = self
            .servers
            .iter()
            .filter(|server| !server.stickers.is_empty())
            .collect();
        servers.sort_by_key(|server| here != Some(server.id.as_str()));
        let in_server = |server: &ServerStickers| {
            let usable = unlocked || here == Some(server.id.as_str()) || (nitro && self.external);
            move |_: &Sticker| usable
        };
        if !search.is_empty() {
            // A search lists the matches alone, the best first.
            let mut found: Vec<(u32, &Sticker, bool)> = vec![];
            for server in &servers {
                let usable = in_server(server);
                for sticker in &server.stickers {
                    found.push((
                        search_score(sticker, &server.name, true, &search),
                        sticker,
                        usable(sticker),
                    ));
                }
            }
            for pack in &self.packs {
                for sticker in &pack.stickers {
                    found.push((
                        search_score(sticker, &pack.name, false, &search),
                        sticker,
                        true,
                    ));
                }
            }
            found.retain(|(score, ..)| *score > 0);
            // Those this account may send here first, then those it needs
            // Nitro for, as Discord's client splits them; the best first in
            // each.
            found.sort_by_key(|(score, _, usable)| (!*usable, std::cmp::Reverse(*score)));
            let mut seen = HashSet::new();
            let stickers: Vec<(&Sticker, bool)> = found
                .into_iter()
                .filter(|(_, sticker, _)| seen.insert(sticker.id.as_str()))
                .map(|(_, sticker, usable)| (sticker, usable))
                .collect();
            return if stickers.is_empty() {
                vec![]
            } else {
                vec![ListedCollection {
                    id: SEARCH_RESULTS,
                    name: "Search results",
                    cover: "",
                    stickers,
                }]
            };
        }
        let mut listed = vec![];
        if let Some(collection) = ListedCollection::of(
            "favorites",
            "Favorites",
            "",
            self.favorite_stickers(&known).into_iter(),
            usable,
        ) {
            listed.push(collection);
        }
        if let Some(collection) = ListedCollection::of(
            "frequent",
            "Frequently Used",
            "",
            self.frequent_stickers(&known).into_iter(),
            usable,
        ) {
            listed.push(collection);
        }
        for server in servers {
            if let Some(collection) = ListedCollection::of(
                &server.id,
                &server.name,
                "",
                server.stickers.iter(),
                in_server(server),
            ) {
                listed.push(collection);
            }
        }
        for pack in &self.packs {
            if let Some(collection) = ListedCollection::of(
                &pack.id,
                &pack.name,
                &pack.cover,
                pack.stickers.iter(),
                |_| true,
            ) {
                listed.push(collection);
            }
        }
        listed
    }

    /// Where the sticker `id` is from, by its server's id, when this account
    /// can't send it where the picker looks, whatever `unlocked` offers:
    /// another server's without Nitro or Use External Stickers there, or one
    /// its server's boosts no longer cover. `None` for one it may send, a
    /// pack's among them, or one the picker doesn't know.
    pub fn locked_server(&self, nitro: bool, id: &str) -> Option<&str> {
        let here = self.server_for.as_deref();
        let server = self
            .servers
            .iter()
            .find(|server| server.stickers.iter().any(|sticker| sticker.id == id))?;
        let usable = !self.unavailable.contains(id)
            && (here == Some(server.id.as_str()) || (nitro && self.external));
        (!usable).then_some(server.id.as_str())
    }

    /// The stickers Favorites lists: the account's, in the order it
    /// favourited them, those whose server or pack is known; then those only
    /// this device keeps.
    pub fn favorite_stickers<'a>(&'a self, known: &HashMap<&str, &'a Sticker>) -> Vec<&'a Sticker> {
        let mut listed: Vec<&Sticker> = self
            .discord_favorites
            .iter()
            .filter_map(|id| known.get(id.as_str()).copied())
            .collect();
        for sticker in &self.favorites {
            if !self.discord_favorites.contains(&sticker.id) {
                listed.push(sticker);
            }
        }
        listed
    }

    /// Whether `id` is among the favourites, the account's or this device's.
    pub fn is_favorite_sticker(&self, id: &str) -> bool {
        self.discord_favorites.iter().any(|known| known == id)
            || self.favorites.iter().any(|sticker| sticker.id == id)
    }

    /// The stickers Frequently Used lists: those the Discord account uses,
    /// ranked as its clients rank them, and then the ones this device sent,
    /// the most sent first; at most [`FREQUENT_STICKERS`].
    pub fn frequent_stickers<'a>(&'a self, known: &HashMap<&str, &'a Sticker>) -> Vec<&'a Sticker> {
        let now = crate::clock::now_ms();
        let mut listed: Vec<&Sticker> =
            crate::application::state::place_search::rank_used(self.discord_used.clone(), now)
                .iter()
                .filter_map(|id| known.get(id.as_str()).copied())
                .collect();
        listed.truncate(FREQUENT_STICKERS);
        let mut used: Vec<&StickerUse> = self.uses.iter().filter(|used| used.uses > 0).collect();
        used.sort_by(|a, b| {
            b.uses
                .cmp(&a.uses)
                .then_with(|| a.sticker.name.cmp(&b.sticker.name))
        });
        for used in used {
            if listed.len() >= FREQUENT_STICKERS {
                break;
            }
            if !listed.iter().any(|known| known.id == used.sticker.id) {
                listed.push(&used.sticker);
            }
        }
        listed
    }
}

impl AppState {
    /// The sticker picker is offered: in a Discord room this account can
    /// write in, as the GIFs are.
    pub fn can_pick_stickers(&self) -> bool {
        self.can_pick_gifs()
    }
}

/// The pictures of a collection's stickers, at the size the picker's tiles
/// show them.
pub fn pictures(collection: &StickerCollection) -> impl Iterator<Item = String> + '_ {
    collection
        .stickers
        .iter()
        .map(|sticker| sticker.picture.clone())
}

impl Application {
    pub fn follow_picker_stickers(
        &mut self,
        server: &str,
        stickers: &[crate::chat::ServerSticker],
    ) {
        #[cfg(feature = "discord")]
        {
            let Some(guild) = server.strip_prefix("discord:") else {
                return;
            };
            // A closed picker lists the snapshot's as it opens.
            if !self.state.stickers.open {
                return;
            }
            let stickers: Vec<Sticker> = stickers
                .iter()
                .filter(|sticker| sticker.available)
                .map(|sticker| Sticker {
                    picture: icebreak_discord::ready::sticker_at(
                        &sticker.id,
                        sticker.format.into(),
                        icebreak_discord::stickers::TILE_SIZE,
                    ),
                    id: sticker.id.clone(),
                    name: sticker.form.name.clone(),
                    format: sticker.format.into(),
                    usable: true,
                    tags: sticker.form.tags.clone(),
                })
                .collect();
            let name = self.server_name(guild);
            let picker = &mut self.state.stickers;
            match picker.servers.iter_mut().find(|known| known.id == guild) {
                Some(known) => known.stickers = stickers,
                None => picker.servers.push(ServerStickers {
                    id: guild.to_owned(),
                    name,
                    stickers,
                }),
            }
        }
        #[cfg(not(feature = "discord"))]
        let _ = (server, stickers);
    }
}

impl Application {
    #[cfg(feature = "discord")]
    pub fn server_name(&self, id: &str) -> String {
        self.discord
            .as_ref()
            .and_then(|snapshot| snapshot.servers.iter().find(|server| server.id == id))
            .map(|server| server.name.clone())
            .unwrap_or_default()
    }
}
