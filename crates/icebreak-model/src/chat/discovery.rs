/// A GIF Discord's picker found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gif {
    /// The provider's id, which a pick is reported by.
    pub id: Option<String>,
    /// Its page, which a message sends and favourites are kept by.
    pub url: String,
    /// Its picture.
    pub src: String,
    /// The same picture as a `.gif`.
    pub gif_src: String,
    pub width: u32,
    pub height: u32,
}

/// A trending search term in the GIF picker, with a GIF of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GifCategory {
    pub name: String,
    pub src: String,
}

/// Whether the pickers hold their pictures decoded from the start, every
/// favourite GIF, emoji and sticker, so that nothing is seen loading. A phone
/// has less memory, and reads them from the disk as they come near.
pub const HOLDS_EXPRESSIONS: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// The size the GIF picker holds a favourite at, to fill a column. The ones
/// near the screen are decoded again where their tiles take more pixels.
pub const GIF_TILE: (u32, u32) = (240, 480);

/// The size a trending term's picture is decoded at, which its card crops.
pub const GIF_CARD: (u32, u32) = if HOLDS_EXPRESSIONS {
    (460, 460)
} else {
    (230, 230)
};

/// The size the sticker picker's tiles download a sticker's picture at.
pub const STICKER_TILE_SIZE: u32 = 96;

/// The most stickers an account keeps among its favourites, as Discord's
/// client allows.
pub const MOST_FAVORITE_STICKERS: usize = 250;

/// A server's own stickers, by its id.
#[derive(Clone, Debug, Default)]
pub struct ServerStickers {
    /// The server's own id, as its network writes it.
    pub id: String,
    pub name: String,
    pub stickers: Vec<Sticker>,
}

/// A sticker the sticker picker offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sticker {
    pub id: String,
    pub name: String,
    /// Discord's `format_type`: 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    pub format: u64,
    /// Its picture's address, at the size the picker's tiles show it.
    pub picture: String,
    /// This account may use it where it is looking: another server's sticker
    /// or Discord's own needs Nitro, which the picker marks with a lock.
    pub usable: bool,
    /// What its search matches besides the name: a server sticker's related
    /// emoji's name. A pack sticker's keywords are kept too, which Discord's
    /// search doesn't match.
    pub tags: String,
}

/// Stickers the picker lists under one heading: a server's own, or one of
/// Discord's default packs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickerCollection {
    /// The pack's id, or a server's for its own stickers.
    pub id: String,
    pub name: String,
    pub stickers: Vec<Sticker>,
    /// A pack's cover sticker's id, whose picture is the pack's on the rail.
    pub cover: String,
}

/// How often a Discord server or channel was used: in all, and when lately,
/// in Unix milliseconds, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceUses {
    pub total: u32,
    pub recent: Vec<u64>,
}

/// The Discord account's favourite emoji and the emoji it uses, as all its
/// clients share them: each a custom emoji's id or a Unicode emoji's Discord
/// name, such as `skull_crossbones`; `None` for one not known, or in an update,
/// not changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscordEmojis {
    /// In the order the account favourited them.
    pub favorites: Option<Vec<String>>,
    pub used: Option<Vec<(String, PlaceUses)>>,
    /// Those it reacts with, which its clients count apart.
    pub reactions: Option<Vec<(String, PlaceUses)>>,
    /// The favourite stickers' ids, in the order the account favourited them.
    pub sticker_favorites: Option<Vec<String>>,
    /// The stickers it uses, by id.
    pub stickers_used: Option<Vec<(String, PlaceUses)>>,
}

/// A favourite GIF, as Discord's settings keep it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FavoriteGif {
    /// Its page, by which it's kept.
    pub url: String,
    /// The picture shown for it.
    pub src: String,
    /// The picture is a video rather than an image.
    pub video: bool,
    pub width: u32,
    pub height: u32,
    /// When it was added: one more than the newest before it.
    pub order: u32,
}

impl FavoriteGif {
    /// `gif` as a favourite after those `kept`, as Discord's client adds
    /// one: a video keeps its `.gif` instead, which every client shows.
    pub fn of(gif: &Gif, kept: &[Self]) -> Self {
        let video_src = gif.src.ends_with(".mp4") || gif.src.ends_with(".webm");
        let src = if video_src && !gif.gif_src.is_empty() && gif.gif_src != gif.src {
            gif.gif_src.clone()
        } else {
            gif.src.clone()
        };
        let image = [".webp", ".avif", ".gif"]
            .iter()
            .any(|extension| src.ends_with(extension));
        Self {
            url: gif.url.clone(),
            video: !image && video_src,
            src,
            width: gif.width,
            height: gif.height,
            order: kept.iter().map(|kept| kept.order).max().unwrap_or(0) + 1,
        }
    }
}

/// A public server shown on Discord's Server Discovery screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoverableServer {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub splash: Option<String>,
    pub members: u64,
    pub online: u64,
    pub vanity_url: Option<String>,
    pub verified: bool,
    pub partnered: bool,
}

/// One page of Server Discovery results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryPage {
    pub guilds: Vec<DiscoverableServer>,
    pub total: u64,
}

/// What an invite to a Discord server shows before joining by it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvitePreview {
    pub code: String,
    /// The server, by its server id, its name and the address of its icon.
    pub server: String,
    pub name: String,
    pub icon: Option<String>,
    /// The channel joining lands in, by its room id, its name, Discord's
    /// type of it, which joining names, and whether it's a voice channel.
    pub room: String,
    pub channel: String,
    pub channel_type: u64,
    pub voice: bool,
    /// How many members the server has, and how many are online, when
    /// Discord counts them.
    pub members: Option<u64>,
    pub online: Option<u64>,
}

/// What the card of a Discord server's emoji shows of it beyond the name and
/// icon Icebreak already has, as `GET /guilds/{guild.id}/preview` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerPreview {
    /// How many of its members are online, when Discord counts them.
    pub online: Option<u64>,
    /// Discover lists it, as the features it lists say.
    pub discoverable: bool,
}

/// What a server tag's card shows of the server it's from, as `GET
/// /guilds/{guild.id}/profile` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagServer {
    pub name: String,
    /// The address of its icon, when it has one.
    pub icon: Option<String>,
    /// What it says of itself; empty without it.
    pub description: String,
    /// How many members it has, and how many are online, when Discord
    /// counts them.
    pub members: Option<u64>,
    pub online: Option<u64>,
    /// When it was made, from its id, in Unix milliseconds.
    pub created_ms: u64,
    /// The picture across its card's top, when it has one, and its accent
    /// colour, which fills the top without one.
    pub banner: Option<String>,
    pub color: Option<u32>,
    /// The words it describes itself with, each with its emoji, if any.
    pub traits: Vec<(String, String)>,
}

/// What Discord answered for a server tag's card: the server's profile, none
/// for a server that shows it only to its members, or why it failed.
pub type TagServerAnswer = Result<Option<TagServer>, String>;

/// A Discord server joined by an invite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedServer {
    /// The server, by its server id, and the channel the invite lands in,
    /// by its room id.
    pub server: String,
    pub room: String,
    /// Whether the server asks new members to fill in its form, such as
    /// accepting its rules, before they may talk.
    pub form: bool,
}
