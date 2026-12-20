//! Bots' buttons, select menus and the forms they open, used as this
//! account; see docs/discord/messages.md, "Bots' buttons, menus and forms".
//! While a control waits for its bot, its message's other controls wait
//! too, as Discord's client queues one interaction a message; other
//! messages' controls can still be used.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::chat::Interaction;
use icebreak_app_state::state::interactions::{
    CHECKBOX, CHECKBOX_GROUP, FILE_UPLOAD, InteractionModal, MOST_FILES, ModalField, NO_ANSWER,
    Pending, RADIO_GROUP, SelectChoice, SelectMenu, TEXT_INPUT, select_kind,
};
use serde_json::Value;

#[doc(hidden)]
pub trait InteractionsActions {
    fn use_button(&mut self, item: String, custom_id: String) -> Vec<Effect>;
    fn open_select(&mut self, item: String, custom_id: String) -> Vec<Effect>;
    fn select_channels<'a>(&'a self, room: &'a str, types: &[u64]) -> Option<HashSet<&'a str>>;
    fn search_select(&mut self, query: String) -> Vec<Effect>;
    fn select_member_matches(&mut self, room: &str, query: &str, members: &[ChatMember]);
    /// Picks or unpicks the choice at `index` of the open menu. A menu of
    /// one option takes it at once, as Discord's does: under a message it
    /// is sent, in a form it is the field's.
    fn toggle_select(&mut self, index: usize) -> Vec<Effect>;
    /// Closes the open menu. One of several options takes what changed, as
    /// Discord's dropdown does when it closes; otherwise nothing is sent.
    fn close_select(&mut self) -> Vec<Effect>;
    fn submit_select(&mut self) -> Vec<Effect>;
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
    /// [`Action::SetModalField`].
    fn set_modal_field(&mut self, index: usize, value: String) -> Vec<Effect>;
    /// [`Action::AddModalFiles`]: up to as many as the upload takes, and
    /// the form's attachments may carry.
    fn add_modal_files(&mut self, index: usize, files: Vec<PathBuf>) -> Vec<Effect>;
    /// [`Action::RemoveModalFile`].
    fn remove_modal_file(&mut self, index: usize, file: usize) -> Vec<Effect>;
    fn submit_modal(&mut self) -> Vec<Effect>;
}

#[doc(hidden)]
pub trait InteractionsHelpers {
    fn entity_choices(&self, kind: u64, room: &str, channel_types: &[u64]) -> Vec<SelectChoice>;
    /// Uses the control `custom_id` of kind `kind` under the message `item`.
    fn component(
        &mut self,
        item: String,
        kind: u64,
        custom_id: String,
        values: Option<Vec<String>>,
    ) -> Vec<Effect>;
    /// The form's field at `index`, while it can be changed. What's entered
    /// next answers the form's error.
    fn modal_field(&mut self, index: usize) -> Option<&mut ModalField>;
}

impl InteractionsActions for Application {
    fn use_button(&mut self, item: String, custom_id: String) -> Vec<Effect> {
        if self.state.interactions.busy(&item) {
            return vec![];
        }
        let known = self.state.message(&item).is_some_and(|message| {
            message.cards.iter().any(|card| {
                card.rows.iter().any(|row| match row {
                    chat::CardRow::Buttons(buttons) => buttons.iter().any(|button| {
                        button.custom_id.as_deref() == Some(&custom_id) && !button.disabled
                    }),
                    chat::CardRow::Text {
                        beside: Some(chat::Beside::Button(button)),
                        ..
                    } => button.custom_id.as_deref() == Some(&custom_id) && !button.disabled,
                    _ => false,
                })
            })
        });
        if !known {
            return vec![];
        }
        self.component(item, 2, custom_id, None)
    }

    fn open_select(&mut self, item: String, custom_id: String) -> Vec<Effect> {
        if self.state.interactions.busy(&item) {
            return vec![];
        }
        let Some(message) = self.state.message(&item) else {
            return vec![];
        };
        let Some((label, kind, options, defaults, channel_types, min, max)) = message
            .cards
            .iter()
            .flat_map(|card| &card.rows)
            .find_map(|row| match row {
                chat::CardRow::Select {
                    text,
                    disabled: false,
                    kind,
                    custom_id: id,
                    options,
                    defaults,
                    channel_types,
                    min_values,
                    max_values,
                } if id == &custom_id => Some((
                    text.clone(),
                    *kind,
                    options.clone(),
                    defaults.clone(),
                    channel_types.clone(),
                    *min_values as usize,
                    *max_values as usize,
                )),
                _ => None,
            })
        else {
            return vec![];
        };
        let room = self.state.room_of(&item).cloned().unwrap_or_default();
        let mut choices: Vec<SelectChoice> = options
            .into_iter()
            .map(|option| SelectChoice {
                label: option.label,
                value: option.value,
                description: option.description.unwrap_or_default(),
                selected: option.default,
                emoji: option.emoji.unwrap_or_default(),
            })
            .collect();
        choices.extend(self.entity_choices(kind, &room, &channel_types));
        for value in &defaults {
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
            choice.selected |= defaults.contains(&choice.value);
        }
        let mut seen = std::collections::HashSet::new();
        choices.retain(|choice| seen.insert(choice.value.clone()));
        let mut menu = SelectMenu {
            item,
            room,
            custom_id,
            kind,
            label,
            min,
            max,
            choices,
            query: String::new(),
            modal_field: None,
            initial: Vec::new(),
        };
        menu.initial = menu.picked();
        self.state.select_menu = Some(menu);
        vec![]
    }

