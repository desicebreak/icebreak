//! The Requests screen: incoming friend requests and message requests, sent
//! friend requests, and spam folded away.

use icebreak_app_state::{Action, AppState};
use icebreak_rune_kit::discord;
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, Tx, col, row, text};

use icebreak_rune_kit::widgets::{Kind, avatar, line, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

/// Incoming friend requests and message requests waiting for an answer.
pub fn waiting(state: &AppState) -> usize {
    let mut count = state
        .discord()
        .friend_requests
        .iter()
        .filter(|req| !req.spam && req.incoming)
        .count();
    for room in state
        .scoped_rooms()
        .filter(|r| r.category == discord::REQUESTS)
    {
        let duplicate = room.person.as_deref().is_some_and(|person| {
            state
                .discord()
                .friend_requests
                .iter()
                .any(|req| !req.spam && req.incoming && req.id == person)
        });
        if !duplicate {
            count += 1;
        }
    }
    count
}

struct RequestRow<'a> {
    id: &'a str,
    name: &'a str,
    avatar: Option<&'a str>,
    friend: Option<bool>,
    room: Option<&'a str>,
    message: Option<&'a str>,
    unread: bool,
}

fn collect(
    state: &AppState,
) -> (
    Vec<RequestRow<'_>>,
    Vec<RequestRow<'_>>,
    Vec<RequestRow<'_>>,
) {
    let msg_reqs: Vec<_> = state
        .scoped_rooms()
        .filter(|r| r.category == discord::REQUESTS)
        .collect();
    let spam_rooms: Vec<_> = state
        .scoped_rooms()
        .filter(|r| r.category == discord::SPAM)
        .collect();
    let (mut incoming, mut sent, mut spam) = (Vec::new(), Vec::new(), Vec::new());
    for req in state.discord().friend_requests.iter() {
        let room = msg_reqs
            .iter()
            .chain(&spam_rooms)
            .find(|r| r.person.as_deref() == Some(req.id.as_str()));
        let row = RequestRow {
            id: &req.id,
            name: &req.name,
            avatar: req.avatar.as_deref(),
            friend: Some(req.incoming),
            room: room.map(|r| r.id.as_str()),
            message: room.and_then(|r| r.preview.as_ref().map(|p| p.text.as_str())),
            unread: room.is_some_and(|r| r.unread > 0),
        };
        if req.spam || room.is_some_and(|r| r.category == discord::SPAM) {
            spam.push(row);
        } else if req.incoming || room.is_some() {
            incoming.push(row);
        } else {
            sent.push(row);
        }
    }
    let has_friend_req = |person: Option<&str>| {
        person.is_some_and(|id| state.discord().friend_requests.iter().any(|r| r.id == id))
    };
    for room in msg_reqs {
        if !has_friend_req(room.person.as_deref()) {
            incoming.push(RequestRow {
                id: room.person.as_deref().unwrap_or(&room.id),
                name: &room.name,
                avatar: room.avatar.as_deref(),
                friend: None,
                room: Some(&room.id),
                message: room.preview.as_ref().map(|p| p.text.as_str()),
                unread: room.unread > 0,
            });
        }
    }
    for room in spam_rooms {
        if !has_friend_req(room.person.as_deref()) {
            spam.push(RequestRow {
                id: room.person.as_deref().unwrap_or(&room.id),
                name: &room.name,
                avatar: room.avatar.as_deref(),
                friend: None,
                room: Some(&room.id),
                message: room.preview.as_ref().map(|p| p.text.as_str()),
                unread: room.unread > 0,
            });
        }
    }
    (incoming, sent, spam)
}

