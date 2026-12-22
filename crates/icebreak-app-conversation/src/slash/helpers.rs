//! What the command being written asks of the application.

use super::*;
pub(super) trait SlashHelpers {
    /// The enabled plugins' commands that answer `query`, with the plugin each
    /// belongs to and its name.
    ///
    /// Empty in a build without plugins, whose `plugins` state the feature
    /// leaves out, and while none is enabled. The types are the ones
    /// `icebreak-plugin-api` declares either way, so the signature is the same
    /// in both builds and only the state behind the feature is gated.
    fn plugin_commands(
        &self,
        query: &str,
    ) -> Vec<(
        icebreak_plugin_api::PluginId,
        String,
        icebreak_plugin_api::manifest::CommandDecl,
    )>;
    /// The command whose whole name `query` starts with, followed by a
    /// space, and what follows the space. The longest name wins, so
    /// `config set` over `config`.
    fn named_command(&self, room: &str, query: &str) -> Option<(SlashCommand, String)>;
    /// The draft is `/` and `query` after it: the picker follows it, and
    /// the room's commands are asked for unless they're kept or on their
    /// way.
    fn follow_slash(&mut self, room: String, query: String) -> Vec<Effect>;
    /// Starts writing `picked` in `room`'s composer, its options as pills.
    fn write_command(&mut self, room: String, picked: SlashCommand) -> Vec<Effect>;
    /// The composer's text changed with a command being written: it's the
    /// focused option's, and an option with autocomplete asks the app.
    fn edit_option(&mut self, room: &str, body: &str) -> Vec<Effect>;
    /// A server's members named as typed in a user or mentionable option,
    /// asked of Discord as a mention's are, since a server lists only some:
    /// unless the option already offers enough, or that was asked.
    fn search_option_members(&mut self, room: &str, typed: &str) -> Vec<Effect>;
    /// Sends the sent command at `index`, again for a retry, with a new
    /// nonce, and shows it as sending.
    fn send_command(&mut self, index: usize) -> Vec<Effect>;
    fn sent_command(&mut self, nonce: &str) -> Option<&mut SentCommand>;
}

impl SlashHelpers for Application {
    fn plugin_commands(
        &self,
        query: &str,
    ) -> Vec<(
        icebreak_plugin_api::PluginId,
        String,
        icebreak_plugin_api::manifest::CommandDecl,
    )> {
        #[cfg(feature = "plugins")]
        if let Some(plugins) = self.state.plugins.as_deref() {
            let query = query.to_ascii_lowercase();
            // A plugin turned off where the composer is offers nothing there.
            let place = self.state.selected.as_deref().map_or(
                icebreak_plugins_store::scopes::Place::Unscoped,
                icebreak_plugins_store::scopes::Place::of_room,
            );
            return plugins
                .commands_named()
                .into_iter()
                .filter(|(plugin, _, command)| {
                    command.name.to_ascii_lowercase().starts_with(&query)
                        && plugins.runs_in(plugin, &place)
                })
                .collect();
        }
        let _ = query;
        Vec::new()
    }

    fn named_command(&self, room: &str, query: &str) -> Option<(SlashCommand, String)> {
        let picked = self
            .slash_commands(room, "")
            .into_iter()
            .filter(|command| {
                let len = command.name.len();
                query
                    .get(..len)
                    .is_some_and(|head| head.to_lowercase() == command.name.to_lowercase())
                    && query[len..].starts_with(char::is_whitespace)
            })
            .max_by_key(|command| command.name.len())?;
        let rest = query[picked.name.len()..].trim_start().to_owned();
        Some((picked, rest))
    }

    fn follow_slash(&mut self, room: String, query: String) -> Vec<Effect> {
        self.state.slash.query = Some((room, query));
        self.ask_command_index().into_iter().collect()
    }

    fn write_command(&mut self, room: String, picked: SlashCommand) -> Vec<Effect> {
        let Some((command, options)) = self.slash_command_spec(&room, &picked) else {
            return vec![];
        };
        let draft = CommandDraft {
            room: room.clone(),
            application: picked.app,
            app_name: picked.app_name,
            app_icon: picked.app_icon,
            command,
            name: picked.name,
            path: picked.path,
            options: options
                .into_iter()
                .map(|spec| OptionDraft {
                    name: text(&spec, "name").to_owned(),
                    description: text(&spec, "description").to_owned(),
                    kind: kind(&spec),
                    required: spec.get("required") == Some(&Value::Bool(true)),
                    text: String::new(),
                    chosen: None,
                    file: None,
                    channels: (kind(&spec) == CHANNEL)
                        .then(|| {
                            let types: Vec<u64> = list(&spec, "channel_types")
                                .iter()
                                .filter_map(Value::as_u64)
                                .collect();
                            self.select_channels(&room, &types).map(|ids| {
                                ids.into_iter().map(str::to_owned).collect::<HashSet<_>>()
                            })
                        })
                        .flatten(),
                    spec,
                })
                .collect(),
            focused: 0,
            tried: false,
            autocomplete: None,
            answered: Vec::new(),
            suggested: Vec::new(),
            choices_dismissed: false,
        };
        self.state.slash.command = Some(draft);
        self.state.slash.query = None;
        self.state.slash.dismissed = false;
        self.state.drafts.insert(room.clone(), String::new());
        // The `/word` typed to find it is not a draft to keep; a message kept
        // while the command is written still is.
        let body = self
            .state
            .slash
            .kept
            .get(&room)
            .cloned()
            .unwrap_or_default();
        vec![
            Effect::Backend(Command::Room(RoomCommand::Typing {
                room: room.clone(),
                typing: false,
            })),
            Effect::Backend(Command::Room(RoomCommand::SaveDraft { room, body })),
        ]
    }

