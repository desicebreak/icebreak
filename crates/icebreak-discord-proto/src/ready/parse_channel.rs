use super::*;

pub(super) fn parse_channel(channel: &Value) -> Option<Channel> {
    let obfuscated = obfuscated(channel);
    Some(Channel {
        channel_type: channel["type"]
            .as_u64()
            .and_then(|kind| u8::try_from(kind).ok()),
        id: channel["id"].as_str()?.to_owned(),
        name: shown_name(channel, obfuscated),
        position: channel["position"].as_i64().unwrap_or_default(),
        parent: channel["parent_id"].as_str().map(str::to_owned),
        topic: channel["topic"]
            .as_str()
            .filter(|topic| !obfuscated && *topic != HIDDEN_NAME && !topic.trim().is_empty())
            .map(Arc::from),
        obfuscated,
        overwrites: Arc::new(overwrites(channel)),
        announcement: channel["type"].as_u64() == Some(GUILD_ANNOUNCEMENT),
        stage: channel["type"].as_u64() == Some(GUILD_STAGE_VOICE),
        voice_limit: channel["user_limit"]
            .as_u64()
            .and_then(|limit| u8::try_from(limit).ok())
            .and_then(std::num::NonZeroU8::new)
            .filter(|_| !obfuscated && channel["type"].as_u64() == Some(GUILD_VOICE)),
        media: channel["type"].as_u64() == Some(GUILD_MEDIA),
        nsfw: channel["nsfw"].as_bool().unwrap_or(false),
        archive_after: channel["default_auto_archive_duration"]
            .as_u64()
            .and_then(|minutes| u16::try_from(minutes).ok())
            .unwrap_or_default(),
        forum: forum::parse(channel),
        slowmode: channel["rate_limit_per_user"]
            .as_u64()
            .and_then(|seconds| u32::try_from(seconds).ok())
            .unwrap_or_default(),
        ..Default::default()
    })
}

/// The name Discord shows for a user object: their display name, else their
/// username.
pub fn display_name(user: &Value) -> Option<&str> {
    user["global_name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or_else(|| user["username"].as_str())
}

/// Discord's CDN, or the test server.
pub fn cdn() -> &'static str {
    client::test_server().unwrap_or("https://cdn.discordapp.com")
}

/// Discord's media proxy, or the test server.
pub(crate) fn media() -> &'static str {
    client::test_server().unwrap_or("https://media.discordapp.net")
}

/// Discord's sticker formats besides PNG and APNG: a Lottie animation, which
/// is JSON, and a GIF.
pub const STICKER_LOTTIE: u64 = 3;

pub const STICKER_GIF: u64 = 4;

/// A sticker's picture at the size Discord shows it in a message. Animated
/// GIF stickers come from the media proxy; Lottie stickers are JSON from the
/// CDN.
pub fn sticker(id: &str, format: u64) -> String {
    sticker_at(id, format, crate::stickers::MESSAGE_SIZE)
}

/// Whether `url` is a sticker's, of any size, as [`sticker`] and
/// [`sticker_at`] make them: Discord's CDN's or its media proxy's.
pub fn is_sticker(url: &str) -> bool {
    [cdn(), media()].iter().any(|base| {
        url.strip_prefix(*base)
            .and_then(|path| path.strip_prefix("/stickers/"))
            .is_some()
    })
}

/// A sticker's picture at `size` pixels: the message shows it at 160, and
/// the picker's tiles at [`crate::stickers::TILE_SIZE`].
pub fn sticker_at(id: &str, format: u64, size: u32) -> String {
    match format {
        STICKER_GIF => format!("{}/stickers/{id}.gif?size={size}", media()),
        STICKER_LOTTIE => format!("{}/stickers/{id}.json", cdn()),
        _ => format!("{}/stickers/{id}.png?size={size}", cdn()),
    }
}

/// Whether `url` is a Lottie sticker's, as [`sticker`] makes them: the only
/// pictures that decode as Lottie.
pub fn lottie_sticker(url: &str) -> bool {
    url.strip_prefix(cdn())
        .and_then(|path| path.strip_prefix("/stickers/"))
        .and_then(|file| file.strip_suffix(".json"))
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
}

/// A custom emoji's picture, at `size` pixels at most: as WebP, the one format
/// Discord has every emoji in. One uploaded as WebP or AVIF has no other.
pub fn custom_emoji(id: &str, animated: bool, size: u32) -> String {
    let moves = if animated { "&animated=true" } else { "" };
    format!("{}/emojis/{id}.webp?size={size}{moves}", cdn())
}

