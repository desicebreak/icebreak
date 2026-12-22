//! Staging files and sending what the composer holds.
use icebreak_model::capability::Capability;

use super::*;
use icebreak_model::chat::{MAX_MESSAGE_BYTES, OutgoingFile};
use icebreak_protocol::chat::SendOptions;

#[doc(hidden)]
pub trait ComposeSendActions {
    fn unstage(&mut self, index: usize) -> Vec<Effect>;
    /// Takes the file at `index` out of a room's next message.
    fn unstage_in(&mut self, room: String, index: usize) -> Vec<Effect>;
    fn toggle_spoiler(&mut self, index: usize) -> Vec<Effect>;
    /// Marks the file at `index` of a room's next message as a spoiler, or
    /// not, where the room has them.
    fn toggle_spoiler_in(&mut self, room: String, index: usize) -> Vec<Effect>;
    /// Whether `room`'s slowmode still holds this account's next message,
    /// as Discord's client checks before sending: the message isn't sent,
    /// the draft stays, and the strip's countdown flashes.
    fn slowmode_holds(&mut self, room: &str) -> bool;
    /// A message of this account's went in `room`: where it waits out a
    /// slowmode, the wait starts, as Discord's client starts it.
    fn slowmode_starts(&mut self, room: &str);
    fn send(&mut self) -> Vec<Effect>;
    /// Sends `text` in a room as its composer would, leaving what the
    /// composer holds as it was.
    fn send_text_in(&mut self, room: String, text: String) -> Vec<Effect>;
    /// Sends what the composer of a room on screen holds: the selected
    /// room's, or the thread's beside it.
    fn send_in(&mut self, id: String) -> Vec<Effect>;
    /// Sends what a room on screen holds, once [`Self::send_in`] has said it
    /// may: from the text to the command the network receives.
    fn send_composed_in(&mut self, id: String) -> Vec<Effect>;
    fn outgoing_files(&self, id: &str) -> Vec<OutgoingFile>;
    fn send_composed(
        &mut self,
        id: String,
        draft: String,
        compose: Option<Compose>,
        files: Vec<OutgoingFile>,
    ) -> Vec<Effect>;
    /// Adds files to the selected room's next message, saying why any can't go.
    fn stage(&mut self, paths: Vec<PathBuf>);
    /// Adds files to the thread beside's next message, saying why any can't go.
    fn stage_aside(&mut self, paths: Vec<PathBuf>);
    /// Leave reply mode.
    fn finish_compose(&mut self, room: &str);
}
impl ComposeSendActions for Application {
    fn unstage(&mut self, index: usize) -> Vec<Effect> {
        match self.state.selected.clone() {
            Some(id) => self.unstage_in(id, index),
            None => vec![],
        }
    }

    fn unstage_in(&mut self, room: String, index: usize) -> Vec<Effect> {
        if let Some(staged) = self.state.staged.get_mut(&room)
            && index < staged.len()
        {
            staged.remove(index);
        }
        vec![]
    }

    fn toggle_spoiler(&mut self, index: usize) -> Vec<Effect> {
        match self.state.selected.clone() {
            Some(id) => self.toggle_spoiler_in(id, index),
            None => vec![],
        }
    }

    fn toggle_spoiler_in(&mut self, room: String, index: usize) -> Vec<Effect> {
        let spoilers = self
            .state
            .rooms
            .iter()
            .find(|listed| listed.id == room)
            .is_some_and(|listed| listed.capabilities.contains(Capability::Spoilers));
        if spoilers
            && let Some(file) = self
                .state
                .staged
                .get_mut(&room)
                .and_then(|staged| staged.get_mut(index))
        {
            file.spoiler = !file.spoiler;
        }
        vec![]
    }

    fn slowmode_holds(&mut self, room: &str) -> bool {
        let held = self
            .state
            .slowmode_wait(room, icebreak_text::clock::now_ms())
            > 0;
        if held {
            self.state.slowmode_held += 1;
        }
        held
    }

    fn slowmode_starts(&mut self, room: &str) {
        let slowmode = self
            .state
            .rooms
            .iter()
            .find(|listed| listed.id == room && listed.slowed)
            .map_or(0, |listed| listed.slowmode);
        if slowmode > 0 {
            let until = icebreak_text::clock::now_ms()
                + u64::from(slowmode) * 1000
                + icebreak_app_state::SLOWMODE_MARGIN_MS;
            self.state.slowmode_until.insert(room.to_owned(), until);
        }
    }

    fn send(&mut self) -> Vec<Effect> {
        match self.state.selected.clone() {
            Some(id) if self.state.command_draft().is_some() => self.run_written_command(&id),
            // Until the room's commands come, `/` and what follows may be one
            // of them: it isn't sent as a message.
            Some(id)
                if self.state.slash_query().is_some() && self.state.app_commands.loading(&id) =>
            {
                vec![]
            }
            Some(id) => self.send_in(id),
            None => vec![],
        }
    }

    fn send_text_in(&mut self, room: String, text: String) -> Vec<Effect> {
        let draft = self.state.drafts.insert(room.clone(), text);
        let compose = self.state.compose.remove(&room);
        let staged = self.state.staged.remove(&room);
        let effects = self.send_in(room.clone());
        match draft {
            Some(draft) => self.state.drafts.insert(room.clone(), draft),
            None => self.state.drafts.remove(&room),
        };
        if let Some(compose) = compose {
            self.state.compose.insert(room.clone(), compose);
        }
        if let Some(staged) = staged {
            self.state.staged.insert(room, staged);
        }
        effects
    }

