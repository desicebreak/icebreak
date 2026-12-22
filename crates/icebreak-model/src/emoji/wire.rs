//! What a composed message's `:name:`s go out as.

use std::fmt::Write as _;

use super::table;
use crate::chat::CustomEmoji;

/// `text` in the form it goes out in: outside code, each `:name:` of a usable
/// custom emoji as Discord's `<:name:id>` (the first emoji of a name wins),
/// and each of Discord's names for a Unicode emoji, `:wave::skin-tone-2:`
/// too, as the emoji, as Discord's client sends what is typed. A name after a
/// backslash, in a link or in other `<…>` markup stays as written.
pub fn wire_emoji(text: &str, usable: &[CustomEmoji]) -> String {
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
        {
            let name = &rest[1..1 + end];
            let after = &rest[end + 2..];
            if let Some(emoji) = custom(name, usable) {
                let animated = if emoji.animated { "a" } else { "" };
                let _ = write!(out, "<{animated}:{name}:{}>", emoji.id);
                rest = after;
                continue;
            }
            if let Some(emoji) = table::by_name(name) {
                let toned = after
                    .strip_prefix(":skin-tone-")
                    .and_then(|tail| tail.split_once(':'))
                    .and_then(|(tone, tail)| Some((emoji.toned(tone.parse().ok()?)?, tail)));
                let (emoji, after) = toned.unwrap_or((emoji, after));
                out.push_str(emoji.glyph());
                rest = after;
                continue;
            }
        }
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    out
}

fn custom<'a>(name: &str, usable: &'a [CustomEmoji]) -> Option<&'a CustomEmoji> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    if name.len() < 2 || !name.bytes().all(plain) {
        return None;
    }
    usable
        .iter()
        .find(|emoji| emoji.text[1..emoji.text.len() - 1] == *name)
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
