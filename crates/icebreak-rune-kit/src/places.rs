//! A conversation as a dialog's list names one to send to: its picture, its
//! name and where it is. Forward To and Share to draw their rows with it.

use icebreak_model::chat::{ChatRoom, ChatServer, MarkKind};
use icebreak_text::i18n::{tr, trn};
use rune::{Color, El, Icon, col, el, row, text};

use crate::{
    icons,
    look::type_,
    widgets::{avatar, group_avatar, server_icon},
    window::Window,
};

const FACE: f32 = 32.0;

/// A conversation's picture alone, `side` points square: a list that names
/// many draws it without decoration or status.
pub fn face_at(w: &Window, room: &ChatRoom, side: f32, ring: Color) -> El {
    if let Some(group) = &room.group_avatars {
        return w
            .icon(room.avatar.as_deref(), side, side / 2.)
            .unwrap_or_else(|| group_avatar(w, group, side, ring));
    }
    avatar(w, room.avatar.as_deref(), &room.name, side, None, ring)
}

/// The icon for a channel's kind and who may read it.
pub fn channel_icon(room: &ChatRoom) -> &'static Icon {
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

fn server<'a>(w: &'a Window, room: &ChatRoom) -> Option<&'a ChatServer> {
    if room.direct {
        return None;
    }
    let servers = &w.client.state().servers;
    servers
        .iter()
        .map(std::sync::Arc::as_ref)
        .find(|s| s.channels.contains(&room.id))
}

/// A row for `room`, for the caller to give its key, its press and what
/// stands at its end. It asks for its picture once it shows.
pub fn place(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let server = server(w, room);
    let face = match server {
        Some(server) => server_icon(w, server.icon.as_deref(), &server.name, FACE),
        None if room.direct => face_at(w, room, FACE, look.sidebar),
        None => el()
            .size(FACE, FACE)
            .radius(FACE / 2.0)
            .fill(look.raised)
            .center()
            .child(icons::draw(channel_icon(room), 18.0, look.secondary)),
    };
    let wherein = match server {
        Some(server) => server.name.clone(),
        None if room.direct && room.group_avatars.is_some() => {
            trn("{n} member", "{n} members", room.members as usize)
        }
        None if room.direct => tr("Direct message").to_owned(),
        None => tr("Channel").to_owned(),
    };
    let mut name = row().w_full().min_w(0.0).gap(4.0).items_center();
    if server.is_some() {
        name = name.child(icons::draw(channel_icon(room), 16.0, look.muted));
    }
    let line = row()
        .role("button")
        .label(&room.name)
        .focusable(true)
        .w_full()
        .h(48.0)
        .px(8.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .child(face)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    name.child(
                        text(&room.name)
                            .font(type_::ROW)
                            .color(look.text)
                            .shrink()
                            .min_w(0.0)
                            .truncate(),
                    ),
                )
                .child(
                    text(wherein)
                        .font(type_::SMALL)
                        .color(look.muted)
                        .truncate(),
                ),
        );
    if !room.direct {
        // The rail loads the servers'.
        return line;
    }
    let group = room.group_avatars.iter().flatten();
    let group = group.map(|face| face.avatar.as_str());
    w.loading(line, room.avatar.as_deref().into_iter().chain(group))
}
