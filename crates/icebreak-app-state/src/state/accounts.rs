//! The accounts this build signs in to, each with what the app keeps of it:
//! its network's last view, its connection, its people and settings, and
//! what its card shows.

use super::*;
use icebreak_model::chat::{
    Activities, Blocked, ChannelFavorite, CustomStatus, Friend, FriendRequest, Playing,
};
use icebreak_model::network::AccountKey;
use icebreak_protocol::chat::{AccountView, DiscordAccount};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::sync::LazyLock;

/// One account's state in the app. Today a build has one account per
/// network it signs in to; see [`Accounts`].
pub struct AccountState {
    pub key: AccountKey,
    pub network: Network,
    /// What the account looks like now, as its network last published it;
    /// `None` until it did.
    pub view: Option<Arc<AccountView>>,
    /// Who its session signed in as: Matrix's user id, or `Discord` in a
    /// build without Matrix, whose start signs in for the window. The card
    /// shows it until it has a name.
    pub signed_in: Option<String>,
    /// The account is connected, as its view says: for Discord, linked on
    /// this device and connected.
    pub online: bool,
    /// The device is trusted, as Matrix's verification says.
    pub trusted: bool,
    /// Where the sign-in is kept.
    pub storage: Option<&'static str>,
    /// The connection ended and Icebreak stopped reconnecting, while it
    /// stays so.
    pub stopped: Option<DiscordStopped>,
    /// The account's user id.
    pub user: Option<String>,
    /// Its status as its settings keep it: `online`, `idle`, `dnd` or
    /// `invisible`.
    pub presence: Option<AccountPresence>,
    /// Its friends, by user id.
    pub friend_ids: Arc<[String]>,
    /// The same friends by name, as the friends list shows them, and the
    /// friend requests waiting for an answer.
    pub friends: Arc<[Friend]>,
    pub friend_requests: Arc<[FriendRequest]>,
    /// Those it blocked, by name, and those it ignores, by user id and by name.
    pub blocked: Arc<[Blocked]>,
    pub ignored: Arc<[String]>,
    pub ignored_list: Arc<[Blocked]>,
    /// Its custom status, while it lasts.
    pub custom_status: Option<CustomStatus>,
    /// Whether it shares the game it plays, and the game it shows.
    pub show_game: bool,
    pub playing: Option<Playing>,
    /// What it shows it's doing, on this device and its others, as its own
    /// profile shows it.
    pub activities: Activities,
    /// How loud its soundboard plays, as Discord keeps it: from 0 to 100, on
    /// its slider's curve.
    pub soundboard_volume: f32,
    /// Its join sounds: each one's server, none for every server without
    /// its own, then its sound's id and its sound's own server.
    pub join_sounds: Arc<[JoinSound]>,
    /// Its Favorites, whether they show, and whether they're muted as a
    /// whole: their tile shows mentions but no unread mark.
    pub favorites: Arc<[ChannelFavorite]>,
    pub favorites_visible: bool,
    pub favorites_muted: bool,
    /// Its favourite emoji and the emoji it uses, which the emoji picker
    /// shows first.
    pub emojis: DiscordEmojiLists,
    /// The emoji each server uses most, by its id, the most used first;
    /// empty while asked for, or when they didn't come. A server in it isn't
    /// asked about again.
    pub top_emojis: HashMap<String, Vec<String>>,
    /// An account of this network is linked on this device, whether or not
    /// it's connected, and adding one, while that's under way.
    pub linked: bool,
    pub sign_in: Option<SignInPhase>,
    /// The accounts of this network saved on this device, in the order they
    /// were linked, and the active one's id, which is empty while none is.
    pub saved: Vec<DiscordAccount>,
    pub active: String,
    /// The account last unlinked was linked with a pasted token, whose
    /// session in the app or browser it came from stays signed in, as the
    /// sign-in screen says until linking starts again.
    pub session_kept: bool,
    /// What its card shows: its name, username (shown in place of its status
    /// while the pointer is on the card), avatar address, the decoration
    /// around the avatar, its nameplate and its connection status.
    pub name: Option<String>,
    pub username: Option<String>,
    pub avatar: Option<String>,
    pub decoration: Option<Arc<str>>,
    pub nameplate: Option<icebreak_model::chat::Nameplate>,
    pub status: Option<String>,
    /// Its own profile, for its card's banner, theme, name and badges, once
    /// its card asked for it.
    pub profile: Option<Arc<Profile>>,
}

impl AccountState {
    /// An account of `network` that nothing has been said of yet.
    pub fn new(key: AccountKey, network: Network) -> Self {
        Self {
            key,
            network,
            view: None,
            signed_in: None,
            online: false,
            trusted: false,
            storage: None,
            stopped: None,
            user: None,
            presence: None,
            friend_ids: Arc::default(),
            friends: Arc::default(),
            friend_requests: Arc::default(),
            blocked: Arc::default(),
            ignored: Arc::default(),
            ignored_list: Arc::default(),
            custom_status: None,
            show_game: false,
            playing: None,
            activities: Activities::default(),
            soundboard_volume: 0.0,
            join_sounds: Arc::default(),
            favorites: Arc::default(),
            favorites_visible: false,
            favorites_muted: false,
            emojis: DiscordEmojiLists::default(),
            top_emojis: HashMap::new(),
            linked: false,
            sign_in: None,
            saved: Vec::new(),
            active: String::new(),
            session_kept: false,
            name: None,
            username: None,
            avatar: None,
            decoration: None,
            nameplate: None,
            status: None,
            profile: None,
        }
    }

