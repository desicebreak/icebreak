//! What a network says of expressions: GIFs, emoji, stickers and sounds.

use super::*;

/// What a network says of GIFs, emoji, stickers and sounds, in answer to an
/// [`ExpressionCommand`] or as another client changes them.
pub enum ExpressionEvent {
    /// The GIF picker's home, or why it couldn't load.
    GifCategories(Result<(Vec<GifCategory>, Option<Gif>), String>),
    /// GIFs for a search, or with `None` those trending, or why not.
    Gifs {
        query: Option<String>,
        result: Result<Vec<Gif>, String>,
    },
    GifSuggestions {
        query: String,
        terms: Vec<String>,
    },
    /// The account's favourite GIFs, all of them, as fetched or as another
    /// client changed them; or why they couldn't be fetched.
    FavoriteGifs(Result<Vec<FavoriteGif>, String>),
    /// The favourite GIFs as Icebreak last saw them, to show until Discord's
    /// come.
    KeptFavoriteGifs(Vec<FavoriteGif>),
    /// The favourite GIFs that can't be had, by their pictures' addresses: gone
    /// from where they were, or refused. All of them, each time it changes.
    MissingFavoriteGifs(Vec<String>),
    /// The Discord servers and channels the account used, by id, as fetched
    /// or as another client counted them; or why they couldn't be fetched.
    PlacesUsed(Result<Vec<(String, PlaceUses)>, String>),
    /// The account's favourite emoji and the emoji it uses, as fetched or as
    /// another client changed them.
    DiscordEmojis(DiscordEmojis),
    /// A GIF's picture, or none when it failed.
    GifPicture {
        url: String,
        picture: Option<Arc<Picture>>,
    },
    /// Discord's default sticker packs, or why they couldn't be fetched.
    StickerPacks(Result<Vec<StickerCollection>, String>),
    /// The default sticker packs Icebreak kept, to show until Discord's come.
    KeptStickerPacks(Vec<StickerCollection>),
    /// A sticker was sent, or why it couldn't be.
    StickerSent {
        room: String,
        result: Result<(), String>,
    },
    /// Whether [`ExpressionCommand::SoundboardVolume`] changed it, or why not.
    SoundboardVolumeSet(Result<(), String>),
    /// [`ExpressionCommand::SoundCatalog`]'s sounds, in groups as the
    /// soundboard shows them, or why they didn't come.
    SoundCatalog(Result<Arc<[icebreak_model::voice::SoundGroup]>, String>),
    /// Whether [`ExpressionCommand::SetJoinSound`] changed it, or why not.
    JoinSoundSet(Result<(), String>),
    /// [`ExpressionCommand::TopEmojis`]'s emoji of `server`, by id, the most
    /// used first, or why they didn't come.
    TopEmojis {
        server: String,
        result: Result<Vec<String>, String>,
    },
}
