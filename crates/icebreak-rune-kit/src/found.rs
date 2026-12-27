//! A message shown outside its conversation, as the inbox, search results
//! and pins list them: the author's avatar and name, when it was sent, and
//! what it says, drawn as the timeline draws it.

use std::collections::HashMap;

use icebreak_app_state::AppState;
use icebreak_model::{
    chat::{ChatMessage, ChatRoom, ChatServer},
    network::Network,
};
use rune::{El, col, row, text};

use crate::{look::type_, markdown, times::WindowTimes, widgets::avatar, window::Window};

/// Rooms and the servers they're in by id, for a list that names many.
pub struct Places<'a> {
    rooms: HashMap<&'a str, &'a ChatRoom>,
    servers: HashMap<&'a str, &'a ChatServer>,
}

impl<'a> Places<'a> {
    pub fn of(state: &'a AppState) -> Self {
        Self {
            rooms: state
                .rooms
                .iter()
                .map(|room| (room.id.as_str(), &**room))
                .collect(),
            servers: state
                .servers
                .iter()
                .flat_map(|server| {
                    let server = &**server;
                    server.channels.iter().map(move |id| (id.as_str(), server))
                })
                .collect(),
        }
    }

    pub fn room(&self, id: &str) -> Option<&'a ChatRoom> {
        self.rooms.get(id).copied()
    }

    pub fn server(&self, room: &str) -> Option<&'a ChatServer> {
        self.servers.get(room).copied()
    }

    /// The line over a message: its channel, then its server; a DM's name.
    pub fn heading(&self, w: &Window, id: &str) -> Option<El> {
        let room = self.room(id)?;
        let thread = room.parent.is_some().then_some(room.name.as_str());
        self.heading_of(w, id, thread)
    }

    /// The same over a message of `thread`, whose own room may not be held:
    /// `id` is then the channel it is in.
    pub fn heading_of(&self, w: &Window, id: &str, thread: Option<&str>) -> Option<El> {
        let room = self.room(id);
        let name = match (thread, room) {
            (Some(name), _) => name.to_owned(),
            (None, Some(room)) if room.direct => room.name.clone(),
            (None, Some(room)) => format!("#{}", room.name),
            (None, None) => return None,
        };
        let look = &w.look;
        let mut line = row()
            .w_full()
            .min_w(0.0)
            .gap(6.0)
            .items_center()
            .children(
                thread.map(|_| crate::icons::draw(&crate::icons::THREAD, 14.0, look.secondary)),
            )
            .child(text(name).font(type_::HEADING).color(look.text).truncate());
        if let Some(server) = self.server(id) {
            line = line.child(
                text(&server.name)
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate(),
            );
        }
        Some(line)
    }
}

/// `room`'s `message` with its author's face beside it. `key` is the list's
/// own, so that a spoiler opened here stays shut in the conversation;
/// `trailing` goes at the end of the author's line.
pub fn message(
    w: &Window,
    key: String,
    room: &str,
    message: &ChatMessage,
    trailing: Option<El>,
) -> El {
    let look = &w.look;
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
        row()
            .w_full()
            .min_h(20.0)
            .gap(6.0)
            .items_center()
            .child(
                text(&message.author)
                    .font(type_::NAME)
                    .color(look.text)
                    .truncate(),
            )
            .child(
                text(w.sent_time(message))
                    .font(type_::SMALL)
                    .color(look.muted)
                    .max_lines(1),
            )
            .child(rune::el().grow(1.0))
            .children(trailing),
    );
    if !message.body.is_empty() {
        words = words.child(markdown::found(
            w,
            key,
            Network::of(room).info().markup,
            message,
        ));
    }
    if let Some(poll) = &message.poll {
        words = words.child(crate::poll::found_view(w, message, poll));
    }
    row()
        .w_full()
        .gap(10.0)
        .child(avatar(
            w,
            message.avatar.as_deref(),
            &message.author,
            32.0,
            None,
            look.chat,
        ))
        .child(words)
}
