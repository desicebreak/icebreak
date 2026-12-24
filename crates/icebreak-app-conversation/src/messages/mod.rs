//! Acting on messages: reactions, deleting, forwarding, retrying, attachments and the image viewer, and loading history.

mod actions;
mod history;
mod viewer;

use crate::prelude::*;
use crate::*;
pub use actions::MessagesActions;
pub use history::MessagesHistoryActions;
use icebreak_model::chat::Delivery;
use icebreak_protocol::chat::History;
pub use viewer::MessagesViewerActions;

/// What the window asks of this area.
pub trait MessagesQueries {
    /// Whether a message's menu offers Mark Unread, as Discord's client
    /// does: on a sent message in a Discord channel or DM, or in a thread
    /// this account is in and that isn't archived, since Discord's client
    /// would join it or open it again first.
    fn marks_unread(&self, item: &str) -> bool;
}

trait MessagesHelpers {
    fn delete_message(&mut self, item: String) -> Vec<Effect>;
    /// Adds the forward to the preview's samples of `target`, with `note`.
    fn forward_sample(&mut self, forwarding: &Forwarding, target: &str, note: Option<String>);
    /// The newest messages came. When none after the last read one shows,
    /// as when they were deleted, are of a kind Icebreak doesn't show or are
    /// hidden as blocked, there's no divider to wait for: the channel
    /// reads like any other once its newest message is in view, as in
    /// Discord's client. A divider that waited for them is placed now, or
    /// without them, from what's kept.
    fn latest_loaded(&mut self, history: History) -> Vec<Effect>;
    /// Settles where the selected room's new messages start, once its
    /// newest messages came: after the last one read when it opened, as
    /// Discord orders them even unloaded, else after the newest it has, so
    /// that only those coming while it's open are new. A room opened with
    /// nothing unread has no divider, but its replies are new the same way.
    fn place_seen(&mut self);
}

impl MessagesQueries for Application {
    fn marks_unread(&self, item: &str) -> bool {
        let Some(room) = self.state.room_of(item) else {
            return false;
        };
        Network::of(room)
            .info()
            .rooms
            .contains(Capability::MarkUnread)
            && ids::item_order(item).is_some()
            && self
                .state
                .message(item)
                .is_some_and(|message| message.delivery == Delivery::Sent)
            && self
                .thread_state(room)
                .is_none_or(|(joined, archived)| joined && !archived)
    }
}

impl MessagesHelpers for Application {
    fn delete_message(&mut self, item: String) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        if self
            .state
            .compose
            .get(&room)
            .is_some_and(|Compose::Reply { item: target, .. }| target == &item)
        {
            self.finish_compose(&room);
        }
        // A deleted message can't be edited.
        if self
            .state
            .edit
            .as_ref()
            .is_some_and(|edit| edit.item == item)
        {
            self.state.edit = None;
        }
        if self.state.preview {
            self.update_sample(&room, &item, |message| {
                message.body = "Message deleted".into();
                message.deleted = true;
                message.reactions.clear();
                message.can_reply = false;
                message.can_edit = false;
                message.can_delete = false;
                message.can_react = false;
                message.can_forward = false;
            });
            vec![]
        } else {
            vec![Effect::Backend(Command::Room(RoomCommand::Delete {
                room,
                item,
            }))]
        }
    }

    fn forward_sample(&mut self, forwarding: &Forwarding, target: &str, note: Option<String>) {
        let Some(message) = self
            .samples
            .get(&forwarding.room)
            .and_then(|messages| {
                messages
                    .iter()
                    .find(|message| message.item == forwarding.item)
            })
            .cloned()
        else {
            return;
        };
        let sample = |body: String, formatted, attachments, forwarded, forward_origin| {
            let item = uuid::Uuid::new_v4().to_string();
            Arc::new(ChatMessage {
                id: item.clone(),
                item,
                author: "You".into(),
                sender: "You".into(),
                time: "Local preview".into(),
                own: true,
                body,
                formatted,
                attachments,
                forwarded,
                forward_origin,
                ..sample_actions()
            })
        };
        let messages = self.samples.entry(target.to_owned()).or_default();
        messages.push(sample(
            message.body.clone(),
            message.formatted,
            message.attachments.clone(),
            true,
            Some(icebreak_model::chat::ForwardOrigin {
                room: forwarding.room.clone(),
                item: forwarding.item.clone(),
                timestamp: message.timestamp,
            }),
        ));
        if let Some(note) = note {
            messages.push(sample(note, true, vec![], false, None));
        }
        if self.state.selected.as_deref() == Some(target) {
            self.state.messages = Arc::new(messages.clone());
        }
    }

    fn latest_loaded(&mut self, history: History) -> Vec<Effect> {
        // It says how far back what shows reaches, so a short conversation
        // opens at its start rather than asking for earlier messages first.
        if let History::Loaded { start, .. } = history {
            self.state.history_start = start;
        }
        let mut effects = if std::mem::take(&mut self.divider_waits) {
            self.place_unread()
        } else {
            vec![]
        };
        if history == History::Failed
            || self.state.detached
            || self.focusing
            || self.read_marker.is_none()
        {
            return effects;
        }
        self.read_marker = None;
        effects.extend(self.read_latest());
        effects
    }

    fn place_seen(&mut self) {
        if !self.placing_seen || !self.state.room_ready || self.focusing || self.state.detached {
            return;
        }
        let messages = &self.state.messages;
        let Some(newest) = messages.last() else {
            return;
        };
        self.placing_seen = false;
        let known = self.state.seen.as_deref().is_some_and(|seen| {
            ids::item_order(seen).is_some() || messages.iter().any(|message| message.item == seen)
        });
        if !known {
            self.state.seen = Some(newest.item.clone());
        }
    }
}
