use super::*;

/// The server tag a Discord user wears beside their name: a few letters
/// from a server they represent, with that server's badge.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ServerTag {
    pub text: Arc<str>,
    /// The address of the badge's picture; see [`MediaCommand::Pictures`].
    pub badge: Option<Arc<str>>,
    /// The Discord server it's from, by its guild id, whose card it opens;
    /// none when that isn't known.
    pub guild: Option<NonZeroU64>,
}

/// A nameplate someone equips from Discord's shop: a strip of picture behind
/// their row in a member list or their account card, in a palette's colour.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Nameplate {
    /// The address of its picture; see [`MediaCommand::Pictures`].
    pub picture: Arc<str>,
    /// The RGB colours its gradient takes from its palette, on a dark theme
    /// and on a light one; none leaves the picture bare.
    pub colors: Option<[u32; 2]>,
}

/// A Discord display name style: how someone's name is drawn, with up to
/// five colours. See Discord's collectibles `Style` for the ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NameStyle {
    pub font: u8,
    pub effect: u8,
    pub(super) len: u8,
    colors: [u32; 5],
}

impl NameStyle {
    /// A style with up to five of `colors`.
    pub fn new(font: u8, effect: u8, colors: &[u32]) -> Self {
        let len = colors.len().min(5);
        let mut kept = [0; 5];
        kept[..len].copy_from_slice(&colors[..len]);
        Self {
            font,
            effect,
            len: len as u8,
            colors: kept,
        }
    }

    /// The RGB colours it asks for.
    pub fn colors(&self) -> &[u32] {
        &self.colors[..usize::from(self.len)]
    }
}

/// One layer of a profile effect: an animated picture laid over a profile
/// card at a place, shown from a time for a duration, and again after a delay
/// when it loops. Times are milliseconds after the card opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectLayer {
    /// The address of its picture; see [`MediaCommand::Pictures`].
    pub src: String,
    pub x: i32,
    pub y: i32,
    pub start: u32,
    pub duration: u32,
    pub looped: bool,
    pub loop_delay: u32,
}

/// A Discord profile effect, which plays over a profile card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileEffect {
    /// The SKU a profile names it by.
    pub sku: String,
    /// The picture that shows while it doesn't play.
    pub still: Option<String>,
    /// Its layers, the lowest first.
    pub layers: Vec<EffectLayer>,
}

impl ProfileEffect {
    /// The addresses of its pictures.
    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        self.still
            .as_deref()
            .into_iter()
            .chain(self.layers.iter().map(|layer| layer.src.as_str()))
    }
}

/// Whether a picture is a layer of a profile frame,
/// `/collectibles-shop/{sku}/{id}/static`, where a decoration's or
/// nameplate's still is `/collectibles-shop/{sku}/static`.
pub fn is_frame_layer(url: &str) -> bool {
    url.split_once("/collectibles-shop/")
        .is_some_and(|(_, rest)| rest.ends_with("/static") && rest.matches('/').count() == 2)
}

/// The address of a banner's moving version: Discord's moving pictures have
/// hashes that start with `a_`, and come as GIFs.
pub fn moving_banner(url: &str) -> Option<String> {
    let (start, end) = url.split_once(".png?")?;
    let hash = start.rsplit('/').next()?;
    hash.starts_with("a_").then(|| format!("{start}.gif?{end}"))
}

/// Marks the address of a profile effect's picture, which decodes at the
/// card's size rather than an avatar's.
pub const EFFECT_PICTURE: &str = "#effect";

/// A person's profile, as their profile card shows it. Matrix gives what the
/// member list knows; Discord adds the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Their Discord user id or Matrix ID, as in [`ChatMember::id`].
    pub id: String,
    pub name: String,
    /// Their Discord username or Matrix ID.
    pub handle: String,
    /// The address of their avatar; see [`MediaCommand::Pictures`].
    pub avatar: Option<String>,
    /// The address of the decoration they wear around it.
    pub decoration: Option<Arc<str>>,
    /// How they draw their name.
    pub style: Option<Arc<NameStyle>>,
    /// The SKU of the profile effect they equip, which
    /// [`PeopleEvent::ProfileEffect`] describes.
    pub effect: Option<String>,
    /// The layers of the frame around their card, the back ones first; none
    /// without one, or until [`PeopleEvent::ProfileFrame`] says what it is.
    pub frame: Arc<[ProfileFrameLayer]>,
    /// The two colours of their profile's theme, when they set one.
    pub theme: Option<[u32; 2]>,
    /// Their Discord profile is private: it hides some of what it holds
    /// from those who aren't their friends.
    pub private: bool,
    /// The address of their banner, and its colour when there's no picture.
    pub banner: Option<String>,
    pub accent: Option<u32>,
    pub pronouns: String,
    /// Their "About me", as Markdown.
    pub bio: String,
    pub presence: Option<Presence>,
    pub activity: Option<String>,
    pub activities: Activities,
    /// Their roles, highest first: Discord roles in this server, or Matrix
    /// room roles above member.
    pub roles: Vec<ProfileRole>,
    /// When they made their Discord account, as a date.
    pub created: Option<String>,
    /// When they joined this server, as a date.
    pub joined: Option<String>,
    /// The server `joined` is of, whose icon shows beside it: its name and
    /// the address of its icon.
    pub server_name: String,
    pub server_icon: Option<String>,
    /// The servers and friends this account shares with them.
    pub servers: Vec<ProfileServer>,
    pub friends: Vec<ProfileFriend>,
    /// The server tag they wear by their name, on Discord.
    pub tag: Option<ServerTag>,
    /// The badges their Discord profile shows, in Discord's order.
    pub badges: Vec<ProfileBadge>,
    /// The custom emoji in their bio, which show as their pictures once
    /// those arrive; the bio names each as `:name:`.
    pub bio_emoji: Vec<CustomEmoji>,
    /// The note this account keeps on them, as the full profile edits it.
    pub note: String,
    /// The accounts on other services their profile shows.
    pub connections: Vec<ProfileConnection>,
    /// The widgets on their Discord board.
    pub widgets: Vec<ProfileWidget>,
    /// Where their Discord wishlist is, if they have one that's said.
    pub wishlist_place: Option<WishlistPlace>,
    /// Their Discord wishlist, as far as it's been asked for.
    pub wishlist: Wishlist,
    /// Their board's games and applications were asked after, and came.
    pub board_asked: bool,
    pub board_named: bool,
    /// What they did lately, once asked for.
    pub recent: Vec<RecentActivity>,
    pub recent_asked: bool,
    /// Discord's answer to it came, even an empty or failed one.
    pub recent_came: bool,
}

