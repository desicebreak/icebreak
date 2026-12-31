//! Messages' text. The core parses a message once into rich text, by
//! Discord's Markdown or Matrix's CommonMark; `rich_text` draws it. Only
//! the visible rows are built, and unchanged bodies reuse the mounted
//! subtree.

use std::hash::{DefaultHasher, Hash, Hasher};

use icebreak_app_state::Action;
use icebreak_model::{
    chat::{ChatMessage, CustomEmoji},
    network::Markup,
};
use icebreak_text::{
    discord_markdown::{self, Options},
    links, matrix_markdown,
    mention::{self, Mentioned},
    rich::{Mark, Marked, RichText},
    spoiler,
};
use rune::{Color, El, memo};

use crate::look::bits;
use crate::pictures;
use crate::rich_text::{Ctx, draw};
use crate::window::Window;

/// The switch in Settings → Messages for tables, task lists and swatches.
pub fn extras(w: &Window) -> bool {
    crate::code::enabled(w)
}

/// A message's text, drawn by the rules of the network it's on (`markup`,
/// from its [`icebreak_model::network::NetworkInfo`]).
pub fn view(w: &Window, message: &ChatMessage, markup: Markup, ink: Color) -> El {
    let extras = extras(w);
    let build = || {
        let rich = parse(message, markup, extras);
        let ctx = Ctx {
            item: &message.item,
            src: &message.body,
            marks: &message.marks,
            mentions: &message.mentions,
            emoji: &message.emoji,
            ink,
            extras,
            edited: message.edited,
            jumbo: true,
        };
        draw(w, &ctx, &rich)
    };
    memo(
        message.item.as_str(),
        (
            &message.body,
            (message.deleted, message.edited),
            message.formatted,
            markup,
            extras,
            revealed_stamp(w, &message.item, &message.body, markup),
            (w.look.stamp(), bits(ink)),
            crate::code::stamp(w, &message.body),
            mentions_stamp(&message.mentions),
            emoji_stamp(w, &message.emoji),
        ),
        build,
    )
}

/// What a message says, by its network's rules: chat Markdown (Discord's),
/// CommonMark (Matrix's), or plain text with its addresses linked.
fn parse(message: &ChatMessage, markup: Markup, extras: bool) -> RichText<'_> {
    if !message.formatted {
        return matrix_markdown::plain(&message.body);
    }
    match markup {
        Markup::ChatMarkdown => {
            let options = Options {
                spoilers: true,
                tags: false,
                extras,
            };
            discord_markdown::parse(&message.body, &message.marks, options)
        }
        Markup::MatrixHtml => matrix_markdown::parse(&message.body, extras),
    }
}

/// Order-independent hash of `w.revealed` entries belonging to `item`, skipped
/// completely when `w.revealed` is empty or `text` has no spoiler/code markers.
fn revealed_stamp(w: &Window, item: &str, text: &str, markup: Markup) -> u64 {
    if w.revealed.is_empty() {
        return 0;
    }
    let has_spoiler = text.contains("||");
    let has_code = match markup {
        Markup::ChatMarkdown => text.contains("```"),
        Markup::MatrixHtml => {
            text.contains("```")
                || text.contains("~~~")
                || text.contains("    ")
                || text.contains('\t')
        }
    };
    if !has_spoiler && !has_code {
        return 0;
    }
    let mut hash = 0u64;
    let mut count = 0u64;
    for key in &w.revealed {
        let mine = (has_spoiler && spoiler::target(key).is_some_and(|(it, _)| it == item))
            || (has_code
                && key
                    .strip_prefix(item)
                    .is_some_and(|rest| rest.starts_with("/code/")));
        if mine {
            let mut hasher = DefaultHasher::new();
            key.hash(&mut hasher);
            hash ^= hasher.finish();
            count += 1;
        }
    }
    if count == 0 {
        0
    } else {
        hash ^ count.rotate_left(32)
    }
}

fn mentions_stamp(mentions: &[Mentioned]) -> u64 {
    if mentions.is_empty() {
        return 0;
    }
    let mut hasher = DefaultHasher::new();
    mentions.len().hash(&mut hasher);
    for m in mentions {
        m.text.hash(&mut hasher);
        m.color.hash(&mut hasher);
        m.at.hash(&mut hasher);
        match &m.target {
            mention::Target::User(id) => (0u8, id).hash(&mut hasher),
            mention::Target::Role(id) => (1u8, id).hash(&mut hasher),
            mention::Target::Channel(id) => (2u8, id).hash(&mut hasher),
            mention::Target::Everyone => 3u8.hash(&mut hasher),
        }
    }
    hasher.finish()
}

