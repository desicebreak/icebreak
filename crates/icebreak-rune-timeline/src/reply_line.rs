//! The quote above a reply, as Discord draws it: a spine from the author's
//! avatar, then the answered message's author, server tag and first line.
//! A click jumps to that message.

use icebreak_app_state::Action;
use icebreak_model::chat::{ChatMessage, Reply};
use icebreak_rune_kit::{icons, widgets::initials, window::Window};
use rune::{El, TextStyle, el, row, text};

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
    let left = AVATAR / 2.0;
    let spine = el()
        .key("reply/spine")
        .absolute(left, HEIGHT / 2.0)
        .size(
            AVATAR + GUTTER - SPINE_GAP - left,
            SPACE - HEIGHT / 2.0 - 1.0,
        )
        .border_sides([2.0, 0.0, 0.0, 2.0], look.spine)
        .corners([6.0, 0.0, 0.0, 0.0]);
    let mut line = row()
        .key(format!("reply/{}", message.item))
        .h(HEIGHT)
        .min_w(0.0)
        .items_center()
        .gap(4.0)
        .child(row().w(AVATAR + GUTTER - 4.0).h(HEIGHT).child(spine));
    if !reply.author.is_empty() {
        let face = w
            .icon(reply.avatar.as_deref(), FACE, FACE / 2.0)
            .unwrap_or_else(|| initials(look, &reply.author, FACE));
        line = line.child(face).child(
            text(format!("@{}", reply.author))
                .font(style(500.0))
                .color(
                    reply
                        .color
                        .map_or(look.text, |color| look.name(color, look.chat)),
                )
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
