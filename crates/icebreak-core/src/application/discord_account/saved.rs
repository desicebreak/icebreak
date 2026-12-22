//! Discord's For Later: its bookmarks and reminders, listed once something
//! needs them and kept by the gateway's word of changes.

use icebreak_app_state::{SavedAction, prelude::*};
use icebreak_model::chat::{SavedMessage, notification_text};
use icebreak_protocol::chat::{Notification, SavedCommand, SavedEvent};
use icebreak_text::i18n::{fill, tr};

pub trait DiscordSaved {
    fn saved_action(&mut self, action: SavedAction) -> Vec<Effect>;
    fn saved_event(&mut self, event: SavedEvent) -> Vec<Effect>;
}

fn send(command: SavedCommand) -> Vec<Effect> {
    vec![Effect::Backend(Command::Room(RoomCommand::Saved(command)))]
}

fn list(app: &mut Application) -> Vec<Effect> {
    if app.state.preview {
        return vec![];
    }
    app.state.saved.loading = true;
    app.state.saved.error = None;
    send(SavedCommand::List)
}

impl DiscordSaved for Application {
    fn saved_action(&mut self, action: SavedAction) -> Vec<Effect> {
        match action {
            SavedAction::Load => {
                let saved = &self.state.saved;
                // A listing that failed is asked for again.
                let listed = saved.loaded && saved.error.is_none();
                if listed || saved.loading || !self.state.discord().linked {
                    return vec![];
                }
                list(self)
            }
            SavedAction::Save { item, due_ms } => {
                let Some(room) = self.state.room_of(&item).cloned() else {
                    return vec![];
                };
                send(SavedCommand::Save { room, item, due_ms })
            }
            SavedAction::Unremind(item) => match self.state.saved.find(&item) {
                Some(saved) => send(SavedCommand::Save {
                    room: saved.room.clone(),
                    item,
                    due_ms: None,
                }),
                None => vec![],
            },
            SavedAction::Unsave(item) => match self.state.saved.find(&item) {
                Some(saved) => send(SavedCommand::Unsave {
                    room: saved.room.clone(),
                    item,
                }),
                None => vec![],
            },
            SavedAction::Remind(item) => {
                let Some(saved) = self.state.saved.find(&item).filter(|s| s.due_ms.is_some())
                else {
                    return vec![];
                };
                // As any notification, so Do Not Disturb and plugins have
                // their say.
                let notification = reminder(saved);
                self.apply(Event::Notify(notification))
            }
        }
    }

    fn saved_event(&mut self, event: SavedEvent) -> Vec<Effect> {
        // One that came after the account was unlinked isn't kept.
        if !self.state.discord().linked {
            return vec![];
        }
        match event {
            SavedEvent::Stale => return list(self),
            SavedEvent::Listed(Ok(mut found)) => {
                found.sort_by_key(|saved| std::cmp::Reverse(saved.saved_ms));
                let saved = &mut self.state.saved;
                saved.list = Arc::new(found);
                saved.loaded = true;
                saved.loading = false;
                saved.error = None;
            }
            SavedEvent::Listed(Err(error)) => {
                tracing::warn!(%error, "could not list saved messages");
                self.state.saved.loading = false;
                self.state.saved.error = Some(error);
            }
            SavedEvent::Changed(changed) => {
                if self.state.saved.find(&changed.item) != Some(&*changed) {
                    let list = Arc::make_mut(&mut self.state.saved.list);
                    list.retain(|saved| saved.item != changed.item);
                    let at = list.partition_point(|saved| saved.saved_ms > changed.saved_ms);
                    list.insert(at, *changed);
                }
            }
            SavedEvent::Removed { item } => {
                if self.state.saved.find(&item).is_some() {
                    Arc::make_mut(&mut self.state.saved.list).retain(|saved| saved.item != item);
                }
            }
        }
        vec![]
    }
}

/// What the notification of a due reminder says.
fn reminder(saved: &SavedMessage) -> Notification {
    let message = saved.message.as_deref();
    let body = match message {
        Some(message) => fill(tr("Reminder: {}"), &[&notification_text(&message.body)]),
        None => tr("Reminder for a message that was deleted").to_owned(),
    };
    Notification {
        room: saved.room.clone(),
        author: message.map_or_else(|| tr("Reminder").to_owned(), |m| m.author.clone()),
        author_id: message.map_or_else(String::new, |m| m.sender.clone()),
        message: saved.item.clone(),
        body,
        avatar: message.and_then(|m| m.avatar.clone()),
        mention: false,
        silent: false,
        reply_author_id: String::new(),
        reply_author: String::new(),
    }
}
