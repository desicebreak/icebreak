//! Materialize the desktop toolbar only on the row under the pointer.
use super::*;
use crate::{message_menu::WindowMessageMenu2, message_quick::WindowMessageQuick};
use icebreak_model::chat::Reacts;

pub(super) fn attach(w: &Window, message: &ChatMessage, container: El, more: El) -> El {
    let item = message.item.as_str();
    let state = w.client.state();
    let reacts = message.can_react
        && !w.plugin_hides(Part::MessageReact)
        && state
            .selected
            .as_deref()
            .is_some_and(|room| state.reacts_in(room) == Reacts::Any);
    let id = item.to_owned();
    let line = container.on_hover_change(move |w: &mut Window, inside, _| {
        if inside {
            let quick = if reacts {
                w.quick_reactions(&id)
            } else {
                Vec::new()
            };
            w.areas.messages.hovered = Some((id.clone(), quick));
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
    let more = more.size(28., 28.).help(tr("More"));
    let Some((_, quick)) = w
        .areas
        .messages
        .hovered
        .as_ref()
        .filter(|(active, _)| active == item)
    else {
        return line.child(more.pin(None, Some(-7.), Some(31.), None));
    };
    let look = &w.look;
    let mut bar = row()
        .key("message/toolbar")
        .h(34.)
        .px(3.)
        .items_center()
        .radius(8.)
        .fill(look.raised)
        .border(1., look.line);
    let button = |key: &str, label: &str| {
        row()
            .key(format!("message/toolbar/{key}"))
            .role("button")
            .label(label)
            .help(label)
            .focusable(true)
            .size(28., 28.)
            .center()
            .radius(5.)
            .hover(look.active)
    };
    if reacts && !quick.is_empty() {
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
            bar = bar.child(button(&format!("quick/{i}"), &q.key).child(face).on_press(
                move |w: &mut Window, tx: &mut Tx| crate::message_quick::react(w, tx, &id, &key),
            ));
        }
        bar = bar.child(row().px(3.).child(row().w(1.).h(22.).fill(look.line)));
    }
    for (enabled, key, shortcut, label, icon) in [
        (
            reacts,
            "reaction",
            "A",
            tr("Add reaction"),
            &icons::SMILE_PLUS,
        ),
        (
            !message.can_edit && message.can_reply && !w.plugin_hides(Part::MessageReply),
            "reply",
            "R",
            tr("Reply"),
            &icons::REPLY,
        ),
        (
            message.can_edit,
            "edit",
            "E",
            tr("Edit message"),
            &icons::PENCIL,
        ),
        (
            message.can_forward,
            "forward",
            "F",
            tr("Forward"),
            &icons::FORWARD,
        ),
    ] {
        if enabled {
            let id = item.to_owned();
            bar = bar.child(
                button(key, label)
                    .child(icons::draw(icon, 18., look.secondary))
                    .on_press(move |w: &mut Window, tx: &mut Tx| {
                        w.message_key_act(&id, shortcut, tx);
                    }),
            );
        }
    }
    line.child(bar.child(more).pin(None, Some(-10.), Some(28.), None))
}
