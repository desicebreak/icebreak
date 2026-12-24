//! Side panel displaying an open Discord thread (`AppState::aside`) alongside
//! the current channel, with its timeline, history loader, and composer.

use icebreak_app_state::{Action, Compose};
use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::icons;
use icebreak_rune_kit::threads::WindowThreads;
use icebreak_rune_kit::times::WindowTimes;
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, line, small_button};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

const PANEL_WIDTH: f32 = 380.0;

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
        .child(small_button(
            look,
            "aside/expand",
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

    let mut list = col().w_full().padding(12.0).gap(10.0);
    if !aside.history_start && !aside.loading_history && aside.ready {
        list = list.child(small_button(
            look,
            "aside/earlier",
            "Load earlier",
            Kind::Plain,
            |w| w.dispatch(Action::AsideEarlier),
        ));
    }
    if aside.messages.is_empty() {
        let empty = if !aside.ready {
            "Loading thread…".to_owned()
        } else if aside.split {
            i18n::fill(tr("This is the start of {}."), &[&title])
        } else {
            i18n::fill(tr("This is the start of the {} thread."), &[&title])
        };
        list = list.child(text(empty).font(type_::SMALL).color(look.muted));
    } else {
        for message in aside.messages.iter() {
            list = list.child(aside_message(look, message, w.sent_time(message)));
        }
    }

    let mut composer_box = col().w_full().px(12.0).py(8.0).gap(6.0);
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
    let mut input = text_input(&w.threads_ui.aside_composer, type_::ROW)
        .key("aside/composer")
        .label(tr("Message"))
        .placeholder(placeholder, look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .grow(1.0)
        .min_w(0.0)
        .px(12.0)
        .radius(8.0)
        .fill(look.field);
    input = w.message_field(input, 38.0);
    if !read_only {
        input = input
            .on_edit(|w: &mut Window| &mut w.threads_ui.aside_composer)
            .on_input_paste(|w: &mut Window, content, _| {
                icebreak_rune_kit::clipboard::mask_paste(&mut w.threads_ui.aside_composer, content)
            })
            .on_submit(|w: &mut Window, _| w.send_aside());
    }
    let mut input_row = row().w_full().gap(6.0).items_center();
    if !read_only && state.aside_can_attach() {
        input_row = input_row.child(
            row()
                .key("aside/attach")
                .role("button")
                .label(tr("Attach files"))
                .focusable(true)
                .size(w.tap(36.0), w.tap(36.0))
                .center()
                .radius(8.0)
                .fill(look.field)
                .hover(look.hover)
                .on_press(|w: &mut Window| {
                    w.attach_files(icebreak_rune_kit::uploads::Place::Aside);
                })
                .child(rune::icon(&icons::FILE, 16.0).color(look.secondary)),
        );
    }
    input_row = input_row.child(input);
    let written = !w.threads_ui.aside_composer.text.trim().is_empty();
    if !read_only && w.fingers() && (written || !state.aside_staged().is_empty()) {
        input_row = input_row.child(w.send_button("aside/send", true, |w| w.send_aside()));
    }
    composer_box = composer_box.child(input_row);

    col()
        .key("aside/panel")
        .w(w.side(PANEL_WIDTH))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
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
                .child(list),
        ))
        .child(line(look))
        .child(composer_box)
}

fn aside_message(look: &Look, message: &ChatMessage, time: String) -> El {
    let name_ink = message
        .color
        .map_or(look.text, |color| look.name(color, look.sidebar));
    col()
        .key(format!("aside/msg/{}", message.item))
        .w_full()
        .gap(2.0)
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(
                    text(message.author.clone())
                        .font(type_::NAME)
                        .color(name_ink)
                        .truncate(),
                )
                .child(text(time).font(type_::SMALL).color(look.faint)),
        )
        .child(
            text(message.body.clone())
                .font(type_::ROW)
                .color(if message.deleted {
                    look.muted
                } else {
                    look.text
                })
                .wrap(),
        )
}