fn emoji_stamp(w: &Window, emoji: &[CustomEmoji]) -> u64 {
    if emoji.is_empty() {
        return 0;
    }
    let pictures = &w.client.state().pictures;
    let mut hasher = DefaultHasher::new();
    emoji.len().hash(&mut hasher);
    for e in emoji {
        e.text.hash(&mut hasher);
        e.id.hash(&mut hasher);
        e.animated.hash(&mut hasher);
        e.picture.hash(&mut hasher);
        let pic = pictures
            .get(e.picture.as_str())
            .map_or(0, |p| pictures::picture_stamp(p, pictures::Kind::Emoji));
        pic.hash(&mut hasher);
    }
    hasher.finish()
}

/// A piece of Discord's text outside a message, such as an embed's field or
/// a profile's bio.
pub fn field(w: &Window, key: String, value: &str) -> El {
    field_with(w, key, value, &[])
}

/// [`field`], with the custom `emoji` written in it as `:name:` drawn: the
/// text of an app's card, whose message says which they are.
pub fn field_with(w: &Window, key: String, value: &str, emoji: &[CustomEmoji]) -> El {
    let extras = extras(w);
    memo(
        key.as_str(),
        (
            value,
            extras,
            revealed_stamp(w, &key, value, Markup::ChatMarkdown),
            crate::code::stamp(w, value),
            w.look.stamp(),
            emoji_stamp(w, emoji),
        ),
        || {
            let marks = emoji_marks(value, emoji);
            let rich = discord_markdown::parse(
                value,
                &marks,
                Options {
                    spoilers: true,
                    tags: false,
                    extras,
                },
            );
            let ctx = Ctx {
                item: &key,
                src: value,
                marks: &marks,
                mentions: &[],
                emoji,
                ink: w.look.text,
                extras,
                edited: false,
                jumbo: false,
            };
            draw(w, &ctx, &rich)
        },
    )
}

/// Where `text` says one of `emoji` by its `:name:`.
fn emoji_marks(text: &str, emoji: &[CustomEmoji]) -> Vec<Mark> {
    let mut marks = Vec::new();
    let mut from = 0;
    while !emoji.is_empty()
        && let Some(at) = text[from..].find(':').map(|at| from + at)
    {
        let named = emoji.iter().position(|emoji| {
            emoji.text.len() > 2
                && emoji.text.starts_with(':')
                && text[at..].starts_with(&emoji.text)
        });
        let len = named.map_or(1, |which| emoji[which].text.len());
        if let Some(which) = named {
            marks.push(Mark {
                at: at as u32,
                len: len as u32,
                what: Marked::Emoji(which as u32),
            });
        }
        from = at + len;
    }
    marks
}

/// A message's text in a list outside its conversation, under the list's own
/// `key`: a spoiler opened there stays shut in the timeline.
pub fn found(w: &Window, key: String, markup: Markup, message: &ChatMessage) -> El {
    let extras = extras(w);
    let body = &message.body;
    memo(
        key.as_str(),
        (
            body,
            (message.formatted, message.edited),
            revealed_stamp(w, &key, body, markup),
            w.look.stamp(),
            crate::code::stamp(w, body),
            mentions_stamp(&message.mentions),
            emoji_stamp(w, &message.emoji),
        ),
        || {
            let ctx = Ctx {
                item: &key,
                src: body,
                marks: &message.marks,
                mentions: &message.mentions,
                emoji: &message.emoji,
                ink: w.look.text,
                extras,
                edited: message.edited,
                jumbo: true,
            };
            draw(w, &ctx, &parse(message, markup, extras))
        },
    )
}

pub fn follow(w: &mut Window, id: &str) {
    if spoiler::target(id).is_some() {
        w.revealed.insert(id.to_owned());
    } else if let Some(emoji) = icebreak_app_state::emoji_card::target(id) {
        crate::emoji_card::open(w, crate::emoji_card::Subject::Emoji(emoji));
    } else if let Some(target) = mention::target(id) {
        match target {
            mention::Target::Channel(room)
                if w.client
                    .state()
                    .rooms
                    .iter()
                    .any(|r| r.id == room && !r.locked) =>
            {
                w.dispatch(Action::SelectRoom(room));
            }
            mention::Target::User(user) => w.dispatch(Action::ShowProfile { user, large: false }),
            _ => {}
        }
    } else if let Some(action) = crate::links::link_action(w.client.state(), id) {
        w.dispatch(action);
    } else if links::masked(id).is_some() || links::openable(id) {
        crate::link_tip::open(w, id);
    }
}
