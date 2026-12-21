//! Spotify as Discord's client follows it: Discord lends the linked account a
//! Spotify token, Spotify's dealer socket says what that account plays on any
//! device, and this session shares it as "Listening to Spotify". Spotify's
//! apps and libraries tell Discord nothing themselves.
//!
//! The tokens stay in memory, and neither they nor the socket's address, which
//! holds one, go in a log or an error; nothing here derives `Debug` for that
//! reason. An idle socket costs one ping every 30 seconds; an account with no
//! linked Spotify costs nothing.

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use futures_util::{SinkExt, StreamExt};

use reqwest::{Client, Response, StatusCode, header};

use serde_json::{Value, json};

use tokio::{
    net::TcpStream,
    sync::{mpsc, watch},
    task::JoinSet,
    time::{Instant, MissedTickBehavior, timeout},
};

use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{self, Message, client::IntoClientRequest, http::HeaderValue},
};

use crate::api::{self, Api, Refused};

use icebreak_discord_proto::{client, websocket};

mod refusal;
mod watch_2;

pub use refusal::*;
pub use watch_2::*;

type Activity = Option<Arc<Value>>;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const API: &str = "https://api.spotify.com/v1";

const DEALER: &str = "wss://dealer.spotify.com";

/// What a dealer message about the socket's connection id starts with.
const CONNECTION: &str = "hm://pusher/v1/connections/";

/// What the cover's address starts with; the activity keeps the rest.
const IMAGE: &str = "https://i.scdn.co/image/";

/// A cover's image id from the address Spotify's player gives it. Spotify
/// serves one picture from `i.scdn.co` and from its `*.spotifycdn.com` hosts
/// (`image-cdn-ak`, `image-cdn-fa`...), and its answers name either; Discord's
/// client shares the id (`spotify:<id>`) whichever host it came from, and the
/// picture is always asked of [`IMAGE`], the one host a plugin's cover lists.
fn cover_id(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    if host != "i.scdn.co" && !host.ends_with(".spotifycdn.com") {
        return None;
    }
    let id = path.strip_prefix("image/")?.split(['?', '#']).next()?;
    (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric())).then_some(id)
}

/// Discord's "connection revoked" refusal.
const REVOKED: u64 = 40012;

const PING: Duration = Duration::from_secs(30);

/// How long a song may run past its end with no word before it's taken as
/// over, for a player that stopped and said nothing.
const GRACE: Duration = Duration::from_secs(5);

/// A player state this close to the last one is the same play, not a seek.
const SAME_PLAY_MS: u64 = 1500;

/// Device changes ask for the player at most this often.
const DEVICES_THROTTLE: Duration = Duration::from_secs(3);

/// Spotify answers 202 to a subscription it wants asked again, after a wait.
const SUBSCRIBE_TRIES: usize = 3;

const SUBSCRIBE_WAIT: Duration = Duration::from_secs(5);

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

const FLAG_SYNC: u64 = 16;

const FLAG_PLAY: u64 = 32;

/// Discord's client names up to five artists, and cuts each text past 128 of
/// JavaScript's characters, the most an activity's field holds.
const ARTISTS: usize = 5;

const LONGEST: usize = 128;

/// The account's Spotify links that share what they play, from READY or
/// Discord's list of connections.
#[derive(Clone, Default)]
pub(crate) struct Accounts {
    me: String,
    linked: Vec<Account>,
}

#[derive(Clone)]
struct Account {
    id: String,
    /// READY's token, if it gave one; Discord lends another when it's refused.
    token: Option<String>,
}

impl Accounts {
    /// Takes in Discord's list of connections, for `me`. Returns whether what
    /// to watch changed. A link with `show_activity` off, Discord's "Display
    /// Spotify as your status", isn't watched. The tokens aren't compared: a
    /// new one for the same link changes nothing.
    pub(crate) fn keep(&mut self, me: &str, connections: &Value) -> bool {
        let linked: Vec<Account> = connections
            .as_array()
            .into_iter()
            .flatten()
            .filter(|connection| {
                connection["type"] == "spotify"
                    && connection["show_activity"] == true
                    && connection["revoked"] != true
            })
            .filter_map(|connection| {
                Some(Account {
                    id: connection["id"].as_str()?.to_owned(),
                    token: connection["access_token"].as_str().map(str::to_owned),
                })
            })
            .collect();
        let same = self.me == me
            && self
                .linked
                .iter()
                .map(|a| &a.id)
                .eq(linked.iter().map(|a| &a.id));
        if !same {
            me.clone_into(&mut self.me);
            self.linked = linked;
        }
        !same
    }
}

