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

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::slash::{
    ANSWERS_KEPT, ATTACHMENT, CHANNEL, CommandDraft, CommandRow, MENTIONABLE, OPTION_SUGGESTIONS,
    OptionDraft, SENT_COMMAND, SUB_COMMAND, SUB_COMMAND_GROUP, SentCommand, Suggestion, USER, kind,
    list, mention_id, text,
};
use icebreak_protocol::chat::CommandRun;
use serde_json::{Value, json};
use std::cell::OnceCell;

mod actions;
mod helpers;
#[cfg(test)]
mod tests;

use helpers::SlashHelpers;

pub use actions::SlashActions;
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

fn command_nonce() -> String {
    #[cfg(feature = "discord")]
    {
        icebreak_discord_proto::message::nonce()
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
