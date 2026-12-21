//! Places to go, searched as Discord's clients search them: where a
//! (the behaviour is in the conversation area; this file holds the types)

use super::{AppState, PlacesUsed};
use icebreak_model::chat::{ChatRoom, ChatServer, PlaceUses};
use icebreak_model::chat::{REQUESTS, SPAM};
use icebreak_model::network::Network;
use icebreak_model::{capability::AccountCapability, ids};
use std::{cell::OnceCell, collections::HashMap, sync::Arc};

/// The most places listed before a search.
pub const LISTED: usize = 15;
/// The conversations opened lately that are listed, and that are kept.
pub const VISITED: usize = 8;
pub const VISITED_KEPT: usize = 16;
/// The most places the quick switcher lists for a search.
pub const FOUND: usize = 50;
/// How many places the header search suggests to jump to.
pub const SUGGESTED: usize = 3;
/// The most used places that count, and the uses of each kept.
pub const FREQUENT: usize = 100;
pub const SAMPLES: usize = 10;
/// The emoji Discord's client keeps as frequently used.
pub const FREQUENT_EMOJIS: usize = 42;
pub const DAY_MS: i64 = 86_400_000;

impl PlacesUsed {
    /// Asks for Discord's counts once, the first time a Discord message is
    /// forwarded or the quick switcher opens.
    pub fn ask(&mut self) -> bool {
        let ask = !self.fresh && !self.asked;
        self.asked |= ask;
        ask
    }

    /// Counts a conversation opened at `now`: any as opened lately, and a
    /// Discord one for Discord's counts too.
    pub fn visit(&mut self, room: &str, now: u64) {
        self.visited.retain(|id| id != room);
        self.visited.insert(0, room.to_owned());
        self.visited.truncate(VISITED_KEPT);
        self.changes += 1;
        let Some((_, channel)) = ids::split_room(room) else {
            return;
        };
        self.pending.push((channel.to_owned(), now));
        track(&mut self.uses, channel, now);
    }

    /// Takes Discord's counts in place of the old, with this session's uses
    /// added again, as Discord's client does until it saves its own.
    pub fn came(&mut self, result: Result<Vec<(String, PlaceUses)>, String>) {
        self.asked = false;
        match result {
            Ok(places) => {
                self.fresh = true;
                self.changes += 1;
                self.uses = places.into_iter().collect();
                for (id, at) in &self.pending {
                    track(&mut self.uses, id, *at);
                }
            }
            Err(error) => tracing::debug!(%error, "could not fetch the places used"),
        }
    }

    /// Counts the changes to what ranks places, so a client can tell when
    /// its list of them is out of date.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The most used places' frecency at `now`, as Discord's client works it
    /// out, by channel id; and the highest.
    pub fn frequent(&self, now: u64) -> (HashMap<&str, u32>, u32) {
        let mut ranked: Vec<(&str, u32)> = self
            .uses
            .iter()
            .map(|(id, uses)| (id.as_str(), frecency(uses, now)))
            .filter(|(_, frecency)| *frecency > 0)
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        ranked.truncate(FREQUENT);
        let highest = ranked.first().map_or(0, |(_, frecency)| *frecency);
        (ranked.into_iter().collect(), highest)
    }
}

/// Adds a use of `id` at `at`, keeping the latest [`SAMPLES`].
pub fn track(uses: &mut HashMap<String, PlaceUses>, id: &str, at: u64) {
    let place = uses.entry(id.to_owned()).or_default();
    place.total += 1;
    let after = place.recent.partition_point(|used| *used <= at);
    place.recent.insert(after, at);
    let over = place.recent.len().saturating_sub(SAMPLES);
    place.recent.drain(..over);
}

/// What a use counts for by its age, as Discord's client weighs it.
pub fn weight(days: i64) -> u32 {
    match days {
        0 => 100,
        1 => 70,
        2..=3 => 50,
        4..=6 => 30,
        7.. => 10,
        _ => 1,
    }
}

/// A place's frecency: its uses in all, scaled by how recent the latest were;
/// none for a place not used lately.
pub fn frecency(uses: &PlaceUses, now: u64) -> u32 {
    frecency_by(weight, uses, now)
}

pub fn frecency_by(weight: fn(i64) -> u32, uses: &PlaceUses, now: u64) -> u32 {
    let score: u32 = uses
        .recent
        .iter()
        .take(SAMPLES)
        .map(|at| weight((now as i64 - *at as i64) / DAY_MS))
        .sum();
    if score == 0 {
        return 0;
    }
    (u64::from(uses.total) * u64::from(score)).div_ceil(uses.recent.len() as u64) as u32
}

