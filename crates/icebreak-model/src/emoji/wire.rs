//! What a composed message's `:name:`s go out as.

use std::fmt::Write as _;

use super::table;
use crate::chat::CustomEmoji;

/// `text` in the form it goes out in: outside code, each `:name:` of a usable
/// custom emoji as Discord's `<:name:id>`, by the name [`composer_name`] gives
/// it in the same `usable`, and each of Discord's names for a Unicode emoji, `:wave::skin-tone-2:`
/// too, as the emoji, as Discord's client sends what is typed. A name after a
/// backslash, in a link or in other `<…>` markup stays as written.
pub fn wire_emoji(text: &str, usable: &[CustomEmoji]) -> String {
    wire_edited(text, &[], usable)
}

/// [`wire_emoji`] of an edited message's text: a `:name:` it showed one of
/// its `own` emoji by stays that one.
pub fn wire_edited(text: &str, own: &[CustomEmoji], usable: &[CustomEmoji]) -> String {
    replace_names(text, |out, name, after| {
        let kept = || own.iter().find(|emoji| bare(emoji) == name);
        if let Some(emoji) = kept().or_else(|| custom(name, usable)) {
            write_custom(out, emoji);
            return Some(after);
        }
        let emoji = table::by_name(name)?;
        let toned = after
            .strip_prefix(":skin-tone-")
            .and_then(|tail| tail.split_once(':'))
            .and_then(|(tone, tail)| Some((emoji.toned(tone.parse().ok()?)?, tail)));
        let (emoji, after) = toned.unwrap_or((emoji, after));
        out.push_str(emoji.glyph());
        Some(after)
    })
}

/// `text` with only the emoji of `sendable` this account can't use written
/// as Discord's `<:name:id>`, by the names [`wire_emoji`] reads.
pub fn wire_locked(text: &str, sendable: &[CustomEmoji]) -> String {
    replace_names(text, |out, name, after| {
        let emoji = custom(name, sendable).filter(|emoji| !emoji.usable)?;
        write_custom(out, emoji);
        Some(after)
    })
}

/// `text` with each `:name:` that `replace` writes something for replaced:
/// it's given what follows the name, and gives back what is still to read.
/// Names in code, after a backslash, in a link or in `<…>` stay.
fn replace_names<'a>(
    text: &'a str,
    replace: impl Fn(&mut String, &str, &'a str) -> Option<&'a str>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut code = false;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        if next == '`' {
            code = !code;
        }
        if !code
            && next == ':'
            && !as_written(&out)
            && let Some(end) = rest[1..].find(':')
            && let Some(after) = replace(&mut out, &rest[1..1 + end], &rest[end + 2..])
        {
            rest = after;
            continue;
        }
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    out
}

fn write_custom(out: &mut String, emoji: &CustomEmoji) {
    let animated = if emoji.animated { "a" } else { "" };
    let _ = write!(out, "<{animated}:{}:{}>", bare(emoji), emoji.id);
}

/// What the composer calls the custom emoji `id` of `usable`, as Discord's
/// client does: its `:name:`, or `:name~1:` and so on after a Unicode emoji
/// or custom ones of that name, so that each has a name of its own.
pub fn composer_name(id: &str, usable: &[CustomEmoji]) -> Option<String> {
    let at = usable.iter().position(|emoji| emoji.id == id)?;
    let name = bare(&usable[at]);
    let before = usable[..at].iter().filter(|emoji| bare(emoji) == name);
    Some(match before.count() + first_number(name) {
        0 => format!(":{name}:"),
        number => format!(":{name}~{number}:"),
    })
}

/// The emoji of `usable` that [`composer_name`] calls `:name:`.
fn custom<'a>(name: &str, usable: &'a [CustomEmoji]) -> Option<&'a CustomEmoji> {
    let (name, number) = match name.split_once('~') {
        Some((name, number)) => (name, number.parse().ok().filter(|number| *number > 0)?),
        None => (name, 0),
    };
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    if name.len() < 2 || !name.bytes().all(plain) {
        return None;
    }
    usable
        .iter()
        .filter(|emoji| bare(emoji) == name)
        .nth(usize::checked_sub(number, first_number(name))?)
}

/// The number of the first custom emoji named `name`: 0 is a Unicode emoji's
/// where there is one.
fn first_number(name: &str) -> usize {
    usize::from(table::by_name(name).is_some())
}

/// A custom emoji's name without its colons.
fn bare(emoji: &CustomEmoji) -> &str {
    emoji.text.trim_matches(':')
}

/// Whether a `:` after `before` is part of something else.
fn as_written(before: &str) -> bool {
    let word = before
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or_default();
    ["<", "<a", "<t", "\\"]
        .iter()
        .any(|start| before.ends_with(start))
        || word.contains("://")
}
