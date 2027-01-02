//! Bans: the server's bans, as Discord's client lists them. They're
//! (the behaviour is in the admin area; this file holds the types)

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use icebreak_protocol::chat::{Ban, BanRecord};

/// How many bans Discord sends at a time; a batch this full may have more
/// after it.
pub const BANS_BATCH: usize = 1000;
/// How near the last ban fetched the list asks for the next batch.
const NEAR: usize = 200;

/// What's done on Bans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BanInput {
    /// The search box's text, as it's typed.
    Query(String),
    /// Ask Discord for it, as Enter and Search do.
    Search,
    /// Those of the bans shown on the screen, by place.
    Seen(Range<usize>),
    /// Fetch the next batch, as Load More does.
    More,
    /// Show a ban's details beside the list, by the user's id.
    Choose(String),
    /// Ask the audit log who made a ban and when, by the user's id.
    Trace(String),
    /// Show a ban's dialog, by the user's id, or no longer.
    Open(String),
    Close,
    /// Lift the ban in the dialog, as Revoke Ban does.
    Unban,
}

/// Bans, as far as Discord sent them.
#[derive(Clone, Debug, Default)]
pub struct BansPage {
    /// In Discord's order: the batches, then what searches found and bans
    /// made since.
    pub bans: Vec<Ban>,
    /// The places in `bans` of those the search box's text matches.
    pub matches: Vec<u32>,
    /// The last batch was full, so Discord may have more, after this
    /// user's id: the last batch's last, not a search's.
    pub more: bool,
    pub after: Option<String>,
    /// Discord is sending a batch or a search's bans.
    pub fetching: bool,
    /// Discord didn't send the last batch: only Load More asks again.
    pub stopped: bool,
    /// Those of `matches` on the screen, by place.
    pub seen: Range<usize>,
    /// What the search box has, and what Discord was last asked for.
    pub query: String,
    pub search: Option<String>,
    /// The ban whose details show beside the list, by the user's id.
    pub chosen: Option<String>,
    /// What the audit log says of the bans asked about, by the user's id:
    /// none until Discord answers, or when it no longer has it.
    pub records: HashMap<String, Option<BanRecord>>,
    /// The ban in the dialog, by the user's id.
    pub open: Option<String>,
    pub unbanning: bool,
    /// Why Discord didn't lift it.
    pub open_error: Option<String>,
}

impl BansPage {
    pub fn new(bans: Vec<Ban>) -> Self {
        let mut page = Self {
            more: bans.len() == BANS_BATCH,
            after: bans.last().map(|ban| ban.user.id.clone()),
            bans,
            ..Default::default()
        };
        page.find();
        page
    }

    /// Works out which bans the search box's text matches, after it or
    /// the bans change.
    fn find(&mut self) {
        let (ids, names) = split(&self.query);
        let name = names.first().map(|name| name.to_lowercase());
        let all = ids.is_empty() && name.is_none();
        let matching = (0..).zip(&self.bans).filter(|(_, ban)| {
            let user = &ban.user;
            all || ids.contains(&user.id.as_str())
                || name.as_ref().is_some_and(|name| {
                    user.name.to_lowercase().contains(name)
                        || user
                            .username
                            .as_ref()
                            .is_some_and(|username| username.to_lowercase().contains(name))
                })
        });
        self.matches = matching.map(|(index, _)| index).collect();
    }

    /// The ban at a place of the list.
    pub fn at(&self, place: usize) -> Option<&Ban> {
        self.bans.get(*self.matches.get(place)? as usize)
    }

    /// The bans on the screen.
    pub fn on_screen(&self) -> impl Iterator<Item = &Ban> {
        self.seen.clone().filter_map(|place| self.at(place))
    }

    /// Whether Discord may have bans past those fetched; a search finds
    /// its own.
    pub fn may_have_more(&self) -> bool {
        self.more && self.query.trim().is_empty()
    }

    /// Whether Discord was asked for what the search box has.
    pub fn asked(&self) -> bool {
        self.search.as_deref() == Some(self.query.trim())
    }

