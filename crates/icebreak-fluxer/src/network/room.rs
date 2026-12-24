//! The open room: its history, what is sent there, and reactions.

use std::sync::Arc;

use icebreak_model::chat::{Reaction, Reactor};
use icebreak_protocol::chat::{Direction, Event, History, RoomCommand, RoomEvent};
use tokio::sync::mpsc::UnboundedSender;

use super::{Login, pictures::Downloads, views};
use crate::{
    client::{Cursor, Page},
    model::{Id, Message},
};

/// How many messages a page of history asks for.
const PAGE: u32 = 50;

impl Login {
    pub(super) fn command(
        &mut self,
        command: RoomCommand,
        events: &UnboundedSender<Event>,
        downloads: &Downloads,
    ) {
        let earlier = matches!(command, RoomCommand::Earlier(_));
        let room = match command {
            RoomCommand::Open(room) | RoomCommand::Present(room) => room,
            RoomCommand::Earlier(room) if self.opened.as_ref() == Some(&room) => room,
            RoomCommand::CloseRoom => {
                self.forget_room();
                return;
            }
            RoomCommand::VisibleMessages { room, items, .. } => {
                if self.opened.as_ref() == Some(&room) {
                    let next: std::collections::HashSet<String> = items.into_iter().collect();
                    if next != self.visible {
                        self.visible = next;
                        self.load_pictures(&room, downloads);
                        if self.show_pictures() {
                            self.publish(&room, events);
                        }
                    }
                }
                return;
            }
            RoomCommand::React { room, item, key } => {
                self.react(room, &item, &key, events);
                return;
            }
            RoomCommand::Reactors {
                room,
                item,
                key,
                after,
                limit,
            } => {
                // The instance lists them all at once: there is no next page.
                let result = match after {
                    Some(_) => Ok(Vec::new()),
                    None => self.reactors(&room, &item, &key),
                };
                let _ = events.send(Event::Room(RoomEvent::Reactors {
                    room,
                    item,
                    key,
                    after,
                    limit,
                    result,
                }));
                return;
            }
            RoomCommand::Send {
                room,
                body,
                reply,
                files,
                ..
            } => {
                let Some(channel) = self.channel(&room) else {
                    return;
                };
                let sent = if files.is_empty() {
                    self.account
                        .send(&self.http, &channel, &body, reply.map(Id::new).as_ref())
                        .map_err(|_| "Fluxer could not send this message.")
                } else {
                    Err("Fluxer uploads are unavailable.")
                };
                let (message, result) = match sent {
                    Ok(message) => (Some(message), Ok(())),
                    Err(error) => (None, Err(error)),
                };
                let _ = events.send(
                    RoomEvent::SendResult {
                        room: room.clone(),
                        body,
                        result,
                    }
                    .into(),
                );
                let Some(message) = message else {
                    return;
                };
                if self.opened.as_deref() == Some(room.as_str()) {
                    let row = self.row(message);
                    if !self
                        .timeline
                        .iter()
                        .any(|existing| existing.item == row.item)
                    {
                        self.timeline.push(row);
                        self.publish(&room, events);
                        self.load_pictures(&room, downloads);
                    }
                    return;
                }
                room
            }
            _ => return,
        };
        self.load(room, earlier, events, downloads);
    }

    /// Reads a page of `room`'s history, the newest or the one before what is
    /// shown, and shows it.
    fn load(
        &mut self,
        room: String,
        earlier: bool,
        events: &UnboundedSender<Event>,
        downloads: &Downloads,
    ) {
        let Some(channel) = self.channel(&room) else {
            return;
        };
        let page = Page {
            limit: PAGE,
            cursor: if earlier {
                self.timeline
                    .first()
                    .map(|message| Cursor::Before(message.item.clone()))
            } else {
                None
            },
        };
        let direction = if earlier {
            Direction::Earlier
        } else {
            Direction::Latest
        };
        let history = match self.account.fetch_history(&self.http, &channel, &page, 1) {
            Ok(messages) => {
                let start = messages.len() < page.limit as usize;
                if !earlier {
                    if self.opened.as_ref() != Some(&room) {
                        self.forget_room();
                    }
                    self.files.clear();
                }
                let mut rows: Vec<_> = messages
                    .into_iter()
                    .rev()
                    .map(|message| self.row(message))
                    .collect();
                if earlier {
                    rows.append(&mut self.timeline);
                }
                self.opened = Some(room.clone());
                self.timeline = rows;
                self.show_pictures();
                self.publish(&room, events);
                // The window says again what is on screen when it changes.
                self.load_pictures(&room, downloads);
                History::Loaded {
                    start,
                    present: true,
                }
            }
            Err(error) => {
                let _ = events.send(
                    RoomEvent::RoomError {
                        room: room.clone(),
                        message: error.to_string(),
                    }
                    .into(),
                );
                History::Failed
            }
        };
        let _ = events.send(
            RoomEvent::HistoryLoaded {
                room,
                direction,
                history,
            }
            .into(),
        );
    }