    fn edit_option(&mut self, room: &str, body: &str) -> Vec<Effect> {
        self.state.drafts.insert(room.to_owned(), body.to_owned());
        {
            let Some(command) = self.state.slash.command.as_mut() else {
                return vec![];
            };
            let Some(option) = command.options.get_mut(command.focused) else {
                return vec![];
            };
            if option.text == body {
                return vec![];
            }
            body.clone_into(&mut option.text);
            command.choices_dismissed = false;
            if matches!(option.kind, USER | MENTIONABLE) {
                return self.search_option_members(room, body);
            }
            if option.spec.get("autocomplete") != Some(&Value::Bool(true)) || self.state.preview {
                return vec![];
            }
        }
        let Some(command) = self.state.slash.command.as_mut() else {
            return vec![];
        };
        let (focused, typed) = (command.focused, body.to_owned());
        if let Some((.., answer)) = command
            .answered
            .iter()
            .find(|(option, text, _)| *option == focused && *text == typed)
        {
            command.suggested = answer.clone();
            command.autocomplete = None;
            return vec![];
        }
        let Some(command) = self.state.slash.command.as_ref() else {
            return vec![];
        };
        // Autocomplete always gets the focused option as a string; the
        // others go as they would be sent, attachments left out.
        let mut options = Vec::new();
        for (index, option) in command.options.iter().enumerate() {
            if index == command.focused {
                options.push(json!({
                    "type": option.kind, "name": option.name,
                    "value": option.text, "focused": true,
                }));
            } else if option.kind != ATTACHMENT
                && let Ok(Some(value)) = self.state.option_value(option)
            {
                options.push(json!({"type": option.kind, "name": option.name, "value": value}));
            }
        }
        let nonce = command_nonce();
        let run = CommandRun {
            nonce: nonce.clone(),
            room: room.to_owned(),
            application: command.application.clone(),
            command: command.command.clone(),
            options: nest(&command.path, options),
            target: None,
            files: Vec::new(),
        };
        if let Some(command) = self.state.slash.command.as_mut() {
            command.autocomplete = Some((nonce, focused, typed));
        }
        vec![Effect::Backend(Command::Apps(AppsCommand::Autocomplete(
            Box::new(run),
        )))]
    }

    fn search_option_members(&mut self, room: &str, typed: &str) -> Vec<Effect> {
        let query = typed.trim().trim_start_matches('@');
        let in_server = ids::split_room(room).is_some_and(|(guild, _)| guild != ids::DM);
        if self.state.preview
            || !in_server
            || query.is_empty()
            || mention_id(query).is_some()
            || mention::enough_member_prefixes(
                &self.state.mention_candidates(),
                query,
                OPTION_SUGGESTIONS,
            )
            || !self.searched.insert(query.to_lowercase())
        {
            return vec![];
        }
        vec![Effect::Backend(Command::People(
            PeopleCommand::SearchMembers {
                room: room.to_owned(),
                query: query.to_owned(),
            },
        ))]
    }

    fn send_command(&mut self, index: usize) -> Vec<Effect> {
        let mut nonce = command_nonce();
        // A retry, or a control's click, within the same millisecond takes
        // the next one.
        while self.state.interactions.is_pending(&nonce)
            || self
                .state
                .slash
                .sent
                .iter()
                .any(|sent| sent.run.nonce == nonce)
        {
            nonce = match nonce.parse::<u64>() {
                Ok(number) => (number + 1).to_string(),
                Err(_) => command_nonce(),
            };
        }
        let sent = &mut self.state.slash.sent[index];
        sent.run.nonce.clone_from(&nonce);
        sent.interaction = None;
        sent.failed = None;
        let run = sent.run.clone();
        // A form it answers with opens as a control's does.
        let guild = ids::split_room(&run.room)
            .map(|(guild, _)| guild)
            .filter(|guild| *guild != ids::DM)
            .map(str::to_owned);
        self.state.interactions.command_sent(nonce, guild);
        self.show_sent_commands();
        vec![Effect::Backend(Command::Apps(AppsCommand::RunCommand(
            Box::new(run),
        )))]
    }

    fn sent_command(&mut self, nonce: &str) -> Option<&mut SentCommand> {
        self.state
            .slash
            .sent
            .iter_mut()
            .find(|sent| sent.run.nonce == nonce)
    }
}
