//! Discord's inline rules, one [`winnow`] parser each, as they are in its
//! client's `simple-markdown`: a rule that starts at a place in the text
//! either matches the shortest span that satisfies it or doesn't match.
//! Each only reads the text and says what it found.

use std::{cell::Cell, ops::Range};

use winnow::{
    Parser as _,
    combinator::{alt, delimited, opt, repeat_till},
    error::EmptyError,
    token::{any, literal, none_of, one_of, take_till, take_while},
};

use super::block::Parser;

type R<T> = Result<T, EmptyError>;

/// A span with its text's range and where it ends.
pub(super) type Span = (Range<usize>, usize);

/// What a masked link found says.
pub(super) struct Linked {
    pub text: Range<usize>,
    pub dest: Range<usize>,
    pub after: usize,
}

/// Per-`end` watermarks: once a delimiter rule scans to `end` from `at` and
/// finds no closer, no later position in `at..end` can close it either.
#[derive(Clone, Copy)]
pub(super) struct NoCloser {
    spoiler: usize,
    strong: usize,
    underline: usize,
    strike: usize,
    italic_star: usize,
    italic_underscore: usize,
    link_bracket: usize,
    link_paren: usize,
    /// Watermarks for backtick runs of length `1..=4`.
    code: [usize; 4],
    /// `(from, max_run)`: no backtick run longer than `max_run` exists in `from..end`.
    code_over: (usize, usize),
}

impl NoCloser {
    pub(super) fn new() -> Self {
        Self {
            spoiler: usize::MAX,
            strong: usize::MAX,
            underline: usize::MAX,
            strike: usize::MAX,
            italic_star: usize::MAX,
            italic_underscore: usize::MAX,
            link_bracket: usize::MAX,
            link_paren: usize::MAX,
            code: [usize::MAX; 4],
            code_over: (usize::MAX, 0),
        }
    }

    fn code_fails(&self, at: usize, ticks: usize) -> bool {
        if ticks <= 4 && at >= self.code[ticks - 1] {
            return true;
        }
        at >= self.code_over.0 && ticks > self.code_over.1
    }

    fn mark_code_failed(&mut self, scan_start: usize, ticks: usize, max_run: usize) {
        if ticks <= 4 && scan_start < self.code[ticks - 1] {
            self.code[ticks - 1] = scan_start;
        }
        if scan_start < self.code_over.0 {
            self.code_over = (scan_start, max_run);
        }
    }
}