    /// Takes which bans are on the screen, giving the user id to fetch the
    /// next batch after when the last ones are near.
    pub fn look(&mut self, seen: Range<usize>) -> Option<String> {
        self.seen = seen;
        if self.stopped || self.seen.end + NEAR < self.matches.len() {
            return None;
        }
        self.fetch_more()
    }

    /// The user id to fetch the next batch after.
    pub fn fetch_more(&mut self) -> Option<String> {
        if self.fetching || !self.may_have_more() {
            return None;
        }
        self.stopped = false;
        self.fetching = true;
        self.after.clone()
    }

    /// Gives the text to ask Discord with, if there is any.
    pub fn search(&mut self) -> Option<String> {
        let query = self.query.trim().to_owned();
        if query.is_empty() || self.fetching {
            return None;
        }
        self.search = Some(query.clone());
        self.fetching = true;
        Some(query)
    }

    /// Takes the search box's text, which narrows the bans fetched as it's
    /// typed.
    pub fn write(&mut self, query: String) {
        self.query = query;
        self.find();
    }

    /// Takes a batch, or a search's bans, after those fetched.
    pub fn take(&mut self, bans: Vec<Ban>, searched: bool) {
        self.fetching = false;
        if !searched {
            self.more = bans.len() == BANS_BATCH;
            if let Some(last) = bans.last() {
                self.after = Some(last.user.id.clone());
            }
        }
        let known: HashSet<&str> = self.bans.iter().map(|ban| ban.user.id.as_str()).collect();
        let new: Vec<Ban> = bans
            .into_iter()
            .filter(|ban| !known.contains(ban.user.id.as_str()))
            .collect();
        self.bans.extend(new);
        self.find();
    }

    /// Discord didn't send what was asked.
    pub fn refused(&mut self, searched: bool) {
        self.fetching = false;
        if searched {
            self.search = None;
        } else {
            self.stopped = true;
        }
    }

    /// A ban made or lifted, here or elsewhere.
    pub fn follow(&mut self, ban: Ban, banned: bool) {
        if banned {
            if !self.bans.iter().any(|known| known.user.id == ban.user.id) {
                self.bans.push(ban);
            }
        } else {
            self.bans.retain(|known| known.user.id != ban.user.id);
            // Another ban of theirs has an entry of its own.
            self.records.remove(&ban.user.id);
            if self.open.as_ref() == Some(&ban.user.id) {
                self.close();
            }
            if self.chosen.as_ref() == Some(&ban.user.id) {
                self.chosen = None;
            }
        }
        self.find();
    }

    fn ban(&self, user: &str) -> Option<&Ban> {
        self.bans.iter().find(|ban| ban.user.id == user)
    }

    /// Gives the user to ask the audit log about, once for each ban.
    pub fn trace(&mut self, user: String) -> Option<String> {
        if self.ban(&user).is_none() || self.records.contains_key(&user) {
            return None;
        }
        self.records.insert(user.clone(), None);
        Some(user)
    }

    /// What the audit log said of a ban asked about.
    pub fn traced(&mut self, user: &str, found: Option<BanRecord>) {
        if let Some(record) = self.records.get_mut(user) {
            *record = found;
        }
    }

    /// Who made a ban and when, if the audit log said.
    pub fn record(&self, user: &str) -> Option<&BanRecord> {
        self.records.get(user)?.as_ref()
    }

    /// The ban in the dialog.
    pub fn open_ban(&self) -> Option<&Ban> {
        self.ban(self.open.as_ref()?)
    }

    /// The ban whose details show beside the list: the one chosen, else
    /// the first.
    pub fn chosen_ban(&self) -> Option<&Ban> {
        self.chosen
            .as_ref()
            .and_then(|user| self.ban(user))
            .or_else(|| self.at(0))
    }

    /// Opens a ban's dialog.
    pub fn open(&mut self, user: String) {
        if self.ban(&user).is_some() {
            self.close();
            self.open = Some(user);
        }
    }

    pub fn close(&mut self) {
        self.open = None;
        self.unbanning = false;
        self.open_error = None;
    }
}

/// A search's user ids and names, split at commas as Discord's client
/// splits it: an id is 17 to 19 digits.
pub fn split(query: &str) -> (Vec<&str>, Vec<&str>) {
    query
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .partition(|part| {
            (17..=19).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
        })
}
