//! The `/` picker in the composer and the app command being written there:
//! which commands fit the channel, the options as the person fills them, and
//! the checks Discord leaves to the client before a command goes. See
//! docs/discord/messages.md, "Apps' commands".
//!
//! A command is written one option at a time. The composer's text is the
//! focused option's, so the draft of a room in command mode is that text,
//! never saved; Tab moves between options, and Enter runs the command once
//! every option passes its checks. docs.discord.food says these checks are
//! the client's alone ("This validation is client-side only").
//!
//! The index is asked for only once the person types `/`, and kept, by
//! application/commands.rs, which also says which of its commands the person
//! may use; autocomplete only on a keystroke in an option that has it; a
//! command runs only on Enter, or from a menu's "Apps" (application/commands.rs).

use crate::application::conversation::prelude::*;
use crate::application::state::slash::{
    ANSWERS_KEPT, ATTACHMENT, CHANNEL, CommandDraft, CommandRow, MENTIONABLE, OPTION_SUGGESTIONS,
    OptionDraft, SENT_COMMAND, SUB_COMMAND, SUB_COMMAND_GROUP, SentCommand, Suggestion, USER, kind,
    list, mention_id, number, text,
};
use crate::application::*;
use crate::chat::CommandRun;
use serde_json::{Value, json};
use std::cell::OnceCell;

/// What the window asks of this area.
pub trait SlashQueries {
    /// What the picker says above `rows`, [`Self::command_rows`]'s, or in
    /// their place: what it lists, that the commands are on their way, or
    /// why they aren't.
    fn command_heading(&self, rows: &[CommandRow]) -> String;
    /// The rows the list above the composer shows: the commands the picker
    /// offers, or the values the focused option may take.
    fn command_rows(&self) -> Vec<CommandRow>;
}

#[doc(hidden)]
pub trait SlashActions {
    /// The selected room's draft changed: opens or follows the `/` picker,
    /// or, with a command being written, changes its focused option. Gives
    /// back `None` when the draft is the composer's ordinary text.
    fn slash_draft(&mut self, room: &str, body: &str) -> Option<Vec<Effect>>;
    /// The `/` picker is open in `room`.
    fn slash_open_in(&self, room: &str) -> bool;
    /// [`Action::SlashQuery`]: as typing `/` and `query` would.
    fn slash_query_action(&mut self, query: String) -> Vec<Effect>;
    /// [`Event::AutocompleteChoices`]: the app's suggestions for the focused
    /// option, if they answer the newest keystroke.
    fn slash_autocomplete(&mut self, nonce: &str, choices: &Value) -> Vec<Effect>;
    /// [`Action::PickCommand`]: a command the picker offers, which the
    /// composer then writes, or a value for the focused option.
    fn pick_command(&mut self, index: usize) -> Vec<Effect>;
    /// [`Action::FocusCommandOption`]: the composer writes that option.
    fn focus_option(&mut self, index: usize) -> Vec<Effect>;
    /// [`Action::SetCommandOption`]: a file for an attachment option, or
    /// text for any other, as typed.
    fn set_command_option(&mut self, index: usize, value: String) -> Vec<Effect>;
    /// [`Action::CloseCommand`]: Escape closes the list above the composer,
    /// then stops writing the command; with `back`, as Backspace in an
    /// empty first option, the command's name goes back in the composer.
    fn close_command(&mut self, back: bool) -> Vec<Effect>;
    /// Enter with a command being written: it runs when every option can
    /// be sent and none required is missing; otherwise each pill says
    /// what's wrong, and the first wrong one takes the composer.
    fn run_written_command(&mut self, room: &str) -> Vec<Effect>;
    /// Sends `run`, from `app_name`'s app, and shows it as sending until
    /// its answer comes: a command written in the composer, or one chosen
    /// from a menu's "Apps".
    fn start_command(
        &mut self,
        run: CommandRun,
        app_name: String,
        app_icon: Option<String>,
    ) -> Vec<Effect>;
    /// Retry on a command that failed, by its row's item.
    fn retry_command(&mut self, item: &str) -> Vec<Effect>;
    /// Cancel on a command that failed: its row goes.
    fn cancel_command(&mut self, item: &str);
    /// [`Event::InteractionCreated`]: the id its answer will name.
    fn command_created(&mut self, nonce: &str, id: String);
    /// Discord's word on the command `nonce`: answered, when its row goes,
    /// or failed with `failure`, or neither in time when `settled`.
    fn command_answered(&mut self, nonce: &str, failure: Option<String>, settled: bool);
    /// Puts the open room's sent commands under its messages, and lets go
    /// of those whose answer is among them.
    fn show_sent_commands(&mut self);
}