    fn select_channels<'a>(&'a self, room: &'a str, types: &[u64]) -> Option<HashSet<&'a str>> {
        if types.is_empty() {
            return None;
        }
        #[cfg(feature = "discord")]
        if let Some((server, _, _)) = self.discord_place(room) {
            return Some(
                server
                    .text_channels
                    .iter()
                    .chain(&server.voice_channels)
                    .chain(server.threads.iter())
                    .filter(|channel| {
                        channel
                            .channel_type
                            .is_some_and(|kind| types.contains(&u64::from(kind)))
                    })
                    .map(|channel| channel.id.as_str())
                    .collect(),
            );
        }
        let _ = room;
        Some(HashSet::new())
    }

    fn search_select(&mut self, query: String) -> Vec<Effect> {
        let room = self
            .state
            .select_menu
            .as_ref()
            .map(|menu| menu.room.clone());
        if let Some(menu) = &mut self.state.select_menu {
            menu.query.clone_from(&query);
            if matches!(menu.kind, 5 | 7)
                && query.chars().count() >= 2
                && let Some(room) = room
            {
                return vec![Effect::Backend(Command::Discord(
                    DiscordCommand::SearchMembers { room, query },
                ))];
            }
        }
        vec![]
    }

    fn select_member_matches(&mut self, room: &str, query: &str, members: &[ChatMember]) {
        let menu_room = self
            .state
            .select_menu
            .as_ref()
            .map(|menu| menu.room.clone());
        let Some(menu) = &mut self.state.select_menu else {
            return;
        };
        if !matches!(menu.kind, 5 | 7) || menu.query != query || menu_room.as_deref() != Some(room)
        {
            return;
        }
        for member in members {
            if !menu.choices.iter().any(|choice| choice.value == member.id) {
                menu.choices.push(SelectChoice {
                    label: member.name.clone(),
                    value: member.id.clone(),
                    description: member.username.clone().unwrap_or_default(),
                    selected: false,
                    ..Default::default()
                });
            }
        }
    }

    fn toggle_select(&mut self, index: usize) -> Vec<Effect> {
        if let Some(menu) = &mut self.state.select_menu {
            if index >= menu.choices.len() {
                return vec![];
            }
            if menu.max == 1 {
                let clear = menu.min == 0 && menu.choices[index].selected;
                for (position, choice) in menu.choices.iter_mut().enumerate() {
                    choice.selected = !clear && position == index;
                }
                if menu.picked() == menu.initial {
                    self.state.select_menu = None;
                    return vec![];
                }
                return self.submit_select();
            }
            let chosen = menu.choices.iter().filter(|choice| choice.selected).count();
            if let Some(choice) = menu.choices.get_mut(index)
                && (choice.selected || chosen < menu.max)
            {
                choice.selected = !choice.selected;
            }
        }
        vec![]
    }

    fn close_select(&mut self) -> Vec<Effect> {
        let Some(menu) = &self.state.select_menu else {
            return vec![];
        };
        let picked = menu.picked();
        if menu.max > 1
            && picked != menu.initial
            && picked.len() >= menu.min
            && picked.len() <= menu.max
        {
            return self.submit_select();
        }
        self.state.select_menu = None;
        vec![]
    }

    fn submit_select(&mut self) -> Vec<Effect> {
        let Some(menu) = self.state.select_menu.as_ref() else {
            return vec![];
        };
        if menu.modal_field.is_none() && self.state.interactions.busy(&menu.item) {
            return vec![];
        }
        let values: Vec<String> = menu
            .choices
            .iter()
            .filter(|choice| choice.selected)
            .map(|choice| choice.value.clone())
            .collect();
        if values.len() < menu.min || values.len() > menu.max {
            self.state.notice = Some("Choose the required number of options.".into());
            return vec![];
        }
        let menu = self.state.select_menu.take().unwrap();
        if let Some(index) = menu.modal_field {
            if let Some(field) = self
                .state
                .interaction_modal
                .as_mut()
                .and_then(|modal| modal.fields.get_mut(index))
            {
                let additions: Vec<_> = menu
                    .choices
                    .iter()
                    .filter(|choice| {
                        values.contains(&choice.value)
                            && !field
                                .options
                                .iter()
                                .any(|option| option.value == choice.value)
                    })
                    .cloned()
                    .collect();
                field.options.extend(additions);
                field.values = values;
            }
            return vec![];
        }
        self.component(menu.item, menu.kind, menu.custom_id, Some(values))
    }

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
        let room = discord::room_id(
            modal.guild_id.as_deref().unwrap_or(discord::DM_GUILD),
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
            self.state.notice = Some("Icebreak couldn't show this app's form.".into());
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
                    .filter_map(|room| discord::parse_room(&room.id))
                    .find(|(_, channel)| *channel == modal.channel_id)
                    .map(|(guild, _)| guild)
                    .filter(|guild| *guild != discord::DM_GUILD)
                    .map(str::to_owned),
            };
        }
        let room = discord::room_id(
            modal.guild_id.as_deref().unwrap_or(discord::DM_GUILD),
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
            self.state.notice = Some(notice);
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
        vec![Effect::Backend(Command::Discord(DiscordCommand::Interact(
            Box::new(interaction),
        )))]
    }
}

