//! A forwarded message as Discord draws one: a bar beside what was
//! forwarded, "Forwarded" over it, and under it where and when the original
//! was sent.

use icebreak_app_state::{Action, AppState};
use icebreak_model::{
    chat::{ChatRoom, ChatServer, ForwardOrigin},
    ids,
};
use icebreak_rune_kit::{icons, places, times::WindowTimes, widgets::server_icon, window::Window};
use icebreak_text::{clock, i18n::tr};
use rune::{El, col, el, row, text};

/// The mark over a forwarded message's text.
fn mark(w: &Window) -> El {
    row()
        .gap(4.0)
        .items_center()
        .child(rune::icon(&icons::FORWARD, 14.0).color(w.look.muted))
        .child(
            text(tr("Forwarded"))
                .font(w.look.size.small())
                .color(w.look.muted),
        )
}

/// What a forward holds, `body`, beside its bar.
pub(super) fn view(w: &Window, item: &str, origin: Option<&ForwardOrigin>, body: El) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(
            el().w(4.0)
                .self_stretch()
                .radius(2.0)
                .fill(w.look.faint.alpha(0.5)),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(mark(w))
                .child(body)
                .children(origin.and_then(|origin| footer(w, item, origin))),
        )
}

/// Where a forward's original was sent, as far as this account sees it.
enum Place<'a> {
    /// A channel of the server that's open.
    Channel(&'a ChatRoom),
    /// Another server, or a channel of this one that isn't listed.
    Server(&'a ChatServer),
    /// A DM or group of this account's.
    Direct(&'a ChatRoom),
}

/// The original's place, and whether it can be opened there.
fn place<'a>(state: &'a AppState, origin: &ForwardOrigin) -> (Option<Place<'a>>, bool) {
    let room = state.rooms.iter().find(|room| room.id == origin.room);
    if let Some(room) = room.filter(|room| room.direct) {
        return (Some(Place::Direct(room)), true);
    }
    let server = match room {
        Some(room) => state
            .servers
            .iter()
            .find(|server| server.channels.contains(&room.id)),
        None => ids::split_room(&origin.room)
            .filter(|(server, _)| *server != ids::DM)
            .and_then(|(server, _)| {
                state
                    .servers
                    .iter()
                    .find(|listed| ids::split_server(&listed.id) == Some(server))
            }),
    };
    let Some(server) = server else {
        return (None, false);
    };
    let here = state
        .selected
        .as_ref()
        .is_some_and(|open| server.channels.contains(open));
    match room {
        Some(room) if here && room.locked => (None, false),
        Some(room) if here => (Some(Place::Channel(room)), true),
        Some(room) => (Some(Place::Server(server)), !room.locked),
        None => (
            Some(Place::Server(server)),
            state.discord().online && !state.preview,
        ),
    }
}

/// The line under a forward: from a channel of the open server, its name;
/// from another server, its icon and name; from one of this account's DMs,
/// who it's with. Then when the original was sent. A press opens it there.
/// Where this account can't see the place, only the time.
fn footer(w: &Window, item: &str, origin: &ForwardOrigin) -> Option<El> {
    let look = &w.look;
    let (place, opens) = place(w.client.state(), origin);
    let sent = (origin.timestamp != 0)
        .then(|| clock::forwarded(origin.timestamp, clock::now_ms() / 1000, w.twelve_hour()));
    let (face, name) = match place {
        Some(Place::Channel(room)) if room.parent.is_some() => {
            (None, Some(format!("\"{}\"", room.name)))
        }
        Some(Place::Channel(room)) if room.voice => (None, Some(room.name.clone())),
        Some(Place::Channel(room)) => (None, Some(format!("#{}", room.name))),
        Some(Place::Server(server)) => (
            Some(server_icon(w, server.icon.as_deref(), &server.name, 16.0)),
            Some(server.name.clone()),
        ),
        Some(Place::Direct(room)) => (
            Some(places::face_at(w, room, 16.0, look.chat)),
            Some(room.name.clone()),
        ),
        None => (None, None),
    };
    let words = match (name, sent) {
        (Some(name), Some(sent)) => format!("{name}  \u{2022}  {sent}"),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => return None,
    };
    let line = row()
        .mt(4.0)
        .key(format!("forward/{item}"))
        .label(&words)
        .max_w_full()
        .gap(6.0)
        .items_center()
        .children(face)
        .child(
            text(words)
                .font(look.size.small())
                .color(look.muted)
                .shrink()
                .min_w(0.0)
                .truncate(),
        );
    if !opens {
        return Some(row().w_full().child(line));
    }
    let (room, original) = (origin.room.clone(), origin.item.clone());
    let line = line
        .role("button")
        .focusable(true)
        .radius(4.0)
        .hover(look.hover)
        .child(icons::draw(&icons::CHEVRON_RIGHT, 14.0, look.muted))
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::JumpInRoom {
                room: room.clone(),
                item: original.clone(),
            });
        });
    Some(row().w_full().child(line))
}