trait SlashHelpers {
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

fn command_nonce() -> String {
    #[cfg(feature = "discord")]
    {
        icebreak_discord::message::nonce()
    }
    #[cfg(not(feature = "discord"))]
    {
        uuid::Uuid::new_v4().simple().to_string()
    }
}
impl SlashQueries for Application {
    fn command_heading(&self, rows: &[CommandRow]) -> String {
        let state = &self.state;
        if let Some(command) = state.command_draft() {
            return command
                .options
                .get(command.focused)
                .map(|option| option.name.to_uppercase())
                .unwrap_or_default();
        }
        let (Some(room), Some(_)) = (state.selected.as_deref(), state.slash_query()) else {
            return String::new();
        };
        if state.app_commands.loading(room) {
            return "Loading commands…".into();
        }
        if let Some(error) = &state.app_commands.error {
            return error.clone();
        }
        if rows.is_empty() {
            "No commands match".into()
        } else {
            "COMMANDS".into()
        }
    }

    fn command_rows(&self) -> Vec<CommandRow> {
        let state = &self.state;
        if state.command_draft().is_some() {
            return state
                .option_suggestions_among(&OnceCell::new())
                .into_iter()
                .map(|suggestion| CommandRow {
                    app: String::new(),
                    icon: suggestion.picture,
                    name: suggestion.name,
                    description: suggestion.detail,
                    plugin: None,
                })
                .collect();
        }
        let (Some(room), Some(query)) = (state.selected.as_deref(), state.slash_query()) else {
            return vec![];
        };
        let mut rows: Vec<CommandRow> = self
            .slash_commands(room, query)
            .into_iter()
            .map(|command| CommandRow {
                app: command.app_name,
                icon: command.app_icon,
                name: command.name,
                description: command.description,
                plugin: None,
            })
            .collect();
        // Then the plugins' own, each saying which plugin it would run.
        for (plugin, app, command) in self.plugin_commands(query) {
            rows.push(CommandRow {
                app,
                icon: None,
                name: command.name,
                description: command.description.unwrap_or_default(),
                plugin: Some(plugin.to_string()),
            });
        }
        rows
    }
}

impl SlashActions for Application {
    fn slash_draft(&mut self, room: &str, body: &str) -> Option<Vec<Effect>> {
        if self
            .state
            .slash
            .command
            .as_ref()
            .is_some_and(|command| command.room == room)
        {
            return Some(self.edit_option(room, body));
        }
        let writing = Network::of(room) == Network::Discord && !self.state.preview;
        let query = body.strip_prefix('/').filter(|_| writing);
        let Some(query) = query else {
            self.state.slash.query = None;
            self.state.slash.dismissed = false;
            return None;
        };
        if query.contains(char::is_whitespace) && !self.state.app_commands.loading(room) {
            // A command's whole name and a space picks it, as in Discord's
            // client, the rest going to its first option; a name a
            // subcommand's starts keeps the picker; anything else is text.
            if let Some((picked, rest)) = self.named_command(room, query) {
                let mut effects = self.write_command(room.to_owned(), picked);
                let takes_text = self
                    .state
                    .command_draft()
                    .is_some_and(|command| !command.options.is_empty());
                if takes_text && !rest.is_empty() {
                    effects.extend(self.set_draft(rest));
                }
                return Some(effects);
            }
            let lower = query.to_lowercase();
            if !self
                .slash_commands(room, "")
                .iter()
                .any(|command| command.name.to_lowercase().starts_with(&lower))
            {
                self.state.slash.query = None;
                self.state.slash.dismissed = false;
                return None;
            }
        }
        Some(self.follow_slash(room.to_owned(), query.to_owned()))
    }

    fn slash_open_in(&self, room: &str) -> bool {
        self.state
            .slash
            .query
            .as_ref()
            .is_some_and(|(at, _)| at == room)
    }

