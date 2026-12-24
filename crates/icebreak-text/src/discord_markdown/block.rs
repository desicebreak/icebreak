//! Discord's blocks: headings, subtext, list items, quotes, fenced code and
//! the text between them, found line by line. Each block's text is read for
//! its inline styles as it is found.

use std::{borrow::Cow, ops::Range};

use super::{Options, Tag, rules::NoCloser, table};
use crate::rich::{Block, Inline, Kind, Mark, Marker, RichText, Style};

/// Whether the text being read is inside a quote, and how.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    None,
    /// Lines that each start with `> `, which a line's text goes without.
    Lines,
    /// `>>> ` and the rest of the message.
    Rest,
}

pub(super) struct Parser<'a> {
    pub(super) src: &'a str,
    pub(super) marks: &'a [Mark],
    pub(super) options: Options,
    pub(super) out: RichText<'a>,
    /// When set, parsed tags are collected here directly instead of re-parsing
    /// `Item::Tag` spans after `parse`.
    pub(super) found_tags: Option<Vec<(Range<usize>, Tag<'a>)>>,
    quote: Quote,
    /// How many styles the inline text being read is in.
    pub(super) depth: u8,
    /// The number the next item at each depth of the list being read has,
    /// when its last was a numbered one.
    list: Vec<Option<u64>>,
}

/// A list item line.
struct Item {
    depth: usize,
    /// The number it was typed with, when it was a numbered item.
    typed: Option<u64>,
    numbered: bool,
    task: Option<bool>,
    content: Range<usize>,
    line_end: usize,
}

/// A heading or subtext line.
struct Heading {
    kind: Kind<'static>,
    content: Range<usize>,
    /// The line break after it.
    line_end: usize,
}

/// A quote found at a line's start.
struct Quoted {
    quote: Quote,
    /// Where its first line's text starts, and where its last ends.
    content: Range<usize>,
    /// Where the text after it starts.
    next: usize,
}

/// Fenced code.
struct Fence {
    lang: Option<Range<usize>>,
    content: Range<usize>,
    /// Past the closing fence.
    next: usize,
}

impl<'a> Parser<'a> {
    pub(super) fn new(src: &'a str, marks: &'a [Mark], options: Options) -> Self {
        Self {
            src,
            marks,
            options,
            out: RichText::default(),
            found_tags: None,
            quote: Quote::None,
            depth: 0,
            list: Vec::new(),
        }
    }