/// How well `name` matches `query`, both in lower case, as Discord's search
/// scores a channel or group: the whole name, its start, within it, each
/// word within it, its letters in order. A channel's dashes match spaces.
pub fn name_score(name: &str, query: &str) -> u32 {
    let name = name.replace('-', " ");
    if name == query {
        10
    } else if name.starts_with(query) {
        7
    } else if name.contains(query) {
        5
    } else if query
        .split([',', ' '])
        .filter(|word| !word.is_empty())
        .all(|word| name.contains(word))
    {
        3
    } else if in_order(&name, query) {
        1
    } else {
        0
    }
}

/// How well a person's `name` matches `query`, as Discord's search scores
/// people: by its start, or its letters in order.
pub fn person_score(name: &str, query: &str) -> u32 {
    if name.starts_with(query) {
        10
    } else if in_order(name, query) {
        1
    } else {
        0
    }
}

/// The Discord channel a room is.
pub fn channel(room: &ChatRoom) -> Option<&str> {
    ids::split_room(&room.id).map(|(_, channel)| channel)
}

/// `query`'s letters all come in `name`, in order.
pub fn in_order(name: &str, query: &str) -> bool {
    let mut letters = name.chars();
    query
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .all(|wanted| letters.any(|letter| letter == wanted))
}

/// A place the quick switcher goes to: a conversation, or a server.
#[derive(Clone, Copy)]
pub enum Place<'a> {
    Room(&'a ChatRoom),
    Server(&'a ChatServer),
}

impl Place<'_> {
    pub fn name(&self) -> &str {
        match self {
            Place::Room(room) => &room.name,
            Place::Server(server) => &server.name,
        }
    }
}

/// What a search looks for, by the character it starts with.
#[derive(Clone, Copy)]
pub enum Only {
    Everything,
    /// `@`: people.
    People,
    /// `#` in Forward To: channels.
    Channels,
    /// `#` in the quick switcher: text channels.
    Text,
    /// `!`: voice channels.
    Voice,
    /// `*`: servers.
    Servers,
}

impl Only {
    /// What `query` looks for, and the rest of it. Forward To knows `@` and
    /// `#`, and the quick switcher `!` and `*` too, as Discord's do.
    pub fn of(query: &str, switcher: bool) -> (Self, &str) {
        let only = match query.chars().next() {
            Some('@') => Only::People,
            Some('#') if switcher => Only::Text,
            Some('#') => Only::Channels,
            Some('!') if switcher => Only::Voice,
            Some('*') if switcher => Only::Servers,
            _ => return (Only::Everything, query),
        };
        (only, query[1..].trim_start())
    }
}

/// Ranks places by name and by how much this account uses them.
pub struct Ranking<'a> {
    pub state: &'a AppState,
    /// The most used places' frecency, by Discord id, and the highest.
    pub frequent: HashMap<&'a str, u32>,
    pub highest: u32,
    /// The servers' names in lower case, by their place in
    /// [`AppState::servers`], made the first time a search needs them.
    pub server_names: OnceCell<Vec<String>>,
}

impl<'a> Ranking<'a> {
    pub fn new(state: &'a AppState) -> Self {
        let (frequent, highest) = state.places_used.frequent(icebreak_text::clock::now_ms());
        Self {
            state,
            frequent,
            highest,
            server_names: OnceCell::new(),
        }
    }

    /// What using the Discord server or channel `id` raises a score by: up
    /// to twice for the most used.
    pub fn boost(&self, id: Option<&str>) -> f64 {
        let used = id.and_then(|id| self.frequent.get(id));
        1.0 + used.map_or(0.0, |used| {
            f64::from(*used) / f64::from(self.highest.max(1))
        })
    }