    fn slash_query_action(&mut self, query: String) -> Vec<Effect> {
        self.set_draft(format!("/{query}"))
    }

    fn slash_autocomplete(&mut self, nonce: &str, choices: &Value) -> Vec<Effect> {
        let Some(command) = self.state.slash.command.as_mut() else {
            return vec![];
        };
        let Some((_, option, typed)) = command.autocomplete.take_if(|(asked, ..)| asked == nonce)
        else {
            return vec![];
        };
        command.suggested = choices
            .as_array()
            .into_iter()
            .flatten()
            .map(|choice| Suggestion {
                name: choice
                    .get("name_localized")
                    .and_then(Value::as_str)
                    .unwrap_or(text(choice, "name"))
                    .to_owned(),
                detail: String::new(),
                picture: None,
                value: choice.get("value").cloned().unwrap_or(Value::Null),
            })
            .collect();
        if command.answered.len() >= ANSWERS_KEPT {
            command.answered.remove(0);
        }
        command
            .answered
            .push((option, typed, command.suggested.clone()));
        vec![]
    }

    fn pick_command(&mut self, index: usize) -> Vec<Effect> {
        if self.state.command_draft().is_some() {
            let Some(suggestion) = self.state.option_suggestions().into_iter().nth(index) else {
                return vec![];
            };
            let Some(command) = self.state.slash.command.as_mut() else {
                return vec![];
            };
            let focused = command.focused;
            let Some(option) = command.options.get_mut(focused) else {
                return vec![];
            };
            option.text.clone_from(&suggestion.name);
            option.chosen = Some((suggestion.name, suggestion.value));
            let next = (focused + 1).min(command.options.len() - 1);
            return self.focus_option(next);
        }
        let (Some(room), Some(query)) = (
            self.state.selected.clone(),
            self.state.slash_query().map(str::to_owned),
        ) else {
            return vec![];
        };
        let commands = self.slash_commands(&room, &query);
        // The plugins' rows come after the apps' in `command_rows`, so an index
        // past the apps' count is one of theirs to run. Without the feature
        // there are none, and the apps' rows are the only ones to pick.
        #[cfg(feature = "plugins")]
        if index >= commands.len() {
            let plugins = self.plugin_commands(&query);
            let row = index - commands.len();
            let Some((plugin, _, command)) = plugins.into_iter().nth(row) else {
                return vec![];
            };
            // A command isn't a message: its text leaves the composer.
            let mut effects = self.set_draft_in(room, String::new());
            effects.extend(self.dispatch(Action::Plugin(
                crate::application::state::plugins::Action::Command {
                    plugin,
                    invocation: icebreak_plugin_api::call::CommandInvocation {
                        name: command.name,
                        options: serde_json::Map::new(),
                        room: None,
                    },
                },
            )));
            return effects;
        }
        let Some(picked) = commands.into_iter().nth(index) else {
            return vec![];
        };
        self.write_command(room, picked)
    }

    fn focus_option(&mut self, index: usize) -> Vec<Effect> {
        let Some(command) = self.state.slash.command.as_mut() else {
            return vec![];
        };
        let Some(option) = command.options.get(index) else {
            return vec![];
        };
        let text = option.text.clone();
        command.focused = index;
        command.autocomplete = None;
        command.suggested.clear();
        command.choices_dismissed = false;
        let room = command.room.clone();
        self.state.drafts.insert(room, text);
        vec![]
    }

    fn set_command_option(&mut self, index: usize, value: String) -> Vec<Effect> {
        let Some(command) = self.state.slash.command.as_mut() else {
            return vec![];
        };
        let Some(option) = command.options.get_mut(index) else {
            return vec![];
        };
        if option.kind == ATTACHMENT {
            option.file = (!value.is_empty()).then(|| PathBuf::from(value));
            return vec![];
        }
        option.text.clone_from(&value);
        option.chosen = None;
        if command.focused == index {
            let room = command.room.clone();
            self.state.drafts.insert(room, value);
        }
        vec![]
    }

