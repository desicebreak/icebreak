//! Pending on the Friends page: incoming friend requests and message
//! requests, sent friend requests, and spam folded away.

use std::collections::{HashMap, HashSet};

use icebreak_app_state::{Action, AppState};
use icebreak_model::chat::ChatRoom;
use icebreak_rune_kit::discord;
use icebreak_text::i18n::tr;
use rune::{El, Icon, ScrollSpec, Tx, col, el, row, text};

use crate::friends::{ROW, STATUS, count_text, search};
use icebreak_rune_kit::widgets::{Kind, avatar, small_button};
use icebreak_rune_kit::{icons, look::type_, window::Window};

/// Incoming friend requests and message requests waiting for an answer.
pub fn waiting(state: &AppState) -> usize {
    let mut count = 0;
    let mut incoming_ids = HashSet::new();
    for req in state.discord().friend_requests.iter() {
        if !req.spam && req.incoming {
            count += 1;
            incoming_ids.insert(req.id.as_str());
        }
    }
    for room in state
        .scoped_rooms()
        .filter(|r| r.category == discord::REQUESTS)
    {
        let duplicate = room
            .person
            .as_deref()
            .is_some_and(|person| incoming_ids.contains(person));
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
    let msg_reqs: Vec<&ChatRoom> = state
        .scoped_rooms()
        .filter(|r| r.category == discord::REQUESTS)
        .collect();
    let spam_rooms: Vec<&ChatRoom> = state
        .scoped_rooms()
        .filter(|r| r.category == discord::SPAM)
        .collect();
    let mut room_by_person: HashMap<&str, &ChatRoom> =
        HashMap::with_capacity(msg_reqs.len() + spam_rooms.len());
    for &room in msg_reqs.iter().chain(&spam_rooms) {
        if let Some(person) = room.person.as_deref() {
            room_by_person.entry(person).or_insert(room);
        }
    }
    let friend_req_ids: HashSet<&str> = state
        .discord()
        .friend_requests
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    let (mut incoming, mut sent, mut spam) = (Vec::new(), Vec::new(), Vec::new());
    for req in state.discord().friend_requests.iter() {
        let room = room_by_person.get(req.id.as_str()).copied();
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
    let has_friend_req =
        |person: Option<&str>| person.is_some_and(|id| friend_req_ids.contains(id));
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

/// Pending, under the friends header: what waits for an answer, as friend
/// rows.
pub(super) fn view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let (mut incoming, mut sent, mut spam) = collect(state);
    let trimmed = w.friends.filter.text.trim();
    let filtered = !trimmed.is_empty();
    if filtered {
        let needle = trimmed.to_lowercase();
        for list in [&mut incoming, &mut sent, &mut spam] {
            list.retain(|item| crate::friends::contains_lower(item.name, &needle));
        }
    }
    let mut list = col().w_full().pl(14.).pr(26.);
    if incoming.is_empty() && sent.is_empty() && spam.is_empty() {
        let (title, words) = if filtered {
            (tr("No requests"), tr("No request's name matches that."))
        } else {
            (
                tr("No requests"),
                tr("Friend requests and messages from people you don't know show up here."),
            )
        };
        list = list.child(
            col()
                .w_full()
                .px(10.)
                .py(16.)
                .gap(6.)
                .child(text(title).font(type_::ROW).color(look.text))
                .child(text(words).font(type_::ROW).color(look.muted).wrap()),
        );
    }
    for (label, items) in [(tr("Requests"), incoming), (tr("Sent"), sent)] {
        if items.is_empty() {
            continue;
        }
        // The list is inset by what a friend row is; its headings aren't.
        list = list.child(
            row()
                .w_full()
                .px(10.)
                .pt(6.)
                .h(58.)
                .items_center()
                .child(count_text(look, label, items.len())),
        );
        for item in items {
            list = list.child(request_item(w, &item, false));
        }
    }
    if !spam.is_empty() {
        let label = format!("{} \u{2013} {}", tr("Spam"), spam.len());
        list = list.child(row().w_full().px(10.).py(12.).child(small_button(
            look,
            "requests/spam-toggle",
            label,
            Kind::Plain,
            |w| w.friends.spam_open = !w.friends.spam_open,
        )));
        if w.friends.spam_open {
            for item in spam {
                list = list.child(request_item(w, &item, true));
            }
        }
    }
    col()
        .key("requests")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .child(search(w))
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
    let message = item.message.filter(|preview| !preview.is_empty());
    let line = match message {
        Some(preview) => format!("{about} \u{b7} {preview}"),
        None if item.friend.is_none() => tr("Open to read their message").to_owned(),
        None => about.to_owned(),
    };
    let ink = if spam {
        look.danger
    } else if item.unread {
        look.text
    } else {
        look.secondary
    };
    let mut r = row()
        .key(format!("request/{}", item.id))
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
        .child(avatar(w, item.avatar, item.name, 32.0, None, look.chat).mr(2.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(item.name)
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(text(line).font(STATUS).color(ink).truncate()),
        );
    if let Some(room) = item.room {
        let room_id = room.to_owned();
        r = r.role("button").label(item.name).focusable(true).on_press(
            move |w: &mut Window, _: &mut Tx| {
                w.dispatch(Action::SelectRoom(room_id.clone()));
            },
        );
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
    let round = |key: String, icon: &'static Icon, label: &str, press: fn(&mut Window, String)| {
        let id = item.id.to_owned();
        icons::ghost_button(
            look,
            key,
            icon,
            label,
            (36., 20.),
            look.secondary,
            Some(move |w: &mut Window| press(w, id.clone())),
        )
        .radius(18.)
    };
    if item.friend == Some(true) {
        r = r.child(round(
            format!("request-accept/{}", item.id),
            &icons::CHECK,
            tr("Accept"),
            |w, id| w.dispatch(Action::Befriend(id)),
        ));
    }
    if let Some(incoming) = item.friend {
        r = r.child(round(
            format!("request-remove/{}", item.id),
            &icons::X,
            if incoming { tr("Ignore") } else { tr("Cancel") },
            |w, id| w.dispatch(Action::RemoveFriendRequest(id)),
        ));
    }
    r
}