/// One picture of a profile frame; see Discord's profile `FrameLayer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileFrameLayer {
    pub src: String,
    pub kind: String,
    pub anchor: String,
    pub front: bool,
}

/// A past thing on someone's Activity tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentActivity {
    pub title: String,
    pub subtitle: String,
    pub picture: Option<String>,
    pub music: bool,
    /// When it ended, in Unix milliseconds.
    pub at: Option<u64>,
    /// A game played, and how many days in a row, "13x Streak".
    pub game: bool,
    pub streak: Option<u32>,
}

/// A widget on a Discord board.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileWidget {
    pub title: String,
    /// The application it shows, whose name is its title once it's asked.
    pub application: Option<String>,
    pub games: Vec<ProfileGame>,
    /// It lists games, rather than something shown only in Discord.
    pub lists_games: bool,
    /// What its application shows, once it's asked and if it says.
    pub card: Option<Box<GameCard>>,
}

/// A game on a widget.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileGame {
    pub id: String,
    pub name: String,
    /// The address of its picture.
    pub icon: Option<String>,
    /// What they said about it.
    pub comment: Option<String>,
    /// How they play it, in Discord's words: `intermediate`, `obsessed`.
    pub tags: Vec<String>,
}

/// Where a Discord wishlist is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WishlistPlace {
    pub id: String,
    /// Only its owner may see it.
    pub private: bool,
}

/// An item on a Discord wishlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WishlistItem {
    pub name: String,
    /// The address of its picture, for those that have one.
    pub picture: Option<String>,
}

/// A Discord wishlist, as far as Icebreak has asked for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Wishlist {
    /// Nobody opened it yet.
    #[default]
    Unasked,
    /// Discord is being asked.
    Loading,
    Loaded(Vec<WishlistItem>),
    /// Discord won't show it to this account.
    Hidden,
    /// Discord didn't answer or wasn't understood.
    Failed,
}

/// An account on another service on a profile, such as Steam.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileConnection {
    /// The service: `steam`, `twitch`, `github`.
    pub kind: String,
    pub name: String,
    pub verified: bool,
    /// Where the account is, when it can be opened.
    pub url: Option<String>,
    /// When the account was made, as a date, when the service says.
    pub since: Option<String>,
}

/// A badge on a profile, such as HypeSquad Bravery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileBadge {
    /// What it says on hover.
    pub description: String,
    /// The address of its picture; see [`MediaCommand::Pictures`].
    pub icon: String,
    /// Where a click on it goes, when it goes anywhere.
    pub link: Option<String>,
    /// What its tooltip shows when it levels up.
    pub level: Option<ProfileBadgeLevel>,
}

/// The level a badge has reached, as its tooltip shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileBadgeLevel {
    /// The kind of badge, above the level's name.
    pub kind: Option<String>,
    /// The level's name.
    pub title: String,
    /// How far along they are.
    pub progress: String,
    /// The address of the large picture of the level.
    pub picture: String,
}

/// A server a profile's person shares with this account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileServer {
    /// As in [`ChatServer::id`].
    pub id: String,
    pub name: String,
    /// The addresses of its icon and banner; see [`MediaCommand::Pictures`].
    pub icon: Option<String>,
    pub banner: Option<String>,
    /// How many members it has, when known, and channels this account sees.
    pub members: Option<u64>,
    pub channels: usize,
    /// The person's nickname there, when they set one.
    pub nick: Option<String>,
}

/// A friend a profile's person shares with this account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileFriend {
    /// Their Discord user id.
    pub id: String,
    pub name: String,
    /// The address of their avatar; see [`MediaCommand::Pictures`].
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileRole {
    /// Its id, which a plugin's role menu row names; the name where roles
    /// have no ids.
    pub id: String,
    pub name: String,
    /// Its RGB colour, for a coloured Discord role.
    pub color: Option<u32>,
}
