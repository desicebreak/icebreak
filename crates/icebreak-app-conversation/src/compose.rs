//! The composer: drafts, replies and edits, mentions, files and sending.

use crate::prelude::*;
use crate::*;

/// What the window asks of this area.
pub trait ComposeQueries {
    /// Whether a voice message can be recorded in the open conversation, as
    /// Discord's client shows its button: a Discord DM, or a channel that
    /// isn't a forum where this account may write and send voice messages.
    fn can_record_voice_messages(&self) -> bool;
}

#[doc(hidden)]
pub trait ComposeActions {
    fn edit_last(&mut self) -> Vec<Effect>;
    /// Starts recording a Discord voice message in the open room.
    fn start_voice_recording(&mut self) -> Vec<Effect>;
    /// Cancels and discards the active voice message recording.
    fn cancel_voice_recording(&mut self) -> Vec<Effect>;
    /// Throws away a voice message being recorded, as leaving its room or
    /// account does, and lets go of the microphone; one already sending
    /// goes on.
    fn drop_voice_recording(&mut self) -> Option<Effect>;
    /// Stops recording and uploads/sends the recorded voice message.
    fn send_voice_recording(&mut self) -> Vec<Effect>;
    fn mention_query(&mut self, query: Option<(char, String)>) -> Vec<Effect>;
    fn set_draft(&mut self, body: String) -> Vec<Effect>;
    /// Changes the draft of a room on screen: the selected one, or the
    /// thread beside it.
    fn set_draft_in(&mut self, id: String, body: String) -> Vec<Effect>;
    fn reply(&mut self, item: String) -> Vec<Effect>;
    /// Opens a message of this account's for editing in place, in a field of
    /// its own: the room's draft and any reply stay as they are.
    fn begin_edit(&mut self, item: String) -> Vec<Effect>;
    fn set_edit_text(&mut self, text: String) -> Vec<Effect>;
    /// Closes the edit, and the question about deleting its message if that
    /// was asked.
    fn cancel_edit(&mut self) -> Vec<Effect>;
    /// Saves the edit, first asking the plugins that intercept sends about its
    /// text, as [`Self::send_in`] asks them about a message's. Text that didn't
    /// change closes it without asking Discord; no text at all asks whether to
    /// delete the message, unless files stay on it, which an empty text may be
    /// left with.
    fn save_edit(&mut self) -> Vec<Effect>;
    /// Saves the edit once its interceptors are done with it, which is what a
    /// held chain's answer calls.
    fn save_edit_now(&mut self) -> Vec<Effect>;
    /// What a message carries on the wire for text as typed in a room: links
    /// without tracking, mentions and custom emoji written as Discord has them.
    /// `kept` are mentioned too, after the room's own candidates, so a name
    /// both know goes to the room's.
    fn outgoing_body(&self, room: &str, text: &str, kept: Vec<Candidate>) -> String;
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
    fn outgoing_files(&self, id: &str) -> Vec<chat::OutgoingFile>;
    fn send_composed(
        &mut self,
        id: String,
        draft: String,
        compose: Option<Compose>,
        files: Vec<chat::OutgoingFile>,
    ) -> Vec<Effect>;
    /// Adds files to the selected room's next message, saying why any can't go.
    fn stage(&mut self, paths: Vec<PathBuf>);
    /// Adds files to the thread beside's next message, saying why any can't go.
    fn stage_aside(&mut self, paths: Vec<PathBuf>);
    /// Leave reply mode.
    fn finish_compose(&mut self, room: &str);
}

trait ComposeHelpers {
    /// Adds files to a room's next message, up to as many and as large as
    /// it takes, saying why any can't go.
    fn stage_in(&mut self, id: String, paths: Vec<PathBuf>);
}

impl ComposeQueries for Application {
    fn can_record_voice_messages(&self) -> bool {
        !self.state.preview
            && self.state.conversation_that(|_| true).is_some_and(|room| {
                room.network == icebreak_app_state::network::Network::Discord
                    && self.state.discord_online
                    && self.state.forum().is_none()
                    && self.state.can_write_in(&room.id)
                    && (room.direct
                        || self.may(
                            &room.id,
                            icebreak_app_state::chat::Permission::SendVoiceMessages,
                        ))
            })
    }
}

impl ComposeActions for Application {
    fn edit_last(&mut self) -> Vec<Effect> {
        // Up in an empty option of a command being written, or in the `/`
        // picker, is the command's.
        if self.state.command_draft().is_some() || self.state.slash_query().is_some() {
            return vec![];
        }
        let last = self
            .state
            .messages
            .iter()
            .rev()
            .find(|message| message.own && message.can_edit && !message.deleted)
            .map(|message| message.item.clone());
        match last {
            Some(item) => self.dispatch(Action::Edit(item)),
            None => vec![],
        }
    }

