//! Discord's inline rules in order, tried where each can start.

use std::ops::Range;

use super::{
    Tag,
    block::Parser,
    rules::{NoCloser, Span},
    tag,
};
use crate::rich::{self, Inline, Item, Link, Style};

/// How far styles nest before the rest is text.
const MAX_DEPTH: u8 = 24;

/// The bytes a rule can start with; the text between them is text.
const fn starts() -> [bool; 256] {
    let mut table = [false; 256];
    let bytes = *b"\\`|*_~[<@hH\n$";
    let mut i = 0;
    while i < bytes.len() {
        table[bytes[i] as usize] = true;
        i += 1;
    }
    // `¯`, which the shrug starts with.
    table[0xc2] = true;
    table
}

static STARTS: [bool; 256] = starts();

/// The shrug, `¯\_(ツ)_/¯`, which Discord keeps the backslash of.
const SHRUG: &str = "\u{af}\\_(\u{30c4})_/\u{af}";

/// What a rule found.
enum Hit<'a> {
    /// Styled text: its range.
    Wrap(u8, Range<usize>),
    Spoiler(Range<usize>),
    Code(Range<usize>),
    Link {
        text: Range<usize>,
        dest: Range<usize>,
    },
    /// Text that is an address, which links to itself.
    Address(Range<usize>),
    /// Text the rule's own characters leave.
    Text(Range<usize>),
    Tag {
        len: usize,
        tag: Tag<'a>,
    },
    Break,
    /// A formula between `$$`, an extra.
    Math(Range<usize>),
}

impl<'a> Parser<'a> {
    /// The text in `range`, in `style`, as inlines of `link`'s address.
    pub(super) fn inlines(
        &mut self,
        range: Range<usize>,
        style: Style,
        link: Option<u32>,
        out: &mut Vec<Inline<'a>>,
    ) {
        let src = self.src;
        let bytes = src.as_bytes();
        let end = range.end;
        let (mut i, mut lit) = (range.start, range.start);
        let mut mark = self.marks.partition_point(|mark| (mark.at as usize) < i);
        let mut no_closer = NoCloser::new();
        let push = |out: &mut Vec<Inline<'a>>, item: Item<'a>| {
            out.push(Inline { item, style, link });
        };
        while i < end {
            if let Some(found) = self.marks.get(mark) {
                let at = found.at as usize;
                if at == i && found.range().end <= end {
                    if lit < i {
                        push(out, Item::Text(&src[lit..i]));
                    }
                    push(out, Item::Mark(mark as u32));
                    i = found.range().end;
                    lit = i;
                    mark += 1;
                    continue;
                }
                if at < i {
                    mark += 1;
                    continue;
                }
            }
            if !STARTS[bytes[i] as usize] {
                i += 1;
                continue;
            }
            let Some((hit, after)) = self.rule(i, end, link.is_some(), &mut no_closer) else {
                i += 1;
                continue;
            };
            if lit < i {
                push(out, Item::Text(&src[lit..i]));
            }
            i = self.apply((i, end, after), hit, (style, link), out);
            lit = i;
        }
        if lit < end {
            push(out, Item::Text(&src[lit..end]));
        }
    }

    /// The rule that matches at `at`, and where the text goes on after it.
    fn rule(
        &self,
        at: usize,
        end: usize,
        in_link: bool,
        no_closer: &mut NoCloser,
    ) -> Option<(Hit<'a>, usize)> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        let src = self.src;
        match src.as_bytes()[at] {
            b'\n' => Some((Hit::Break, at + 1)),
            b'\\' => {
                let next = src[at + 1..end].chars().next()?;
                let after = at + 1 + next.len_utf8();
                (!next.is_ascii_alphanumeric() && !next.is_whitespace())
                    .then(|| (Hit::Text(at + 1..after), after))
            }
            b'`' => {
                let (content, after) = self.code_span(at, end, no_closer)?;
                Some((Hit::Code(content), after))
            }
            b'|' if self.options.spoilers => {
                let (content, after) = self.spoiler(at, end, no_closer)?;
                Some((Hit::Spoiler(content), after))
            }
            b'*' => widest(
                self.strong(at, end, no_closer),
                self.italic_star(at, end, no_closer),
                Style::BOLD,
            ),
            b'_' => widest(
                self.underline(at, end, no_closer),
                self.italic_underscore(at, end, no_closer),
                Style::UNDERLINE,
            ),
            b'$' if self.options.extras => {
                let (content, after) = self.math(at, end)?;
                Some((Hit::Math(content), after))
            }
            b'~' => {
                let (content, after) = self.strike(at, end, no_closer)?;
                Some((Hit::Wrap(Style::STRIKE, content), after))
            }
            b'[' if !in_link => {
                let linked = self.link(at, end, no_closer)?;
                let after = linked.after;
                let hit = Hit::Link {
                    text: linked.text,
                    dest: linked.dest,
                };
                Some((hit, after))
            }
            b'<' => {
                if self.options.tags
                    && let Some((tag, len)) = tag::parse(&src[at..end])
                {
                    return Some((Hit::Tag { len, tag }, at + len));
                }
                if let Some((inner, after)) = self.autolink(at, end) {
                    let hit = if in_link {
                        Hit::Text(inner)
                    } else {
                        Hit::Address(inner)
                    };
                    return Some((hit, after));
                }
                let (inner, after) = self.contact(at, end)?;
                Some((Hit::Text(inner), after))
            }
            b'@' if self.options.tags => {
                let (tag, len) = tag::parse(&src[at..end])?;
                Some((Hit::Tag { len, tag }, at + len))
            }
            b'h' | b'H' if !in_link => {
                let after = self.address(at, end)?;
                Some((Hit::Address(at..after), after))
            }
            0xc2 if src[at..end].starts_with(SHRUG) => {
                let after = at + SHRUG.len();
                Some((Hit::Text(at..after), after))
            }
            _ => None,
        }
    }

