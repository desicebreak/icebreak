//! Server categories, their saved folds and the channel marks under them.

use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, Navigation, PlaceAction};
use icebreak_model::chat::{ChannelKind, ChatRoom, MarkKind};
use icebreak_rune_kit::{icons, window::Window};
use icebreak_rune_people::menu::place::WindowMenuPlace;
use icebreak_text::i18n::tr;
use rune::{El, Icon, el, row, text};

type Folds = BTreeMap<String, BTreeSet<String>>;

pub(crate) fn restore(w: &mut Window) {
    if let Some(saved) = w.prefs.value::<Folds>("collapsed") {
        publish(w, saved);
    }
}

fn publish(w: &mut Window, saved: Folds) {
    // Older layouts also store non-channel section headings in this map.
    let ids = saved
        .into_values()
        .flatten()
        .filter(|id| icebreak_model::ids::split_room(id).is_some())
        .collect();
    w.dispatch(Action::FoldedCategories(ids));
}

fn toggle(w: &mut Window, id: &str) {
    let Navigation::Server(server) = &w.client.state().navigation else {
        return;
    };
    let mut saved = w.prefs.value::<Folds>("collapsed").unwrap_or_default();
    let folded = saved.entry(server.clone()).or_default();
    if !folded.remove(id) {
        folded.insert(id.to_owned());
    }
    if folded.is_empty() {
        saved.remove(server);
    }
    w.prefs.set_value("collapsed", &saved);
    publish(w, saved);
}

pub(super) fn heading(w: &Window, name: &str, id: &str, height: f32) -> El {
    let look = &w.look;
    let folded = w.client.state().folded_categories.contains(id);
    let chevron = if folded {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let category: Rc<str> = id.into();
    let menu = category.clone();
    let mut heading = row()
        .role("button")
        .label(name)
        .focusable(true)
        .w_full()
        .h(height)
        .pt(14.)
        .px(8.)
        .gap(4.)
        .items_center()
        .on_press(move |w: &mut Window| toggle(w, &category))
        .on_secondary_press(move |w: &mut Window, at, tx| {
            w.felt(tx);
            w.open_place_menu(&menu, (at.x, at.y), false);
        })
        .child(
            text(name)
                .font(rune::TextStyle::new(12., 600.))
                .color(look.secondary)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
        .child(icons::draw(chevron, 12., look.secondary));
    if w.client.app.may_create_channel(id) {
        let place = id.to_owned();
        heading = heading.child(el().grow(1.)).child(
            row()
                .key(format!("category/create/{id}"))
                .role("button")
                .label(tr("Create text channel"))
                .help(tr("Create text channel"))
                .focusable(true)
                .size(22., 22.)
                .center()
                .radius(5.)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::NewChannel {
                        place: place.clone(),
                        kind: ChannelKind::Text,
                    }));
                })
                .child(icons::draw(&icons::ADD, 16., look.secondary)),
        );
    }
    heading
}

fn channel_icon(room: &ChatRoom) -> &'static Icon {
    use icons::*;
    let private = room.mark.private || room.locked || room.join_locked;
    let (plain, lock, warning) = match room.mark.kind {
        MarkKind::Rules => return &RULES,
        MarkKind::Stage => return if private { &STAGE_LOCK } else { &STAGE },
        MarkKind::Announcement => (&ANNOUNCEMENT, &ANNOUNCEMENT_LOCK, &ANNOUNCEMENT_WARNING),
        MarkKind::Media => (&MEDIA, &MEDIA_LOCK, &MEDIA_WARNING),
        MarkKind::Plain if room.voice => (&VOICE, &VOICE_LOCK, &VOICE_WARNING),
        MarkKind::Plain if room.forum => (&FORUM, &FORUM_LOCK, &FORUM_WARNING),
        MarkKind::Plain => (&HASH, &HASH_LOCK, &HASH_WARNING),
    };
    if room.mark.age_restricted {
        warning
    } else if private {
        lock
    } else {
        plain
    }
}

/// Only connect adjacent visible siblings. A folded category may leave
/// one unread thread visible with its parent hidden.
pub(super) fn lead(w: &Window, room: &ChatRoom, index: usize, height: f32, ink: rune::Color) -> El {
    use icebreak_rune_kit::lists::Row;
    let Some(parent) = room.parent.as_deref() else {
        return icons::draw(channel_icon(room), 20., ink);
    };
    let rows = &w.lists.rows;
    let previous = index.checked_sub(1).and_then(|i| rows.get(i));
    if !matches!(previous, Some(Row::Room(prev)) if prev.id == parent || prev.parent.as_deref() == Some(parent))
    {
        return icons::draw(&icons::THREAD, 20., ink);
    }
    let more = matches!(rows.get(index + 1), Some(Row::Room(next)) if next.parent.as_deref() == Some(parent));
    static BEND: Icon = Icon::svg(
        "thread-branch",
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M1 0v4q0 7 7 7h4" fill="none" stroke="currentColor" stroke-width="2"/></svg>"#,
    );
    let half = height / 2.;
    let mut branch = el()
        .key("row/branch")
        .size(20., height - 2.)
        .child(
            el().absolute(9., -2.)
                .w(2.)
                .h(if more { height } else { (half - 11.).max(0.) })
                .fill(w.look.muted),
        )
        .child(icons::draw(&BEND, 12., w.look.muted).absolute(9., half - 13.));
    if more {
        branch = branch.child(
            el().absolute(10., half - 3.)
                .size(11., 2.)
                .fill(w.look.muted),
        );
    }
    branch
}

pub(super) fn actions(w: &Window, mut item: El, room: &ChatRoom) -> El {
    let look = &w.look;
    let control = |key: &str, label: &str, icon| {
        row()
            .key(key)
            .role("button")
            .label(label)
            .help(label)
            .focusable(true)
            .size(22., 22.)
            .center()
            .radius(5.)
            .hover(look.active)
            .child(icons::draw(icon, 16., look.secondary))
    };
    if room.voice_chat() {
        let id = room.id.clone();
        item = item.child(
            control("row/chat", tr("Open chat"), &icons::MESSAGE_CIRCLE)
                .on_press(move |w: &mut Window| w.dispatch(Action::OpenChat(id.clone()))),
        );
    }
    if w.client.state().discord().online && w.client.app.invite_channel(&room.id).is_some() {
        let id = room.id.clone();
        item = item.child(
            control("row/invite", tr("Create invite"), &icons::USER_PLUS).on_press(
                move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::OpenInvite(id.clone())));
                },
            ),
        );
    }
    item
}

pub(super) fn occupancy(
    item: El,
    look: &icebreak_rune_kit::look::Look,
    room: &ChatRoom,
    count: usize,
    open: bool,
) -> El {
    use icebreak_rune_kit::look::type_;
    if let Some(limit) = room.voice_limit
        && !open
        && !room.join_locked
        && !room.locked
    {
        let number = |n: usize| {
            text(format!("{n:02}"))
                .font(type_::SMALL)
                .color(look.secondary)
        };
        item.child(
            row()
                .key("row/voice-limit")
                .h(20.)
                .items_center()
                .radius(5.)
                .fill(look.hover)
                .child(row().px(5.).child(number(count)))
                .child(
                    row()
                        .h(20.)
                        .px(5.)
                        .center()
                        .radius(5.)
                        .fill(look.active)
                        .child(number(limit.get() as usize)),
                ),
        )
    } else if count > 0 {
        item.child(text(count.to_string()).font(type_::SMALL).color(look.muted))
    } else {
        item
    }
}