    fn send_in(&mut self, id: String) -> Vec<Effect> {
        if !self.state.can_send_in(&id) || self.slowmode_holds(&id) {
            return vec![];
        }
        #[cfg(feature = "plugins")]
        {
            // A `/name option…` the plugin system declares is that command, not
            // a message; anything else typed with a slash goes as text.
            if let Some(effects) = self.tap_plugins_typed_command(&id) {
                return effects;
            }
            // Plugins that intercept outgoing messages see the draft before
            // any of the message is composed from it, and may hold or stop it.
            if let Some(effects) = self.tap_plugins_send(&id) {
                return effects;
            }
        }
        self.send_composed_in(id)
    }

    fn send_composed_in(&mut self, id: String) -> Vec<Effect> {
        let draft = self.state.drafts.get(&id).cloned().unwrap_or_default();
        let compose = self.state.compose.get(&id).cloned();
        let files = self.outgoing_files(&id);
        self.send_composed(id, draft, compose, files)
    }

    fn outgoing_files(&self, id: &str) -> Vec<OutgoingFile> {
        self.state
            .staged
            .get(id)
            .into_iter()
            .flatten()
            .map(OutgoingFile::from)
            .collect()
    }

    fn send_composed(
        &mut self,
        id: String,
        draft: String,
        compose: Option<Compose>,
        files: Vec<OutgoingFile>,
    ) -> Vec<Effect> {
        // `@silent` at the start sends a message that notifies nobody, where
        // the network has that (Discord; Matrix has no such thing). An edit can't change it.
        let silent_text = draft
            .strip_prefix("@silent")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            .filter(|_| Network::of(&id).info().rooms.contains(Capability::Silent));
        let silent = silent_text.is_some();
        let text = silent_text.map_or(draft.as_str(), str::trim_start);
        let body = self.outgoing_body(&id, text, Vec::new(), &[]);
        if body.len() > MAX_MESSAGE_BYTES {
            self.state.notice = Some("Keep messages under 16 KB.".into());
            return vec![];
        }
        if self.state.preview {
            let item = uuid::Uuid::new_v4().to_string();
            let messages = self.samples.entry(id.clone()).or_default();
            messages.push(Arc::new(ChatMessage {
                id: item.clone(),
                item,
                author: "You".into(),
                sender: "You".into(),
                formatted: has_markdown(&body),
                body,
                time: "Local preview".into(),
                own: true,
                reply: match compose {
                    Some(Compose::Reply {
                        item,
                        author,
                        body,
                        has_image,
                        emoji,
                        ..
                    }) => Some(Reply {
                        author,
                        avatar: self
                            .state
                            .message(&item)
                            .and_then(|original| original.avatar.clone()),
                        color: self
                            .state
                            .message(&item)
                            .and_then(|original| original.color),
                        tag: self
                            .state
                            .message(&item)
                            .and_then(|original| original.tag.clone()),
                        body,
                        has_image,
                        emoji,
                        item: Some(item),
                    }),
                    _ => None,
                },
                ..sample_actions()
            }));
            self.state.messages = Arc::new(messages.clone());
            self.state.drafts.remove(&id);
            self.state.compose.remove(&id);
            return vec![];
        }
        if !files.is_empty()
            && !self
                .state
                .rooms
                .iter()
                .any(|room| room.id == id && room.can_attach)
        {
            self.state.notice = Some("You don't have permission to attach files here.".into());
            return vec![];
        }
        self.state.sending = Some(id.clone());
        self.state.notice = None;
        self.state.mention_query = None;
        self.sent_draft = Some(SentDraft::Visible(draft));
        self.sent_reply = compose
            .as_ref()
            .map(|Compose::Reply { item, .. }| item.clone());
        self.sent_files = files.iter().map(|file| file.path.clone()).collect();
        // A message goes after the newest, which show again for it.
        let mut effects = if self.state.selected.as_ref() == Some(&id) {
            self.jump_to_present()
        } else {
            vec![]
        };
        effects.push(Effect::Backend(Command::Room(RoomCommand::Send {
            room: id,
            body,
            options: SendOptions {
                quiet_reply: matches!(compose, Some(Compose::Reply { ping: false, .. })),
                silent,
            },
            reply: match compose {
                Some(Compose::Reply { item, .. }) => Some(item),
                _ => None,
            },
            files,
        })));
        effects
    }

    fn stage(&mut self, paths: Vec<PathBuf>) {
        // Checked here rather than with can_attach, which a full message also
        // turns off, so a paste that can't be added says why.
        if !self.state.can_write()
            || !self
                .state
                .selected_room()
                .is_some_and(|room| room.can_attach)
            || self.state.preview
            || paths.is_empty()
        {
            return;
        }
        // A forum's files go with a post, whose form they open, as Discord's
        // client opens it for files dropped on a forum.
        if self.state.forum().is_some() {
            if self.state.new_post().is_some_and(|post| post.posting) {
                return;
            }
            self.open_new_post();
            if self.state.new_post().is_none() {
                return;
            }
        }
        if let Some(id) = self.state.selected.clone() {
            self.stage_in(id, paths);
        }
    }

    fn stage_aside(&mut self, paths: Vec<PathBuf>) {
        let Some(id) = self.state.aside.as_ref().map(|aside| aside.room.clone()) else {
            return;
        };
        if !self.state.can_write_in(&id)
            || !self.state.aside_room().is_some_and(|room| room.can_attach)
            || self.state.preview
            || paths.is_empty()
        {
            return;
        }
        self.stage_in(id, paths);
    }

    fn finish_compose(&mut self, room: &str) {
        self.state.compose.remove(room);
    }
}
