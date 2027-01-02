//! Materialize the desktop toolbar only on the row under the pointer.
use super::*;
use crate::{
    message_menu::bar::{blank, buttons},
    message_quick::WindowMessageQuick,
};
use icebreak_model::emoji;
use icebreak_rune_kit::message_shift;
use rune::row_reverse;

/// From the row's right edge, and how far the bar stands over its top.
const RIGHT: f32 = 16.;
const OVER: f32 = -17.;

/// `row`, `item`'s, kept as the one under the pointer while it is, with the
/// reactions its toolbar offers if it `reacts`.
fn follow(w: &Window, item: &str, reacts: bool, row: El) -> El {
    let id = item.to_owned();
    let row = row.on_hover_change(move |w: &mut Window, inside, _| {
        if inside {
            let quick = if reacts {
                w.quick_reactions_shared(&id)
            } else {
                std::sync::Arc::from([])
            };
            w.areas.messages.hovered = Some((id.clone(), quick));
            message_shift::ask(w);
        } else if w
            .areas
            .messages
            .hovered
            .as_ref()
            .is_some_and(|(active, _)| active == &id)
        {
            w.areas.messages.hovered = None;
        }
    });
    // What was typed stops counting once the pointer is used again.
    if w.areas.messages.typed && over(w, item) {
        row.on_pointer_move_local(|w: &mut Window, _, _| w.areas.messages.typed = false)
    } else {
        row
    }
}

pub(super) fn over(w: &Window, item: &str) -> bool {
    let hovered = w.areas.messages.hovered.as_ref();
    hovered.is_some_and(|(active, _)| active == item)
}

fn pill(w: &Window, key: &str) -> El {
    row()
        .key(key)
        .max_w_full()
        .min_h(34.)
        .px(3.)
        .items_center()
        .radius(8.)
        .fill(w.look.raised)
        .border(1., w.look.line)
}

/// What Shift adds: under the bar where the column has no room beside it.
fn added(w: &Window, buttons: Vec<El>) -> Option<El> {
    (!buttons.is_empty()).then(|| {
        pill(w, "message/toolbar/all")
            .flex_wrap()
            .justify_end()
            .py(2.)
            .children(buttons)
    })
}

/// `bar` and what Shift adds to it, which grows away from `bar`'s left.
fn pinned(bar: Option<El>, added: Option<El>) -> El {
    row_reverse().flex_wrap().children(bar).children(added).pin(
        Some(RIGHT),
        Some(OVER),
        Some(RIGHT),
        None,
    )
}

/// A row that has no toolbar, as where one may not write: the pointer is
/// followed for its author's colours, and for what Shift shows.
pub(super) fn bare(w: &Window, message: &ChatMessage, container: El) -> El {
    let line = follow(w, &message.item, false, container);
    if !shows_all(w, &message.item) {
        return line;
    }
    let (mut all, rest) = buttons(w, message, true);
    all.extend(rest);
    line.child(pinned(None, added(w, all)))
}

pub(super) fn attach(w: &Window, message: &ChatMessage, container: El, more: El) -> El {
    let item = message.item.as_str();
    let reacts = super::can_add_reaction(w, message);
    let line = follow(w, item, reacts, container);
    let more = more.size(28., 28.).help(tr("More"));
    if !over(w, item) {
        return line.child(more.pin(None, Some(-14.), Some(19.), None));
    }
    let look = &w.look;
    let quick = w.areas.messages.hovered.as_ref().map(|(_, quick)| quick);
    let mut bar = pill(w, "message/toolbar");
    if let Some(quick) = quick.filter(|quick| reacts && !quick.is_empty()) {
        for (i, q) in quick.iter().take(3).enumerate() {
            let face = q
                .picture
                .as_deref()
                .and_then(|url| w.icon(Some(url), 20., 3.))
                .unwrap_or_else(|| {
                    text(q.key.split(':').next().unwrap_or_default())
                        .font(type_::TITLE)
                        .color(look.text)
                        .truncate()
                });
            let id = item.to_owned();
            let key = q.key.clone();
            let button = blank(w, &format!("quick/{i}"), &emoji::shortcode(&q.key)).child(face);
            bar = bar.child(button.on_press(move |w: &mut Window, tx: &mut Tx| {
                crate::message_quick::react(w, tx, &id, &key);
            }));
        }
        bar = bar.child(row().px(3.).child(row().w(1.).h(22.).fill(look.line)));
    }
    let (always, rest) = buttons(w, message, message_shift::shown(w));
    line.child(pinned(
        Some(bar.children(always).child(more)),
        added(w, rest),
    ))
}
