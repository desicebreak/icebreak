//! A plugin's files and how a held send is answered.

use super::*;

#[doc(hidden)]
pub trait PluginsComposeUploads {
    /// The `attachment.pre_upload` chain, asked about a file the composer is
    /// taking.
    ///
    /// True when a plugin may rename or withhold it: the file stays here, in
    /// [`Application::pending_uploads`], until [`Notice::Attachment`] says what
    /// became of it, and the composer keeps working in the meantime.
    fn plugins_upload(&mut self, room: &str, file: &icebreak_app_state::chat::Staged) -> bool;
    /// Carries out what the `attachment.pre_upload` chain said about a file it
    /// held: the name it gives it, or the reason it doesn't go.
    fn plugins_upload_answered(
        &mut self,
        id: u64,
        name: Option<String>,
        blocked: Option<String>,
    ) -> Vec<AppEffect>;
    /// A plugin kept a file to work on its bytes: the composer says so, and
    /// goes on without it until the plugin says what goes.
    fn plugins_upload_held(&mut self, id: u64, plugin: &PluginId, name: &str) -> Vec<AppEffect>;
    /// The plugin that held a file said what goes: the file it wrote or the
    /// person's, under the name it gives, or nothing, and text for the
    /// composer, such as a link to where it put the file.
    fn plugins_upload_finished(
        &mut self,
        id: u64,
        file: Option<(std::path::PathBuf, u64)>,
        name: String,
        insert: Option<String>,
    ) -> Vec<AppEffect>;
    fn cancel_held_edit(&mut self);
    fn plugins_send_answer(&mut self, id: u64, answer: Result<Draft, String>) -> Vec<AppEffect>;
    /// Runs a `/name option…` the composer holds, leaving the composer empty
    /// when it does.
    ///
    /// `None` leaves a `/` as the text it is, which is what the composer has
    /// always sent when nothing claims what was typed.
    fn plugins_typed_command(&mut self, room: &str) -> Option<Vec<AppEffect>>;
}
impl PluginsComposeUploads for Application {
    fn plugins_upload(&mut self, room: &str, file: &icebreak_app_state::chat::Staged) -> bool {
        if self.state.preview || !self.plugins_on() {
            return false;
        }
        let pending = AttachmentPending {
            room: room.to_owned(),
            name: file.name.clone(),
            bytes: file.size,
            content_type: content_type(&file.name),
            upload: 0,
            hold: false,
        };
        let limit = self
            .state
            .rooms
            .iter()
            .find(|candidate| candidate.id == room)
            .map_or(file.size, |candidate| candidate.upload_limit);
        let held = self
            .state
            .plugins
            .as_mut()
            .and_then(|plugins| plugins.attachment(pending, &file.path, limit));
        match held {
            Some(id) => {
                self.pending_uploads
                    .insert(id, (room.to_owned(), file.clone()));
                true
            }
            None => false,
        }
    }

    fn plugins_upload_answered(
        &mut self,
        id: u64,
        name: Option<String>,
        blocked: Option<String>,
    ) -> Vec<AppEffect> {
        let Some((room, mut file)) = self.pending_uploads.remove(&id) else {
            return vec![];
        };
        if let Some(reason) = blocked {
            self.state.notice = Some(reason);
            return vec![];
        }
        if let Some(name) = name {
            file.name = upload_name(&name, &file.name);
        }
        let staged = self.state.staged.entry(room).or_default();
        if staged.len() >= icebreak_app_state::chat::MAX_FILES {
            self.state.notice = Some(format!(
                "A message carries up to {} files.",
                icebreak_app_state::chat::MAX_FILES
            ));
            return vec![];
        }
        staged.push(file);
        vec![]
    }

    fn plugins_upload_held(&mut self, id: u64, plugin: &PluginId, name: &str) -> Vec<AppEffect> {
        if self.pending_uploads.contains_key(&id) {
            let by = self.plugin_name(plugin);
            self.state.notice = Some(format!("{by} is working on {name}."));
        }
        vec![]
    }