    /// Those listed with nothing searched for: `first`, then the
    /// conversations opened lately, then those used most.
    pub fn unsearched<'b>(
        &self,
        places: impl Iterator<Item = &'b ChatRoom>,
        first: &[&str],
    ) -> Vec<&'b ChatRoom> {
        let places: Vec<&ChatRoom> = places.collect();
        let visited: Vec<&str> = self
            .state
            .places_used
            .visited
            .iter()
            .map(String::as_str)
            .filter(|id| !first.contains(id) && places.iter().any(|room| room.id == *id))
            .take(VISITED)
            .collect();
        let mut listed: Vec<(usize, &ChatRoom)> = places
            .into_iter()
            .filter_map(|room| {
                let at = first
                    .iter()
                    .position(|id| *id == room.id)
                    .or_else(|| {
                        let at = visited.iter().position(|id| *id == room.id);
                        at.map(|at| first.len() + at)
                    })
                    .or_else(|| {
                        let used = *self.frequent.get(channel(room)?)?;
                        Some(usize::MAX - used as usize)
                    })?;
                Some((at, room))
            })
            .collect();
        listed.sort_by_key(|(at, _)| *at);
        listed
            .into_iter()
            .take(LISTED)
            .map(|(_, room)| room)
            .collect()
    }

    /// How well a conversation matches `query`, in lower case; not at all
    /// if it isn't what the search looks for.
    pub fn room(&self, room: &ChatRoom, only: Only, query: &str) -> f64 {
        let person = room.person.as_deref().filter(|_| room.direct);
        let wanted = match only {
            Only::Everything => true,
            Only::People => person.is_some(),
            Only::Channels => !room.direct,
            Only::Text => !room.direct && !room.voice,
            Only::Voice => !room.direct && room.voice,
            Only::Servers => false,
        };
        if !wanted {
            return 0.0;
        }
        let name = room.name.to_lowercase();
        let boost = self.boost(channel(room));
        match person {
            Some(person) => {
                // People get more for being friends, and for a DM.
                let friend = self
                    .state
                    .discord()
                    .friend_ids
                    .iter()
                    .any(|friend| friend == person);
                let boost = boost + if friend { 0.2 } else { 0.0 } + 0.1;
                f64::from(person_score(&name, query)) * boost
            }
            None if room.direct => f64::from(name_score(&name, query)) * boost,
            None => {
                // A channel's server's name may hold words of it too.
                let in_server = || {
                    let servers = &self.state.servers;
                    let Some(at) = servers
                        .iter()
                        .position(|server| server.channels.contains(&room.id))
                    else {
                        return false;
                    };
                    let names = self.server_names.get_or_init(|| {
                        servers
                            .iter()
                            .map(|server| server.name.to_lowercase())
                            .collect()
                    });
                    let server = &names[at];
                    query
                        .split(' ')
                        .filter(|word| !word.is_empty())
                        .all(|word| name.contains(word) || server.contains(word))
                };
                let score = match name_score(&name, query) {
                    0 if query.contains(' ') && in_server() => 3,
                    score => score,
                };
                f64::from(score) * boost
            }
        }
    }

    /// How well a server matches `query`, in lower case.
    pub fn server(&self, server: &ChatServer, query: &str) -> f64 {
        let score = name_score(&server.name.to_lowercase(), query);
        f64::from(score) * self.boost(ids::split_server(&server.id))
    }
}

/// `name`'s letters in lower case, for ordering without allocating.
pub fn lower(name: &str) -> impl Iterator<Item = char> + '_ {
    name.chars().flat_map(char::to_lowercase)
}

/// The places that matched, the best first, and those as good by `name`
/// regardless of case.
pub fn found<T>(scored: impl Iterator<Item = (f64, T)>, name: impl Fn(&T) -> &str) -> Vec<T> {
    let mut found: Vec<(f64, T)> = scored.filter(|(score, _)| *score > 0.0).collect();
    found.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| lower(name(&a.1)).cmp(lower(name(&b.1))))
    });
    found.into_iter().map(|(_, place)| place).collect()
}

impl AppState {
    /// Where the message being forwarded may go, in the order its dialog
    /// lists them.
    pub fn forward_places(&self) -> Vec<&ChatRoom> {
        let Some(forwarding) = &self.forwarding else {
            return vec![];
        };
        let places = self
            .rooms
            .iter()
            .map(Arc::as_ref)
            .filter(|room| self.can_forward_to(&forwarding.room, room));
        let query = forwarding.query.trim().to_lowercase();
        if !Network::of(&forwarding.room)
            .info()
            .accounts
            .contains(AccountCapability::PlacesUsed)
        {
            return places
                .filter(|room| room.name.to_lowercase().contains(&query))
                .collect();
        }
        let ranking = Ranking::new(self);
        if query.is_empty() {
            // Those chosen, the latest first, as when the search last
            // changed; and not the message's own conversation, unless it's
            // chosen.
            let first: Vec<&str> = forwarding.pinned.iter().rev().map(String::as_str).collect();
            let own = |room: &ChatRoom| {
                room.id == forwarding.room && !forwarding.chosen.contains(&room.id)
            };
            return ranking.unsearched(places.filter(|room| !own(room)), &first);
        }
        let (only, query) = Only::of(&query, false);
        found(
            places.map(|room| (ranking.room(room, only, query), room)),
            |room| &room.name,
        )
    }

