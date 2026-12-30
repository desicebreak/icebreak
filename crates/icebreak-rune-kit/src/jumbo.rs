//! Emoji at Discord's sizes: a little over the text's in a line of words,
//! and large in a message of emoji alone.

use icebreak_text::rich::{Item, Kind, Marked, RichText};
use rune::{Span, TextStyle};

use crate::{look::Chat, rich_text::Ctx};

/// The most emoji a message of them alone draws large.
const MOST: usize = 30;
/// An emoji's side beside words, and in a message of emoji alone, of the
/// text's size: 22 and 48 pixels at the default 16. The emoji font fills its
/// size, so the same goes for a Unicode one.
const INLINE: f32 = 1.375;
const LARGE: f32 = 3.0;

/// A custom emoji's side.
pub(crate) fn side(chat: Chat, jumbo: bool) -> f32 {
    chat.body().size * if jumbo { LARGE } else { INLINE }
}

/// What a line of emoji alone is set in.
pub(crate) fn font(chat: Chat) -> TextStyle {
    let side = side(chat, true);
    TextStyle {
        line_height: side * 1.125,
        ..TextStyle::new(side, 400.0)
    }
}

/// `span`'s look for the Unicode emoji at `range` of a line of words in `font`:
/// as large as a custom one beside it.
pub(crate) fn inline(span: &Span, range: std::ops::Range<usize>, font: TextStyle) -> Span {
    let mut span = span.clone();
    (span.start, span.end) = (range.start as u32, range.end as u32);
    span.size = Some(font.size * INLINE);
    span
}

/// How far an emoji beside words in `font` goes under their baseline, so its
/// middle is at theirs. It takes no part in the line's height then.
pub(crate) fn lowered(font: TextStyle) -> f32 {
    font.size * INLINE * -0.11
}

/// Whether the message is emoji alone, up to [`MOST`] of them, which are
/// drawn large.
pub(crate) fn alone(rich: &RichText<'_>, ctx: &Ctx<'_>) -> bool {
    if !ctx.jumbo {
        return false;
    }
    let mut count = 0;
    for block in &rich.blocks {
        if !matches!(block.kind, Kind::Paragraph) {
            return false;
        }
        for inline in &block.inlines {
            match inline.item {
                Item::Mark(mark) => {
                    let mark = ctx.marks.get(mark as usize);
                    if !mark.is_some_and(|mark| matches!(mark.what, Marked::Emoji(_))) {
                        return false;
                    }
                    count += 1;
                }
                Item::Text(words) => match unicode(words) {
                    Some(found) => count += found,
                    None => return false,
                },
                Item::Break => {}
                _ => return false,
            }
        }
    }
    (1..=MOST).contains(&count)
}

/// How many emoji `words` is made of, or none if it says anything else.
fn unicode(words: &str) -> Option<usize> {
    // Most messages start with a letter, which settles it.
    let first = words.trim_start().chars().next();
    if first.is_some_and(char::is_alphabetic) {
        return None;
    }
    let found = icebreak_model::emoji::found(words);
    let mut end = 0;
    for at in &found {
        if !words[end..at.start].trim().is_empty() {
            return None;
        }
        end = at.end;
    }
    words[end..].trim().is_empty().then_some(found.len())
}

#[cfg(test)]
mod tests {
    use super::unicode;

    #[test]
    fn words_of_emoji_alone_are_counted() {
        assert_eq!(unicode("😭😭😭"), Some(3));
        assert_eq!(unicode(" 🎉 👍🏽 "), Some(2));
        assert_eq!(unicode("👨‍👩‍👧"), Some(1));
        assert_eq!(unicode("  "), Some(0));
        assert_eq!(unicode("🎉 yes"), None);
        assert_eq!(unicode("yes 🎉"), None);
        assert_eq!(unicode("12"), None);
    }
}
