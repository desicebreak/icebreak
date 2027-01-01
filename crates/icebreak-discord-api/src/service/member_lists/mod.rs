//! The member lists Icebreak shows beside a channel: the one on screen, those
//! kept for channels shown lately, and the subscriptions that bring them.

use std::{
    collections::{HashMap, HashSet},
    pin::Pin,
    sync::{Arc, RwLock},
};

use anyhow::Result;

use serde_json::Value;

use tokio::{
    sync::{broadcast, watch},
    time::{Duration, Instant, Sleep},
};

use super::{Live, Snapshot, tracker::Tracker};

use crate::{
    cache,
    gateway::{Dispatch, Gateway},
};

use icebreak_discord_proto::{
    event::Event,
    member_list::{self, ListedMember, MemberList, Presence},
    message::Names,
    ready::PRIVATE,
};

mod new;

/// Member lists kept for channels shown again.
const LISTS: usize = 40;

/// How long a member list Discord sent stands without asking again. A list
/// Discord still sends stays current however old.
const LIST_FRESH: Duration = Duration::from_secs(10 * 60);

/// Background presence and member changes publish the list at most this often.
const PUBLISH_GAP: Duration = Duration::from_millis(100);

/// The ranges a list asks for until its rows in view say otherwise, as
/// Discord's client asks for a channel's list as it's opened.
const FIRST_RANGE: [[usize; 2]; 1] = [[0, member_list::ROWS - 1]];

pub(super) enum ListTick {
    Flush,
    Stale,
}

pub(super) struct MemberLists {
    live: broadcast::Sender<Live>,
    names: Arc<RwLock<Names>>,
    /// Servers with a channel on screen, subscribed again after reconnecting.
    viewing: HashSet<String>,
    /// Servers subscribed to this session for a channel loaded ahead there,
    /// with none on screen yet. A new session loads those channels again,
    /// which follows their servers again.
    followed: HashSet<String>,
    /// The servers asked this session when their busy voice channels'
    /// calls started, with op 43, and the server on screen, a forum's
    /// included, which a new session asks again; none for a DM.
    asked: HashSet<String>,
    on_screen: Option<String>,
    /// The server and channel whose member list is on screen.
    listing: Option<(String, String)>,
    /// The group DM on screen, whose members Icebreak lists itself.
    group: Option<String>,
    /// Member lists of channels shown lately, newest last, to show again at
    /// once while Discord sends them afresh.
    kept: Vec<Arc<MemberList>>,
    /// The member list of the channel on screen, while connected.
    shown: Option<MemberList>,
    /// The ranges of rows the list on screen wants, for those in view;
    /// see [`member_list::ranges`].
    ranges: Vec<[usize; 2]>,
    /// The readers each server's subscription lists, while connected, and
    /// the ranges of rows it asked for.
    subscribed: HashMap<String, (String, Vec<[usize; 2]>)>,
    /// When the list on screen goes stale, unless Discord still sends it.
    stale: Pin<Box<Sleep>>,
    /// Whether a background presence or member change is waiting to publish
    /// the list on screen.
    dirty: bool,
    /// When the list on screen was last published.
    published: Instant,
    /// When a pending background change publishes next.
    flush_at: Pin<Box<Sleep>>,
    /// This account's presence as it last told Discord, which its row
    /// shows: Discord lists it online even while it's invisible.
    own: Presence,
}

#[cfg(test)]
mod tests;