    fn close_command(&mut self, back: bool) -> Vec<Effect> {
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        if self.state.command_draft().is_none() {
            if self.state.slash_query().is_some() {
                self.state.slash.dismissed = true;
            }
            return vec![];
        }
        let shows_choices = !self.state.option_suggestions().is_empty();
        if !back
            && shows_choices
            && let Some(command) = self.state.slash.command.as_mut()
        {
            command.choices_dismissed = true;
            return vec![];
        }
        let Some(command) = self.state.slash.command.take() else {
            return vec![];
        };
        if back {
            let body = format!("/{}", command.name);
            self.state.drafts.insert(room.clone(), body);
            self.state.slash.query = Some((room, command.name));
        } else {
            self.state.drafts.insert(room, String::new());
        }
        vec![]
    }

    fn run_written_command(&mut self, room: &str) -> Vec<Effect> {
        let Some(command) = self.state.command_draft() else {
            return vec![];
        };
        let known = OnceCell::new();
        let wrong = command.options.iter().position(|option| {
            match self.state.option_value_among(option, &known) {
                Err(_) => true,
                Ok(value) => value.is_none() && option.required,
            }
        });
        if let Some(wrong) = wrong {
            if let Some(command) = self.state.slash.command.as_mut() {
                command.tried = true;
            }
            return self.focus_option(wrong);
        }
        let mut options = Vec::new();
        let mut files = Vec::new();
        for option in &command.options {
            let value = if option.kind == ATTACHMENT {
                match &option.file {
                    // Its index among the files, a number, as Discord's
                    // client names it.
                    Some(path) => {
                        files.push(path.clone());
                        json!(files.len() - 1)
                    }
                    None => continue,
                }
            } else {
                match self.state.option_value_among(option, &known) {
                    Ok(Some(value)) => value,
                    _ => continue,
                }
            };
            options.push(json!({"type": option.kind, "name": option.name, "value": value}));
        }
        let run = CommandRun {
            // send_command gives it one.
            nonce: String::new(),
            room: room.to_owned(),
            application: command.application.clone(),
            command: command.command.clone(),
            options: nest(&command.path, options),
            target: None,
            files,
        };
        let Some(command) = self.state.slash.command.take() else {
            return vec![];
        };
        self.state.drafts.insert(room.to_owned(), String::new());
        self.start_command(run, command.app_name, command.app_icon)
    }

    fn start_command(
        &mut self,
        run: CommandRun,
        app_name: String,
        app_icon: Option<String>,
    ) -> Vec<Effect> {
        if self.state.preview {
            return vec![];
        }
        self.state.slash.sent.push(SentCommand {
            run,
            app_name,
            app_icon,
            interaction: None,
            failed: None,
        });
        self.send_command(self.state.slash.sent.len() - 1)
    }

    fn retry_command(&mut self, item: &str) -> Vec<Effect> {
        let nonce = item.strip_prefix(SENT_COMMAND).unwrap_or_default();
        match self
            .state
            .slash
            .sent
            .iter()
            .position(|sent| sent.run.nonce == nonce && sent.failed.is_some())
        {
            Some(index) => self.send_command(index),
            None => vec![],
        }
    }

    fn cancel_command(&mut self, item: &str) {
        let nonce = item.strip_prefix(SENT_COMMAND).unwrap_or_default();
        self.state
            .slash
            .sent
            .retain(|sent| sent.run.nonce != nonce || sent.failed.is_none());
        self.show_sent_commands();
    }

    fn command_created(&mut self, nonce: &str, id: String) {
        if let Some(sent) = self.sent_command(nonce) {
            sent.interaction = Some(id);
        }
    }

    fn command_answered(&mut self, nonce: &str, failure: Option<String>, settled: bool) {
        let Some(sent) = self.sent_command(nonce) else {
            return;
        };
        match failure {
            Some(reason) => sent.failed = Some(reason),
            None if settled => {
                sent.failed = Some(
                    "Discord didn't confirm this command was sent. Check for the app's answer before sending it again."
                        .into(),
                );
            }
            None => self.state.slash.sent.retain(|sent| sent.run.nonce != nonce),
        }
        self.show_sent_commands();
    }