/// Follows the accounts' players, and gives the activity to share, until the
/// receiver goes or the accounts' sender does.
pub(crate) fn start(
    api: Arc<Api>,
    accounts: watch::Receiver<Accounts>,
) -> watch::Receiver<Activity> {
    let (shown, receiver) = watch::channel(None);
    // A test server doesn't stand in for Spotify, so nothing reaches it.
    if client::test_server().is_none() {
        tokio::spawn(run(api, Endpoints::spotify(), accounts, shown));
    }
    receiver
}

/// Where Spotify is, and how soon to act, which tests shorten.
#[derive(Clone)]
struct Endpoints {
    api: String,
    dealer: String,
    ping: Duration,
    grace: Duration,
}

impl Endpoints {
    fn spotify() -> Self {
        Self {
            api: API.to_owned(),
            dealer: DEALER.to_owned(),
            ping: PING,
            grace: GRACE,
        }
    }
}

async fn run(
    api: Arc<Api>,
    endpoints: Endpoints,
    mut accounts: watch::Receiver<Accounts>,
    shown: watch::Sender<Activity>,
) {
    loop {
        let Accounts { me, linked } = accounts.borrow_and_update().clone();
        let (found, mut finds) = mpsc::unbounded_channel();
        // Dropped, and with it what they watch, when the accounts change.
        let mut watching = JoinSet::new();
        if !linked.is_empty() {
            match http() {
                Ok(http) => {
                    for (slot, account) in linked.iter().enumerate() {
                        watching.spawn(
                            Watch {
                                api: api.clone(),
                                http: http.clone(),
                                endpoints: endpoints.clone(),
                                me: me.clone(),
                                id: account.id.clone(),
                                token: account.token.clone(),
                                player: Player::default(),
                                ends: None,
                                slot,
                                found: found.clone(),
                            }
                            .run(),
                        );
                    }
                }
                Err(error) => tracing::warn!(%error, "Spotify can't be followed"),
            }
        }
        drop(found);
        let mut playing: Vec<Activity> = vec![None; linked.len()];
        show(&shown, None);
        loop {
            tokio::select! {
                () = shown.closed() => return,
                changed = accounts.changed() => {
                    if changed.is_err() {
                        show(&shown, None);
                        return;
                    }
                    break;
                }
                Some((slot, activity)) = finds.recv() => {
                    playing[slot] = activity;
                    // The first link that plays, as in Discord's client.
                    show(&shown, playing.iter().flatten().next().cloned());
                }
            }
        }
    }
}

fn show(shown: &watch::Sender<Activity>, next: Activity) {
    shown.send_if_modified(|old| {
        let changed = *old != next;
        *old = next;
        changed
    });
}

/// A client of its own, so that Discord's cookies and login never reach Spotify.
fn http() -> reqwest::Result<Client> {
    icebreak_discord_proto::net::with_proxy(Client::builder())
        .user_agent(client::user_agent())
        .connect_timeout(REQUEST_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()
}

/// Why following a link stopped or paused.
#[derive(Debug, PartialEq)]
enum Failed {
    /// Discord won't lend a token for it: it was revoked or removed. It's
    /// left be until the connections change.
    Stop,
    /// Discord lent no token this time.
    NoToken,
    /// Spotify refused, or couldn't be reached.
    Spotify,
}

/// Following one link: a token, what's playing now, then the socket.
struct Watch {
    api: Arc<Api>,
    http: Client,
    endpoints: Endpoints,
    me: String,
    id: String,
    token: Option<String>,
    player: Player,
    /// When the song on show should have ended.
    ends: Option<Instant>,
    slot: usize,
    found: mpsc::UnboundedSender<(usize, Activity)>,
}

#[cfg(test)]
mod control_tests;

#[cfg(test)]
mod tests;