impl Parser<'_> {
    /// Where `input`, a part of the message's text, starts in it.
    pub(super) fn pos(&self, input: &str) -> usize {
        input.as_ptr() as usize - self.src.as_ptr() as usize
    }

    /// The mark that starts at `at`, by its place in the list.
    pub(super) fn mark_at(&self, at: usize) -> Option<usize> {
        let found = self.marks.partition_point(|mark| (mark.at as usize) < at);
        self.marks
            .get(found)
            .filter(|mark| mark.at as usize == at)
            .map(|_| found)
    }

    /// How long the mark that starts at `at` is, if one does.
    #[inline]
    fn mark_len(&self, at: usize) -> Option<usize> {
        if self.marks.is_empty() {
            return None;
        }
        self.mark_at(at).map(|found| self.marks[found].len as usize)
    }

    /// Whether a mark ends at `at`, which makes what's before it not a word.
    fn mark_ends_at(&self, at: usize) -> bool {
        if self.marks.is_empty() {
            return false;
        }
        let found = self.marks.partition_point(|mark| mark.range().end < at);
        self.marks
            .get(found)
            .is_some_and(|mark| mark.range().end == at)
    }

    /// One character of a span's text, or a mark whole; and, where
    /// `escapes`, the character a backslash escapes with it.
    fn unit(&self, input: &mut &str, escapes: bool) -> R<()> {
        if let Some(len) = self.mark_len(self.pos(input)) {
            *input = &input[len.min(input.len())..];
            return Ok(());
        }
        let first = any.parse_next(input)?;
        if escapes && first == '\\' {
            opt(any).parse_next(input)?;
        }
        Ok(())
    }

    /// `open`, some text, then `close` not followed by `after`, as the rules
    /// for bold, underline, strike and spoilers are.
    fn wrapped(
        &self,
        at: usize,
        end: usize,
        (open, close): (&str, &str),
        after: Option<char>,
        escapes: bool,
        failed: &mut usize,
    ) -> Option<Span> {
        if at >= *failed {
            return None;
        }
        let mut input = self.src[at..end].strip_prefix(open)?;
        let closer = |input: &mut &str| -> R<()> {
            literal(close).void().parse_next(input)?;
            match after {
                Some(next) if input.starts_with(next) => Err(EmptyError),
                _ => Ok(()),
            }
        };
        if repeat_till::<_, _, (), _, _, _, _>(1.., |i: &mut &str| self.unit(i, escapes), closer)
            .parse_next(&mut input)
            .is_err()
        {
            if at < *failed {
                *failed = at;
            }
            return None;
        }
        let after = self.pos(input);
        Some((at + open.len()..after - close.len(), after))
    }

    pub(super) fn spoiler(&self, at: usize, end: usize, no_closer: &mut NoCloser) -> Option<Span> {
        self.wrapped(at, end, ("||", "||"), None, false, &mut no_closer.spoiler)
    }

    pub(super) fn strong(&self, at: usize, end: usize, no_closer: &mut NoCloser) -> Option<Span> {
        self.wrapped(
            at,
            end,
            ("**", "**"),
            Some('*'),
            true,
            &mut no_closer.strong,
        )
    }

    pub(super) fn underline(
        &self,
        at: usize,
        end: usize,
        no_closer: &mut NoCloser,
    ) -> Option<Span> {
        self.wrapped(
            at,
            end,
            ("__", "__"),
            Some('_'),
            true,
            &mut no_closer.underline,
        )
    }

    pub(super) fn strike(&self, at: usize, end: usize, no_closer: &mut NoCloser) -> Option<Span> {
        self.wrapped(
            at,
            end,
            ("~~", "~~"),
            Some('_'),
            true,
            &mut no_closer.strike,
        )
    }

    /// `*text*`: a character that isn't white space after the opener, and
    /// none before the closer. A `**` inside doesn't close it.
    pub(super) fn italic_star(
        &self,
        at: usize,
        end: usize,
        no_closer: &mut NoCloser,
    ) -> Option<Span> {
        if at >= no_closer.italic_star {
            return None;
        }
        let mut rest = self.src[at..end].strip_prefix('*')?;
        if !rest.starts_with(|c: char| !c.is_whitespace()) {
            return None;
        }
        let mut units = 0usize;
        while !rest.is_empty() {
            if units >= 1
                && let Some(after) = rest.strip_prefix('*')
                && !after.starts_with('*')
            {
                let close_end = self.pos(after);
                return Some((at + 1..close_end - 1, close_end));
            }
            if let Some(len) = self.mark_len(self.pos(rest)) {
                rest = &rest[len.min(rest.len())..];
                units += 1;
                continue;
            }
            if let Some(after) = rest.strip_prefix("**") {
                rest = after;
                units += 1;
                continue;
            }
            if let Some(after) = rest.strip_prefix('\\') {
                let Some(next) = after.chars().next() else {
                    if at < no_closer.italic_star {
                        no_closer.italic_star = at;
                    }
                    return None;
                };
                rest = &after[next.len_utf8()..];
                units += 1;
                continue;
            }
            let first = rest.chars().next()?;
            if first.is_whitespace() {
                let after_ws = rest.trim_start_matches(char::is_whitespace);
                if after_ws.is_empty() {
                    if at < no_closer.italic_star {
                        no_closer.italic_star = at;
                    }
                    return None;
                }
                if let Some(after) = after_ws.strip_prefix("**") {
                    rest = after;
                    units += 1;
                    continue;
                }
                if let Some(after) = after_ws.strip_prefix('\\') {
                    let Some(next) = after.chars().next() else {
                        if at < no_closer.italic_star {
                            no_closer.italic_star = at;
                        }
                        return None;
                    };
                    rest = &after[next.len_utf8()..];
                    units += 1;
                    continue;
                }
                if let Some(len) = self.mark_len(self.pos(after_ws)) {
                    rest = &after_ws[len.min(after_ws.len())..];
                    units += 1;
                    continue;
                }
                let next = after_ws.chars().next()?;
                if next == '*' {
                    // Stops before whitespace followed by a lone `*`.
                    return None;
                }
                rest = &after_ws[next.len_utf8()..];
                units += 1;
                continue;
            }
            if first == '*' {
                // Stops before an unclosed lone `*` after opener or `**`.
                return None;
            }
            rest = &rest[first.len_utf8()..];
            units += 1;
        }
        if at < no_closer.italic_star {
            no_closer.italic_star = at;
        }
        None
    }

    /// `_text_`, where neither underscore is in a word, as ASCII has words.
    pub(super) fn italic_underscore(
        &self,
        at: usize,
        end: usize,
        no_closer: &mut NoCloser,
    ) -> Option<Span> {
        if at >= no_closer.italic_underscore {
            return None;
        }
        let before = self.src[..at].chars().next_back();
        if before.is_some_and(is_word) && !self.mark_ends_at(at) {
            return None;
        }
        let mut rest = self.src[at..end].strip_prefix('_')?;
        let mut units = 0usize;
        while !rest.is_empty() {
            if units >= 1
                && let Some(after) = rest.strip_prefix('_')
                && !after.starts_with(is_word)
            {
                let close_end = self.pos(after);
                return Some((at + 1..close_end - 1, close_end));
            }
            if let Some(len) = self.mark_len(self.pos(rest)) {
                rest = &rest[len.min(rest.len())..];
                units += 1;
                continue;
            }
            if let Some(after) = rest.strip_prefix("__") {
                rest = after;
                units += 1;
                continue;
            }
            if let Some(after) = rest.strip_prefix('\\') {
                let Some(next) = after.chars().next() else {
                    if at < no_closer.italic_underscore {
                        no_closer.italic_underscore = at;
                    }
                    return None;
                };
                rest = &after[next.len_utf8()..];
                units += 1;
                continue;
            }
            let first = rest.chars().next()?;
            if first == '_' {
                // Stops before `_` followed by a word character (or right after opener).
                return None;
            }
            rest = &rest[first.len_utf8()..];
            units += 1;
        }
        if at < no_closer.italic_underscore {
            no_closer.italic_underscore = at;
        }
        None
    }

    /// Inline code: a run of backticks, any text, then a run of as many. Only
    /// a space next to a backtick is taken off the text.
    pub(super) fn code_span(
        &self,
        at: usize,
        end: usize,
        no_closer: &mut NoCloser,
    ) -> Option<Span> {
        let bytes = self.src.as_bytes();
        let ticks = self.run(at, end, b'`');
        if no_closer.code_fails(at, ticks) {
            return None;
        }
        let start = at + ticks;
        let scan_start = start + self.src[start..end].chars().next()?.len_utf8();
        let mut i = scan_start;
        let mut max_run = 0usize;
        while i < end {
            if let Some(len) = self.mark_len(i) {
                i += len;
            } else if bytes[i] == b'`' {
                let run = self.run(i, end, b'`');
                if run == ticks {
                    return Some((self.trim_code(start..i), i + ticks));
                }
                max_run = max_run.max(run);
                i += run;
            } else {
                i += 1;
            }
        }
        no_closer.mark_code_failed(scan_start, ticks, max_run);
        None
    }

    fn trim_code(&self, range: Range<usize>) -> Range<usize> {
        let text = &self.src[range.clone()];
        let (mut start, mut end) = (range.start, range.end);
        if text.starts_with(' ') && text.trim_start_matches(' ').starts_with('`') {
            start += 1;
        }
        if text.ends_with(' ') && text.trim_end_matches(' ').ends_with('`') {
            end -= 1;
        }
        start.min(end)..end
    }

    /// `[text](address "title")`: the text may have brackets in pairs, the
    /// address may have parentheses in pairs, and `<>` around it hide.
    pub(super) fn link(&self, at: usize, end: usize, no_closer: &mut NoCloser) -> Option<Linked> {
        if at >= no_closer.link_bracket {
            return None;
        }
        let bytes = self.src.as_bytes();
        let mut depth = 0usize;
        let mut saw_close_bracket = false;
        let mut i = at + 1;
        let close = loop {
            if i >= end {
                if !saw_close_bracket && at < no_closer.link_bracket {
                    no_closer.link_bracket = at;
                }
                return None;
            }
            if let Some(len) = self.mark_len(i) {
                i += len;
                continue;
            }
            match bytes[i] {
                b'\\' => i += 1,
                b'[' => depth += 1,
                b']' if depth == 0 => break i,
                b']' => {
                    saw_close_bracket = true;
                    depth -= 1;
                }
                _ => {}
            }
            i += 1;
        };
        if close == at + 1 || bytes.get(close + 1) != Some(&b'(') {
            return None;
        }
        let dest_start = close + 2;
        if dest_start >= no_closer.link_paren {
            return None;
        }
        let mut input = &self.src[dest_start..end];
        take_while::<_, _, EmptyError>(0.., char::is_whitespace)
            .parse_next(&mut input)
            .ok()?;
        input = input.strip_prefix('<').unwrap_or(input);
        let start = self.pos(input);
        let finished = Cell::new(start);
        let saw_paren = Cell::new(false);
        let unit = |input: &mut &str| -> R<()> {
            alt((
                delimited('(', take_till(0.., ')'), ')').map(|_| saw_paren.set(true)),
                ('\\', any).void(),
                none_of(|c: char| c.is_whitespace() || c == '\\').void(),
            ))
            .parse_next(input)
        };
        let finish = |input: &mut &str| -> R<()> {
            finished.set(self.pos(input));
            opt('>').parse_next(input)?;
            alt((
                (
                    take_while(1.., char::is_whitespace),
                    one_of(['"', '\'']),
                    repeat_till::<_, _, (), _, _, _, _>(
                        0..,
                        any.void(),
                        (
                            one_of(['"', '\'']),
                            take_while(0.., char::is_whitespace),
                            ')',
                        ),
                    ),
                )
                    .void(),
                (take_while(0.., char::is_whitespace), ')').void(),
            ))
            .parse_next(input)
        };
        if repeat_till::<_, _, (), _, _, _, _>(0.., unit, finish)
            .parse_next(&mut input)
            .is_err()
        {
            if !saw_paren.get()
                && (input.is_empty() || input == "\\")
                && dest_start < no_closer.link_paren
            {
                no_closer.link_paren = dest_start;
            }
            return None;
        }
        Some(Linked {
            text: at + 1..close,
            dest: start..finished.get(),
            after: self.pos(input),
        })
    }

    /// `<scheme:/address>`, which links without its brackets.
    pub(super) fn autolink(&self, at: usize, end: usize) -> Option<Span> {
        let mut input = &self.src[at..end];
        input = input.strip_prefix('<')?;
        take_while::<_, _, EmptyError>(1.., |c: char| !matches!(c, ':' | ' ' | '>'))
            .parse_next(&mut input)
            .ok()?;
        input = input.strip_prefix(":/")?;
        take_while::<_, _, EmptyError>(1.., |c: char| !matches!(c, ' ' | '>'))
            .parse_next(&mut input)
            .ok()?;
        input = input.strip_prefix('>')?;
        let after = self.pos(input);
        Some((at + 1..after - 1, after))
    }

    /// `<name@host.tld>` and `<+1 555…>`, which show without their brackets.
    pub(super) fn contact(&self, at: usize, end: usize) -> Option<Span> {
        let inner = self.src[at + 1..end].split_once('>')?.0;
        let plain = |c: char| !c.is_whitespace() && !matches!(c, '<' | '>' | '@');
        let email = inner.split_once('@').is_some_and(|(name, host)| {
            !name.is_empty()
                && name.chars().all(plain)
                && host.contains('.')
                && host.chars().all(plain)
                && !host.starts_with('.')
                && !host.ends_with('.')
        });
        let phone = inner.strip_prefix('+').is_some_and(|digits| {
            digits.len() >= 5
                && digits.chars().next().is_some_and(|c| c.is_ascii_digit())
                && digits
                    .chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '(' | ')'))
        });
        (email || phone).then_some((at + 1..at + 1 + inner.len(), at + inner.len() + 2))
    }

    /// An `http://` or `https://` address, not in a word, which stops before
    /// a mark.
    pub(super) fn address(&self, at: usize, end: usize) -> Option<usize> {
        if self.src[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
        {
            return None;
        }
        let found = crate::links::address_end(&self.src[..end], at)?;
        let next = self.marks.partition_point(|mark| (mark.at as usize) <= at);
        let stop = self.marks.get(next).map_or(end, |mark| mark.at as usize);
        let found = found.min(stop);
        (found > at + "http://".len()).then_some(found)
    }
}

/// `\w` in a JavaScript pattern without the `u` flag, as Discord's client has it.
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
