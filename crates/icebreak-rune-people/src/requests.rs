//! Message Requests on the DM home: the conversations people outside the
//! account's DMs started, and on a tab of its own what Discord takes for
//! spam.

use icebreak_app_state::{Action, AppState};
use icebreak_model::chat::ChatRoom;
use icebreak_rune_kit::discord;
use icebreak_text::{clock, i18n::tr};
use rune::{Color, El, Icon, ScrollSpec, TextStyle, Tx, col, el, row, text};

use crate::friends::{ROW, STATUS, contains_lower, count_text, search};
use icebreak_rune_kit::widgets::{avatar, count_pill};
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    window::Window,
};

/// The page's title beside its icon, as the Friends page's.
const TITLE: TextStyle = TextStyle::new(14.0, 600.0);

/// Message requests waiting for an answer, spam left out.
pub fn waiting(state: &AppState) -> u64 {
    of(state, false).count() as u64
}

fn of(state: &AppState, spam: bool) -> impl Iterator<Item = &ChatRoom> {
    let category = if spam {
        discord::SPAM
    } else {
        discord::REQUESTS
    };
    state
        .rooms
        .iter()
        .map(std::ops::Deref::deref)
        .filter(move |room| room.request && room.category == category)
}

/// The page: its header over the tab's conversations.
pub(crate) fn view(w: &Window) -> El {
    let spam = w.friends.spam_requests;
    let needle = w.friends.filter.text.trim().to_lowercase();
    let rooms: Vec<_> = of(w.client.state(), spam)
        .filter(|room| contains_lower(&room.name, &needle))
        .collect();
    let mut rows = Vec::new();
    if rooms.is_empty() {
        rows.push(words(
            &w.look,
            tr("No requests"),
            if !needle.is_empty() {
                tr("No request's name matches that.")
            } else if spam {
                tr("Requests Discord thinks may be spam show up here.")
            } else {
                tr("Messages from people you don't know show up here.")
            },
        ));
    } else {
        let label = if spam { tr("Spam") } else { tr("Requests") };
        rows.push(section(&w.look, label, rooms.len()));
        rows.extend(rooms.into_iter().map(|room| conversation(w, room)));
    }
    page(w, "requests", rows)
}

/// Its title, then Requests and Spam, each with how many it holds.
pub(crate) fn header(w: &Window) -> El {
    let look = &w.look;
    let compact = w.compact();
    let tab = |key: &str, label: &str, spam: bool, count: u64| {
        let active = w.friends.spam_requests == spam;
        let ink = if active { look.text } else { look.secondary };
        let mut tab = row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .h(w.tap(32.))
            .px(if compact { 8. } else { 13. })
            .gap(6.)
            .radius(8.)
            .center()
            .fill(if active { look.active } else { look.chat })
            .hover(look.hover)
            .child(text(label).font(type_::MENU).color(ink))
            .on_press(move |w: &mut Window| w.friends.spam_requests = spam);
        if count > 0 {
            tab = tab.child(if spam {
                // Spam asks for nothing, so its count isn't a badge.
                text(count.to_string()).font(type_::SMALL).color(look.muted)
            } else {
                count_pill(look, count)
            });
        }
        tab
    };
    let state = w.client.state();
    row()
        .key("requests/header")
        .w_full()
        .h(49.)
        .pt(1.)
        .px(if compact { 4. } else { 16. })
        .gap(if compact { 2. } else { 8. })
        .items_center()
        .children(w.back_lead())
        .child(
            row()
                .pl(6.)
                .pr(5.)
                .gap(6.)
                .shrink()
                .min_w(0.)
                .items_center()
                .child(icons::draw(&icons::MAIL, 20., look.secondary))
                .child(
                    text(tr("Message Requests"))
                        .font(TITLE)
                        .color(look.text)
                        .truncate(),
                )
                .child(el().size(4., 4.).ml(7.).radius(2.).fill(look.faint)),
        )
        .child(tab(
            "requests/tab-requests",
            tr("Requests"),
            false,
            waiting(state),
        ))
        .child(tab(
            "requests/tab-spam",
            tr("Spam"),
            true,
            of(state, true).count() as u64,
        ))
}