impl InteractionsHelpers for Application {
    fn entity_choices(&self, kind: u64, room: &str, channel_types: &[u64]) -> Vec<SelectChoice> {
        let mut choices = Vec::new();
        if matches!(kind, 5 | 7) {
            if let Some(Ok(members)) = &self.state.members {
                choices.extend(members.iter().map(|member| SelectChoice {
                    label: member.name.clone(),
                    value: member.id.clone(),
                    description: member.username.clone().unwrap_or_default(),
                    selected: false,
                    ..Default::default()
                }));
            }
            choices.extend(self.state.messages.iter().filter_map(|message| {
                let id = message.sender.strip_prefix("discord:")?;
                (!message.bot).then(|| SelectChoice {
                    label: message.author.clone(),
                    value: id.to_owned(),
                    description: String::new(),
                    selected: false,
                    ..Default::default()
                })
            }));
            choices.extend(self.state.found_members.iter().map(|member| SelectChoice {
                label: member.name.clone(),
                value: member.id.clone(),
                description: member.username.clone().unwrap_or_default(),
                selected: false,
                ..Default::default()
            }));
        }
        if matches!(kind, 6 | 7) {
            choices.extend(
                self.server_roles(room)
                    .into_iter()
                    .map(|role| SelectChoice {
                        label: format!("@{}", role.name),
                        value: role.id,
                        description: "Role".into(),
                        selected: false,
                        ..Default::default()
                    }),
            );
        }
        if kind == 8
            && let Some((guild, _)) = discord::parse_room(room)
        {
            let prefix = format!("discord:{guild}:");
            let allowed = self.select_channels(room, channel_types);
            choices.extend(self.state.rooms.iter().filter_map(|room| {
                let id = room.id.strip_prefix(&prefix)?;
                (!room.locked && allowed.as_ref().is_none_or(|ids| ids.contains(id))).then(|| {
                    SelectChoice {
                        label: format!("#{}", room.name),
                        value: id.to_owned(),
                        description: String::new(),
                        selected: false,
                        ..Default::default()
                    }
                })
            }));
            if channel_types.is_empty() || channel_types.contains(&4) {
                choices.extend(
                    self.categories(&discord::server_id(guild))
                        .into_iter()
                        .filter_map(|category| {
                            Some(SelectChoice {
                                value: category.id.strip_prefix(&prefix)?.to_owned(),
                                label: category.name,
                                description: "Category".into(),
                                selected: false,
                                ..Default::default()
                            })
                        }),
                );
            }
        }
        choices
    }

    fn component(
        &mut self,
        item: String,
        kind: u64,
        custom_id: String,
        values: Option<Vec<String>>,
    ) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item) else {
            return vec![];
        };
        let Some((guild, channel)) = discord::parse_room(room) else {
            return vec![];
        };
        let Some(message) = self.state.message(&item) else {
            return vec![];
        };
        let Some(message_id) = item.strip_prefix("d:") else {
            return vec![];
        };
        // As in Discord's client: the message's app, or else its author,
        // a bot's user having its app's id.
        let Some(application) = message
            .application_id
            .as_deref()
            .or_else(|| discord::sender_user(&message.sender))
            .map(str::to_owned)
        else {
            return vec![];
        };
        let guild = (guild != discord::DM_GUILD).then(|| guild.to_owned());
        let nonce = self.state.interactions.nonce();
        let interaction = Interaction::Component {
            nonce: nonce.clone(),
            guild: guild.clone(),
            channel: channel.to_owned(),
            message: message_id.to_owned(),
            message_flags: message.flags,
            application,
            component_type: kind,
            custom_id,
            values,
        };
        // Using a control of the message again takes back why the last
        // one failed.
        if self
            .state
            .interaction_failed
            .as_ref()
            .is_some_and(|(failed, _)| *failed == item)
        {
            self.state.interaction_failed = None;
        }
        self.state.interactions.start(
            nonce,
            Pending {
                control: Some(item),
                guild,
            },
        );
        vec![Effect::Backend(Command::Discord(DiscordCommand::Interact(
            Box::new(interaction),
        )))]
    }

    fn modal_field(&mut self, index: usize) -> Option<&mut ModalField> {
        let modal = self
            .state
            .interaction_modal
            .as_mut()
            .filter(|modal| !modal.saving())?;
        modal.error = None;
        modal.fields.get_mut(index)
    }
}