    fn start_voice_recording(&mut self) -> Vec<Effect> {
        if self.state.voice_recording.is_some() || !self.can_record_voice_messages() {
            return vec![];
        }
        let Some(room_id) = self.state.selected.clone() else {
            return vec![];
        };
        self.state.voice_recording = Some(VoiceRecording {
            room: room_id.clone(),
            ..VoiceRecording::default()
        });
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::StartVoiceRecording {
                room: room_id,
                device: self.state.voice.microphone.clone(),
            },
        ))]
    }

    fn cancel_voice_recording(&mut self) -> Vec<Effect> {
        let Some(recording) = self.state.voice_recording.take() else {
            return vec![];
        };
        if recording.sending {
            self.state.voice_recording = Some(recording);
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::CancelVoiceRecording,
        ))]
    }

    fn drop_voice_recording(&mut self) -> Option<Effect> {
        self.state
            .voice_recording
            .take_if(|recording| !recording.sending)
            .map(|_| Effect::Backend(Command::Discord(DiscordCommand::CancelVoiceRecording)))
    }

    fn send_voice_recording(&mut self) -> Vec<Effect> {
        let Some(recording) = self
            .state
            .voice_recording
            .as_mut()
            .filter(|recording| !recording.sending)
        else {
            return vec![];
        };
        let room = recording.room.clone();
        recording.sending = true;
        recording.error = None;
        let (reply_to, reply_ping) = match self.state.compose.remove(&room) {
            Some(Compose::Reply { item, ping, .. }) => (Some(item), ping),
            _ => (None, true),
        };
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SendVoiceRecording {
                room,
                reply_to,
                reply_ping,
            },
        ))]
    }

    fn mention_query(&mut self, query: Option<(char, String)>) -> Vec<Effect> {
        self.state.mention_query.clone_from(&query);
        // Discord servers list only some members; ask for the rest by name.
        let (Some(room), Some(('@', query))) = (self.state.selected.clone(), query) else {
            return vec![];
        };
        let in_server =
            discord::parse_room(&room).is_some_and(|(guild, _)| guild != discord::DM_GUILD);
        if self.state.preview
            || !in_server
            || query.is_empty()
            || mention::enough_member_prefixes(
                &self.state.mention_candidates(),
                &query,
                MENTION_SUGGESTIONS,
            )
            || !self.searched.insert(query.to_lowercase())
        {
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SearchMembers { room, query },
        ))]
    }

    fn set_draft(&mut self, body: String) -> Vec<Effect> {
        let Some(id) = self.state.selected.clone() else {
            return vec![];
        };
        // `/` opens the app command picker; with a command being written,
        // the text is its focused option's. See application/slash.rs.
        match self.slash_draft(&id, &body) {
            Some(mut effects) if self.state.command_draft().is_none() => {
                effects.extend(self.set_draft_in(id, body));
                effects
            }
            Some(effects) => effects,
            None => self.set_draft_in(id, body),
        }
    }

    fn set_draft_in(&mut self, id: String, body: String) -> Vec<Effect> {
        if self
            .state
            .drafts
            .get(&id)
            .map_or(body.is_empty(), |draft| draft == &body)
        {
            return vec![];
        }
        self.state.drafts.insert(id.clone(), body.clone());
        #[cfg(feature = "plugins")]
        self.tap_plugins_composer(&id, &body);
        if self.state.preview {
            vec![]
        } else {
            let typing = !body.trim().is_empty();
            let mut effects = Vec::new();
            // `typing.pre_send` sees the indicator before it goes: a plugin may
            // withhold it, and then sends it itself when its chain answers, so
            // the composer never waits on one.
            #[cfg(feature = "plugins")]
            let held = typing && self.tap_plugins_typing(&id);
            #[cfg(not(feature = "plugins"))]
            let held = false;
            if !held {
                effects.push(Effect::Backend(Command::Typing {
                    room: id.clone(),
                    typing,
                }));
            }
            effects.push(Effect::Backend(Command::SaveDraft { room: id, body }));
            effects
        }
    }

    fn reply(&mut self, item: String) -> Vec<Effect> {
        let (Some(id), Some(message)) = (
            self.state.room_of(&item).cloned(),
            self.state.message(&item),
        ) else {
            return vec![];
        };
        if !message.can_reply || !self.state.can_write_in(&id) {
            return vec![];
        }
        let (body, emoji) = chat::reply_snippet(&message.body, message.emoji.clone());
        let reply = Compose::Reply {
            item,
            author: message.author.clone(),
            body,
            has_image: message.attachments.iter().any(|file| {
                file.image && file.placement == chat::Placement::Message && !file.from_embed
            }),
            emoji,
            ping: self.state.reply_ping,
        };
        #[cfg(feature = "plugins")]
        let started = (id.clone(), reply.clone());
        self.state.compose.insert(id, reply);
        // The plugins listening hear of it, and may set its @.
        #[cfg(feature = "plugins")]
        self.tap_plugins_reply_start(&started.0, &started.1);
        vec![]
    }

    fn begin_edit(&mut self, item: String) -> Vec<Effect> {
        let (Some(room), Some(message)) = (
            self.state.room_of(&item).cloned(),
            self.state.message(&item),
        ) else {
            return vec![];
        };
        if !message.can_edit || !self.state.can_write_in(&room) {
            return vec![];
        }
        let text = message.body.clone();
        #[cfg(feature = "plugins")]
        self.tap_cancel_held_edit();
        self.state.edit = Some(Editing {
            room,
            item,
            original: text.clone(),
            text,
        });
        vec![]
    }

    fn set_edit_text(&mut self, text: String) -> Vec<Effect> {
        #[cfg(feature = "plugins")]
        if self
            .state
            .edit
            .as_ref()
            .is_some_and(|edit| edit.text != text)
        {
            self.tap_cancel_held_edit();
        }
        if let Some(edit) = &mut self.state.edit {
            edit.text = text;
        }
        vec![]
    }

    fn cancel_edit(&mut self) -> Vec<Effect> {
        #[cfg(feature = "plugins")]
        self.tap_cancel_held_edit();
        if let Some(edit) = self.state.edit.take()
            && self.state.confirm_delete.as_ref() == Some(&edit.item)
        {
            self.state.confirm_delete = None;
        }
        vec![]
    }

    fn save_edit(&mut self) -> Vec<Effect> {
        if self.state.sending.is_some() {
            return vec![];
        }
        // A chain that holds the edit answers later; a chain that changes the
        // text has already put its answer in the edit's field.
        #[cfg(feature = "plugins")]
        if let Some(effects) = self.tap_plugins_edit() {
            return effects;
        }
        self.save_edit_now()
    }

    fn save_edit_now(&mut self) -> Vec<Effect> {
        let Some(edit) = self.state.edit.clone() else {
            return vec![];
        };
        if self.state.sending.is_some() || !self.state.can_write_in(&edit.room) {
            return vec![];
        }
        if edit.text.trim() == edit.original.trim() {
            self.state.edit = None;
            return vec![];
        }
        if edit.text.trim().is_empty()
            && !self
                .state
                .message(&edit.item)
                .is_some_and(|message| !message.attachments.is_empty())
        {
            return self.request_delete(edit.item);
        }
        // People the message mentioned stay mentioned, even if they're no
        // longer among those to suggest (they left, or were never listed);
        // otherwise their `@Name` would go back as plain text.
        let kept: Vec<Candidate> = self
            .state
            .message(&edit.item)
            .filter(|_| Network::of(&edit.room) == Network::Discord)
            .map(|message| unambiguous(message.mentions.iter().filter_map(kept_mention).collect()))
            .unwrap_or_default();
        let body = self.outgoing_body(&edit.room, &edit.text, kept);
        if body.len() > chat::MAX_MESSAGE_BYTES {
            self.state.notice = Some("Keep messages under 16 KB.".into());
            return vec![];
        }
        if self.state.preview {
            self.update_sample(&edit.room, &edit.item, |message| {
                message.body.clone_from(&body);
                message.formatted = has_markdown(&body);
                message.edited = true;
            });
            self.state.edit = None;
            return vec![];
        }
        self.state.sending = Some(edit.room.clone());
        self.state.notice = None;
        self.state.mention_query = None;
        vec![Effect::Backend(Command::Edit {
            room: edit.room,
            item: edit.item,
            body,
        })]
    }

    fn outgoing_body(&self, room: &str, text: &str, kept: Vec<Candidate>) -> String {
        let text = if self.state.strip_tracking {
            icebreak_app_state::links::without_tracking(text)
        } else {
            std::borrow::Cow::Borrowed(text)
        };
        if self.state.preview {
            return text.into_owned();
        }
        let mut candidates = if text.contains(['@', '#']) {
            self.state.mention_candidates_in(room)
        } else {
            Vec::new()
        };
        candidates.extend(kept);
        let wired = mention::wire(&text, &candidates);
        if Network::of(room) == Network::Discord && wired.contains(':') {
            let unlock = self.unlocks_emoji();
            let mut usable: Vec<chat::CustomEmoji> = self
                .emoji_sets_as(Some(room), unlock)
                .into_iter()
                .flat_map(|set| set.emoji)
                .filter(|emoji| unlock || emoji.usable)
                .collect();
            // The first match wins. Keep the picker's order within each group.
            if unlock {
                usable.sort_by_key(|emoji| !emoji.usable);
            }
            chat::wire_emoji(&wired, &usable)
        } else {
            wired
        }
    }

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
            .is_some_and(|listed| listed.capabilities.spoilers);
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
            .slowmode_wait(room, icebreak_app_state::clock::now_ms())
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
            let until = icebreak_app_state::clock::now_ms()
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

    fn outgoing_files(&self, id: &str) -> Vec<chat::OutgoingFile> {
        self.state
            .staged
            .get(id)
            .into_iter()
            .flatten()
            .map(chat::OutgoingFile::from)
            .collect()
    }

    fn send_composed(
        &mut self,
        id: String,
        draft: String,
        compose: Option<Compose>,
        files: Vec<chat::OutgoingFile>,
    ) -> Vec<Effect> {
        // Discord's `@silent` at the start sends a message that notifies
        // nobody; Matrix has no such thing. An edit can't change it.
        let silent_text = draft
            .strip_prefix("@silent")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            .filter(|_| Network::of(&id) == Network::Discord);
        let silent = silent_text.is_some();
        let text = silent_text.map_or(draft.as_str(), str::trim_start);
        let body = self.outgoing_body(&id, text, Vec::new());
        if body.len() > chat::MAX_MESSAGE_BYTES {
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
        effects.push(Effect::Backend(Command::Send {
            room: id,
            body,
            options: chat::SendOptions {
                quiet_reply: matches!(compose, Some(Compose::Reply { ping: false, .. })),
                silent,
            },
            reply: match compose {
                Some(Compose::Reply { item, .. }) => Some(item),
                _ => None,
            },
            files,
        }));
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

impl ComposeHelpers for Application {
    fn stage_in(&mut self, id: String, paths: Vec<PathBuf>) {
        let Some(limit) = self
            .state
            .rooms
            .iter()
            .find(|room| room.id == id)
            .map(|room| room.upload_limit)
        else {
            return;
        };
        // [`stage_files`] can't ask about a file, its answer living on the
        // application, so this room's files go in the same way here, a plugin
        // seeing each one first.
        let mut files = Vec::new();
        let mut problem = None;
        let mut taken = self.state.staged.get(&id).map_or(0, Vec::len);
        for path in paths {
            if taken >= chat::MAX_FILES {
                problem = problem.or(Some(too_many_files()));
                break;
            }
            match chat::Staged::read(path, limit) {
                Ok(file) => {
                    taken += 1;
                    // `attachment.pre_upload` sees the file before the composer
                    // takes it: a plugin may rename it or withhold it, and the
                    // answer stages it, so nothing here waits on a plugin.
                    #[cfg(feature = "plugins")]
                    if self.tap_plugins_upload(&id, &file) {
                        continue;
                    }
                    files.push(file);
                }
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        let staged = self.state.staged.entry(id).or_default();
        staged.extend(files);
        self.state.notice = problem;
    }
}

/// Preview messages render as Markdown when they contain its punctuation.
pub fn has_markdown(body: &str) -> bool {
    body.contains(['*', '_', '`', '~', '['])
}

/// Why a message can't take another file.
pub(crate) fn too_many_files() -> String {
    format!("A message carries up to {} files.", chat::MAX_FILES)
}

/// Adds files to a message's, up to as many and as large as it takes:
/// why any couldn't go, if any couldn't.
pub(crate) fn stage_files(
    staged: &mut Vec<chat::Staged>,
    paths: Vec<PathBuf>,
    limit: u64,
) -> Option<String> {
    let mut problem = None;
    for path in paths {
        if staged.len() >= chat::MAX_FILES {
            problem = Some(too_many_files());
            break;
        }
        match chat::Staged::read(path, limit) {
            Ok(file) => staged.push(file),
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    problem
}

/// A person an edited Discord message mentioned, as a candidate the edit's
/// text can name again: `@Name` goes back as `<@id>`.
fn kept_mention(mentioned: &mention::Mentioned) -> Option<Candidate> {
    let mention::Target::User(id) = &mentioned.target else {
        return None;
    };
    let name = mentioned.text.strip_prefix('@')?;
    if name.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(Candidate {
        name: name.to_owned(),
        username: None,
        mention: format!("<@{id}>"),
        avatar: None,
        color: None,
        group: false,
        channel: false,
        voice: false,
    })
}

/// `kept` without the names two different people share (ignoring case),
/// such as two unknown people both shown as `@Discord user`: which of them
/// the text means can't be told, so such a name stays plain text rather than
/// mentioning the wrong one.
fn unambiguous(kept: Vec<Candidate>) -> Vec<Candidate> {
    let shared = |candidate: &Candidate| {
        kept.iter().any(|other| {
            other.mention != candidate.mention && other.name.eq_ignore_ascii_case(&candidate.name)
        })
    };
    let keep: Vec<bool> = kept.iter().map(|candidate| !shared(candidate)).collect();
    kept.into_iter()
        .zip(keep)
        .filter_map(|(candidate, keep)| keep.then_some(candidate))
        .collect()
}
