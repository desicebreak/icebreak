//! Side panel displaying an open Discord thread (`AppState::aside`) alongside
//! the current channel, with its timeline, history loader, and composer.

use std::sync::Arc;

use icebreak_app_state::state::aside::Aside;
use icebreak_app_state::{Action, Compose};
use icebreak_rune_composer::chrome::composer::tool;
use icebreak_rune_composer::picker::{PickerTarget, WindowPicker2};
use icebreak_rune_kit::icons;
use icebreak_rune_kit::threads::WindowThreads;
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, GrowthSpec, ScrollSpec, col, el, row, text, text_input};

use crate::timeline_place::WindowTimelinePlace;
use icebreak_rune_kit::widgets::{Kind, line, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

/// The panel's width: a share of the window's, so that a wide one gives the
/// thread room to read, between these.
const SHARE: f32 = 0.28;
const NARROWEST: f32 = 380.0;
const WIDEST: f32 = 640.0;
/// How close to the first message loaded the ones before it are asked for.
const EARLIER: usize = 5;
/// The messages around those on screen whose pictures load with them.
const AROUND: usize = 6;

/// How wide a panel of messages beside the main one is.
pub(crate) fn width(w: &Window) -> f32 {
    w.side((w.mobile.layout().width * SHARE).clamp(NARROWEST, WIDEST))
}

/// Side panel displaying `AppState::aside` alongside the channel.
pub fn panel(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let Some(aside) = state.aside.as_ref() else {
        return el();
    };
    let room = state.aside_room();
    let title = room.map_or(aside.room.as_str(), |r| r.name.as_str());
    let read_only = !state.can_write_in(&aside.room);

    let header = row()
        .w_full()
        .h(48.0)
        .px(12.0)
        .gap(6.0)
        .items_center()
        .children(w.back_lead())
        .child(rune::icon(&icons::THREAD, 16.0).color(look.faint))
        .child(
            text(title.to_owned())
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(icons::icon_button(
            look,
            "aside/expand",
            &icons::MAXIMIZE,
            tr("Expand"),
            Kind::Plain,
            |w| w.dispatch(Action::ExpandAside),
        ))
        .child(icons::icon_button(
            look,
            "aside/close",
            &icons::X,
            tr("Close"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::CloseAside);
            },
        ));

    let mut composer_box = col().w_full().px(8.0).pt(4.0).pb(8.0).gap(6.0);
    if let Some(Compose::Reply { author, .. }) = state.aside_compose() {
        composer_box = composer_box.child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(
                    text(format!("Replying to {author}"))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .grow(1.0)
                        .truncate(),
                )
                .child(icons::icon_button(
                    look,
                    "aside/cancel-reply",
                    &icons::X,
                    tr("Close"),
                    Kind::Plain,
                    |w| w.dispatch(Action::CancelAsideCompose),
                )),
        );
    }
    if let Some(tray) = icebreak_rune_kit::uploads::aside_tray(w) {
        composer_box = composer_box.child(tray);
    }
    let placeholder = if read_only {
        tr("You do not have permission to send messages in this channel.").to_owned()
    } else {
        i18n::fill(tr("Message {}"), &[&title])
    };
    let mut input = text_input(&w.threads_ui.aside_composer, w.look.size.body())
        .key("aside/composer")
        .label(tr("Message"))
        .placeholder(placeholder, look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .grow(1.0)
        .min_w(0.0)
        .min_h(44.0)
        .px(4.0)
        .py(12.0)
        .radius(8.0)
        .fill(look.field);
    if !read_only {
        input = w
            .message_input(input)
            .on_edit(|w: &mut Window| &mut w.threads_ui.aside_composer)
            .on_input_paste(|w: &mut Window, content, _| {
                icebreak_rune_kit::clipboard::mask_paste(&mut w.threads_ui.aside_composer, content)
            })
            .on_submit(|w: &mut Window, _| w.send_aside());
    }
    // The box the open conversation's composer is in.
    let mut input_row = row()
        .key("aside/input-row")
        .on_layout(|w: &mut Window, bounds: [f32; 4]| {
            w.picker.aside_bounds = Some(bounds);
        })
        .w_full()
        .min_h(58.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .border(1.0, look.line);
    if !read_only && state.aside_can_attach() {
        input_row = input_row.child(
            tool(
                w,
                "aside/attach",
                tr("Attach files"),
                &icons::ADD,
                false,
                true,
            )
            .on_press(|w: &mut Window| {
                w.attach_files(icebreak_rune_kit::uploads::Place::Aside);
            }),
        );
    }
    input_row = input_row.child(input);
    if !read_only {
        input_row = input_row.child(
            tool(
                w,
                "aside/emoji",
                tr("Open emoji picker"),
                &icons::SMILE,
                w.picker.open && w.picker.target == PickerTarget::Aside,
                true,
            )
            .on_press(|w: &mut Window| w.open_emoji_picker_for(PickerTarget::Aside)),
        );
    }
    let written = !w.threads_ui.aside_composer.text.trim().is_empty();
    if !read_only && w.fingers() && (written || !state.aside_staged().is_empty()) {
        input_row = input_row.child(w.send_button("aside/send", true, |w| w.send_aside()));
    }
    composer_box = composer_box.child(input_row);

    col()
        .key("aside/panel")
        .w(width(w))
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .on_drop_hover(|w: &mut Window, over, _| {
            w.set_drop_hover(icebreak_rune_kit::uploads::Place::Aside, over);
        })
        .on_drop_files(|w: &mut Window, paths, _| {
            w.stage_dropped(icebreak_rune_kit::uploads::Place::Aside, paths);
        })
        .child(header)
        .child(line(look))
        .child(crate::timeline_place::follow_aside(
            col()
                .key("aside/list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: true })
                .child(el().grow(1.0).min_h(0.0))
                .child(top(w, aside, title))
                .child(rows(w, aside))
                .child(el().h(8.0)),
        ))
        .child(composer_box)
}

/// Whether `item` is a message of the thread beside the open conversation.
pub(crate) fn holds(w: &Window, item: &str) -> bool {
    let aside = w.client.state().aside.as_ref();
    aside.is_some_and(|aside| aside.messages.iter().any(|message| message.item == item))
}

/// What's above the first message loaded: the thread's own start once it's
/// reached, and a way to try again when the ones before didn't come. They're
/// asked for as they come near, as the open conversation's are.
fn top(w: &Window, aside: &Aside, title: &str) -> El {
    let look = &w.look;
    let edge = col().key("aside/top").w_full().px(16.0).pt(16.0).gap(8.0);
    if aside.history_failed {
        return edge.child(small_button(
            look,
            "aside/earlier",
            tr("Couldn't load earlier messages. Retry"),
            Kind::Plain,
            |w| w.dispatch(Action::AsideEarlier),
        ));
    }
    if !aside.ready || !(aside.history_start || aside.messages.is_empty()) {
        return edge;
    }
    let words = if aside.split {
        i18n::fill(tr("This is the start of {}."), &[&title])
    } else {
        i18n::fill(tr("This is the start of the {} thread."), &[&title])
    };
    let mark = if aside.split {
        &icons::HASH
    } else {
        &icons::THREAD
    };
    edge.child(
        el().size(56.0, 56.0)
            .center()
            .radius(28.0)
            .fill(look.raised)
            .child(rune::icon(mark, 28.0).color(look.text)),
    )
    .child(
        text(title.to_owned())
            .font(type_::HERO)
            .color(look.text)
            .wrap(),
    )
    .child(text(words).font(type_::ROW).color(look.secondary).wrap())
}

/// The thread's messages, as the open conversation draws its own.
fn rows(w: &Window, aside: &Aside) -> El {
    let state = w.client.state();
    let room = state.aside_room();
    let markup = room.map_or(icebreak_model::network::Markup::ChatMarkdown, |room| {
        room.network.info().markup
    });
    let op = crate::message_extras::post_author_in(state, room).map(str::to_owned);
    col()
        .key("aside/rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            aside.messages.len(),
            48.0,
            |w: &Window, index| {
                let aside = w.client.state().aside.as_ref();
                aside
                    .and_then(|aside| aside.messages.get(index))
                    .map_or("".into(), |message| message.item.as_str().into())
            },
            move |w: &Window, index| {
                let Some(aside) = w.client.state().aside.as_ref() else {
                    return el();
                };
                let ends = crate::timeline::Ends {
                    start: aside.history_start,
                    unread: None,
                };
                crate::timeline::row_at(w, &aside.messages, index, &ends, markup, op.as_deref())
            },
        )
        .on_visible_rows(seen)
}

/// Messages `range` of the thread beside are on screen: their pictures load,
/// and the ones before them once the first is near.
fn seen(w: &mut Window, range: std::ops::Range<usize>) -> bool {
    let state = w.client.state();
    let Some(aside) = state.aside.as_ref() else {
        return false;
    };
    let messages = Arc::clone(&aside.messages);
    if state.preview || range.is_empty() || range.end > messages.len() {
        return false;
    }
    let earlier = range.start < EARLIER
        && aside.ready
        && !aside.loading_history
        && !aside.history_start
        && !aside.history_failed;
    let near = range.start.saturating_sub(AROUND)..(range.end + AROUND).min(messages.len());
    let urls = w.missing(messages[near.clone()].iter().flat_map(|message| {
        message
            .avatar
            .as_deref()
            .into_iter()
            .chain(
                message
                    .reply
                    .as_ref()
                    .and_then(|reply| reply.avatar.as_deref()),
            )
            .chain(message.emoji.iter().map(|emoji| emoji.picture.as_str()))
    }));
    w.load(urls);
    w.resolve_invites_in(&messages, near.clone());
    let place = &mut w.areas.messages.place;
    if place.aside_near != near {
        place.aside_near = near;
        place.aside_moved = true;
        w.sync_aside_reading();
    }
    if earlier {
        w.dispatch(Action::AsideEarlier);
    }
    false
}
