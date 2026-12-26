//! The quote above a reply, as Discord draws it: a spine from the author's
//! avatar, then the answered message's author, server tag and first line.
//! A click jumps to that message. An app's answer to a command has the same
//! line, saying who used it.

use icebreak_app_state::Action;
use icebreak_model::chat::{ChatMessage, Reply, UsedCommand};
use icebreak_rune_kit::{icons, widgets::initials, window::Window};
use icebreak_text::i18n::{self, tr};
use rune::{Color, El, TextStyle, el, row, text};

use super::timeline::{AVATAR, GUTTER};

/// The line's own height, and how far it pushes the message under it down.
const HEIGHT: f32 = 18.0;
pub(super) const SPACE: f32 = HEIGHT + 5.0;
const FACE: f32 = 16.0;
/// The spine turns into the quote this far short of the body's column.
const SPINE_GAP: f32 = 4.0;

/// The quote of `reply` over `message`, starting at the avatars' column.
pub(super) fn view(w: &Window, message: &ChatMessage, reply: &Reply) -> El {
    let look = &w.look;
    let style = |weight: f32| w.look.size.scaled(TextStyle::new(14.0, weight));
    let mut line = lead(w).key(format!("reply/{}", message.item));
    if !reply.author.is_empty() {
        line = line
            .child(face(w, reply.avatar.as_deref(), &reply.author))
            .child(
                text(format!("@{}", reply.author))
                    .font(style(500.0))
                    .color(name_colour(w, reply.color))
                    .truncate(),
            );
    }
    if let Some(tag) = reply
        .tag
        .as_ref()
        .filter(|_| w.prefs.flag("server_tags", true))
    {
        line = line.child(
            row()
                .key("reply/tag")
                .h(16.0)
                .px(4.0)
                .gap(3.0)
                .items_center()
                .radius(4.0)
                .fill(look.active)
                .children(w.icon(tag.badge.as_deref(), 12.0, 2.0))
                .child(
                    text(tag.text.as_ref())
                        .font(w.look.size.small())
                        .color(look.text),
                ),
        );
    }
    let preview: std::borrow::Cow<'_, str> = if reply.body.contains(['\n', '\r']) {
        std::borrow::Cow::Owned(reply.body.replace(['\n', '\r'], " "))
    } else {
        std::borrow::Cow::Borrowed(&reply.body)
    };
    line = line.child(
        text(preview.as_ref())
            .font(style(400.0))
            .color(look.secondary)
            .shrink()
            .min_w(0.0)
            .truncate(),
    );
    if reply.has_image {
        line = line.child(icons::draw(&icons::IMAGE, 16.0, look.secondary).key("reply/image"));
    }
    if let Some(original) = reply.item.clone() {
        line = line
            .role("button")
            .label(reply.body.clone())
            .focusable(true)
            .on_press(move |w: &mut Window| w.dispatch(Action::Jump(original.clone())));
    }
    line
}

/// "{user} used /{command}" over an app's answer, and on whom.
pub(super) fn used(w: &Window, message: &ChatMessage, used: &UsedCommand) -> El {
    lead(w)
        .key(format!("used-line/{}", message.item))
        .child(face(w, used.avatar.as_deref(), &used.user))
        .children(used_words(w, used))
}

/// The words of that line, which the compact display puts in the message.
pub(super) fn used_words(w: &Window, used: &UsedCommand) -> Vec<El> {
    let look = &w.look;
    let style = |weight: f32| w.look.size.scaled(TextStyle::new(14.0, weight));
    let plain = |words: String| text(words).font(style(400.0)).color(look.secondary);
    let mut command = text(used.name.clone())
        .font(style(500.0))
        .color(look.accent)
        .truncate();
    if let Some(slash) = used.slash.clone().filter(|slash| !slash.is_empty()) {
        command = command
            .key(format!("used/{slash}"))
            .role("button")
            .focusable(true)
            .on_press(move |w: &mut Window| w.composer.replace_text(format!("/{slash} ")));
    }
    let mut words = vec![
        text(used.user.clone())
            .font(style(500.0))
            .color(name_colour(w, used.color))
            .truncate(),
        plain(tr("used").to_owned()),
        command,
    ];
    if let Some(target) = used.target.as_deref().filter(|target| !target.is_empty()) {
        words.push(plain(i18n::fill(tr("on @{}"), &[&target])));
    }
    words
}

/// The line's start: the spine, from the avatars' middle to the quote.
fn lead(w: &Window) -> El {
    let left = AVATAR / 2.0;
    let spine = el()
        .key("reply/spine")
        .absolute(left, HEIGHT / 2.0)
        .size(
            AVATAR + GUTTER - SPINE_GAP - left,
            SPACE - HEIGHT / 2.0 - 1.0,
        )
        .border_sides([2.0, 0.0, 0.0, 2.0], w.look.spine)
        .corners([6.0, 0.0, 0.0, 0.0]);
    row()
        .h(HEIGHT)
        .min_w(0.0)
        .items_center()
        .gap(4.0)
        .child(row().w(AVATAR + GUTTER - 4.0).h(HEIGHT).child(spine))
}

fn face(w: &Window, avatar: Option<&str>, name: &str) -> El {
    w.icon(avatar, FACE, FACE / 2.0)
        .unwrap_or_else(|| initials(&w.look, name, FACE))
}

fn name_colour(w: &Window, color: Option<u32>) -> Color {
    let look = &w.look;
    color.map_or(look.text, |color| look.name(color, look.chat))
}
