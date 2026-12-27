//! GIFs as Discord's picker finds them, and the account's favourites.
//!
//! Discord asks its GIF provider, Klipy now, through `/gifs/*`: trending
//! categories for the picker's home, a search, and terms to suggest when a
//! search finds little. Each GIF comes in the format asked for; Icebreak asks for
//! `tinywebp`, as Discord's Linux client does, which its picture decoder
//! animates. Favourites live in the second settings protobuf,
//! `FrecencyUserSettings.favorite_gifs`, keyed by the GIF's page address.

use base64::Engine;
use serde_json::Value;

use crate::settings::{Field, VARINT, fields, put_bytes, put_varint};

/// The format the picker asks for: small animated WebP.
pub const MEDIA_FORMAT: &str = "tinywebp";
/// The language of category names and suggestions.
pub const LOCALE: &str = "en-US";

/// Where GIFs' pictures come from, which Discord's client loads directly.
pub const HOSTS: [&str; 6] = [
    "media.tenor.com",
    "media.tenor.co",
    "c.tenor.com",
    "static.klipy.com",
    "media.giphy.com",
    "i.giphy.com",
];

/// Whether `url` is a GIF provider's picture, which Icebreak may download.
pub fn provider_media(url: &str) -> bool {
    let host = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or_default();
    HOSTS.contains(&host)
        || host
            .strip_prefix("media")
            .and_then(|rest| rest.strip_suffix(".giphy.com"))
            .is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit()))
}

/// Tenor's small MP4 of the GIF whose picture is `url`, which Tenor names
/// by the GIF's id and a code for the format: `AAAP1` the small MP4, 320px
/// wide, where `AAAAC` is the full GIF. Measured on Tenor's GIFs, it took
/// 106 KB at the median, to the full GIF's few megabytes.
pub fn small_video(url: &str) -> Option<String> {
    const SMALL_VIDEO: &str = "AAAP1";
    let (folder, file) = url
        .strip_prefix("https://media.tenor.com/")?
        .split_once('/')?;
    let id = folder.get(..folder.len().checked_sub(SMALL_VIDEO.len())?)?;
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    (!id.is_empty() && folder != format!("{id}{SMALL_VIDEO}") && !name.contains('/'))
        .then(|| format!("https://media.tenor.com/{id}{SMALL_VIDEO}/{name}.mp4"))
}

/// How wide the GIFs kept of the favourites are: sharp on the picker's widest
/// tile, and as wide as Tenor's small MP4.
pub const KEPT_WIDTH: u32 = 320;

/// The picture at `url` made [`KEPT_WIDTH`] wide by Discord's media proxy, as
/// an animated WebP: a fraction of a full-size GIF. Only what the proxy
/// serves, and no video, of which it makes a still.
pub fn resized(url: &str) -> Option<String> {
    let (host, rest) = url.strip_prefix("https://")?.split_once('/')?;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let host = match host {
        // The CDN keeps attachments as they were sent.
        "cdn.discordapp.com" if path.starts_with("attachments/") => "media.discordapp.net",
        "media.discordapp.net" => host,
        _ if host.starts_with("images-ext-") && host.ends_with(".discordapp.net") => host,
        _ => return None,
    };
    if path.ends_with(".mp4") || path.ends_with(".webm") {
        return None;
    }
    let mut asked: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair.split('=').next().unwrap_or_default();
            !matches!(
                name,
                "" | "width" | "height" | "quality" | "size" | "format" | "animated"
            )
        })
        .collect();
    let width = format!("width={KEPT_WIDTH}");
    asked.extend(["animated=true", "format=webp", &width]);
    Some(format!("https://{host}/{path}?{}", asked.join("&")))
}

/// Whether `url` is a file's attached to a message, which Discord serves only
/// with a signature that runs out.
pub fn attached(url: &str) -> bool {
    [
        "https://cdn.discordapp.com/",
        "https://media.discordapp.net/",
    ]
    .iter()
    .filter_map(|host| url.strip_prefix(host))
    .any(|path| path.starts_with("attachments/") || path.starts_with("ephemeral-attachments/"))
}

