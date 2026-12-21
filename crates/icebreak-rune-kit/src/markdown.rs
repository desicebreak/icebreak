//! Messages' text. The core parses a message once into rich text, by
//! Discord's Markdown or Matrix's CommonMark; `rich_text` draws it. Only
//! the visible rows are built, and unchanged bodies reuse the mounted
//! subtree.

use icebreak_app_state::Action;
use icebreak_model::chat::ChatMessage;
use icebreak_text::{
    discord_markdown::{self, Options},
    links, matrix_markdown, mention,
    rich::RichText,
    spoiler,
};
use rune::{Color, El, memo};

use crate::rich_text::{Ctx, draw};
use crate::window::Window;

/// The switch in Settings → Messages for tables, task lists and swatches.
pub fn extras(w: &Window) -> bool {
    crate::code::enabled(w)
}

pub fn view(w: &Window, message: &ChatMessage, ink: Color) -> El {
    let extras = extras(w);
    let build = || {
        let rich = parse(message, extras);
        let ctx = Ctx {
            item: &message.item,
            src: &message.body,
            marks: &message.marks,
            mentions: &message.mentions,
            emoji: &message.emoji,
            ink,
            extras,
        };
        draw(w, &ctx, &rich)
    };
    // Mention targets, colours, and loaded emoji bitmaps may change without an edit.
    if !message.mentions.is_empty() || !message.emoji.is_empty() {
        return build();
    }
    memo(
        message.item.as_str(),
        (
            &message.body,
            message.deleted,
            message.formatted,
            message.spoilers,
            extras,
            w.client.state().selection_version,
            w.revealed.len(),
            w.look.size,
            crate::code::stamp(w, &message.body),
        ),
        build,
    )
}

/// What a message says, by its network's rules: Discord's Markdown, Matrix's
/// CommonMark, or plain text with its addresses linked.
fn parse(message: &ChatMessage, extras: bool) -> RichText<'_> {
    if !message.formatted {
        matrix_markdown::plain(&message.body)
    } else if message.spoilers || !message.marks.is_empty() {
        let options = Options {
            spoilers: true,
            tags: false,
            extras,
        };
        discord_markdown::parse(&message.body, &message.marks, options)
    } else {
        matrix_markdown::parse(&message.body, extras)
    }
}

/// A piece of Discord's text outside a message, such as an embed's field or
/// a profile's bio.
pub fn field(w: &Window, key: String, value: &str) -> El {
    let extras = extras(w);
    memo(
        key.as_str(),
        (
            value,
            extras,
            w.client.state().selection_version,
            w.revealed.len(),
            crate::code::stamp(w, value),
        ),
        || {
            let rich = discord_markdown::parse(
                value,
                &[],
                Options {
                    spoilers: true,
                    tags: false,
                    extras,
                },
            );
            let ctx = Ctx {
                item: &key,
                src: value,
                marks: &[],
                mentions: &[],
                emoji: &[],
                ink: w.look.text,
                extras,
            };
            draw(w, &ctx, &rich)
        },
    )
}

pub fn follow(w: &mut Window, id: &str) {
    if spoiler::target(id).is_some() {
        w.revealed.insert(id.to_owned());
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
    } else if let Some(action) = crate::links::discord_action(w.client.state(), id) {
        w.dispatch(action);
    } else if links::masked(id).is_some() || links::openable(id) {
        // Kept as the link says it, so the question can warn about its text.
        w.leaving = Some(id.to_owned());
    }
}
