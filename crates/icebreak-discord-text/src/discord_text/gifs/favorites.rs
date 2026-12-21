use super::*;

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

/// `url` as Discord's client keys a favourite by: an attached file's address
/// on Discord's CDN or media proxy without `ex`, `is` and `hm`, which sign it
/// for a while, and any other address as it is.
pub(super) fn favorite_key(url: &str) -> String {
    let attached = url
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .is_some_and(|(host, path)| {
            ["cdn.discordapp.com", "media.discordapp.net"]
                .iter()
                .any(|known| discord_host(host, known))
                && ["attachments/", "ephemeral-attachments/"]
                    .iter()
                    .any(|kept| path.starts_with(kept))
        });
    let Some((path, query)) = url.split_once('?').filter(|_| attached) else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| !matches!(pair.split('=').next(), Some("" | "ex" | "is" | "hm")))
        .collect();
    if kept.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", kept.join("&"))
    }
}

/// Whether `host` is `known` as Discord's client matches it: itself, a name
/// under it, or a numbered sibling such as `cdn-2.discordapp.com`.
pub(super) fn discord_host(host: &str, known: &str) -> bool {
    if host == known
        || host
            .strip_suffix(known)
            .is_some_and(|start| start.ends_with('.'))
    {
        return true;
    }
    let (Some((label, domain)), Some((known_label, known_domain))) =
        (host.split_once('.'), known.split_once('.'))
    else {
        return false;
    };
    domain == known_domain
        && label
            .strip_prefix(known_label)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|rest| !rest.is_empty())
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
        src: favorite.src,
        video: favorite.video,
        width: favorite.width,
        height: favorite.height,
        order: favorite.order,
    }
}