/// The tag a server offers its members, from its `profile`, which a user
/// account's READY puts under its `properties`.
pub(super) fn offered_tag(guild: &Value) -> Option<crate::message::Tag> {
    let id = guild["id"]
        .as_str()
        .or_else(|| guild["properties"]["id"].as_str())?;
    let guild_id = id.parse().ok()?;
    let profile = match &guild["properties"]["profile"] {
        Value::Null => &guild["profile"],
        profile => profile,
    };
    let text = profile["tag"]
        .as_str()
        .map(str::trim)
        .filter(|tag| !tag.is_empty())?;
    Some(crate::message::Tag {
        text: text.into(),
        badge: profile["badge"]
            .as_str()
            .filter(|badge| !badge.is_empty())
            .map(|badge| guild_tag_badge(id, badge).into()),
        guild: Some(guild_id),
    })
}

/// The badge of a server's tag, which people wearing it show by their name.
/// Shown at 14px; this is sharp at twice that.
pub fn guild_tag_badge(guild: &str, hash: &str) -> String {
    format!("{}/clan-badges/{guild}/{hash}.png?size=32", cdn())
}

/// The picture of a profile badge, such as HypeSquad Bravery, by the icon
/// hash its profile gives.
pub fn badge_icon(hash: &str) -> String {
    format!("{}/badge-icons/{hash}.png", cdn())
}

/// Whether an address is one of Discord's own SVG assets, as the large pictures
/// of its badges are. Nothing anyone uploads is served from there.
pub fn is_asset_svg(url: &str) -> bool {
    url.ends_with(".svg")
        && url
            .strip_prefix(cdn())
            .is_some_and(|path| path.starts_with("/assets/content/"))
}

pub fn server_icon(guild: &str, hash: &str) -> String {
    format!("{}/icons/{guild}/{hash}.png?size={PICTURE_SIZE}", cdn())
}

/// A user's avatar. Without one, Discord shows one of its default avatars,
/// picked from the account's id.
pub fn avatar(user: &str, hash: Option<&str>) -> String {
    match hash {
        Some(hash) => format!("{}/avatars/{user}/{hash}.png?size={PICTURE_SIZE}", cdn()),
        None => {
            let index = user.parse::<u64>().map_or(0, |id| (id >> 22) % 6);
            format!("{}/embed/avatars/{index}.png", cdn())
        }
    }
}

/// A role's picture, at twice the size a member list draws it.
pub fn role_icon(role: &str, hash: &str) -> String {
    format!("{}/role-icons/{role}/{hash}.png?size=64", cdn())
}

/// A profile or server banner, at the profile card's widest.
pub fn banner(user: &str, hash: &str) -> String {
    format!("{}/banners/{user}/{hash}.png?size=600", cdn())
}

/// A server's invite background, at the width its settings show it.
pub fn splash(guild: &str, hash: &str) -> String {
    format!("{}/splashes/{guild}/{hash}.png?size=600", cdn())
}

/// An application's icon, as authorizing it shows it.
pub fn application_icon(application: &str, hash: &str) -> String {
    format!(
        "{}/app-icons/{application}/{hash}.png?size={PICTURE_SIZE}",
        cdn()
    )
}

/// The banner a member set for one server.
pub fn member_banner(guild: &str, user: &str, hash: &str) -> String {
    format!(
        "{}/guilds/{guild}/users/{user}/banners/{hash}.png?size=600",
        cdn()
    )
}

/// The avatar a member set for one server, which Discord shows there instead.
pub fn member_avatar(guild: &str, user: &str, hash: &str) -> String {
    format!(
        "{}/guilds/{guild}/users/{user}/avatars/{hash}.png?size={PICTURE_SIZE}",
        cdn()
    )
}

/// MurmurHash3's 32-bit hash with seed 0, which Discord's client hashes
/// member list ids with.
pub(super) fn murmur3(data: &[u8]) -> u32 {
    const C1: u32 = 0xcc9e_2d51;
    const C2: u32 = 0x1b87_3593;
    let scramble = |k: u32| k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
    let mut hash = 0u32;
    let (blocks, tail) = data.as_chunks::<4>();
    for &block in blocks {
        let k = u32::from_le_bytes(block);
        hash = (hash ^ scramble(k))
            .rotate_left(13)
            .wrapping_mul(5)
            .wrapping_add(0xe654_6b64);
    }
    if !tail.is_empty() {
        let k = tail
            .iter()
            .rev()
            .fold(0, |k, &byte| k << 8 | u32::from(byte));
        hash ^= scramble(k);
    }
    hash ^= data.len() as u32;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ hash >> 16
}
