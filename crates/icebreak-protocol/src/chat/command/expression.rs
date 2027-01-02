//! What the UI asks for expressions: GIFs, sticker packs, favourites, the
//! places used, and the soundboard's catalogue and volume.

use super::*;

/// What the UI asks for GIFs, stickers, emoji favourites and sounds.
#[derive(Clone)]
pub enum ExpressionCommand {
    /// The GIF picker's home: trending terms with a GIF each, and a GIF for
    /// "Trending GIFs"; [`ExpressionEvent::GifCategories`] follows, and an
    /// [`ExpressionEvent::GifPicture`] of each, to fit [`GIF_CARD`], where
    /// the picker holds them.
    GifCategories,
    /// Fetches every favourite GIF at these addresses to the disk, the first
    /// first. The list is the whole set: what's kept of a GIF no longer
    /// favourited goes. Those in `decode` are decoded as well, to fit
    /// [`GIF_TILE`], each an [`ExpressionEvent::GifPicture`].
    PrefetchFavorites {
        urls: Vec<String>,
        decode: HashSet<String>,
    },
    /// GIFs for a search, or with `None` those trending; [`ExpressionEvent::Gifs`]
    /// follows.
    Gifs(Option<String>),
    /// Terms to search for instead of one; [`ExpressionEvent::GifSuggestions`] follows.
    GifSuggestions(String),
    /// Tell Discord's GIF provider a search for `query` led to the GIF `id`.
    GifPicked { id: String, query: String },
    /// Fetch the account's favourite GIFs; [`ExpressionEvent::FavoriteGifs`] follows,
    /// after [`ExpressionEvent::DiscordEmojis`], from the same settings.
    FavoriteGifs,
    /// Fetch which servers and channels the account used, and when, as
    /// Discord's clients count them; [`ExpressionEvent::PlacesUsed`] follows.
    PlacesUsed,
    /// Keep these as the account's favourite GIFs, in place of the old.
    SetFavoriteGifs(Vec<FavoriteGif>),
    /// Keep these as the account's favourite emoji, in place of the old: each
    /// a custom emoji's id or a Unicode emoji's Discord name.
    SetFavoriteEmojis(Vec<String>),
    /// Keep these as the account's favourite stickers, in place of the old,
    /// by id.
    SetFavoriteStickers(Vec<String>),
    /// Download a GIF's picture and decode it to fit `width` by `height`;
    /// [`ExpressionEvent::GifPicture`] follows. A favourite's comes from a thumbnail
    /// kept on disk, made the first time.
    GifPicture {
        url: String,
        width: u32,
        height: u32,
        favorite: bool,
        /// The higher this is the sooner it goes, also while it waits.
        urgency: std::sync::Arc<std::sync::atomic::AtomicU64>,
        cancelled: tokio::sync::watch::Receiver<bool>,
    },
    /// Discord's default sticker packs, as its own client offers them;
    /// [`ExpressionEvent::StickerPacks`] follows, and [`ExpressionEvent::KeptStickerPacks`] first
    /// when Icebreak kept them.
    StickerPacks,
    /// Post sticker `id` in `room` as a message of its own, as Discord's
    /// client does, as a reply to timeline item `reply` when the composer
    /// replies to one (`quiet_reply`: without notifying its author); the
    /// gateway shows it.
    SendSticker {
        room: String,
        id: String,
        reply: Option<String>,
        quiet_reply: bool,
    },
    /// Set how loud the soundboard plays, as Discord keeps it, from 0 to
    /// 100; [`ExpressionEvent::SoundboardVolumeSet`] follows.
    SoundboardVolume(f32),
    /// List every sound the account may join calls with;
    /// [`ExpressionEvent::SoundCatalog`] follows.
    SoundCatalog,
    /// The custom emoji used most in the Discord server `server`, for the
    /// picker's "Top Emojis"; [`ExpressionEvent::TopEmojis`] follows.
    TopEmojis { server: String },
    /// Set the sound that plays as the account joins a voice channel of
    /// `server`, or of every server without one of its own, or take it
    /// away; `sound` is its id and its own server's, none for Discord's
    /// own. [`ExpressionEvent::JoinSoundSet`] follows.
    SetJoinSound {
        server: Option<String>,
        sound: Option<(String, Option<String>)>,
    },
}
