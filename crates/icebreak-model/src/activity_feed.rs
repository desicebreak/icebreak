//! The entries of the feed behind the member list's Activity panel: what
//! people this account knows are doing, marked live, or did lately.
//! `icebreak-discord-proto` reads them from Discord's answer.

use std::sync::Arc;

/// What an entry is about; each shows differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A game played, or being played.
    Game,
    /// Something watched, or being watched.
    Watched,
    /// The game most played this week.
    TopGame,
    /// Music listened to, or being listened to.
    Listened,
    /// The artist most listened to this week.
    TopArtist,
    /// An Activity launched in a call.
    Launched,
}

/// One card's worth of the feed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub author: Arc<str>,
    pub kind: Kind,
    /// The game, what was watched, the artist or the Activity.
    pub title: Box<str>,
    /// The address of its picture; see the activity module's for an icon's.
    pub picture: Option<Box<str>>,
    pub live: bool,
    /// When it stops being live, in Unix milliseconds.
    pub expires_ms: Option<u64>,
    /// When it was made, in Unix milliseconds.
    pub at_ms: u64,
    /// How many hours a top game was played this week.
    pub hours: Option<u32>,
    /// How many tracks of a top artist were heard.
    pub tracks: Option<u32>,
    /// How many days running it was played, from two up.
    pub streak: Option<u32>,
}

impl Entry {
    /// Whether it is going on now: an entry marked live stops being so at
    /// its expiry, as Discord's client counts it.
    pub fn live_at(&self, now_ms: u64) -> bool {
        self.live && self.expires_ms.is_none_or(|expires| expires > now_ms)
    }
}

/// Someone a channel's panel may show, by the name and picture it shows them
/// by there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: Arc<str>,
    pub name: Box<str>,
    pub avatar: Box<str>,
}
