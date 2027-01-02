//! Answering a conversation from its notification, which may not be open.

use super::*;
use icebreak_model::chat::MAX_MESSAGE_BYTES;
use icebreak_protocol::chat::Alert;
use icebreak_text::i18n::{fill, tr};

pub trait ComposeAnswerActions {
    /// Sends `text` to `room` as its composer would, wherever the window is.
    fn answer(&mut self, room: String, text: String) -> Vec<Effect>;
    /// The answer went, and its conversation was read by it; or it didn't,
    /// and the composer keeps it.
    fn answered(&mut self, room: String, body: String, result: Result<(), String>) -> Vec<Effect>;
}

impl ComposeAnswerActions for Application {
    fn answer(&mut self, room: String, text: String) -> Vec<Effect> {
        if text.trim().is_empty() {
            return vec![];
        }
        let body = self.outgoing_body(&room, text.trim(), Vec::new(), &[]);
        let listed = self.state.rooms.iter().find(|listed| listed.id == room);
        let may = listed.is_some_and(|listed| self.state.writable(listed));
        if self.state.preview || !may || body.len() > MAX_MESSAGE_BYTES {
            return self.answered(room, text, Err(String::new()));
        }
        vec![Effect::Backend(Command::Room(RoomCommand::Answer {
            room,
            body,
        }))]
    }

    fn answered(&mut self, room: String, body: String, result: Result<(), String>) -> Vec<Effect> {
        if result.is_ok() {
            self.slowmode_starts(&room);
            return self.mark_read(room);
        }
        let draft = self.state.drafts.entry(room.clone()).or_default();
        if !draft.trim().is_empty() {
            draft.push('\n');
        }
        draft.push_str(&body);
        let listed = self.state.rooms.iter().find(|listed| listed.id == room);
        let name = listed.map_or("", |listed| listed.name.as_str());
        vec![Effect::Notify(Alert {
            title: fill(tr("Your reply to {} wasn't sent"), &[&name]),
            body: tr("Open the conversation to send it.").into(),
            room,
            picture: None,
            call: false,
            from: None,
            mention: false,
            quiet: false,
            volume: None,
            plugin: None,
        })]
    }
}