    pub(super) fn finish(self) -> RichText<'a> {
        self.out
    }

    /// The blocks in `at..end`, a line's start to the end of a line.
    pub(super) fn blocks(&mut self, mut at: usize, end: usize) {
        // At the start, or just after a heading, subtext or quote, where a
        // heading or subtext may follow spaces, as Discord's client sees it.
        let mut fresh = true;
        // Not after code that a line goes on past.
        let mut line_start = true;
        let mut pending_table = None;
        while at < end {
            if line_start && let Some(found) = self.block_at(at, end, fresh, pending_table.take()) {
                (at, fresh) = found;
                continue;
            }
            let (text_end, stop) = self.paragraph(at, end);
            if let Some(text_end) = text_end {
                let mut inlines = Vec::new();
                self.inlines(at..text_end, Style::default(), None, &mut inlines);
                self.push(Kind::Paragraph, inlines);
                self.list.clear();
            }
            (at, fresh, line_start, pending_table) = match stop {
                Stop::End => (end, false, true, None),
                Stop::Line(next, shape) => (next, false, true, shape),
                Stop::Fence(fence) => {
                    self.code(&fence);
                    // The line break after the fence ends the block.
                    let next = if self.src.as_bytes().get(fence.next) == Some(&b'\n')
                        && fence.next < end
                    {
                        self.after_newline(fence.next, end)
                    } else {
                        fence.next
                    };
                    (next, false, next > fence.next, None)
                }
            };
        }
    }

    /// The block that starts at `at`, a line's start, other than text, and
    /// the next line's start and whether a heading may have spaces before it.
    fn block_at(
        &mut self,
        at: usize,
        end: usize,
        fresh: bool,
        pending_table: Option<table::Shape>,
    ) -> Option<(usize, bool)> {
        if pending_table.is_none() {
            if self.quote == Quote::None
                && let Some(quoted) = self.quoted(at, end)
            {
                let first = self.out.blocks.len();
                self.quote = quoted.quote;
                self.blocks(quoted.content.start, quoted.content.end);
                self.quote = Quote::None;
                // An empty quote still shows, as an empty line.
                if self.out.blocks.len() == first {
                    self.out.blocks.push(Block {
                        kind: Kind::Paragraph,
                        quoted: true,
                        inlines: Vec::new(),
                    });
                }
                self.list.clear();
                return Some((quoted.next, true));
            }
            if let Some(heading) = self.heading(at, end, fresh) {
                let mut inlines = Vec::new();
                self.inlines(heading.content, Style::default(), None, &mut inlines);
                self.push(heading.kind, inlines);
                self.list.clear();
                return Some((self.after_newline(heading.line_end, end), true));
            }
            if let Some(item) = self.item(at, end) {
                let marker = self.number(&item);
                let mut inlines = Vec::new();
                self.inlines(item.content, Style::default(), None, &mut inlines);
                self.out.extras |= item.task.is_some();
                let kind = Kind::Item {
                    depth: item.depth as u8,
                    marker,
                    task: item.task,
                };
                self.push(kind, inlines);
                return Some((self.after_newline(item.line_end, end), false));
            }
        }
        if self.options.extras
            && let Some(shape) = pending_table.or_else(|| self.table_shape(at, end))
        {
            let (table, next) = self.build_table(shape);
            self.out.extras = true;
            self.out.blocks.push(Block {
                kind: Kind::Table(table),
                quoted: self.quote != Quote::None,
                inlines: Vec::new(),
            });
            self.list.clear();
            return Some((next, false));
        }
        None
    }

    fn push(&mut self, kind: Kind<'a>, inlines: Vec<Inline<'a>>) {
        self.out.blocks.push(Block {
            kind,
            quoted: self.quote != Quote::None,
            inlines,
        });
    }

    /// Where the line after the one whose line break is at `newline` starts
    /// its text: past a quote's `> ` there.
    pub(super) fn after_newline(&self, newline: usize, end: usize) -> usize {
        let start = newline + 1;
        if start >= end || newline >= end {
            return end;
        }
        if self.quote == Quote::Lines
            && let Some((after, false)) = marker(&self.src[..end], start)
        {
            return after;
        }
        start
    }

    /// The text from `at` to the next block, and what ends it. A block is
    /// where a line starts one, or where fenced code starts, anywhere. What
    /// is in code, a spoiler or after a backslash starts none.
    fn paragraph(&self, at: usize, end: usize) -> (Option<usize>, Stop) {
        let bytes = self.src.as_bytes();
        let mut no_closer = NoCloser::new();
        let mut i = at;
        while i < end {
            match bytes[i] {
                b'\n' => {
                    let next = self.after_newline(i, end);
                    if next < end
                        && let Some(shape) = self.block_start(next, end)
                    {
                        return (Some(i), Stop::Line(next, shape));
                    }
                    i = next.max(i + 1);
                }
                b'\\' => {
                    i += 1;
                    if let Some(next) = self.src[i..end].chars().next()
                        && !next.is_alphanumeric()
                        && !next.is_whitespace()
                    {
                        i += next.len_utf8();
                    }
                }
                b'`' => {
                    if let Some(fence) = self.fence(i, end) {
                        // The line break before it isn't text.
                        let broke = self.src[at..i]
                            .rfind('\n')
                            .map(|found| at + found)
                            .filter(|&newline| self.after_newline(newline, end) == i);
                        return ((i > at).then(|| broke.unwrap_or(i)), Stop::Fence(fence));
                    }
                    i = self
                        .code_span(i, end, &mut no_closer)
                        .map_or_else(|| i + self.run(i, end, b'`'), |(_, after)| after);
                }
                b'|' if self.options.spoilers => {
                    i = self
                        .spoiler(i, end, &mut no_closer)
                        .map_or(i + 1, |(_, after)| after);
                }
                _ => i += self.src[i..].chars().next().map_or(1, char::len_utf8),
            }
        }
        // The line break before an empty last line isn't text.
        let last = self.src[at..end].rfind('\n').map(|found| at + found);
        let text_end = last
            .filter(|&newline| self.after_newline(newline, end) == end)
            .unwrap_or(end);
        ((at < end).then_some(text_end), Stop::End)
    }

    fn block_start(&self, at: usize, end: usize) -> Option<Option<table::Shape>> {
        if (self.quote == Quote::None && self.quoted(at, end).is_some())
            || self.heading(at, end, false).is_some()
            || self.item(at, end).is_some()
        {
            return Some(None);
        }
        if self.options.extras {
            return self.table_shape(at, end).map(Some);
        }
        None
    }

    /// The length of the run of `byte` at `at`.
    pub(super) fn run(&self, at: usize, end: usize, byte: u8) -> usize {
        self.src.as_bytes()[at..end]
            .iter()
            .take_while(|&&b| b == byte)
            .count()
    }

    /// The heading or subtext on the line at `at`. Spaces may come before
    /// the marker only when `fresh`.
    fn heading(&self, at: usize, end: usize, fresh: bool) -> Option<Heading> {
        let text = &self.src[..end];
        let line_end = text[at..].find('\n').map_or(end, |found| at + found);
        let line = &text[at..line_end];
        let marked = if fresh {
            line.trim_start_matches(' ')
        } else {
            line
        };
        let marker_at = at + line.len() - marked.len();
        let range = |content: &str| {
            let start = content.as_ptr() as usize - text.as_ptr() as usize;
            start..start + content.len()
        };
        if let Some(after) = marked.strip_prefix("-#") {
            // `-# ` and spaces, then the subtext, which isn't more subtext.
            let rest = after.trim_start_matches(' ');
            if rest.len() == after.len() || rest.starts_with("-#") || rest.trim().is_empty() {
                return None;
            }
            return Some(Heading {
                kind: Kind::Subtext,
                content: range(rest.trim()),
                line_end,
            });
        }
        let level = marked.bytes().take_while(|&byte| byte == b'#').count();
        if !(1..=3).contains(&level) {
            return None;
        }
        let after = &text[marker_at + level..line_end];
        let rest = after.trim_start();
        if rest.len() == after.len() || rest.trim().is_empty() {
            return None;
        }
        // Not a heading marker after a heading marker.
        let hashes = rest.bytes().take_while(|&byte| byte == b'#').count();
        if (1..=3).contains(&hashes) && rest[hashes..].starts_with(char::is_whitespace) {
            return None;
        }
        // Closing `#`s go, but a heading of nothing else keeps one.
        let rest = rest.trim_end();
        let stripped = rest.trim_end_matches('#');
        let shown = if stripped.trim().is_empty() {
            &rest[..1]
        } else {
            stripped.trim_end()
        };
        Some(Heading {
            kind: Kind::Heading(level as u8),
            content: range(shown),
            line_end,
        })
    }

    /// The list item on the line at `at`. A bullet is `-` or `*` and a number
    /// is digits and `.`, each with spaces after, and two spaces of indent go
    /// one level in.
    fn item(&self, at: usize, end: usize) -> Option<Item> {
        let text = &self.src[..end];
        let line_end = text[at..].find('\n').map_or(end, |found| at + found);
        let line = &text[at..line_end];
        let marked = line.trim_start_matches(' ');
        let indent = line.len() - marked.len();
        let (typed, width) = match marked.as_bytes().first()? {
            b'-' | b'*' => (None, 1),
            b'0'..=b'9' => {
                let digits = marked.bytes().take_while(u8::is_ascii_digit).count();
                if marked.as_bytes().get(digits) != Some(&b'.') || digits > 18 {
                    return None;
                }
                (marked[..digits].parse::<u64>().ok(), digits + 1)
            }
            _ => return None,
        };
        let rest = &marked[width..];
        let content = rest.trim_start_matches(' ');
        // A space after the bullet, then some text.
        if content.len() == rest.len() || content.trim().is_empty() {
            return None;
        }
        let mut start = at + indent + width + (rest.len() - content.len());
        let mut task = None;
        if self.options.extras {
            for (open, ticked) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                if content.starts_with(open) && !content[open.len()..].trim().is_empty() {
                    task = Some(ticked);
                    start += open.len();
                    break;
                }
            }
        }
        let mut item_end = line_end;
        while item_end > start && self.src.as_bytes()[item_end - 1] == b' ' {
            item_end -= 1;
        }
        Some(Item {
            depth: (indent / 2).min(10),
            typed: typed.filter(|_| marked.as_bytes()[0].is_ascii_digit()),
            numbered: marked.as_bytes()[0].is_ascii_digit(),
            task,
            content: start..item_end,
            line_end,
        })
    }

    /// The marker of `item` in its list, which numbers it after the item
    /// before at its depth, if that was numbered.
    fn number(&mut self, item: &Item) -> Marker {
        self.list.truncate(item.depth + 1);
        self.list.resize(item.depth + 1, None);
        if !item.numbered {
            self.list[item.depth] = None;
            return Marker::Bullet;
        }
        let number = self.list[item.depth].or(item.typed).unwrap_or(0);
        self.list[item.depth] = Some(number.saturating_add(1));
        Marker::Number(number)
    }

    /// The quote on the line at `at`.
    fn quoted(&self, at: usize, end: usize) -> Option<Quoted> {
        let text = &self.src[..end];
        let (content, all) = marker(text, at)?;
        if all {
            return Some(Quoted {
                quote: Quote::Rest,
                content: content..end,
                next: end,
            });
        }
        let mut start = content;
        loop {
            let line_end = text[start..].find('\n').map_or(end, |found| start + found);
            let next = (line_end + 1).min(end);
            match marker(text, next) {
                Some((after, false)) if line_end < end => start = after,
                _ => {
                    return Some(Quoted {
                        quote: Quote::Lines,
                        content: content..line_end,
                        next,
                    });
                }
            }
        }
    }

    /// Fenced code at `at`: three backticks, a language when it has a line
    /// to itself, and code to the next three backticks, at least a
    /// character of it, without the line breaks at either end.
    fn fence(&self, at: usize, end: usize) -> Option<Fence> {
        let text = &self.src[..end];
        if !text[at..].starts_with("```") {
            return None;
        }
        let open = at + 3;
        let language = text[open..]
            .bytes()
            .take_while(|&byte| byte.is_ascii_alphanumeric() || b"_+-.#".contains(&byte))
            .count();
        let with_language = (language > 0 && text.as_bytes().get(open + language) == Some(&b'\n'))
            .then(|| self.after_newline(open + language, end));
        with_language
            .into_iter()
            .map(|start| (start, Some(open..open + language)))
            .chain([(open, None)])
            .find_map(|(mut start, lang)| {
                while text.as_bytes().get(start) == Some(&b'\n') {
                    start = self.after_newline(start, end);
                }
                let first = text.get(start..)?.chars().next()?;
                let after_first = start + first.len_utf8();
                let close = after_first + text[after_first..].find("```")?;
                Some(Fence {
                    lang,
                    content: start..self.trim_code_end(start, close),
                    next: close + 3,
                })
            })
    }

    /// Where code that ends before `close` ends: before the line breaks at
    /// its end, and the quote's `> ` on the last line.
    fn trim_code_end(&self, start: usize, close: usize) -> usize {
        let text = &self.src[..close];
        let mut end = close;
        while end > start + 1 {
            if text.as_bytes()[end - 1] == b'\n' {
                end -= 1;
            } else if self.quote == Quote::Lines
                && let line = text[..end].rfind('\n').map_or(0, |found| found + 1)
                && line > start
                && matches!(marker(text, line), Some((after, false)) if after == end)
            {
                end = line - 1;
            } else {
                break;
            }
        }
        end
    }

    fn code(&mut self, fence: &Fence) {
        let lang = fence.lang.clone().map(|lang| &self.src[lang]);
        let at = fence.content.start as u32;
        let text = self.code_text(fence.content.clone());
        self.out.blocks.push(Block {
            kind: Kind::Code { lang, text, at },
            quoted: self.quote != Quote::None,
            inlines: Vec::new(),
        });
        self.list.clear();
    }

    /// Code's text: as typed, but for a quote's `> ` at each line's start.
    fn code_text(&self, range: Range<usize>) -> Cow<'a, str> {
        let text = &self.src[range.clone()];
        if self.quote != Quote::Lines || !text.contains('\n') {
            return Cow::Borrowed(&self.src[range]);
        }
        let limit = &self.src[..range.end];
        let mut joined = String::with_capacity(text.len());
        let mut at = range.start;
        loop {
            let line_end = limit[at..].find('\n').map_or(range.end, |found| at + found);
            joined.push_str(&limit[at..line_end]);
            if line_end >= range.end {
                break;
            }
            joined.push('\n');
            at = match marker(limit, line_end + 1) {
                Some((after, false)) => after,
                _ => line_end + 1,
            };
        }
        Cow::Owned(joined)
    }
}

/// What ends a paragraph.
enum Stop {
    End,
    /// A block starts on the line that starts here, with its table shape when
    /// one was already parsed to detect it.
    Line(usize, Option<table::Shape>),
    Fence(Fence),
}

/// Where a quote line's text starts, past its marker and the one space taken
/// with it, and whether it's `>>>`, for the line at `at` in `text`.
fn marker(text: &str, at: usize) -> Option<(usize, bool)> {
    let line = text.get(at..)?;
    let marked = line.trim_start_matches(' ');
    let after = at + line.len() - marked.len();
    if let Some(rest) = marked.strip_prefix(">>>") {
        return rest.starts_with(' ').then_some((after + 4, true));
    }
    let rest = marked.strip_prefix('>')?;
    (!rest.starts_with(">>") && rest.starts_with(' ')).then_some((after + 2, false))
}