    fn show_sent_commands(&mut self) {
        let Some(room) = self.state.selected.as_deref() else {
            return;
        };
        let messages = &self.state.messages;
        let answered = |id: &String| {
            messages
                .iter()
                .any(|message| message.interaction.as_ref() == Some(id))
        };
        self.state.slash.sent.retain(|sent| {
            sent.run.room != room || !sent.interaction.as_ref().is_some_and(answered)
        });
        let rows: Vec<Arc<ChatMessage>> = self
            .state
            .slash
            .sent
            .iter()
            .filter(|sent| sent.run.room == room)
            .map(|sent| {
                let item = format!("{SENT_COMMAND}{}", sent.run.nonce);
                Arc::new(ChatMessage {
                    id: item.clone(),
                    item,
                    application_id: Some(sent.run.application.clone()),
                    author: sent.app_name.clone(),
                    avatar: sent.app_icon.clone(),
                    bot: true,
                    body: sent
                        .failed
                        .clone()
                        .unwrap_or_else(|| "Sending command…".into()),
                    delivery: if sent.failed.is_some() {
                        chat::Delivery::Failed
                    } else {
                        chat::Delivery::Sent
                    },
                    ..Default::default()
                })
            })
            .collect();
        let shown = messages
            .iter()
            .any(|message| message.item.starts_with(SENT_COMMAND));
        if !shown && rows.is_empty() {
            return;
        }
        let old = self.state.messages.clone();
        let new = with_rows(&old, &rows);
        // With blocked messages hidden, the full list takes the rows too,
        // and stays the one HideBlocked brings back.
        if let Some((all, hidden)) = self.with_blocked.as_mut()
            && Arc::ptr_eq(hidden, &old)
        {
            *all = with_rows(all, &rows);
            *hidden = new.clone();
        }
        self.state.messages = new;
    }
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
            let place = self
                .state
                .selected
                .as_deref()
                .map_or(crate::plugins::scopes::Place::Unscoped, |room| {
                    crate::plugins::scopes::Place::of_room(room)
                });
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
        // The `/word` typed to find it is not a draft to keep.
        vec![
            Effect::Backend(Command::Typing {
                room: room.clone(),
                typing: false,
            }),
            Effect::Backend(Command::SaveDraft {
                room,
                body: String::new(),
            }),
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
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::Autocomplete(Box::new(run)),
        ))]
    }

    fn search_option_members(&mut self, room: &str, typed: &str) -> Vec<Effect> {
        let query = typed.trim().trim_start_matches('@');
        let in_server =
            discord::parse_room(room).is_some_and(|(guild, _)| guild != discord::DM_GUILD);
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
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SearchMembers {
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
        let guild = discord::parse_room(&run.room)
            .map(|(guild, _)| guild)
            .filter(|guild| *guild != discord::DM_GUILD)
            .map(str::to_owned);
        self.state.interactions.command_sent(nonce, guild);
        self.show_sent_commands();
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::RunCommand(Box::new(run)),
        ))]
    }

    fn sent_command(&mut self, nonce: &str) -> Option<&mut SentCommand> {
        self.state
            .slash
            .sent
            .iter_mut()
            .find(|sent| sent.run.nonce == nonce)
    }
}

/// `messages` with the command rows `rows` in place of those it had.
fn with_rows(messages: &[Arc<ChatMessage>], rows: &[Arc<ChatMessage>]) -> TimelineArc {
    Arc::new(
        messages
            .iter()
            .filter(|message| !message.item.starts_with(SENT_COMMAND))
            .chain(rows)
            .cloned()
            .collect(),
    )
}

/// Wraps a command's options in its subcommand and group, as
/// `/interactions` takes them: `[{type: 1, name: "set", options: [...]}]`.
fn nest(path: &[String], options: Vec<Value>) -> Value {
    let mut options = Value::Array(options);
    for (depth, name) in path.iter().enumerate().rev() {
        let kind = if depth + 1 == path.len() {
            SUB_COMMAND
        } else {
            SUB_COMMAND_GROUP
        };
        options = json!([{"type": kind, "name": name, "options": options}]);
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subcommands_nest_in_their_group() {
        assert_eq!(
            nest(
                &["a".into(), "b".into()],
                vec![json!({"type": 3, "name": "x", "value": "y"})]
            ),
            json!([{"type": 2, "name": "a", "options": [
                {"type": 1, "name": "b", "options": [{"type": 3, "name": "x", "value": "y"}]}
            ]}])
        );
        assert_eq!(nest(&[], vec![]), json!([]));
    }
}
