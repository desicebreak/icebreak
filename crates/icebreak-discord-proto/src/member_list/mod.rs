//! A channel's member list, as Discord's sidebar shows it: the people who can
//! read the channel, under their highest hoisted role, then online, then
//! offline. Discord sends the rows a client subscribed to in
//! GUILD_MEMBER_LIST_UPDATE events, and keeps them current with operations
//! on those rows.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

use serde_json::Value;

use crate::{
    activity::{Activities, activities},
    collectibles::{Nameplate, Style},
    message::{self, CustomEmoji, Names, Tag},
    ready::Server,
};

mod row;

pub use row::*;

/// The rows in one range Discord sends, group headings included, as its
/// client asks for them: `[0, 99]`, `[100, 199]` and on.
pub const ROWS: usize = 100;

/// The ranges a list on screen asks for while its rows `first` to `last`
/// are in view, as Discord's client works them out (module 361610 of its web
/// client): the view and half a view's rows over and under it, in whole
/// ranges, and always the first range.
pub fn ranges(first: usize, last: usize) -> Vec<[usize; 2]> {
    let half = last.saturating_sub(first).div_ceil(2);
    let mut from = first.saturating_sub(half);
    let to = last + half;
    let mut ranges = Vec::new();
    if from > 0 {
        ranges.push([0, ROWS - 1]);
        from = from.max(ROWS);
    }
    from = from / ROWS * ROWS;
    while from <= to {
        ranges.push([from, from + ROWS - 1]);
        from += ROWS;
    }
    ranges
}

/// Where a list's rows fall in a list sized to its full count, as Discord's
/// client lays it out: a heading over each group, then a row for each of
/// its members, whether Discord sent that row or not. Those it didn't show
/// as placeholders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    /// The rows in all, headings included.
    pub total: usize,
    /// Each group's heading: its row, its text with its size, such as
    /// `Online — 12`, and the address of its role's picture.
    pub headings: Vec<(usize, String, Option<Arc<str>>)>,
    /// The row of each member listed, in their order.
    pub members: Vec<usize>,
}

/// One person in the list, ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedMember {
    pub user_id: String,
    /// An application's account.
    pub bot: bool,
    pub name: String,
    pub username: Option<String>,
    /// The address of the avatar Discord shows for them on this server.
    pub avatar: String,
    /// The decoration they wear around their avatar, and the nameplate
    /// behind their row.
    pub decoration: Option<Arc<str>>,
    pub nameplate: Option<Nameplate>,
    /// How they draw their name, when they have a display name style.
    pub style: Option<Style>,
    /// The heading they're listed under, with its size, such as `Mods — 2`.
    pub group: String,
    /// The address of the picture of the role their group is, and of the
    /// highest of their roles that has one.
    pub group_icon: Option<Arc<str>>,
    pub role_icon: Option<Arc<str>>,
    /// The server tag they wear by their name.
    pub tag: Option<Tag>,
    pub presence: Presence,
    /// The RGB colour of their highest coloured role, and where its
    /// gradient ends when that role's name is one.
    pub color: Option<u32>,
    pub color_end: Option<(u32, Option<u32>)>,
    /// Their custom status, else what they're doing, as Discord shows it.
    pub activity: Option<String>,
    /// What they're doing, in full, as their profile shows it.
    pub activities: Activities,
    /// Their roles' ids, shared with [`Names`]; empty outside a server.
    pub roles: Arc<[String]>,
    /// When their timeout ends, in Unix milliseconds, while they're timed
    /// out as far as Icebreak knows.
    pub timed_out_until: Option<u64>,
    /// Since when they've boosted the server, in Unix milliseconds, while
    /// they do, as Discord's member list marks them.
    pub boosting_since: Option<u64>,
}

/// Whether someone is around, as their status dot shows.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Presence {
    Online,
    /// Online, and only on a phone.
    Mobile,
    Idle,
    DoNotDisturb,
    /// Offline or invisible.
    #[default]
    Offline,
}

impl Presence {
    /// Reads a presence object: its status, and from `client_status` whether
    /// they're online only on a phone, which Discord marks with a phone.
    pub fn parse(presence: &Value) -> Self {
        let clients = &presence["client_status"];
        match presence["status"].as_str() {
            Some("online")
                if clients["mobile"] == "online"
                    && clients["desktop"] != "online"
                    && clients["web"] != "online" =>
            {
                Self::Mobile
            }
            Some("online") => Self::Online,
            Some("idle") => Self::Idle,
            Some("dnd") => Self::DoNotDisturb,
            _ => Self::Offline,
        }
    }
}

/// What the list says about one member besides their name.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Person {
    /// Shared with [`Names`] while it knows them.
    roles: Arc<[String]>,
    presence: Presence,
    activity: Option<String>,
    /// Not saved: a game is over by the next start, and the line above
    /// says enough until Discord sends the presence again.
    #[serde(skip)]
    activities: Activities,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Row {
    Group(String),
    Member(String),
    /// A row Discord hasn't sent.
    Unknown,
}

impl Row {
    fn user(&self) -> Option<&str> {
        match self {
            Self::Member(user) => Some(user),
            _ => None,
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct MemberList {
    guild: String,
    /// The channel it shows for, of those sharing it.
    channel: String,
    /// Who can read its channels, as Discord's id for the list; see
    /// [`Server::readers`]. Channels with the same readers share a list.
    readers: String,
    /// When Discord last sent anything for it; not saved, so a saved list
    /// is asked for again.
    #[serde(skip)]
    heard: Option<Instant>,
    /// Whether Discord has sent the list yet.
    #[serde(default)]
    synced: bool,
    /// The rows Discord sent, from the first; rows past them, up to the
    /// list's full count, are ones it hasn't sent.
    rows: Vec<Row>,
    /// Each group's size, which may exceed the rows Icebreak asked for.
    counts: HashMap<String, u64>,
    /// The groups in Discord's order, each a heading row and its members'
    /// rows; empty in a list saved before Icebreak kept it.
    #[serde(default)]
    order: Vec<String>,
    /// How many people can read the channel.
    count: Option<u64>,
    /// The listed members' roles and presence, by user id.
    people: HashMap<String, Person>,
}

#[cfg(test)]
mod tests;