    /// Forgets what the account's session said, as it ends: its view, its
    /// people and what it shows it's doing. The accounts saved, linking
    /// and what its card shows stay.
    pub fn forget(&mut self) {
        self.view = None;
        self.linked = false;
        self.online = false;
        self.user = None;
        self.friend_ids = Arc::default();
        self.friends = Arc::default();
        self.friend_requests = Arc::default();
        self.blocked = Arc::default();
        self.ignored = Arc::default();
        self.ignored_list = Arc::default();
        self.custom_status = None;
        self.show_game = false;
        self.playing = None;
        self.activities = Activities::default();
        self.join_sounds = Arc::default();
        self.top_emojis = HashMap::new();
    }
}

/// Every account, one per network this build signs in to, Matrix's first;
/// see [`AppState::primary`].
pub struct Accounts(SmallVec<[AccountState; 2]>);

impl Default for Accounts {
    fn default() -> Self {
        let order = [Network::Matrix, Network::Discord, Network::Fluxer];
        let networks = order
            .into_iter()
            .filter(|network| crate::signs_in(*network));
        Self(
            networks
                .enumerate()
                .map(|(at, network)| AccountState::new(AccountKey::new(at as u16), network))
                .collect(),
        )
    }
}

impl std::ops::Deref for Accounts {
    type Target = [AccountState];

    fn deref(&self) -> &[AccountState] {
        &self.0
    }
}

impl std::ops::DerefMut for Accounts {
    fn deref_mut(&mut self) -> &mut [AccountState] {
        &mut self.0
    }
}

impl Accounts {
    /// The account on `network`, made if this build has none there yet.
    fn on_mut(&mut self, network: Network) -> &mut AccountState {
        let at = match self.0.iter().position(|account| account.network == network) {
            Some(at) => at,
            None => {
                let key = AccountKey::new(self.0.len() as u16);
                self.0.push(AccountState::new(key, network));
                self.0.len() - 1
            }
        };
        &mut self.0[at]
    }
}

/// What an account nothing was said of answers, for a network this build
/// doesn't sign in to.
static NOBODY: LazyLock<AccountState> =
    LazyLock::new(|| AccountState::new(AccountKey::new(u16::MAX), Network::Discord));

impl AppState {
    /// The account `key` names, if it runs.
    pub fn account(&self, key: AccountKey) -> Option<&AccountState> {
        self.accounts.iter().find(|account| account.key == key)
    }

    /// The account on `network`; one nothing was said of where this build
    /// has none.
    pub fn account_on(&self, network: Network) -> &AccountState {
        self.accounts
            .iter()
            .find(|account| account.network == network)
            .unwrap_or(&NOBODY)
    }

    pub fn account_on_mut(&mut self, network: Network) -> &mut AccountState {
        self.accounts.on_mut(network)
    }

    /// The account a room, server or person of `id` belongs to.
    pub fn account_of(&self, id: &str) -> &AccountState {
        self.account_on(Network::of(id))
    }

    /// The Discord account.
    pub fn discord(&self) -> &AccountState {
        self.account_on(Network::Discord)
    }

    /// Discord is linked but its first lists haven't come yet, so that none
    /// of them can be called empty.
    pub fn discord_opening(&self) -> bool {
        let discord = self.discord();
        discord.linked
            && !discord.online
            && discord.stopped.is_none()
            && !self.preview
            && self.rooms.is_empty()
    }

    pub fn discord_mut(&mut self) -> &mut AccountState {
        self.accounts.on_mut(Network::Discord)
    }

    /// The network the sign-in screen offers: the one picked, else one signed
    /// in to, else the first the build registered.
    pub fn signing_in(&self) -> Network {
        self.sign_in_network.unwrap_or_else(|| {
            let primary = self.primary();
            match crate::networks().first() {
                Some(first) if primary.signed_in.is_none() => Network::of_info(first),
                _ => primary.network,
            }
        })
    }

    /// The account the window signed in with, whose session its notices are
    /// about and whose card the sidebar shows: the first signed in, Matrix's
    /// before Discord's; the first account before any is.
    pub fn primary(&self) -> &AccountState {
        let mut accounts = self.accounts.iter();
        let signed_in = accounts.clone().find(|account| account.signed_in.is_some());
        signed_in.or(accounts.next()).unwrap_or(&NOBODY)
    }

    pub fn primary_mut(&mut self) -> &mut AccountState {
        let at = self
            .accounts
            .iter()
            .position(|account| account.signed_in.is_some())
            .unwrap_or(0);
        if self.accounts.is_empty() {
            return self.accounts.on_mut(Network::Discord);
        }
        &mut self.accounts[at]
    }
}