/// `url` with the signature `fresh`, the same file's address signed again,
/// carries: what else `url` asks for, such as a size, stays.
pub fn signed_as(url: &str, fresh: &str) -> Option<String> {
    const SIGNATURE: [&str; 3] = ["ex", "is", "hm"];
    let is_signature = |pair: &&str| {
        let name = pair.split_once('=').map_or(*pair, |(name, _)| name);
        SIGNATURE.contains(&name)
    };
    let signature: Vec<&str> = fresh
        .split_once('?')?
        .1
        .split('&')
        .filter(is_signature)
        .collect();
    if signature.is_empty() {
        return None;
    }
    let (file, query) = url.split_once('?').unwrap_or((url, ""));
    let rest = query
        .split('&')
        .filter(|pair| !pair.is_empty() && !is_signature(pair));
    let query: Vec<&str> = signature.iter().copied().chain(rest).collect();
    Some(format!("{file}?{}", query.join("&")))
}

/// A GIF the provider found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gif {
    /// The provider's id, which `/gifs/select` reports a pick by.
    pub id: Option<String>,
    /// Its page, which a message sends and favourites are keyed by.
    pub url: String,
    /// Its picture in the format asked for.
    pub src: String,
    /// The same as a `.gif`.
    pub gif_src: String,
    pub width: u32,
    pub height: u32,
}

impl Gif {
    pub fn parse(value: &Value) -> Option<Self> {
        let text = |key: &str| value[key].as_str().map(https).unwrap_or_default();
        let url = value["url"].as_str()?.to_owned();
        let src = text("src");
        if src.is_empty() {
            return None;
        }
        Some(Self {
            id: match &value["id"] {
                Value::String(id) => Some(id.clone()),
                Value::Number(id) => Some(id.to_string()),
                _ => None,
            },
            url,
            src,
            gif_src: text("gif_src"),
            width: dimension(&value["width"]),
            height: dimension(&value["height"]),
        })
    }
}

/// A trending search term, with a GIF of it for its tile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub name: String,
    pub src: String,
}

/// The picker's home: trending terms, and a GIF for its "Trending GIFs" tile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trending {
    pub categories: Vec<Category>,
    pub preview: Option<Gif>,
}

impl Trending {
    pub fn parse(value: &Value) -> Self {
        Self {
            categories: value["categories"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|category| {
                    Some(Category {
                        name: category["name"].as_str()?.to_owned(),
                        src: https(category["src"].as_str()?),
                    })
                })
                .collect(),
            preview: value["gifs"]
                .as_array()
                .and_then(|gifs| gifs.first())
                .and_then(Gif::parse),
        }
    }
}

pub fn parse_list(value: &Value) -> Vec<Gif> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Gif::parse)
        .collect()
}

fn dimension(value: &Value) -> u32 {
    value
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

/// An address the provider gave without its scheme, `//media...`, with it.
fn https(url: &str) -> String {
    match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_owned(),
    }
}

/// A favourite GIF, as the settings keep it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Favorite {
    /// Its page, the key.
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

