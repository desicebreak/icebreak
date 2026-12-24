//! Places to go, searched as Discord's clients search them: where a
//! (the behaviour is in the conversation area; this file holds the types)

use super::AppState;
use icebreak_model::chat::{ChatRoom, ChatServer};
use icebreak_model::chat::{REQUESTS, SPAM};
use icebreak_model::network::Network;
use icebreak_model::{capability::AccountCapability, ids};
use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
    sync::Arc,
};

mod frecency;
mod match_folded;
pub use frecency::{
    emoji_weight, frecency, frecency_by, rank_emojis, rank_used, rank_used_slice, track, weight,
};
use match_folded::{contains_folded, name_score_folded, person_score_folded};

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
    /// Maps each channel room id to its server's name, built lazily once per search.
    pub room_servers: OnceCell<HashMap<&'a str, &'a str>>,
    /// Discord friend user ids for O(1) membership checks, built lazily once per search.
    pub friend_ids: OnceCell<HashSet<&'a str>>,
}

impl<'a> Ranking<'a> {
    pub fn new(state: &'a AppState) -> Self {
        let (frequent, highest) = state.places_used.frequent(icebreak_text::clock::now_ms());
        Self {
            state,
            frequent,
            highest,
            room_servers: OnceCell::new(),
            friend_ids: OnceCell::new(),
        }
    }

    fn room_servers(&self) -> &HashMap<&'a str, &'a str> {
        self.room_servers.get_or_init(|| {
            let count: usize = self
                .state
                .servers
                .iter()
                .map(|server| server.channels.len())
                .sum();
            let mut map = HashMap::with_capacity(count);
            for server in &self.state.servers {
                for channel in &server.channels {
                    map.entry(channel.as_str()).or_insert(server.name.as_str());
                }
            }
            map
        })
    }

    fn friend_ids(&self) -> &HashSet<&'a str> {
        self.friend_ids.get_or_init(|| {
            self.state
                .discord()
                .friend_ids
                .iter()
                .map(String::as_str)
                .collect()
        })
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
        let place_ids: HashSet<&str> = places.iter().map(|room| room.id.as_str()).collect();
        let mut first_ranks: HashMap<&str, usize> = HashMap::with_capacity(first.len());
        for (at, &id) in first.iter().enumerate() {
            first_ranks.entry(id).or_insert(at);
        }
        let visited_ranks: HashMap<&str, usize> = self
            .state
            .places_used
            .visited
            .iter()
            .map(String::as_str)
            .filter(|id| !first_ranks.contains_key(id) && place_ids.contains(id))
            .take(VISITED)
            .enumerate()
            .map(|(at, id)| (id, first.len() + at))
            .collect();
        let mut listed: Vec<(usize, &ChatRoom)> = places
            .into_iter()
            .filter_map(|room| {
                let id = room.id.as_str();
                let at = first_ranks
                    .get(id)
                    .copied()
                    .or_else(|| visited_ranks.get(id).copied())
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
        let boost = self.boost(channel(room));
        match person {
            Some(person) => {
                // People get more for being friends, and for a DM.
                let friend = self.friend_ids().contains(person);
                let boost = boost + if friend { 0.2 } else { 0.0 } + 0.1;
                f64::from(person_score_folded(&room.name, query)) * boost
            }
            None if room.direct => f64::from(name_score_folded(&room.name, query)) * boost,
            None => {
                // A channel's server's name may hold words of it too.
                let in_server = || {
                    let Some(&server) = self.room_servers().get(room.id.as_str()) else {
                        return false;
                    };
                    query
                        .split(' ')
                        .filter(|word| !word.is_empty())
                        .all(|word| {
                            contains_folded(&room.name, word, false)
                                || contains_folded(server, word, false)
                        })
                };
                let score = match name_score_folded(&room.name, query) {
                    0 if query.contains(' ') && in_server() => 3,
                    score => score,
                };
                f64::from(score) * boost
            }
        }
    }

    /// How well a server matches `query`, in lower case.
    pub fn server(&self, server: &ChatServer, query: &str) -> f64 {
        let score = name_score_folded(&server.name, query);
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
                .filter(|room| contains_folded(&room.name, &query, false))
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
        let open = self.selected.as_deref();
        if !self.rooms.iter().any(|room| {
            room.mentions > 0
                && !room.locked
                && room.category != REQUESTS
                && room.category != SPAM
                && Some(room.id.as_str()) != open
        }) {
            return vec![];
        }
        let places = self.switcher_places();
        self.switcher_mentions_excluding(&places)
    }

    /// Like [`Self::switcher_mentions`], reusing an already-computed
    /// [`Self::switcher_places`] result instead of running it a second time.
    pub fn switcher_mentions_excluding(&self, places: &[Place<'_>]) -> Vec<&ChatRoom> {
        if self
            .switcher
            .as_deref()
            .is_none_or(|query| !query.trim().is_empty())
        {
            return vec![];
        }
        let open = self.selected.as_deref();
        let mut mentioned: Vec<&ChatRoom> = self
            .rooms
            .iter()
            .map(Arc::as_ref)
            .filter(|room| {
                room.mentions > 0
                    && !room.locked
                    && room.category != REQUESTS
                    && room.category != SPAM
                    && Some(room.id.as_str()) != open
            })
            .collect();
        if mentioned.is_empty() {
            return mentioned;
        }
        let listed: HashSet<&str> = places
            .iter()
            .filter_map(|place| match place {
                Place::Room(known) => Some(known.id.as_str()),
                Place::Server(_) => None,
            })
            .collect();
        mentioned.retain(|room| !listed.contains(room.id.as_str()));
        mentioned.sort_by_key(|room| std::cmp::Reverse(room.mentions));
        mentioned.truncate(FOUND);
        mentioned
    }
}