pub fn view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let (incoming, sent, spam) = collect(state);
    let mut list = col().w_full().padding(16.0).gap(6.0);
    if incoming.is_empty() && sent.is_empty() && spam.is_empty() {
        list = list
            .child(text(tr("No requests")).font(type_::ROW).color(look.text))
            .child(
                text(tr(
                    "Friend requests and messages from people you don't know show up here.",
                ))
                .font(type_::ROW)
                .color(look.muted)
                .wrap(),
            );
    } else {
        if !incoming.is_empty() {
            list = list.child(
                text(i18n::fill(tr("REQUESTS — {}"), &[&incoming.len()]))
                    .font(type_::HEADING)
                    .color(look.muted),
            );
            for item in incoming {
                list = list.child(request_item(w, &item, false));
            }
        }
        if !sent.is_empty() {
            list = list.child(
                text(i18n::fill(tr("SENT — {}"), &[&sent.len()]))
                    .font(type_::HEADING)
                    .color(look.muted),
            );
            for item in sent {
                list = list.child(request_item(w, &item, false));
            }
        }
        if !spam.is_empty() {
            let label = i18n::fill(tr("SPAM — {}"), &[&spam.len()]);
            list = list.child(small_button(
                look,
                "requests/spam-toggle",
                label,
                Kind::Plain,
                |w| w.friends.spam_open = !w.friends.spam_open,
            ));
            if w.friends.spam_open {
                for item in spam {
                    list = list.child(request_item(w, &item, true));
                }
            }
        }
    }
    col()
        .key("requests")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .child(
            row()
                .w_full()
                .h(48.0)
                .px(16.0)
                .items_center()
                .child(text(tr("Requests")).font(type_::TITLE).color(look.text)),
        )
        .child(line(look))
        .child(
            col()
                .key("requests/scroll")
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
}

fn request_item(w: &Window, item: &RequestRow<'_>, spam: bool) -> El {
    let look = &w.look;
    let about = match (spam, item.friend, item.room.is_some()) {
        (true, _, _) => tr("Maybe spam"),
        (_, Some(true), true) => tr("Sent you a friend request and a message"),
        (_, Some(true), false) => tr("Sent you a friend request"),
        (_, Some(false), _) => tr("You sent a friend request"),
        (_, None, _) => tr("Wants to message you"),
    };
    let mut info = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(
            text(item.name)
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        )
        .child(
            text(about)
                .font(type_::SMALL)
                .color(if spam { look.danger } else { look.muted })
                .truncate(),
        );
    match item.message {
        Some(preview) if !preview.is_empty() => {
            info = info.child(
                text(preview)
                    .font(type_::SMALL)
                    .color(if item.unread {
                        look.text
                    } else {
                        look.secondary
                    })
                    .truncate(),
            );
        }
        _ if item.room.is_some() => {
            info = info.child(
                text(tr("Open to read their message"))
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate(),
            );
        }
        _ => {}
    }
    let mut r = row()
        .key(format!("request/{}", item.id))
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .child(avatar(w, item.avatar, item.name, 36.0, None, look.raised))
        .child(info);
    if let Some(room) = item.room {
        let room_id = room.to_owned();
        r = r
            .role("button")
            .label(item.name)
            .focusable(true)
            .hover(look.hover)
            .on_press(move |w: &mut Window, _: &mut Tx| {
                w.dispatch(Action::SelectRoom(room_id.clone()));
            });
    }
    if item.unread {
        r = r.child(
            text(tr("New"))
                .font(type_::SMALL)
                .color(look.on_accent)
                .px(5.0)
                .fill(look.accent)
                .radius(4.0),
        );
    }
    if item.friend == Some(true) {
        let id = item.id.to_owned();
        r = r.child(small_button(
            look,
            format!("request-accept/{}", item.id),
            tr("Accept"),
            Kind::Primary,
            move |w| w.dispatch(Action::Befriend(id.clone())),
        ));
    }
    if let Some(incoming) = item.friend {
        let id = item.id.to_owned();
        let label = if incoming { tr("Ignore") } else { tr("Cancel") };
        r = r.child(small_button(
            look,
            format!("request-remove/{}", item.id),
            label,
            Kind::Plain,
            move |w| w.dispatch(Action::RemoveFriendRequest(id.clone())),
        ));
    }
    r
}
