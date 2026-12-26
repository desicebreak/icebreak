//! The forms a bot opens: select menus in them, their fields and their files.

use super::*;

#[doc(hidden)]
pub trait InteractionsModalActions {
    fn open_modal_select(&mut self, index: usize) -> Vec<Effect>;
    /// Opens a bot's form. Discord sends it only to the session whose
    /// interaction it answers, so it opens even after its control stopped
    /// waiting. One Icebreak can't read says so rather than leaving the
    /// click unanswered.
    fn open_interaction_modal(&mut self, raw: Value);
    /// Discord's word on the interaction `nonce`: answered, or failed with
    /// `failure`, or neither in time when `settled`. A form that failed
    /// stays open with what was entered and why; a control's message says
    /// why under its components.
    fn interaction_answered(&mut self, nonce: &str, failure: Option<String>, settled: bool);
    /// [`OverlayAction::SetModalField`].
    fn set_modal_field(&mut self, index: usize, value: String) -> Vec<Effect>;
    /// [`OverlayAction::AddModalFiles`]: up to as many as the upload takes, and
    /// the form's attachments may carry.
    fn add_modal_files(&mut self, index: usize, files: Vec<PathBuf>) -> Vec<Effect>;
    /// [`OverlayAction::RemoveModalFile`].
    fn remove_modal_file(&mut self, index: usize, file: usize) -> Vec<Effect>;
    fn submit_modal(&mut self) -> Vec<Effect>;
}
impl InteractionsModalActions for Application {
    fn open_modal_select(&mut self, index: usize) -> Vec<Effect> {
        let Some(modal) = self
            .state
            .interaction_modal
            .as_ref()
            .filter(|modal| !modal.saving())
        else {
            return vec![];
        };
        let Some(field) = modal.fields.get(index).cloned() else {
            return vec![];
        };
        if !select_kind(field.kind) {
            return vec![];
        }
        let room = ids::room_in(
            Network::Discord,
            modal.guild_id.as_deref().unwrap_or(ids::DM),
            &modal.channel_id,
        );
        let mut choices = field.options.clone();
        choices.extend(self.entity_choices(field.kind, &room, &field.channel_types));
        let mut seen = std::collections::HashSet::new();
        choices.retain(|choice| seen.insert(choice.value.clone()));
        for value in &field.values {
            if !choices.iter().any(|choice| &choice.value == value) {
                choices.push(SelectChoice {
                    label: value.clone(),
                    value: value.clone(),
                    description: String::new(),
                    selected: true,
                    ..Default::default()
                });
            }
        }
        for choice in &mut choices {
            choice.selected = field.values.contains(&choice.value);
        }
        self.state.select_menu = Some(SelectMenu {
            item: String::new(),
            room,
            custom_id: field.custom_id.clone(),
            kind: field.kind,
            label: field.label.clone(),
            min: if field.required { field.min_values } else { 0 },
            max: field.max_values,
            choices,
            query: String::new(),
            modal_field: Some(index),
            initial: field.values,
        });
        vec![]
    }

    fn open_interaction_modal(&mut self, raw: Value) {
        let pending = raw["nonce"]
            .as_str()
            .and_then(|nonce| self.state.interactions.finish(nonce));
        // A command answered with a form: its row goes.
        if let Some(nonce) = raw["nonce"].as_str() {
            self.command_answered(nonce, None, false);
        }
        let Some(mut modal) = InteractionModal::parse(raw) else {
            self.state
                .show_error("Icebreak couldn't show this app's form.");
            return;
        };
        if modal.guild_id.is_none() {
            // The event leaves the server out: the interaction's has it,
            // or else the room of the form's channel.
            modal.guild_id = match pending {
                Some(pending) => pending.guild,
                None => self
                    .state
                    .rooms
                    .iter()
                    .filter_map(|room| ids::split_room(&room.id))
                    .find(|(_, channel)| *channel == modal.channel_id)
                    .map(|(guild, _)| guild)
                    .filter(|guild| *guild != ids::DM)
                    .map(str::to_owned),
            };
        }
        let room = ids::room_in(
            Network::Discord,
            modal.guild_id.as_deref().unwrap_or(ids::DM),
            &modal.channel_id,
        );
        for index in 0..modal.fields.len() {
            let field = &modal.fields[index];
            if !matches!(field.kind, 5..=8) || field.values.is_empty() {
                continue;
            }
            let choices = self.entity_choices(field.kind, &room, &field.channel_types);
            let field = &mut modal.fields[index];
            for choice in choices {
                if field.values.contains(&choice.value)
                    && !field
                        .options
                        .iter()
                        .any(|option| option.value == choice.value)
                {
                    field.options.push(choice);
                }
            }
        }
        self.state.interaction_modal = Some(modal);
    }

