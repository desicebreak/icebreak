//! A search of messages as Discord's search box reads it: words, and
//! filters such as `from:bob`, `in:general` and `has:image`, which become
//! the query string of `GET /guilds/{id}/messages/search` or
//! `GET /channels/{id}/messages/search`.
//!
//! It follows the client's tokenizer (its `SearchTokenizer` and the token
//! rules beside it): a filter's key may start anywhere, even inside a word;
//! the answer after it, spaces first allowed, counts only when it checks
//! out, as a person or channel that exists; and whatever isn't a key or an
//! answer is the words to find. A key left without an answer asks for
//! nothing. Nothing here fails: a value Discord wouldn't take is words.

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, TimeZone};

mod word;

pub use word::*;

/// The order results come in, as the results' Sort menu offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    Relevant,
}

impl Sort {
    /// `sort_by` and `sort_order`, as Discord's client sends them.
    pub fn params(self) -> [(&'static str, String); 2] {
        let (by, order) = match self {
            Self::Newest => ("timestamp", "desc"),
            Self::Oldest => ("timestamp", "asc"),
            Self::Relevant => ("relevance", "desc"),
        };
        [("sort_by", by.to_owned()), ("sort_order", order.to_owned())]
    }
}

/// A filter, by its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    From,
    Mentions,
    Has,
    LinkFrom,
    FileType,
    FileName,
    Before,
    /// `during:`, or `on:`.
    During,
    After,
    In,
    Pinned,
    AuthorType,
}

/// The filters' keys in the order the client tries them, any letter case.
const KEYS: [(Filter, &str); 13] = [
    (Filter::From, "from:"),
    (Filter::Mentions, "mentions:"),
    (Filter::Has, "has:"),
    (Filter::LinkFrom, "linkfrom:"),
    (Filter::FileType, "filetype:"),
    (Filter::FileName, "filename:"),
    (Filter::Before, "before:"),
    (Filter::During, "on:"),
    (Filter::During, "during:"),
    (Filter::After, "after:"),
    (Filter::In, "in:"),
    (Filter::Pinned, "pinned:"),
    (Filter::AuthorType, "authortype:"),
];

impl Filter {
    /// Its key as the box writes it.
    pub fn key(self) -> &'static str {
        match self {
            Self::From => "from:",
            Self::Mentions => "mentions:",
            Self::Has => "has:",
            Self::LinkFrom => "linkFrom:",
            Self::FileType => "fileType:",
            Self::FileName => "fileName:",
            Self::Before => "before:",
            Self::During => "during:",
            Self::After => "after:",
            Self::In => "in:",
            Self::Pinned => "pinned:",
            Self::AuthorType => "authorType:",
        }
    }
}

/// What `has:` takes, as Discord names each in its box and in its API: a
/// forwarded message is a snapshot. Listed as its suggestions are.
pub const HAS: [(&str, &str); 9] = [
    ("image", "image"),
    ("video", "video"),
    ("link", "link"),
    ("file", "file"),
    ("embed", "embed"),
    ("sound", "sound"),
    ("poll", "poll"),
    ("sticker", "sticker"),
    ("forward", "snapshot"),
];

/// What `authorType:` takes, which the API calls the same.
pub const AUTHOR_TYPES: [(&str, &str); 3] =
    [("user", "user"), ("bot", "bot"), ("webhook", "webhook")];

/// Who `from:` or `mentions:` names, as it was typed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    /// A user id, which Discord takes as it is.
    Id(String),
    /// `@me`: this account.
    Me,
    /// An old-style `name#1234`.
    Tag(String, String),
    /// A username.
    Username(String),
}

/// What a search's text is checked against, as Discord's box checks it.
pub trait Context {
    /// Whether `in:` is a filter here: in a server, not in a DM.
    fn has_channels(&self) -> bool;
    /// The ids of the channels and threads called exactly `name`.
    fn channels_named(&self, name: &str) -> Vec<String>;
    /// The user `who` names, by id, if there is one.
    fn person(&self, who: &Who) -> Option<String>;
}

