//! What a signed-in account looks like now, as its network publishes it:
//! [`AccountEvent::View`](super::AccountEvent::View).
//!
//! The network builds each view on its own task, off the UI thread. A view
//! shares every list that didn't change with the view before it, so the app
//! compares lists with `Arc::ptr_eq` and a view costs one allocation beside
//! what changed.

use std::fmt;

use icebreak_model::directory::{Directory, NoDirectory};

use super::*;

/// Whether an account is connected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Connecting,
    Online,
    /// Disconnected, with a reason a person can act on; it reconnects.
    Offline(String),
    /// Disconnected for good, as reconnecting can't help, with what to do.
    /// `relink`: the network refused the saved sign-in, so only signing in
    /// again brings it back.
    Stopped {
        reason: String,
        relink: bool,
    },
}

/// The account itself, as it shows to others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnAccount {
    pub name: String,
    /// Its username, such as `derfayberr`; empty while unknown.
    pub username: String,
    /// The address of its avatar.
    pub avatar: String,
    pub decoration: Option<Arc<str>>,
    pub nameplate: Option<Nameplate>,
    /// Its paid tier, 0 for none; on Discord, its Nitro: 1 Nitro Classic,
    /// 2 Nitro, 3 Nitro Basic.
    pub premium: u8,
    /// It has two-factor authentication on.
    pub mfa: bool,
    /// It has an email address the network can write to.
    pub email: bool,
    /// The network lets it see age-restricted content.
    pub adult: bool,
}

/// An account signed in through Icebreak's own sign-in, as Matrix's is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedIn {
    /// Who signed in, as the account switcher shows them.
    pub user: String,
    /// Whether this device is trusted with the account's encrypted rooms.
    pub trusted: bool,
    /// Where the sign-in is kept, as Settings says.
    pub storage: &'static str,
}

/// What changed since the view before, of what a view shares no list for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewChanges {
    /// A server's categories or roles.
    pub categories: bool,
    /// A server's custom emoji.
    pub emoji: bool,
    /// A server's stickers.
    pub stickers: bool,
    /// What this account lets servers' members do.
    pub privacy: bool,
}

/// What a signed-in account looks like now.
#[derive(Clone)]
pub struct AccountView {
    pub network: Network,
    pub status: Connection,
    /// The account's own id; none until the network says.
    pub user: Option<String>,
    pub account: Option<OwnAccount>,
    pub presence: Option<AccountPresence>,
    pub custom_status: Option<CustomStatus>,
    /// Its rooms, DMs first, and its servers, as the lists show them.
    pub rooms: Arc<[Arc<ChatRoom>]>,
    pub servers: Arc<[Arc<ChatServer>]>,
    /// Its friends by id, and by name as the friends list shows them.
    pub friends: Arc<[String]>,
    pub friend_list: Arc<[Friend]>,
    pub friend_requests: Arc<[FriendRequest]>,
    /// Those it blocked and those it ignores, by id and by name.
    pub blocked: Arc<[Blocked]>,
    pub ignored: Arc<[String]>,
    pub ignored_list: Arc<[Blocked]>,
    /// Its Favorites, whether they show, and whether they're muted.
    pub favorites: Arc<[ChannelFavorite]>,
    pub favorites_visible: bool,
    pub favorites_muted: bool,
    /// The sounds that play as it joins voice, and the soundboard's volume.
    pub join_sounds: Arc<[icebreak_model::voice::JoinSound]>,
    pub soundboard_volume: f32,
    /// The game it shows it plays, whether it shares that, and what it's
    /// doing here and on its other devices.
    pub playing: Option<Playing>,
    pub show_game: bool,
    pub activities: Activities,
    /// Goes up each time its linked accounts change elsewhere.
    pub connections_changed: u64,
    /// What a network that signs in through Icebreak's own sign-in says
    /// as it does; the same in each view after.
    pub signed_in: Option<SignedIn>,
    pub changes: ViewChanges,
    /// The rare questions about people and places, which the network
    /// answers from its own records.
    pub directory: Arc<dyn Directory>,
}

impl AccountView {
    /// An empty view of an account on `network`, before it says anything.
    pub fn new(network: Network) -> Self {
        Self {
            network,
            status: Connection::default(),
            user: None,
            account: None,
            presence: None,
            custom_status: None,
            rooms: Arc::default(),
            servers: Arc::default(),
            friends: Arc::default(),
            friend_list: Arc::default(),
            friend_requests: Arc::default(),
            blocked: Arc::default(),
            ignored: Arc::default(),
            ignored_list: Arc::default(),
            favorites: Arc::default(),
            favorites_visible: false,
            favorites_muted: false,
            join_sounds: Arc::default(),
            soundboard_volume: 0.0,
            playing: None,
            show_game: false,
            activities: Activities::default(),
            connections_changed: 0,
            signed_in: None,
            changes: ViewChanges::default(),
            directory: Arc::new(NoDirectory),
        }
    }

    pub fn online(&self) -> bool {
        self.status == Connection::Online
    }
}

impl fmt::Debug for AccountView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AccountView")
            .field("network", &self.network)
            .field("status", &self.status)
            .field("user", &self.user)
            .field("rooms", &self.rooms.len())
            .field("servers", &self.servers.len())
            .finish_non_exhaustive()
    }
}
