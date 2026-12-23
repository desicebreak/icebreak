//! The composer's drafts, voice recordings, replies and edits.

use super::*;
use icebreak_model::chat::{CustomEmoji, MAX_MESSAGE_BYTES, Placement, reply_snippet, wire_edited};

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
    /// both know goes to the room's. `own` are an edited message's emoji.
    fn outgoing_body(
        &self,
        room: &str,
        text: &str,
        kept: Vec<Candidate>,
        own: &[CustomEmoji],
    ) -> String;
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
        vec![Effect::Backend(Command::Media(
            MediaCommand::StartVoiceRecording {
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
        vec![Effect::Backend(Command::Media(
            MediaCommand::CancelVoiceRecording,
        ))]
    }

    fn drop_voice_recording(&mut self) -> Option<Effect> {
        self.state
            .voice_recording
            .take_if(|recording| !recording.sending)
            .map(|_| Effect::Backend(Command::Media(MediaCommand::CancelVoiceRecording)))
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
        let mut effects = self.show_present_of(&room);
        effects.push(Effect::Backend(Command::Media(
            MediaCommand::SendVoiceRecording {
                room,
                reply_to,
                reply_ping,
            },
        )));
        effects
    }

    fn mention_query(&mut self, query: Option<(char, String)>) -> Vec<Effect> {
        self.state.mention_query.clone_from(&query);
        // Discord servers list only some members; ask for the rest by name.
        let (Some(room), Some(('@', query))) = (self.state.selected.clone(), query) else {
            return vec![];
        };
        let in_server = ids::split_room(&room).is_some_and(|(guild, _)| guild != ids::DM);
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
        vec![Effect::Backend(Command::People(
            PeopleCommand::SearchMembers { room, query },
        ))]
    }

    fn set_draft(&mut self, body: String) -> Vec<Effect> {
        let Some(id) = self.state.selected.clone() else {
            return vec![];
        };
        let body = self.kept_draft_back(&id, body);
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
                effects.push(Effect::Backend(Command::Room(RoomCommand::Typing {
                    room: id.clone(),
                    typing,
                })));
            }
            effects.push(Effect::Backend(Command::Room(RoomCommand::SaveDraft {
                room: id,
                body,
            })));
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
        let (body, emoji) = reply_snippet(&message.body, message.emoji.clone());
        let reply = Compose::Reply {
            item,
            author: message.author.clone(),
            body,
            has_image: message
                .attachments
                .iter()
                .any(|file| file.image && file.placement == Placement::Message && !file.from_embed),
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
            .filter(|_| Network::of(&edit.room).info().markup == Markup::ChatMarkdown)
            .map(|message| unambiguous(message.mentions.iter().filter_map(kept_mention).collect()))
            .unwrap_or_default();
        // Its emoji stay too, whichever server's they are.
        let own: Vec<CustomEmoji> = self
            .state
            .message(&edit.item)
            .map(|message| {
                let shown = message.emoji.iter();
                shown
                    .filter(|emoji| message.body.contains(&emoji.text))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let body = self.outgoing_body(&edit.room, &edit.text, kept, &own);
        if body.len() > MAX_MESSAGE_BYTES {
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
        vec![Effect::Backend(Command::Room(RoomCommand::Edit {
            room: edit.room,
            item: edit.item,
            body,
        }))]
    }

    fn outgoing_body(
        &self,
        room: &str,
        text: &str,
        kept: Vec<Candidate>,
        own: &[CustomEmoji],
    ) -> String {
        let text = if self.state.strip_tracking {
            icebreak_text::links::without_tracking(text)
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
        if Network::of(room).info().markup == Markup::ChatMarkdown && wired.contains(':') {
            wire_edited(&wired, own, &self.sendable_emoji(Some(room)))
        } else {
            wired
        }
    }
}