/// A piece of a search's text, by its byte range in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Words to find, spaces and all.
    Text,
    /// A filter's key.
    Key(Filter),
    /// The answer to the key before it.
    Answer(Filter, Answer),
}

/// What an answer asks of the messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A query string value, under its name.
    Value(&'static str, String),
    /// The channels and threads `in:` picks.
    Channels(Vec<String>),
    /// The snowflakes a message falls after (`min_id`) and before (`max_id`).
    Dates { min: Option<u64>, max: Option<u64> },
}

/// A search's text, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub tokens: Vec<Token>,
}

/// The longest search Discord's box takes, in characters.
pub const MAX_LENGTH: usize = 512;

/// When Discord's snowflakes start: 2015 began, in Unix milliseconds.
const DISCORD_EPOCH: u64 = 1_420_070_400_000;

impl Query {
    /// Reads `text` as Discord's box does, with dates read at `now`.
    pub fn parse<Tz: TimeZone>(text: &str, context: &dyn Context, now: &DateTime<Tz>) -> Self {
        let mut tokens: Vec<Token> = Vec::new();
        let mut words = None::<usize>;
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            // An answer only right after its key, then a key.
            let answered = match tokens.last() {
                Some(Token {
                    end,
                    kind: Kind::Key(filter),
                    ..
                }) if *end == at => answer(*filter, rest, context, now)
                    .map(|(length, answer)| (length, Kind::Answer(*filter, answer))),
                _ => None,
            };
            let found = answered
                .or_else(|| key(rest, context).map(|(length, filter)| (length, Kind::Key(filter))));
            let Some((length, kind)) = found else {
                words.get_or_insert(at);
                at += rest.chars().next().map_or(1, char::len_utf8);
                continue;
            };
            if let Some(start) = words.take() {
                tokens.push(Token {
                    start,
                    end: at,
                    kind: Kind::Text,
                });
            }
            tokens.push(Token {
                start: at,
                end: at + length,
                kind,
            });
            at += length;
        }
        if let Some(start) = words {
            tokens.push(Token {
                start,
                end: text.len(),
                kind: Kind::Text,
            });
        }
        Self {
            text: text.to_owned(),
            tokens,
        }
    }

    /// The query string for Discord, as the client builds it: each name
    /// where it first comes, its values once each, the words as one
    /// `content`, and the last date for each end. Keys alone ask nothing.
    pub fn params(&self) -> Vec<(&'static str, String)> {
        let mut named: Vec<(&'static str, Vec<String>)> = Vec::new();
        let mut add = |name: &'static str, value: String| {
            let index = named
                .iter()
                .position(|(known, _)| *known == name)
                .unwrap_or_else(|| {
                    named.push((name, Vec::new()));
                    named.len() - 1
                });
            let values = &mut named[index].1;
            if matches!(name, "min_id" | "max_id") {
                values.clear();
            }
            if !values.contains(&value) {
                values.push(value);
            }
        };
        for token in &self.tokens {
            match &token.kind {
                Kind::Key(_) => {}
                Kind::Text => add(
                    "content",
                    self.text[token.start..token.end].trim().to_owned(),
                ),
                Kind::Answer(_, Answer::Value(name, value)) => add(name, value.clone()),
                Kind::Answer(_, Answer::Channels(ids)) => {
                    for id in ids {
                        add("channel_id", id.clone());
                    }
                }
                Kind::Answer(_, Answer::Dates { min, max }) => {
                    if let Some(min) = min {
                        add("min_id", min.to_string());
                    }
                    if let Some(max) = max {
                        add("max_id", max.to_string());
                    }
                }
            }
        }
        let mut params = Vec::new();
        for (name, values) in named {
            if name == "content" {
                let content = values.join(" ").trim().to_owned();
                if !content.is_empty() {
                    params.push((name, content));
                }
            } else {
                params.extend(values.into_iter().map(|value| (name, value)));
            }
        }
        params
    }

    /// Whether it asks for nothing, as a box holding only keys does, which
    /// Discord doesn't search.
    pub fn is_empty(&self) -> bool {
        self.params().is_empty()
    }

    /// How many filters it has answers for.
    pub fn filters(&self) -> usize {
        self.tokens
            .iter()
            .filter(|token| matches!(token.kind, Kind::Answer(..)))
            .count()
    }
}

