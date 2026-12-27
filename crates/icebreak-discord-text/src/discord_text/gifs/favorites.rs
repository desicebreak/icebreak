use super::*;
use icebreak_discord_proto::gifs::favorite_key;

/// A message's picture as a GIF to keep among the favourites, as Discord's
/// client offers it on any picture that moves: by the address it was linked
/// by, a GIF's page or the picture's own, or an attached file's address.
pub(crate) fn favorite_gif(
    attachment: &icebreak_discord_proto::message::Attachment,
) -> Option<Gif> {
    // Messages kept before Icebreak knew what moves have the name to go by.
    let moves = attachment.animated
        || attachment.link_url.is_some()
        || attachment.name.to_lowercase().ends_with(".gif");
    if !attachment.image || !moves {
        return None;
    }
    let (width, height) = attachment.dimensions.unwrap_or_default();
    let url = attachment.link_url.as_deref().unwrap_or(&attachment.url);
    Some(Gif {
        id: None,
        url: favorite_key(url),
        src: favorite_key(&attachment.url),
        gif_src: String::new(),
        width,
        height,
    })
}

/// The favourites another client changed, as Icebreak shows them.
pub(in super::super) fn favorites(
    favorites: &[icebreak_discord_proto::gifs::Favorite],
) -> Vec<FavoriteGif> {
    favorites.iter().cloned().map(favorite).collect()
}

pub(super) fn gif(gif: icebreak_discord_proto::gifs::Gif) -> Gif {
    Gif {
        id: gif.id,
        url: gif.url,
        src: gif.src,
        gif_src: gif.gif_src,
        width: gif.width,
        height: gif.height,
    }
}

pub(super) fn favorite(favorite: icebreak_discord_proto::gifs::Favorite) -> FavoriteGif {
    FavoriteGif {
        url: favorite.url,
        // Discord's clients sign it again now and then, and the picture is
        // kept, held and shown by its address.
        src: favorite_key(&favorite.src),
        video: favorite.video,
        width: favorite.width,
        height: favorite.height,
        order: favorite.order,
    }
}