/// A request: who, their latest message and when it came. It opens the
/// conversation; its buttons answer without opening it.
fn conversation(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let id = room.id.as_str();
    let said = room
        .preview
        .as_ref()
        .filter(|preview| !preview.text.is_empty());
    let words = said.map_or(tr("Open to read their message"), |preview| &preview.text);
    let unread = room.unread > 0;
    let ink = if unread { look.text } else { look.secondary };
    let open = room.id.clone();
    let mut line = line_of(
        w,
        format!("message-request/{id}"),
        (&room.name, room.avatar.as_deref()),
        words,
        ink,
    )
    .role("button")
    .label(room.name.as_str())
    .focusable(true)
    .on_press(move |w: &mut Window, _: &mut Tx| w.dispatch(Action::SelectRoom(open.clone())));
    if let Some(said) = said {
        line = line.child(
            text(came(said.at / 1000))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    if unread {
        line = line.child(
            text(tr("New"))
                .font(type_::SMALL)
                .color(look.on_accent)
                .px(5.0)
                .fill(look.accent)
                .radius(4.0),
        );
    }
    let reply = |key: &str, icon: &'static Icon, label: &str, accept: bool| {
        let room = room.id.clone();
        answer(look, format!("{key}/{id}"), icon, label, move |w| {
            w.dispatch(Action::AnswerRequest {
                room: room.clone(),
                accept,
            });
        })
    };
    line.child(reply(
        "message-request-accept",
        &icons::CHECK,
        tr("Accept"),
        true,
    ))
    .child(reply(
        "message-request-ignore",
        &icons::X,
        tr("Ignore"),
        false,
    ))
}

/// When a message came: the time today, else the day.
fn came(seconds: u64) -> String {
    let day = clock::day(seconds);
    if day == clock::day(clock::now_ms() / 1000) {
        clock::time(seconds)
    } else {
        day
    }
}

/// A page of requests under its header: the search over its rows.
pub(crate) fn page(w: &Window, key: &str, rows: Vec<El>) -> El {
    col()
        .key(key)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .child(search(w))
        .child(
            col()
                .key(format!("{key}/scroll"))
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(col().w_full().pl(14.).pr(26.).children(rows)),
        )
}

/// The heading over some rows, which are inset where it isn't.
pub(crate) fn section(look: &Look, label: &str, count: usize) -> El {
    row()
        .w_full()
        .px(10.)
        .pt(6.)
        .h(58.)
        .items_center()
        .child(count_text(look, label, count))
}

/// What a page without rows says.
pub(crate) fn words(look: &Look, title: &str, about: &str) -> El {
    col()
        .w_full()
        .px(10.)
        .py(16.)
        .gap(6.)
        .child(text(title).font(type_::ROW).color(look.text))
        .child(text(about).font(type_::ROW).color(look.muted).wrap())
}

/// Someone asking, as a friend's row shows a friend: their picture and
/// name over a line about them.
pub(crate) fn line_of(
    w: &Window,
    key: String,
    (name, picture): (&str, Option<&str>),
    about: &str,
    ink: Color,
) -> El {
    let look = &w.look;
    row()
        .key(key)
        .w_full()
        .h(ROW)
        .px(10.0)
        .pt(2.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .child(
            el().pin(Some(10.), Some(0.), Some(10.), None)
                .h(1.)
                .fill(look.line),
        )
        .child(avatar(w, picture, name, 32.0, None, look.chat).mr(2.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(name).font(type_::NAME).color(look.text).truncate())
                .child(text(about).font(STATUS).color(ink).truncate()),
        )
}

/// A round button that answers a request.
pub(crate) fn answer(
    look: &Look,
    key: String,
    icon: &'static Icon,
    label: &str,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    icons::ghost_button(
        look,
        key,
        icon,
        label,
        (36., 20.),
        look.secondary,
        Some(press),
    )
    .radius(18.)
}