/// Whether `text` asks Discord for anything: Discord's box doesn't search
/// when it holds only filters' keys. `server` says whether `in:` is a
/// filter. It's read as if nobody and no channel had a name, which leaves
/// a person's or channel's answer as words, so it asks something, and
/// leaves a key after such an answer a key: only a username that is also
/// a key, as in `from: has:` with someone called has, is missed.
pub fn asks_anything(text: &str, server: bool) -> bool {
    struct Nameless(bool);
    impl Context for Nameless {
        fn has_channels(&self) -> bool {
            self.0
        }
        fn channels_named(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
        fn person(&self, _: &Who) -> Option<String> {
            None
        }
    }
    !Query::parse(text, &Nameless(server), &chrono::Utc::now()).is_empty()
}

/// The key at the start of `text`, and its length.
fn key(text: &str, context: &dyn Context) -> Option<(usize, Filter)> {
    let (filter, key) = KEYS
        .iter()
        .find(|(_, key)| starts_with_any_case(text, key))?;
    (*filter != Filter::In || context.has_channels()).then_some((key.len(), *filter))
}

fn starts_with_any_case(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(start))
}

/// The answer to `filter` at the start of `text`, if it checks out, and
/// its length with the spaces before it.
fn answer<Tz: TimeZone>(
    filter: Filter,
    text: &str,
    context: &dyn Context,
    now: &DateTime<Tz>,
) -> Option<(usize, Answer)> {
    let spaces = text.len() - text.trim_start().len();
    let rest = &text[spaces..];
    let (length, answer) = match filter {
        Filter::From | Filter::Mentions => {
            let (length, who) = who(rest)?;
            let id = match &who {
                Who::Id(id) => Some(id.clone()),
                who => context.person(who),
            }?;
            let name = if filter == Filter::From {
                "author_id"
            } else {
                "mentions"
            };
            (length, Answer::Value(name, id))
        }
        Filter::Has => word(rest, "has", &HAS)?,
        Filter::AuthorType => word(rest, "author_type", &AUTHOR_TYPES)?,
        Filter::Pinned => {
            let (length, value) = ["true", "false"]
                .into_iter()
                .find(|word| starts_with_any_case(rest, word))
                .map(|word| (word.len(), &rest[..word.len()]))?;
            // The client takes them in small letters only.
            if value != "true" && value != "false" {
                return None;
            }
            (length, Answer::Value("pinned", value.to_owned()))
        }
        Filter::LinkFrom | Filter::FileType | Filter::FileName => {
            let length = rest.find(char::is_whitespace).unwrap_or(rest.len());
            if length == 0 {
                return None;
            }
            let name = match filter {
                Filter::LinkFrom => "link_hostname",
                Filter::FileType => "attachment_extension",
                _ => "attachment_filename",
            };
            (length, Answer::Value(name, rest[..length].to_owned()))
        }
        Filter::In => {
            let (length, value) = channel(rest)?;
            let ids = if is_snowflake(value) {
                vec![value.to_owned()]
            } else {
                let name = if value.starts_with('"') && value.ends_with('"') {
                    unescape(value.get(1..value.len() - 1).unwrap_or_default())
                } else {
                    value.to_owned()
                };
                context.channels_named(&name)
            };
            if ids.is_empty() {
                return None;
            }
            (length, Answer::Channels(ids))
        }
        Filter::Before | Filter::During | Filter::After => {
            let length = date_length(rest)?;
            let (start, end) = period(&rest[..length].to_lowercase(), now)?;
            let (min, max) = match filter {
                Filter::Before => (None, Some(start)),
                Filter::After => (Some(end), None),
                _ => (Some(start), Some(end)),
            };
            (length, Answer::Dates { min, max })
        }
    };
    Some((spaces + length, answer))
}

#[cfg(test)]
mod tests;
