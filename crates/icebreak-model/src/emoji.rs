//! Emoji as the window names and finds them: the `:name` word being typed
//! and what it suggests, a custom emoji's key and what it puts in a message,
//! a reaction's shortcode, and the names Discord's settings keep favourite
//! and used emoji by ([`discord_key`], [`discord_name`]). Every name is one of
//! Discord's own ([`table`]).
//!
//! What draws an emoji is the client's: the functions that list emoji take
//! whether one can be drawn.

use std::collections::HashMap;

use crate::chat::{CustomEmoji, EmojiSet};

pub mod picker;
pub mod table;
#[cfg(test)]
mod tests;
mod wire;

pub use table::Emoji;
pub use wire::wire_emoji;

/// The canonical glyph for a Unicode emoji.
pub fn unicode_glyph(key: &str) -> Option<&'static str> {
    table::by_glyph(key).map(Emoji::glyph)
}

/// The glyph of the Unicode emoji Discord names `name`.
pub fn glyph_by_name(name: &str) -> Option<&'static str> {
    table::by_name(name).map(Emoji::glyph)
}

/// Whether the emoji `glyph` is newer than the emoji font Icebreak carries, so
/// that whether it can be drawn depends on the system's fonts.
pub fn is_newer(glyph: &str) -> bool {
    table::by_glyph(glyph).is_some_and(Emoji::newer)
}

/// Apply the picker's preferred tone only to emoji with a matching variant.
pub fn with_tone(glyph: &'static str, tone: u8) -> &'static str {
    table::by_glyph(glyph)
        .and_then(|emoji| emoji.toned(tone))
        .map_or(glyph, Emoji::glyph)
}

/// A custom emoji's reaction key, Discord's `name:id`.
pub fn custom_key(emoji: &CustomEmoji) -> String {
    format!("{}:{}", emoji.text.trim_matches(':'), emoji.id)
}

/// What an emoji puts in the composer: the emoji itself, or a custom emoji's
/// `:name:`, which goes out in Discord's form; see [`wire_emoji`].
pub fn composer_text(key: &str) -> String {
    match key.split_once(':') {
        Some((name, _)) => format!(":{name}:"),
        None => key.to_owned(),
    }
}

/// A reaction's emoji as Discord's client names it: `:name:` for a custom
/// one, whose key is already that, and for a Unicode one the name Discord
/// shows, such as `:thumbsup:` or `:thumbsup_tone2:`; the emoji itself
/// without one.
pub fn shortcode(key: &str) -> String {
    match table::by_glyph(key) {
        Some(emoji) => format!(":{}:", emoji.name()),
        None => key.to_owned(),
    }
}

/// Emoji names shorter than this aren't looked up while typing, as on Discord.
const MIN_QUERY: usize = 2;
const MAX_QUERY: usize = 32;

/// The `:name` word ending at `cursor`, a byte offset into `text`: where its
/// `:` is, and the name so far, of at least two letters.
pub fn query(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let colon = before.rfind(':')?;
    let query = &before[colon + 1..];
    let starts_word = before[..colon]
        .chars()
        .next_back()
        .is_none_or(|previous| previous.is_whitespace() || "([{\"'".contains(previous));
    // Discord has a name or two outside ASCII, such as `piñata`.
    let name = |c: char| c.is_alphanumeric() || "_+-".contains(c);
    (starts_word
        && (MIN_QUERY..=MAX_QUERY).contains(&query.chars().count())
        && query.chars().all(name))
    .then_some((colon, query))
}

/// An emoji a list offers: its key (the emoji, or a custom one's `name:id`)
/// and the name it's offered by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub key: String,
    pub name: String,
}

/// Suggestions for a `:name` being typed, at most `limit`: emoji with a name
/// that starts with `query`, then those with one that contains it, a server's
/// custom emoji first, of the Unicode ones those `drawn` says the client
/// draws. Each is named by the `:name:` Discord shows, whichever of its names
/// matched.
pub fn suggestions(
    query: &str,
    custom: &[EmojiSet],
    drawn: impl Fn(&str) -> bool,
    limit: usize,
) -> Vec<Found> {
    let query = query.to_lowercase();
    let rank = |lower: &str| {
        if lower == query {
            Some(0)
        } else if lower.starts_with(&query) {
            Some(1)
        } else if lower.contains(&query) {
            Some(2)
        } else {
            None
        }
    };
    let mut found: Vec<(u8, bool, &str, String)> = Vec::new();
    for emoji in custom.iter().flat_map(|set| &set.emoji) {
        let name = emoji.text.trim_matches(':');
        if let Some(rank) = rank(&name.to_lowercase()) {
            found.push((rank, false, name, custom_key(emoji)));
        }
    }
    // A skin tone variant is offered only by its whole name.
    let variant = table::by_name(&query).filter(|emoji| emoji.base() != *emoji);
    if let Some(emoji) = variant.filter(|emoji| drawn(emoji.glyph())) {
        found.push((0, true, emoji.name(), emoji.glyph().to_owned()));
    }
    for emoji in (0..table::CATEGORIES).flat_map(table::category) {
        if let Some(rank) = emoji.names().filter_map(rank).min()
            && drawn(emoji.glyph())
        {
            found.push((rank, true, emoji.name(), emoji.glyph().to_owned()));
        }
    }
    // Stable, so each rank keeps custom emoji, then Discord's own order.
    found.sort_by_key(|(rank, unicode, ..)| (*rank, *unicode));
    found
        .into_iter()
        .take(limit)
        .map(|(_, _, name, key)| Found {
            key,
            name: format!(":{name}:"),
        })
        .collect()
}

/// The picker's key for an emoji as Discord's settings name it, and whether it
/// may be used here: a custom emoji's id, found in `custom`, or a Unicode
/// emoji's Discord name, such as `slight_smile` or `thumbsup_tone2`. `None`
/// for a custom emoji not there, or a name Discord's list doesn't have. A
/// number can be a Unicode emoji's name too: `100`.
pub fn discord_key(name: &str, custom: &HashMap<&str, &CustomEmoji>) -> Option<(String, bool)> {
    if let Some(emoji) = custom.get(name) {
        return Some((custom_key(emoji), emoji.usable));
    }
    glyph_by_name(name).map(|glyph| (glyph.to_owned(), true))
}

/// The name Discord's settings keep the emoji of picker key `key` by, as
/// [`discord_key`] reads it back: a custom emoji's id, or a Unicode emoji's
/// first name without its skin tone, as Discord's client stars the emoji
/// itself.
pub fn discord_name(key: &str) -> Option<String> {
    if let Some((_, id)) = key.rsplit_once(':') {
        return Some(id.to_owned());
    }
    table::by_glyph(key).map(|emoji| emoji.base().name().to_owned())
}

/// The picker's keys of the emoji `names`, those Discord's settings name, and
/// whether each may be used here, leaving out those there's no showing.
pub fn discord_keys<'a>(
    names: impl IntoIterator<Item = &'a String>,
    custom: &HashMap<&str, &CustomEmoji>,
) -> Vec<(String, bool)> {
    names
        .into_iter()
        .filter_map(|name| discord_key(name, custom))
        .collect()
}