    fn interaction_answered(&mut self, nonce: &str, failure: Option<String>, settled: bool) {
        self.command_answered(nonce, failure.clone(), settled);
        let Some(pending) = self.state.interactions.finish(nonce) else {
            return;
        };
        let failure = failure.or_else(|| settled.then(|| NO_ANSWER.to_owned()));
        let modal = self
            .state
            .interaction_modal
            .as_mut()
            .filter(|modal| modal.nonce.as_deref() == Some(nonce));
        match (modal, failure) {
            (Some(modal), Some(reason)) => {
                modal.nonce = None;
                modal.error = Some(reason);
            }
            (Some(_), None) => self.state.interaction_modal = None,
            (None, Some(reason)) => {
                if let Some(item) = pending.control {
                    self.state.interaction_failed = Some((item, reason));
                }
            }
            (None, None) => {}
        }
    }

    fn set_modal_field(&mut self, index: usize, value: String) -> Vec<Effect> {
        let Some(field) = self.modal_field(index) else {
            return vec![];
        };
        let known = field.options.iter().any(|option| option.value == value);
        match field.kind {
            RADIO_GROUP if known => field.values = vec![value],
            CHECKBOX_GROUP if known => {
                if let Some(at) = field.values.iter().position(|picked| picked == &value) {
                    field.values.remove(at);
                } else if field.values.len() < field.max_values {
                    field.values.push(value);
                }
            }
            CHECKBOX => field.checked = !field.checked,
            TEXT_INPUT => field.value = value,
            _ => {}
        }
        vec![]
    }

    fn add_modal_files(&mut self, index: usize, files: Vec<PathBuf>) -> Vec<Effect> {
        let carried: usize = self
            .state
            .interaction_modal
            .as_ref()
            .map(|modal| modal.fields.iter().map(|field| field.files.len()).sum())
            .unwrap_or_default();
        let Some(field) = self
            .modal_field(index)
            .filter(|field| field.kind == FILE_UPLOAD)
        else {
            return vec![];
        };
        let room = field
            .max_values
            .saturating_sub(field.files.len())
            .min(MOST_FILES.saturating_sub(carried));
        if files.len() > room {
            let notice = format!(
                "{} takes up to {} files.",
                field.label,
                field.max_values.min(MOST_FILES)
            );
            field.files.extend(files.into_iter().take(room));
            self.state.show_error(notice);
        } else {
            field.files.extend(files);
        }
        vec![]
    }

    fn remove_modal_file(&mut self, index: usize, file: usize) -> Vec<Effect> {
        if let Some(field) = self.modal_field(index)
            && file < field.files.len()
        {
            field.files.remove(file);
        }
        vec![]
    }

    fn submit_modal(&mut self) -> Vec<Effect> {
        let Some(modal) = self.state.interaction_modal.as_mut() else {
            return vec![];
        };
        if modal.saving() {
            return vec![];
        }
        if !modal.valid() {
            modal.error = Some("Complete the required fields before submitting.".into());
            return vec![];
        }
        let nonce = self.state.interactions.nonce();
        let (components, files) = modal.submitted();
        let interaction = Interaction::Modal {
            nonce: nonce.clone(),
            guild: modal.guild_id.clone(),
            channel: modal.channel_id.clone(),
            application: modal.application_id.clone(),
            id: modal.id.clone(),
            custom_id: modal.custom_id.clone(),
            components,
            files,
        };
        modal.error = None;
        modal.nonce = Some(nonce.clone());
        let guild = modal.guild_id.clone();
        self.state.interactions.start(
            nonce,
            Pending {
                control: None,
                guild,
            },
        );
        vec![Effect::Backend(Command::Apps(AppsCommand::Interact(
            Box::new(interaction),
        )))]
    }
}
