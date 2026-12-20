//! Discord's Markdown, as its client reads it: one pass over a message, into
//! [`RichText`] that borrows the message's text.
//!
//! The rules are Discord's, which are not CommonMark's. Discord's client is
//! built on Khan Academy's `simple-markdown`, whose rules are regular
//! expressions tried in order at each place in the text, with a few of its
//! own. Here each is a small [`winnow`] parser, tried in the same order:
//! `||` spoilers first, then `` ` `` code, escapes, `**` bold, `__`
//! underline, `*` and `_` italics (the longest of the three where they
//! meet), `~~` strike, `[text](address)` links, `<…>` tags and addresses.
//! What matches nothing is text. Every line break is a break, there are no
//! paragraphs, and nothing is a reference, an entity, HTML or an indented
//! block. See `docs/discord/messages.md` for the rules and where Icebreak
//! goes beyond them.
//!
//! The blocks are Discord's too: `#` to `###` headings and `-# ` subtext at
//! the start of a line, `-`, `*` and `1.` lists, quotes of `> ` lines or of
//! `>>> ` and the rest of the message, and code fenced by three backticks
//! anywhere in a line. A table and a task list are the extras of Icebreak's
//! own, which [`Options::extras`] turns off.
//!
//! A message with mentions, emoji and times has them marked: the
//! [`Mark`]s given to [`parse`] are places in its text that the parser takes
//! as one piece, whatever the text there says, so a name that is `**x**`
//! styles nothing. They are found by [`tags`] in the text as Discord sent it,
//! where a tag in code or after a backslash is no tag.
//!
//! This module knows Discord and no windows. It is separate so it can move
//! to the crate for Discord that holds the rest of what is Discord's.

use std::ops::Range;

use crate::rich::{Mark, RichText};

mod block;
mod inline;
mod rules;
mod table;
pub mod tag;

#[cfg(test)]
mod tests;

pub use tag::Tag;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// `||` hides text. A network without spoilers shows the bars.
    pub spoilers: bool,
    /// `<@1>`, `<:a:1>` and the other tags are found in the text, and
    /// `@everyone` and `@here`. A text whose tags are [`Mark`]ed already
    /// has none.
    pub tags: bool,
    /// Tables and task lists, which Discord's own app shows as typed.
    pub extras: bool,
}

impl Options {
    /// For a message whose tags are marked, on a network with spoilers.
    pub const MARKED: Self = Self {
        spoilers: true,
        tags: false,
        extras: true,
    };
}

/// `src` as rich text. `marks` are sorted by where they are in `src`, and
/// apart.
pub fn parse<'a>(src: &'a str, marks: &'a [Mark], options: Options) -> RichText<'a> {
    let mut parser = block::Parser::new(src, marks, options);
    parser.blocks(0, src.len());
    parser.finish()
}

/// The tags in Discord's `raw` text, each with where it is, outside code and
/// not after a backslash, which is where Discord's client finds them.
pub fn tags(raw: &str) -> Vec<(Range<usize>, Tag<'_>)> {
    let options = Options {
        spoilers: true,
        tags: true,
        extras: false,
    };
    let rich = parse(raw, &[], options);
    let mut found = Vec::new();
    let mut visit = |inline: &crate::rich::Inline<'_>| {
        if let crate::rich::Item::Tag { at, len } = inline.item {
            let range = at as usize..(at + len) as usize;
            if let Some((tag, _)) = tag::parse(&raw[range.clone()]) {
                found.push((range, tag));
            }
        }
    };
    for block in &rich.blocks {
        block.inlines.iter().for_each(&mut visit);
    }
    found
}

/// `raw` with each spoiler in it written as `shown`, for what quotes and
/// notifications say instead.
pub fn hide_spoilers(raw: &str, shown: &str) -> String {
    let options = Options {
        spoilers: true,
        tags: false,
        extras: false,
    };
    let rich = parse(raw, &[], options);
    let mut out = String::with_capacity(raw.len());
    let mut last = 0;
    for span in &rich.spoilers {
        out.push_str(&raw[last..span.start as usize]);
        out.push_str(shown);
        last = span.end as usize;
    }
    out.push_str(&raw[last..]);
    out
}

/// Whether `raw` uses what Discord's own app shows as typed, which a window
/// may draw otherwise: a table, a task list or a colour's code.
pub fn uses_extras(raw: &str) -> bool {
    // Each extra is written with one of these.
    if !raw.contains(['|', '[', '#']) {
        return false;
    }
    let options = Options {
        spoilers: true,
        tags: false,
        extras: true,
    };
    parse(raw, &[], options).extras
}
