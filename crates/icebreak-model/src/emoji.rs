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
pub use wire::{composer_name, wire_edited, wire_emoji, wire_locked};

/// The canonical glyph for a Unicode emoji.
pub fn unicode_glyph(key: &str) -> Option<&'static str> {
    table::by_glyph(key).map(Emoji::glyph)
}

/// Where the Unicode emoji in `text` are, each whole: a flag's two letters,
/// a family's people and a skin tone are one. A sign that is text unless its
/// variation selector says otherwise, such as ©, counts only with it.
pub fn found(text: &str) -> Vec<std::ops::Range<usize>> {
    /// The most characters one emoji is made of.
    const LONGEST: usize = 10;
    let mut found = Vec::new();
    if text.is_ascii() {
        return found;
    }
    let mut from = 0;
    while let Some(first) = text[from..].chars().next() {
        let next = from + first.len_utf8();
        let rest = &text[from..];
        let drawn = matches!(first, '\u{231a}'..='\u{23ff}' | '\u{2600}'..='\u{27bf}' | '\u{2b1b}'..='\u{2b55}' | '\u{1f000}'..)
            || text[next..].starts_with('\u{fe0f}');
        let ends = rest.char_indices().skip(1).map(|(at, _)| at);
        let ends = ends.chain([rest.len()]).take(LONGEST);
        let end = drawn
            .then(|| {
                ends.filter(|&end| table::by_glyph(&rest[..end]).is_some())
                    .last()
            })
            .flatten();
        match end {
            Some(end) => {
                found.push(from..from + end);
                from += end;
            }
            None => from = next,
        }
    }
    found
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

fn rank_lower(lower: &str, query: &str, max_rank: u8) -> Option<u8> {
    if lower == query {
        Some(0)
    } else if max_rank >= 1 && lower.starts_with(query) {
        Some(1)
    } else if max_rank >= 2 && lower.contains(query) {
        Some(2)
    } else {
        None
    }
}

fn rank_ci(name: &str, query_lower: &str, max_rank: u8) -> Option<u8> {
    if name.is_ascii() && query_lower.is_ascii() {
        let n = name.as_bytes();
        let q = query_lower.as_bytes();
        if n.len() < q.len() {
            return None;
        }
        if n[..q.len()]
            .iter()
            .zip(q)
            .all(|(&nb, &qb)| nb.to_ascii_lowercase() == qb)
        {
            return if n.len() == q.len() {
                Some(0)
            } else if max_rank >= 1 {
                Some(1)
            } else {
                None
            };
        }
        if max_rank < 2 {
            return None;
        }
        return n
            .windows(q.len())
            .skip(1)
            .any(|w| {
                w.iter()
                    .zip(q)
                    .all(|(&nb, &qb)| nb.to_ascii_lowercase() == qb)
            })
            .then_some(2);
    }
    let mut hay = name.chars().flat_map(char::to_lowercase);
    let mut prefix = true;
    for want in query_lower.chars() {
        if hay.next() != Some(want) {
            prefix = false;
            break;
        }
    }
    if prefix {
        return if hay.next().is_none() {
            Some(0)
        } else if max_rank >= 1 {
            Some(1)
        } else {
            None
        };
    }
    if max_rank < 2 {
        return None;
    }
    let contains = name.char_indices().skip(1).any(|(at, _)| {
        let mut hay = name[at..].chars().flat_map(char::to_lowercase);
        query_lower.chars().all(|want| hay.next() == Some(want))
    }) || (name.chars().any(|c| c.to_lowercase().count() > 1)
        && name.to_lowercase().contains(query_lower));
    contains.then_some(2)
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
    if limit == 0 {
        return Vec::new();
    }
    let query: std::borrow::Cow<'_, str> =
        if query.is_ascii() && query.bytes().all(|b| !b.is_ascii_uppercase()) {
            std::borrow::Cow::Borrowed(query)
        } else {
            std::borrow::Cow::Owned(query.to_lowercase())
        };
    let query = query.as_ref();

    enum Match<'a> {
        Custom(&'a str, &'a CustomEmoji),
        Unicode(&'static str, &'static str),
    }

    // 6 buckets in exact `(rank, unicode)` order:
    // 0: (0, custom), 1: (0, unicode), 2: (1, custom), 3: (1, unicode),
    // 4: (2, custom), 5: (2, unicode).
    let mut buckets: [Vec<Match<'_>>; 6] = Default::default();
    let max_rank_for = |buckets: &[Vec<Match<'_>>; 6]| -> Option<u8> {
        let c0 = buckets[0].len() + buckets[1].len();
        if c0 >= limit {
            return None;
        }
        let c1 = c0 + buckets[2].len() + buckets[3].len();
        if c1 >= limit {
            return Some(0);
        }
        let c2 = c1 + buckets[4].len() + buckets[5].len();
        if c2 >= limit {
            return Some(1);
        }
        Some(2)
    };

    for emoji in custom.iter().flat_map(|set| &set.emoji) {
        let Some(max_rank) = max_rank_for(&buckets) else {
            break;
        };
        let name = emoji.text.trim_matches(':');
        if let Some(rank) = rank_ci(name, query, max_rank) {
            buckets[usize::from(rank) * 2].push(Match::Custom(name, emoji));
        }
    }
    // A skin tone variant is offered only by its whole name.
    if buckets[0].len() + buckets[1].len() < limit {
        let variant = table::by_name(query).filter(|emoji| emoji.base() != *emoji);
        if let Some(emoji) = variant.filter(|emoji| drawn(emoji.glyph())) {
            buckets[1].push(Match::Unicode(emoji.name(), emoji.glyph()));
        }
    }
    for emoji in (0..table::CATEGORIES).flat_map(table::category) {
        let Some(max_rank) = max_rank_for(&buckets) else {
            break;
        };
        let mut best: Option<u8> = None;
        for name in emoji.names() {
            let ceiling = best.map_or(max_rank, |b| b.saturating_sub(1));
            if let Some(rank) = rank_lower(name, query, ceiling) {
                best = Some(rank);
                if rank == 0 {
                    break;
                }
            }
        }
        if let Some(rank) = best
            && drawn(emoji.glyph())
        {
            buckets[usize::from(rank) * 2 + 1].push(Match::Unicode(emoji.name(), emoji.glyph()));
        }
    }

    let total: usize = buckets.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(limit.min(total));
    for matched in buckets.into_iter().flatten().take(limit) {
        let (name, key) = match matched {
            Match::Custom(name, emoji) => (name, custom_key(emoji)),
            Match::Unicode(name, glyph) => (name, glyph.to_owned()),
        };
        out.push(Found {
            key,
            name: format!(":{name}:"),
        });
    }
    out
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