    /// Where the quick switcher goes, in the order it lists them: with
    /// nothing searched for, the conversations opened lately but the one
    /// open, then those used most; otherwise the conversations and servers
    /// that match, the best first, up to [`FOUND`]. Conversations this
    /// account may not read stay out, and so do message requests, as the DM
    /// list leaves them out.
    pub fn switcher_places(&self) -> Vec<Place<'_>> {
        let Some(query) = &self.switcher else {
            return vec![];
        };
        let places = self
            .rooms
            .iter()
            .map(Arc::as_ref)
            .filter(|room| !room.locked && room.category != REQUESTS && room.category != SPAM);
        let ranking = Ranking::new(self);
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            let open = self.selected.as_deref();
            let places = places.filter(|room| Some(room.id.as_str()) != open);
            return ranking
                .unsearched(places, &[])
                .into_iter()
                .map(Place::Room)
                .collect();
        }
        self.matching_places(places, &ranking, &query, FOUND)
    }

    /// Where the header search's suggestions jump to: the conversations
    /// and servers whose names hold what's typed, the best first, three at
    /// most. The quick switcher's ranking and prefix keys serve as they
    /// are, so `@`, `#`, `!` and `*` at the start narrow the search as
    /// they do there. Conversations this account may not read stay out,
    /// and so do message requests.
    pub fn search_suggestions(&self, query: &str) -> Vec<Place<'_>> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return vec![];
        }
        let places = self
            .rooms
            .iter()
            .map(Arc::as_ref)
            .filter(|room| !room.locked && room.category != REQUESTS && room.category != SPAM);
        self.matching_places(places, &Ranking::new(self), &query, SUGGESTED)
    }

    /// The conversations among `places`, and the servers, that match
    /// `query` (in lower case, its prefix key read as the quick
    /// switcher's), the best first, `most` at most.
    pub fn matching_places<'a>(
        &'a self,
        places: impl Iterator<Item = &'a ChatRoom>,
        ranking: &Ranking<'_>,
        query: &str,
        most: usize,
    ) -> Vec<Place<'a>> {
        let (only, query) = Only::of(query, true);
        let rooms = places.map(|room| (ranking.room(room, only, query), Place::Room(room)));
        let servers = self
            .servers
            .iter()
            .filter(|_| matches!(only, Only::Everything | Only::Servers))
            .map(|server| (ranking.server(server, query), Place::Server(server)));
        let mut found = found(rooms.chain(servers), Place::name);
        found.truncate(most);
        found
    }

    /// What the quick switcher lists under Mentions with nothing searched
    /// for, as Discord's does after the channels opened lately: the
    /// conversations that mention this account, other than those
    /// [`switcher_places`](Self::switcher_places) already lists, most
    /// mentions first.
    pub fn switcher_mentions(&self) -> Vec<&ChatRoom> {
        if self
            .switcher
            .as_deref()
            .is_none_or(|query| !query.trim().is_empty())
        {
            return vec![];
        }
        let listed = self.switcher_places();
        let mut mentioned: Vec<&ChatRoom> = self
            .rooms
            .iter()
            .map(Arc::as_ref)
            .filter(|room| {
                room.mentions > 0
                    && !room.locked
                    && room.category != REQUESTS
                    && room.category != SPAM
                    && Some(room.id.as_str()) != self.selected.as_deref()
                    && !listed
                        .iter()
                        .any(|place| matches!(place, Place::Room(known) if known.id == room.id))
            })
            .collect();
        mentioned.sort_by_key(|room| std::cmp::Reverse(room.mentions));
        mentioned.truncate(FOUND);
        mentioned
    }
}

/// What a use of an emoji counts for by its age: Discord's client weighs
/// these otherwise than places.
pub fn emoji_weight(days: i64) -> u32 {
    match days {
        ..=3 => 100,
        4..=15 => 70,
        16..=30 => 50,
        31..=45 => 30,
        46..=80 => 10,
        _ => 1,
    }
}

/// `used`'s emoji as Discord's client ranks them, the most used lately first,
/// and as many as it keeps.
pub fn rank_emojis(used: Vec<(String, PlaceUses)>, now: u64) -> Vec<String> {
    let mut ranked = rank_used(used, now);
    ranked.truncate(FREQUENT_EMOJIS);
    ranked
}

/// `used`, the most used lately first, by Discord's client's weights for
/// emoji and stickers alike, those not used lately left out.
pub fn rank_used(used: Vec<(String, PlaceUses)>, now: u64) -> Vec<String> {
    let mut ranked: Vec<(String, u32)> = used
        .into_iter()
        .map(|(name, uses)| {
            let frecency = frecency_by(emoji_weight, &uses, now);
            (name, frecency)
        })
        .filter(|(_, frecency)| *frecency > 0)
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().map(|(name, _)| name).collect()
}