    fn plugins_upload_finished(
        &mut self,
        id: u64,
        file: Option<(std::path::PathBuf, u64)>,
        name: String,
        insert: Option<String>,
    ) -> Vec<AppEffect> {
        let Some((room, mut staged)) = self.pending_uploads.remove(&id) else {
            return vec![];
        };
        self.state.notice = None;
        let mut effects = Vec::new();
        if let Some(text) = insert {
            let draft = self.state.drafts.get(&room).cloned().unwrap_or_default();
            let joined = if draft.is_empty() || draft.ends_with(char::is_whitespace) {
                format!("{draft}{text}")
            } else {
                format!("{draft} {text}")
            };
            effects.extend(self.set_draft_in(room.clone(), joined));
        }
        let Some((path, size)) = file else {
            return effects;
        };
        staged.name = upload_name(&name, &staged.name);
        if path != staged.path {
            staged.image = ["png", "jpg", "jpeg", "gif", "webp"].iter().any(|kind| {
                staged
                    .name
                    .rsplit_once('.')
                    .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case(kind))
            });
        }
        staged.path = path;
        staged.size = size;
        let files = self.state.staged.entry(room).or_default();
        if files.len() >= icebreak_app_state::chat::MAX_FILES {
            self.state.notice = Some(format!(
                "A message carries up to {} files.",
                icebreak_app_state::chat::MAX_FILES
            ));
            return effects;
        }
        files.push(staged);
        effects
    }

    fn cancel_held_edit(&mut self) {
        if self
            .pending_send
            .as_ref()
            .is_some_and(|held| matches!(held.kind, PendingKind::Edit { .. }))
        {
            self.pending_send = None;
            self.state.sending = None;
        }
    }

    fn plugins_send_answer(&mut self, id: u64, answer: Result<Draft, String>) -> Vec<AppEffect> {
        let Some(held) = self.pending_send.take_if(|held| held.id == id) else {
            return vec![];
        };
        let PendingSend { room, kind, .. } = *held;
        if self.state.sending.as_ref() != Some(&room) {
            return vec![];
        }
        self.state.sending = None;
        match kind {
            PendingKind::Edit { item } => {
                let Some(edit) = self
                    .state
                    .edit
                    .as_mut()
                    .filter(|edit| edit.room == room && edit.item == item)
                else {
                    return vec![];
                };
                match answer {
                    Ok(draft) => {
                        edit.text = draft.body;
                        self.save_edit_now()
                    }
                    Err(reason) => {
                        self.state.notice = Some(reason);
                        vec![]
                    }
                }
            }
            PendingKind::Message {
                original,
                mut compose,
                files,
            } => {
                let effects = match answer {
                    Ok(draft) if self.state.can_write_in(&room) => {
                        if let (Some(answered), Some(Compose::Reply { ping, .. })) =
                            (draft.reply_ping, &mut compose)
                        {
                            *ping = answered;
                        }
                        self.send_composed(room.clone(), draft.body, compose, files)
                    }
                    Ok(_) => vec![],
                    Err(reason) => {
                        self.state.notice = Some(reason);
                        vec![]
                    }
                };
                if self.state.sending.is_some() {
                    self.sent_draft = Some(icebreak_app_state::SentDraft::Cleared(original));
                } else if self.state.drafts.get(&room).is_none_or(String::is_empty) {
                    self.state.drafts.insert(room, original);
                }
                effects
            }
            PendingKind::Sticker { compose } => match answer {
                Ok(draft) if self.state.can_write_in(&room) => {
                    self.plugins_sticker_answer(room, draft, compose)
                }
                Ok(_) => vec![],
                Err(reason) => {
                    self.state.notice = Some(reason);
                    vec![]
                }
            },
        }
    }

    fn plugins_typed_command(&mut self, room: &str) -> Option<Vec<AppEffect>> {
        if self.state.preview
            || !self.plugins_on()
            || self
                .state
                .edit
                .as_ref()
                .is_some_and(|edit| edit.room == room)
        {
            return None;
        }
        let plugins = self.state.plugins.as_ref()?;
        let place = icebreak_app_state::plugins::scopes::Place::of_room(room);
        let declared: Vec<_> = plugins
            .commands()
            .into_iter()
            .filter(|(plugin, _)| plugins.runs_in(plugin, &place))
            .collect();
        let (plugin, invocation) = parse_command(self.state.drafts.get(room)?, &declared)?;
        // A command isn't a message: its text leaves the composer, which saves
        // the empty draft the next keystroke would have saved anyway.
        let mut effects = self.set_draft_in(room.to_owned(), String::new());
        effects.extend(self.dispatch(AppAction::Plugin(Action::Command { plugin, invocation })));
        Some(effects)
    }
}
