//! Writing a command in the composer and running it.

use super::*;
use icebreak_model::chat::Delivery;

#[doc(hidden)]
pub trait SlashActions {
    /// The selected room's draft changed: opens or follows the `/` picker,
    /// or, with a command being written, changes its focused option. Gives
    /// back `None` when the draft is the composer's ordinary text.
    fn slash_draft(&mut self, room: &str, body: &str) -> Option<Vec<Effect>>;
    /// The `/` picker is open in `room`.
    fn slash_open_in(&self, room: &str) -> bool;
    /// [`OverlayAction::SlashQuery`]: as typing `/` and `query` would.
    fn slash_query_action(&mut self, query: String) -> Vec<Effect>;
    /// [`AppsEvent::AutocompleteChoices`]: the app's suggestions for the focused
    /// option, if they answer the newest keystroke.
    fn slash_autocomplete(&mut self, nonce: &str, choices: &Value) -> Vec<Effect>;
    /// [`OverlayAction::PickCommand`]: a command the picker offers, which the
    /// composer then writes, or a value for the focused option.
    fn pick_command(&mut self, index: usize) -> Vec<Effect>;
    /// [`OverlayAction::FocusCommandOption`]: the composer writes that option.
    fn focus_option(&mut self, index: usize) -> Vec<Effect>;
    /// [`OverlayAction::SetCommandOption`]: a file for an attachment option, or
    /// text for any other, as typed.
    fn set_command_option(&mut self, index: usize, value: String) -> Vec<Effect>;
    /// [`OverlayAction::CloseCommand`]: Escape closes the list above the composer,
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
    /// [`AppsEvent::InteractionCreated`]: the id its answer will name.
    fn command_created(&mut self, nonce: &str, id: String);
    /// Discord's word on the command `nonce`: answered, when its row goes,
    /// or failed with `failure`, or neither in time when `settled`.
    fn command_answered(&mut self, nonce: &str, failure: Option<String>, settled: bool);
    /// Puts the open room's sent commands under its messages, and lets go
    /// of those whose answer is among them.
    fn show_sent_commands(&mut self);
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
        let writing = Network::of(room)
            .info()
            .rooms
            .contains(Capability::Commands)
            && !self.state.preview;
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
                icebreak_app_state::state::plugins::Action::Command {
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
            let kept = self.state.slash.kept.remove(&room).unwrap_or_default();
            self.state.drafts.insert(room, kept);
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
        let kept = self.state.slash.kept.remove(room).unwrap_or_default();
        self.state.drafts.insert(room.to_owned(), kept);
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
                        Delivery::Failed
                    } else {
                        Delivery::Sent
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
