//! Discord's `<…>` tags: the mentions, emoji, times, command mentions and
//! guild navigation a message writes in angle brackets, and `@everyone` and
//! `@here`, which need none.

use winnow::{
    ascii::digit1,
    combinator::{alt, opt, preceded, separated, terminated},
    error::EmptyError,
    prelude::*,
    token::{one_of, take_while},
};

type R<T> = Result<T, EmptyError>;

/// A tag, borrowing the text it was written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tag<'a> {
    /// `<@id>` and `<@!id>`.
    User(&'a str),
    /// `<@&id>`.
    Role(&'a str),
    /// `<#id>`.
    Channel(&'a str),
    /// `<:name:id>` and `<a:name:id>`.
    Emoji {
        name: &'a str,
        id: &'a str,
        animated: bool,
    },
    /// `<t:seconds>` and `<t:seconds:style>`.
    Time {
        seconds: i64,
        style: Option<&'a str>,
    },
    /// `</name:id>`, `</name sub:id>` and `</name group sub:id>`: what is
    /// between the slash and the colon, and the id.
    Command { name: &'a str, id: &'a str },
    /// `<id:customize>`, `<id:browse>`, `<id:guide>`, `<id:home>` and
    /// `<id:linked-roles>`, with a role's id after a colon for the last.
    Navigation(&'a str),
    /// `@everyone`.
    Everyone,
    /// `@here`.
    Here,
}

/// The tag `text` starts with, and how long it is in bytes.
pub fn parse(text: &str) -> Option<(Tag<'_>, usize)> {
    let mut input = text;
    let tag = if text.starts_with('@') {
        group(&mut input)
    } else {
        angle(&mut input)
    }
    .ok()?;
    Some((tag, text.len() - input.len()))
}

fn group<'a>(input: &mut &'a str) -> R<Tag<'a>> {
    alt(("@everyone".value(Tag::Everyone), "@here".value(Tag::Here))).parse_next(input)
}

fn angle<'a>(input: &mut &'a str) -> R<Tag<'a>> {
    preceded(
        '<',
        terminated(alt((mention, emoji, time, command, navigation)), '>'),
    )
    .parse_next(input)
}

fn mention<'a>(input: &mut &'a str) -> R<Tag<'a>> {
    alt((
        preceded("@&", digit1).map(Tag::Role),
        preceded(("@", opt('!')), digit1).map(Tag::User),
        preceded('#', digit1).map(Tag::Channel),
    ))
    .parse_next(input)
}

fn emoji<'a>(input: &mut &'a str) -> R<Tag<'a>> {
    let animated = opt('a').parse_next(input)?.is_some();
    ':'.parse_next(input)?;
    let name =
        take_while(1.., |c: char| c.is_ascii_alphanumeric() || c == '_').parse_next(input)?;
    ':'.parse_next(input)?;
    let id = digit1.parse_next(input)?;
    Ok(Tag::Emoji { name, id, animated })
}

/// The styles Discord's client knows for a time.
const STYLES: &str = "tTdDfFsSR";

fn time<'a>(input: &mut &'a str) -> R<Tag<'a>> {
    "t:".parse_next(input)?;
    let digits = (opt('-'), digit1).take().parse_next(input)?;
    if digits.len() > 18 {
        return Err(EmptyError);
    }
    let seconds = digits.parse().map_err(|_| EmptyError)?;
    let style =
        opt(preceded(':', one_of(|c: char| STYLES.contains(c))).take()).parse_next(input)?;
    Ok(Tag::Time {
        seconds,
        style: style.map(|style| &style[1..]),
    })
}

fn command<'a>(input: &mut &'a str) -> R<Tag<'a>> {
    '/'.parse_next(input)?;
    let name = separated::<_, _, (), _, _, _, _>(1..=3, word, ' ')
        .take()
        .parse_next(input)?;
    ':'.parse_next(input)?;
    let id = digit1.parse_next(input)?;
    Ok(Tag::Command { name, id })
}

/// A word of a command's name.
fn word<'a>(input: &mut &'a str) -> R<&'a str> {
    take_while(1..=32, |c: char| {
        c.is_alphanumeric() || matches!(c, '-' | '_' | '\'')
    })
    .parse_next(input)
}

fn navigation<'a>(input: &mut &'a str) -> R<Tag<'a>> {
    preceded(
        (alt(("id", digit1)), ':'),
        alt((
            ("linked-roles", opt(preceded(':', digit1))).take(),
            alt(("customize", "browse", "guide", "home")),
        )),
    )
    .map(Tag::Navigation)
    .parse_next(input)
}