    /// Adds what `hit`, found at `at`, says.
    fn apply(
        &mut self,
        (at, end, after): (usize, usize, usize),
        hit: Hit<'a>,
        (style, link): (Style, Option<u32>),
        out: &mut Vec<Inline<'a>>,
    ) -> usize {
        let src = self.src;
        let push = |out: &mut Vec<Inline<'a>>, item: Item<'a>| {
            out.push(Inline { item, style, link });
        };
        match hit {
            Hit::Break => {
                push(out, Item::Break);
                return self.after_newline(at, end);
            }
            Hit::Text(range) => push(out, Item::Text(&src[range])),
            Hit::Tag { len, tag } => {
                if let Some(found) = &mut self.found_tags {
                    found.push((at..at + len, tag));
                } else {
                    push(
                        out,
                        Item::Tag {
                            at: at as u32,
                            len: len as u32,
                        },
                    );
                }
            }
            Hit::Code(content) => {
                let code = &src[content];
                if self.options.extras && rich::swatch(code).is_some() {
                    self.out.extras = true;
                }
                push(out, Item::Code(code));
            }
            Hit::Math(content) => {
                self.out.extras = true;
                push(out, Item::Math(&src[content]));
            }
            Hit::Wrap(bit, content) => {
                self.depth += 1;
                self.inlines(content, style.with(bit), link, out);
                self.depth -= 1;
            }
            Hit::Spoiler(content) => {
                self.out.spoilers.push(at as u32..after as u32);
                let number = self.out.spoilers.len() as u16;
                self.depth += 1;
                self.inlines(content, style.in_spoiler(number), link, out);
                self.depth -= 1;
            }
            Hit::Address(range) => {
                let id = self.add_link(&src[range.clone()]);
                out.push(Inline {
                    item: Item::Text(&src[range]),
                    style,
                    link: Some(id),
                });
            }
            Hit::Link { text, dest } => {
                let id = self.add_link(&src[dest]);
                let first = out.len();
                self.depth += 1;
                self.inlines(text, style, Some(id), out);
                self.depth -= 1;
                let shown = out[first..]
                    .iter()
                    .filter_map(|inline| match inline.item {
                        Item::Text(text) | Item::Code(text) => Some(text),
                        _ => None,
                    })
                    .collect::<String>();
                self.out.links[id as usize].show(&shown);
            }
        }
        after
    }

    /// A formula between `$$`; see [`rich::formula`].
    fn math(&self, at: usize, end: usize) -> Option<Span> {
        rich::formula(&self.src[..end], at)
    }

    fn add_link(&mut self, dest: &'a str) -> u32 {
        self.out.links.push(Link::new(dest));
        (self.out.links.len() - 1) as u32
    }
}

/// Of the wider rule's match and italics' where they start together, the
/// longer; italics where they match as much.
fn widest<'a>(wide: Option<Span>, italic: Option<Span>, bit: u8) -> Option<(Hit<'a>, usize)> {
    match (wide, italic) {
        (Some((content, after)), Some((_, shorter))) if after > shorter => {
            Some((Hit::Wrap(bit, content), after))
        }
        (_, Some((content, after))) => Some((Hit::Wrap(Style::ITALIC, content), after)),
        (Some((content, after)), None) => Some((Hit::Wrap(bit, content), after)),
        (None, None) => None,
    }
}
