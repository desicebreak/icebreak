//! A channel's Threads panel: its search, the joined, other active and older
//! threads under their headings, and what it says with none.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, PickerAction, ThreadFrom, ThreadList};
use icebreak_model::chat::ListedThread;
use icebreak_rune_kit::icons;
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{Align, El, ScrollSpec, col, row, text, text_input};

use icebreak_rune_kit::chrome::ago::ago;
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, line, small_button},
    window::Window,
};

const PANEL_WIDTH: f32 = 340.0;

pub fn panel(w: &Window, list: &ThreadList) -> El {
    let look = &w.look;
    let sections = w.client.app.thread_sections().unwrap_or_default();
    let can_create = w.client.app.can_start_threads();
    let now = clock::now_ms();

    let mut header = row()
        .w_full()
        .h(48.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .children(w.back_lead())
        .child(
            text(tr("Threads"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        );
    if can_create {
        header = header.child(small_button(
            look,
            "threads/create",
            tr("Create"),
            Kind::Primary,
            create,
        ));
    }
    header = header.child(icons::icon_button(
        look,
        "threads/close",
        &icons::X,
        tr("Close"),
        Kind::Plain,
        |w| w.dispatch(Action::Picker(PickerAction::ShowThreads(false))),
    ));

    let search_bar = row().w_full().px(12.0).py(8.0).gap(6.0).child(
        text_input(&w.threads_ui.search, type_::SMALL)
            .key("threads/search")
            .label(tr("Search for Thread Name"))
            .placeholder(tr("Search for Thread Name"), look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .grow(1.0)
            .h(30.0)
            .px(10.0)
            .radius(6.0)
            .fill(look.field)
            .on_edit(|w: &mut Window| &mut w.threads_ui.search)
            .on_submit(|w: &mut Window, _| {
                let q = w.threads_ui.search.text.trim().to_owned();
                w.dispatch(Action::Picker(PickerAction::SearchThreads(q)));
            }),
    );

    let mut body = col().w_full().padding(12.0).gap(8.0);
    if let Some(search) = &list.search {
        match &search.found {
            None => {
                body = body.child(
                    text(tr("Searching..."))
                        .font(type_::SMALL)
                        .color(look.muted),
                );
            }
            Some(Err(err)) => {
                body = body.child(text(err.clone()).font(type_::SMALL).color(look.danger));
            }
            Some(Ok(found)) if found.is_empty() => {
                body = body.child(
                    text("No matching threads.")
                        .font(type_::ROW)
                        .color(look.muted),
                );
            }
            Some(Ok(found)) => {
                for thread in found {
                    body = body.child(thread_row(look, thread, now));
                }
            }
        }
    } else if sections.is_empty() {
        body = body.child(empty(w, list, can_create));
    } else {
        let headed = [
            (
                &sections.joined,
                i18n::trn(
                    "{n} joined thread",
                    "{n} joined threads",
                    sections.joined.len(),
                ),
            ),
            (
                &sections.other,
                i18n::trn(
                    "{n} other active thread",
                    "{n} other active threads",
                    sections.other.len(),
                ),
            ),
            (&sections.older, tr("OLDER THREADS").to_owned()),
        ];
        for (threads, heading) in headed {
            if threads.is_empty() {
                continue;
            }
            body = body.child(
                text(heading.to_uppercase())
                    .font(type_::HEADING)
                    .color(look.muted),
            );
            for thread in threads {
                body = body.child(thread_row(look, thread, now));
            }
        }
        if list.more && !list.loading {
            body = body.child(small_button(
                look,
                "threads/more",
                "Load more",
                Kind::Plain,
                |w| w.dispatch(Action::Picker(PickerAction::MoreThreads)),
            ));
        }
    }

    col()
        .key("threads/panel")
        .w(w.side(PANEL_WIDTH))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .child(header)
        .child(line(look))
        .child(search_bar)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}

fn create(w: &mut Window) {
    w.dispatch(Action::Picker(PickerAction::NewThread {
        message: None,
        from: ThreadFrom::List,
    }));
}

/// What the panel says while it loads, and with no threads.
fn empty(w: &Window, list: &ThreadList, can_create: bool) -> El {
    let look = &w.look;
    if list.loading {
        return text(tr("Loading threads..."))
            .key("threads/loading")
            .font(type_::ROW)
            .color(look.muted);
    }
    if let Some(error) = &list.error {
        return text(error.clone())
            .font(type_::ROW)
            .color(look.danger)
            .wrap();
    }
    let mut empty = col()
        .key("threads/empty")
        .w_full()
        .items_center()
        .gap(8.0)
        .padding(16.0)
        .child(
            text(tr("There are no threads."))
                .font(type_::TITLE)
                .color(look.text),
        )
        .child(
            text(tr(
                "Stay focused on a conversation with a thread - a temporary text channel.",
            ))
            .font(type_::ROW)
            .color(look.muted)
            .wrap(),
        );
    if can_create {
        empty = empty.child(small_button(
            look,
            "threads/empty-create",
            tr("Create Thread"),
            Kind::Primary,
            create,
        ));
    }
    empty
}

fn thread_row(look: &Look, thread: &ListedThread, now: u64) -> El {
    let room_id = thread.room.clone();
    let when = ago(thread.active_ms, now);
    let (lead, words, time) = match (&thread.recent, &thread.owner, thread.archived) {
        (Some(recent), _, false) => (
            String::new(),
            format!("{}: {}", recent.author.name, recent.text),
            when,
        ),
        (None, _, false) => (String::new(), tr("No recent messages").to_owned(), when),
        (_, Some(owner), true) => (
            format!("{}{}", tr("Started by "), owner.name),
            String::new(),
            i18n::fill(tr("Last active {}"), &[&when]),
        ),
        (_, None, true) => (
            String::new(),
            String::new(),
            i18n::fill(tr("Last active {}"), &[&when]),
        ),
    };
    let mut item = col()
        .key(format!("threads/item/{}", thread.room))
        .role("button")
        .label(&thread.name)
        .focusable(true)
        .w_full()
        .padding(10.0)
        .gap(4.0)
        .radius(8.0)
        .fill(look.raised)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::OpenAside(room_id.clone())))
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(
                    text(thread.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(text(time).font(type_::SMALL).color(look.muted)),
        );
    for line in [lead, words].into_iter().filter(|line| !line.is_empty()) {
        item = item.child(
            text(line)
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        );
    }
    item
}
