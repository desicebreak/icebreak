//! Discord's inline rules, one [`winnow`] parser each, as they are in its
//! client's `simple-markdown`: a rule that starts at a place in the text
//! either matches the shortest span that satisfies it or doesn't match.
//! Each only reads the text and says what it found.

use std::{cell::Cell, ops::Range};

use winnow::{
    Parser as _,
    combinator::{alt, delimited, not, opt, repeat_till},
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
    fn mark_len(&self, at: usize) -> Option<usize> {
        if self.marks.is_empty() {
            return None;
        }
        self.mark_at(at).map(|found| self.marks[found].len as usize)
    }

    /// Whether a mark ends at `at`, which makes what's before it not a word.
    fn mark_ends_at(&self, at: usize) -> bool {
        !self.marks.is_empty() && self.marks.iter().any(|mark| mark.range().end == at)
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

    /// A character that isn't white space, `*` or a backslash, or a mark
    /// whole.
    fn plain_unit(&self, input: &mut &str) -> R<()> {
        if let Some(len) = self.mark_len(self.pos(input)) {
            *input = &input[len.min(input.len())..];
            return Ok(());
        }
        none_of(|c: char| c.is_whitespace() || c == '*' || c == '\\')
            .void()
            .parse_next(input)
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
    ) -> Option<Span> {
        let mut input = &self.src[at..end];
        literal::<_, _, EmptyError>(open)
            .parse_next(&mut input)
            .ok()?;
        let closer = |input: &mut &str| -> R<()> {
            literal(close).void().parse_next(input)?;
            match after {
                Some(next) if input.starts_with(next) => Err(EmptyError),
                _ => Ok(()),
            }
        };
        repeat_till::<_, _, (), _, _, _, _>(1.., |i: &mut &str| self.unit(i, escapes), closer)
            .parse_next(&mut input)
            .ok()?;
        let after = self.pos(input);
        Some((at + open.len()..after - close.len(), after))
    }

    pub(super) fn spoiler(&self, at: usize, end: usize) -> Option<Span> {
        self.wrapped(at, end, ("||", "||"), None, false)
    }

    pub(super) fn strong(&self, at: usize, end: usize) -> Option<Span> {
        self.wrapped(at, end, ("**", "**"), Some('*'), true)
    }

    pub(super) fn underline(&self, at: usize, end: usize) -> Option<Span> {
        self.wrapped(at, end, ("__", "__"), Some('_'), true)
    }

    pub(super) fn strike(&self, at: usize, end: usize) -> Option<Span> {
        self.wrapped(at, end, ("~~", "~~"), Some('_'), true)
    }

    /// `*text*`: a character that isn't white space after the opener, and
    /// none before the closer. A `**` inside doesn't close it.
    pub(super) fn italic_star(&self, at: usize, end: usize) -> Option<Span> {
        let mut input = &self.src[at..end];
        input = input.strip_prefix('*')?;
        if !input.starts_with(|c: char| !c.is_whitespace()) {
            return None;
        }
        let unit = |input: &mut &str| -> R<()> {
            if let Some(len) = self.mark_len(self.pos(input)) {
                *input = &input[len.min(input.len())..];
                return Ok(());
            }
            alt((
                "**".void(),
                ('\\', any).void(),
                (
                    take_while(1.., char::is_whitespace),
                    alt((('\\', any).void(), "**".void(), |input: &mut &str| {
                        self.plain_unit(input)
                    })),
                )
                    .void(),
                |input: &mut &str| self.plain_unit(input),
            ))
            .parse_next(input)
        };
        let closer = |input: &mut &str| -> R<()> {
            '*'.parse_next(input)?;
            not('*').parse_next(input)
        };
        repeat_till::<_, _, (), _, _, _, _>(1.., unit, closer)
            .parse_next(&mut input)
            .ok()?;
        let after = self.pos(input);
        Some((at + 1..after - 1, after))
    }

    /// `_text_`, where neither underscore is in a word, as ASCII has words.
    pub(super) fn italic_underscore(&self, at: usize, end: usize) -> Option<Span> {
        let before = self.src[..at].chars().next_back();
        if before.is_some_and(is_word) && !self.mark_ends_at(at) {
            return None;
        }
        let mut input = &self.src[at..end];
        input = input.strip_prefix('_')?;
        let unit = |input: &mut &str| -> R<()> {
            if let Some(len) = self.mark_len(self.pos(input)) {
                *input = &input[len.min(input.len())..];
                return Ok(());
            }
            alt(("__".void(), ('\\', any).void(), none_of(['\\', '_']).void())).parse_next(input)
        };
        let closer = |input: &mut &str| -> R<()> {
            '_'.parse_next(input)?;
            not(one_of(is_word)).parse_next(input)
        };
        repeat_till::<_, _, (), _, _, _, _>(1.., unit, closer)
            .parse_next(&mut input)
            .ok()?;
        let after = self.pos(input);
        Some((at + 1..after - 1, after))
    }

    /// Inline code: a run of backticks, any text, then a run of as many. Only
    /// a space next to a backtick is taken off the text.
    pub(super) fn code_span(&self, at: usize, end: usize) -> Option<Span> {
        let bytes = self.src.as_bytes();
        let ticks = self.run(at, end, b'`');
        let start = at + ticks;
        let mut i = start + self.src[start..end].chars().next()?.len_utf8();
        while i < end {
            if let Some(len) = self.mark_len(i) {
                i += len;
            } else if bytes[i] == b'`' {
                let run = self.run(i, end, b'`');
                if run == ticks {
                    return Some((self.trim_code(start..i), i + ticks));
                }
                i += run;
            } else {
                i += 1;
            }
        }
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
    pub(super) fn link(&self, at: usize, end: usize) -> Option<Linked> {
        let bytes = self.src.as_bytes();
        let mut depth = 0usize;
        let mut i = at + 1;
        let close = loop {
            if i >= end {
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
                b']' => depth -= 1,
                _ => {}
            }
            i += 1;
        };
        if close == at + 1 || bytes.get(close + 1) != Some(&b'(') {
            return None;
        }
        let mut input = &self.src[close + 2..end];
        take_while::<_, _, EmptyError>(0.., char::is_whitespace)
            .parse_next(&mut input)
            .ok()?;
        input = input.strip_prefix('<').unwrap_or(input);
        let start = self.pos(input);
        let finished = Cell::new(start);
        let unit = |input: &mut &str| -> R<()> {
            alt((
                delimited('(', take_till(0.., ')'), ')').void(),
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
        repeat_till::<_, _, (), _, _, _, _>(0.., unit, finish)
            .parse_next(&mut input)
            .ok()?;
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