    /// A message's row, keeping what the window's row can't hold.
    fn row(&mut self, message: Message) -> Arc<icebreak_model::chat::ChatMessage> {
        for reaction in &message.reactions {
            if reaction.emoji.is_custom() {
                self.emoji
                    .insert(views::shown(&reaction.emoji), reaction.emoji.key());
            }
        }
        if !message.attachments.is_empty() {
            self.files
                .insert(message.id.0.clone(), message.attachments.clone());
        }
        Arc::new(views::message(message, &self.user))
    }

    pub(super) fn forget_room(&mut self) {
        self.opened = None;
        self.timeline.clear();
        self.files.clear();
        self.pictures.clear();
        self.visible.clear();
        self.emoji.clear();
    }

    pub(super) fn publish(&self, room: &str, events: &UnboundedSender<Event>) {
        let _ = events.send(
            RoomEvent::Timeline {
                room: room.to_owned(),
                messages: self.timeline.clone(),
            }
            .into(),
        );
    }

    /// Puts each picture that has come on its row, and takes those of rows
    /// that left the screen off. Whether a row changed.
    pub(super) fn show_pictures(&mut self) -> bool {
        let mut changed = false;
        for row in &mut self.timeline {
            let Some(files) = self.files.get(&row.item) else {
                continue;
            };
            for (at, file) in files.iter().enumerate() {
                let picture = self.pictures.get(file.id.as_str()).and_then(Option::as_ref);
                let same = match (row.attachments[at].preview.as_ref(), picture) {
                    (Some(shown), Some(new)) => Arc::ptr_eq(shown, new),
                    (None, None) => true,
                    _ => false,
                };
                if !same {
                    Arc::make_mut(row).attachments[at].preview = picture.cloned();
                    changed = true;
                }
            }
        }
        changed
    }

    /// Adds this account's reaction `key` to `item`, or takes it back.
    fn react(&mut self, room: String, item: &str, key: &str, events: &UnboundedSender<Event>) {
        if self.opened.as_ref() != Some(&room) {
            return;
        }
        let Some(channel) = self.channel(&room) else {
            return;
        };
        let Some(row) = self.timeline.iter_mut().find(|row| row.item == item) else {
            return;
        };
        let mine = row
            .reactions
            .iter()
            .any(|reaction| reaction.key == key && reaction.mine);
        let route = self.emoji.get(key).map_or(key, String::as_str);
        let message = Id::new(item);
        let answer = if mine {
            self.account.unreact(&self.http, &channel, &message, route)
        } else {
            self.account.react(&self.http, &channel, &message, route)
        };
        if answer.is_err() {
            let _ = events.send(
                RoomEvent::RoomError {
                    room,
                    message: "Could not change the reaction. Check your connection and try again."
                        .into(),
                }
                .into(),
            );
            return;
        }
        // The instance tells every session but this one.
        let reactions = &mut Arc::make_mut(row).reactions;
        match reactions.iter_mut().find(|reaction| reaction.key == key) {
            Some(reaction) if mine => {
                reaction.mine = false;
                reaction.count = reaction.count.saturating_sub(1);
            }
            Some(reaction) => {
                reaction.mine = true;
                reaction.count += 1;
            }
            None => reactions.push(Reaction {
                key: key.to_owned(),
                count: 1,
                mine: true,
            }),
        }
        reactions.retain(|reaction| reaction.count > 0);
        self.publish(&room, events);
    }

    /// Who reacted to `item` with `key`, as many as the instance lists at
    /// once.
    fn reactors(&mut self, room: &str, item: &str, key: &str) -> Result<Vec<Reactor>, String> {
        let channel = (self.opened.as_deref() == Some(room))
            .then(|| self.channel(room))
            .flatten()
            .ok_or("Open this conversation again, then retry.")?;
        let route = self.emoji.get(key).map_or(key, String::as_str);
        let users = self
            .account
            .reactors(&self.http, &channel, &Id::new(item), route)
            .map_err(|_| "Could not list who reacted. Check your connection and try again.")?;
        Ok(users
            .into_iter()
            .map(|user| Reactor {
                me: user.id.as_str() == self.user,
                id: format!("f:{}", user.id.0),
                name: user.display_name().to_owned(),
                username: user.username,
                avatar: String::new(),
            })
            .collect())
    }
}