/// `url` as Discord's client keys a favourite by: an attached file's address
/// on Discord's CDN or media proxy without `ex`, `is` and `hm`, which sign it
/// for a while, and any other address as it is.
pub fn favorite_key(url: &str) -> String {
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
fn discord_host(host: &str, known: &str) -> bool {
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

/// Gives the pictures of `favorites`, read by [`favorite_key`], the addresses
/// they have in `given`, Discord's list: a list written back changes nothing
/// it wasn't meant to.
pub fn restore_signatures(favorites: &mut [Favorite], given: &[Favorite]) {
    let given: std::collections::HashMap<&str, &str> = given
        .iter()
        .map(|given| (given.url.as_str(), given.src.as_str()))
        .collect();
    for favorite in favorites {
        if let Some(src) = given.get(favorite.url.as_str())
            && favorite_key(src) == favorite.src
        {
            favorite.src = (*src).to_owned();
        }
    }
}

/// `FrecencyUserSettings.favorite_gifs`, a `FavoriteGIFs`: its `gifs`, a
/// map from page address to `FavoriteGIF`, and `hide_tooltip`.
const FAVORITE_GIFS: u64 = 2;
const GIFS: u64 = 1;
const HIDE_TOOLTIP: u64 = 2;
/// A map entry's key and value.
const KEY: u64 = 1;
const VALUE: u64 = 2;
/// `FavoriteGIF`'s fields; `format` is 1 for an image and 2 for a video.
const FORMAT: u64 = 1;
const SRC: u64 = 2;
const WIDTH: u64 = 3;
const HEIGHT: u64 = 4;
const ORDER: u64 = 5;
const VIDEO: u64 = 2;

/// The favourites in base64 `FrecencyUserSettings`, as GET
/// `/users/@me/settings-proto/2` or USER_SETTINGS_PROTO_UPDATE carries them;
/// `None` when they don't say, as a partial update may not.
pub fn read_favorites(encoded: &str) -> Option<Vec<Favorite>> {
    let data = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    let favorites = fields(&data).find_map(|(number, value)| match value {
        Field::Bytes(bytes) if number == FAVORITE_GIFS => Some(bytes),
        _ => None,
    })?;
    let mut read = Vec::new();
    for (number, value) in fields(favorites) {
        let (GIFS, Field::Bytes(entry)) = (number, value) else {
            continue;
        };
        let mut favorite = Favorite::default();
        for (number, value) in fields(entry) {
            match (number, value) {
                (KEY, Field::Bytes(key)) => favorite.url = String::from_utf8_lossy(key).into(),
                (VALUE, Field::Bytes(gif)) => {
                    for (number, value) in fields(gif) {
                        match (number, value) {
                            (FORMAT, Field::Varint(format)) => favorite.video = format == VIDEO,
                            (SRC, Field::Bytes(src)) => {
                                favorite.src = String::from_utf8_lossy(src).into();
                            }
                            (WIDTH, Field::Varint(width)) => favorite.width = width as u32,
                            (HEIGHT, Field::Varint(height)) => favorite.height = height as u32,
                            (ORDER, Field::Varint(order)) => favorite.order = order as u32,
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        if !favorite.url.is_empty() {
            read.push(favorite);
        }
    }
    Some(read)
}

/// The favourites as base64 `FrecencyUserSettings` holding only them, which
/// a PATCH of `/users/@me/settings-proto/2` puts in place of the old. The
/// tooltip that explains them hides once there are more than two, as
/// Discord's client hides it.
pub fn write_favorites(favorites: &[Favorite]) -> String {
    let mut message = Vec::new();
    for favorite in favorites {
        let mut gif = Vec::new();
        put_varint(&mut gif, FORMAT << 3 | VARINT);
        put_varint(&mut gif, if favorite.video { VIDEO } else { 1 });
        put_bytes(&mut gif, SRC, favorite.src.as_bytes());
        for (number, value) in [
            (WIDTH, favorite.width),
            (HEIGHT, favorite.height),
            (ORDER, favorite.order),
        ] {
            put_varint(&mut gif, number << 3 | VARINT);
            put_varint(&mut gif, u64::from(value));
        }
        let mut entry = Vec::new();
        put_bytes(&mut entry, KEY, favorite.url.as_bytes());
        put_bytes(&mut entry, VALUE, &gif);
        put_bytes(&mut message, GIFS, &entry);
    }
    if favorites.len() > 2 {
        put_varint(&mut message, HIDE_TOOLTIP << 3 | VARINT);
        put_varint(&mut message, 1);
    }
    let mut settings = Vec::new();
    put_bytes(&mut settings, FAVORITE_GIFS, &message);
    base64::engine::general_purpose::STANDARD.encode(settings)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn a_new_signature_keeps_the_size_asked_for() {
        let file = "https://media.discordapp.net/attachments/1/2/a.png";
        assert_eq!(
            super::signed_as(
                &format!("{file}?ex=1&is=2&hm=3&format=webp&width=550"),
                "https://cdn.discordapp.com/attachments/1/2/a.png?ex=7&is=8&hm=9&",
            ),
            Some(format!("{file}?ex=7&is=8&hm=9&format=webp&width=550"))
        );
        assert_eq!(super::signed_as(file, file), None, "nothing new in it");
    }

    #[test]
    fn finds_tenors_small_video_of_a_gif() {
        assert_eq!(
            super::small_video("https://media.tenor.com/4ktqlaDob2wAAAAC/bowing-thank-you.gif")
                .as_deref(),
            Some("https://media.tenor.com/4ktqlaDob2wAAAP1/bowing-thank-you.mp4")
        );
        // Already the small video, or not Tenor's.
        assert_eq!(
            super::small_video("https://media.tenor.com/4ktqlaDob2wAAAP1/bowing-thank-you.mp4"),
            None
        );
        assert_eq!(
            super::small_video("https://static.klipy.com/ii/a/b/c.gif"),
            None
        );
        assert_eq!(
            super::small_video("https://media.tenor.com/AAAAC/x.gif"),
            None
        );
    }

    use super::*;

    #[test]
    fn favorites_go_and_come_back_as_discords_settings_keep_them() {
        let favorites = vec![
            Favorite {
                url: "https://klipy.com/gifs/cat".into(),
                src: "https://static.klipy.com/cat.gif".into(),
                video: false,
                width: 220,
                height: 124,
                order: 1,
            },
            Favorite {
                url: "https://klipy.com/gifs/dog".into(),
                src: "https://static.klipy.com/dog.mp4".into(),
                video: true,
                width: 220,
                height: 220,
                order: 2,
            },
        ];
        assert_eq!(
            read_favorites(&write_favorites(&favorites)).as_deref(),
            Some(&favorites[..])
        );
        // Settings without favourites don't say.
        assert_eq!(read_favorites(""), None);
    }

    #[test]
    fn a_list_written_back_keeps_the_signatures_discord_gave() {
        let favorite = |url: &str, src: &str| Favorite {
            url: url.into(),
            src: src.into(),
            ..Favorite::default()
        };
        let file = "https://cdn.discordapp.com/attachments/1/2/a.gif";
        let given = [
            favorite("a", &format!("{file}?ex=1&is=2&hm=3")),
            favorite("b", "https://static.klipy.com/b.webp"),
            favorite("c", "https://static.klipy.com/old.webp"),
        ];
        let mut favorites = vec![
            favorite("a", &favorite_key(&given[0].src)),
            favorite("b", &given[1].src),
            favorite("c", "https://static.klipy.com/new.webp"),
            favorite("d", file),
        ];
        assert_eq!(favorites[0].src, file);
        restore_signatures(&mut favorites, &given);
        let restored: Vec<&str> = favorites.iter().map(|one| one.src.as_str()).collect();
        let new = "https://static.klipy.com/new.webp";
        assert_eq!(restored, [&given[0].src, &given[1].src, new, file]);
    }

    #[test]
    fn asks_discords_proxy_for_a_small_moving_picture() {
        let small = "animated=true&format=webp&width=320";
        let external = "https://images-ext-1.discordapp.net/external/x/https/example.com/a.gif";
        assert_eq!(resized(external), Some(format!("{external}?{small}")));
        // An attachment keeps its signature, and comes from the proxy.
        assert_eq!(
            resized("https://cdn.discordapp.com/attachments/1/2/a.gif?ex=1&is=2&hm=3&width=40&"),
            Some(format!(
                "https://media.discordapp.net/attachments/1/2/a.gif?ex=1&is=2&hm=3&{small}"
            ))
        );
        for other in [
            "https://images-ext-1.discordapp.net/external/x/https/media.tenor.com/a.mp4",
            "https://static.klipy.com/a.webp",
            "https://cdn.discordapp.com/emojis/1.gif",
        ] {
            assert_eq!(resized(other), None);
        }
        assert!(attached(
            "https://media.discordapp.net/attachments/1/2/a.gif"
        ));
        assert!(!attached(external));
    }

    #[test]
    fn reads_trending_and_finds_only_providers_pictures() {
        let trending = Trending::parse(&json!({
            "categories": [{"name": "happy", "src": "//static.klipy.com/happy.webp"}],
            "gifs": [{"id": 1, "url": "https://klipy.com/gifs/a", "src": "https://static.klipy.com/a.webp", "width": 10, "height": 20}],
        }));
        assert_eq!(
            trending.categories[0].src,
            "https://static.klipy.com/happy.webp"
        );
        assert_eq!(trending.preview.unwrap().id.as_deref(), Some("1"));
        assert!(provider_media("https://static.klipy.com/a.webp"));
        assert!(provider_media("https://media2.giphy.com/media/x/giphy.gif"));
        assert!(!provider_media("https://example.com/a.gif"));
        assert!(!provider_media("http://static.klipy.com/a.webp"));
    }
}
