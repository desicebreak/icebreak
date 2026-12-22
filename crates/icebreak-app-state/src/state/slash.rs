//! The `/` picker in the composer and the app command being written there:
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
use icebreak_protocol::chat::CommandRun;
use serde_json::{Value, json};
use std::cell::OnceCell;

// Option types, as docs.discord.food lists them
// (interactions/application-commands, "Application Command Option Type").
pub const SUB_COMMAND: u64 = 1;
pub const SUB_COMMAND_GROUP: u64 = 2;
pub const STRING: u64 = 3;
pub const INTEGER: u64 = 4;
pub const BOOLEAN: u64 = 5;
pub const USER: u64 = 6;
pub const CHANNEL: u64 = 7;
pub const ROLE: u64 = 8;
pub const MENTIONABLE: u64 = 9;
pub const NUMBER: u64 = 10;
pub const ATTACHMENT: u64 = 11;

/// How many of an app's autocomplete answers a command being written keeps.
pub const ANSWERS_KEPT: usize = 32;

/// How many people, roles or channels an option offers at once.
pub const OPTION_SUGGESTIONS: usize = 10;

/// The picker and the command being written in a channel's composer.
#[derive(Default)]
pub struct Slash {
    /// The room the picker is open in, and what follows the `/`.
    pub query: Option<(String, String)>,
    /// The picker was closed with Escape; it stays closed until the draft
    /// no longer starts with `/`.
    pub dismissed: bool,
    /// The command being written.
    pub command: Option<CommandDraft>,
    /// The messages rooms' composers held when a command was chosen in the
    /// apps launcher, by room, until that command is done.
    pub kept: HashMap<String, String>,
    /// Commands sent, until their answers come.
    pub sent: Vec<SentCommand>,
}

/// A command sent, which its channel shows as "Sending command…" until the
/// app's answer comes, or, when it failed, as why, with Retry.
pub struct SentCommand {
    pub run: CommandRun,
    pub app_name: String,
    pub app_icon: Option<String>,
    /// The interaction's id, which its answer names in
    /// `interaction_metadata`, once Discord gave it.
    pub interaction: Option<String>,
    /// Why it failed.
    pub failed: Option<String>,
}

/// What a command row's item starts with.
pub const SENT_COMMAND: &str = "c:";

/// A command picked from the picker, with what was entered for its options.
pub struct CommandDraft {
    pub room: String,
    pub application: String,
    pub app_name: String,
    pub app_icon: Option<String>,
    /// The command as the index gives it, sent along with it.
    pub command: Arc<Value>,
    /// Its name with its subcommand's, as "config set".
    pub name: String,
    /// The subcommand group and subcommand chosen, outermost first.
    pub path: Vec<String>,
    pub options: Vec<OptionDraft>,
    /// The option the composer writes.
    pub focused: usize,
    /// Enter was pressed with an option missing or wrong: every option shows
    /// what's wrong with it, the required ones too.
    pub tried: bool,
    /// The newest autocomplete asked, by nonce, with the option and the
    /// text it asked for; older answers are dropped.
    pub autocomplete: Option<(String, usize, String)>,
    /// The app's answers so far, by option and text, newest last: text
    /// answered before isn't asked again, as Discord's client keeps them.
    pub answered: Vec<(usize, String, Vec<Suggestion>)>,
    /// What the app suggested for the focused option.
    pub suggested: Vec<Suggestion>,
    /// The focused option's suggestions were closed with Escape.
    pub choices_dismissed: bool,
}

/// An option of the command being written.
pub struct OptionDraft {
    /// The option as the index gives it.
    pub spec: Value,
    pub name: String,
    pub description: String,
    pub kind: u64,
    pub required: bool,
    /// What the composer shows for it: typed, or a choice's name.
    pub text: String,
    /// The choice taken, by the text it put in, and its value.
    pub chosen: Option<(String, Value)>,
    /// A file for an attachment option.
    pub file: Option<PathBuf>,
    /// For a channel option with `channel_types`, the channels of those
    /// types, by id, as the command was picked; none for any channel.
    pub channels: Option<HashSet<String>>,
}

impl OptionDraft {
    pub fn is_attachment(&self) -> bool {
        self.kind == ATTACHMENT
    }

    /// What its pill shows: the text, or a file's name.
    pub fn shown(&self) -> String {
        match &self.file {
            Some(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            None => self.text.clone(),
        }
    }
}

/// A row of the list above the composer: a command the picker offers, or a
/// value the focused option may take.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandRow {
    /// The app's name, or a plugin's, for a command; nothing for a value.
    pub app: String,
    /// The app's icon or the person's avatar, by address.
    pub icon: Option<String>,
    pub name: String,
    pub description: String,
    /// The plugin whose command this is; `None` for a Discord app's, or a value.
    ///
    /// A plugin and a Discord app may both declare `ping`, and so may two
    /// plugins: the row names its plugin, and picking the row is how the person
    /// says which of them they meant.
    pub plugin: Option<String>,
}

/// A value an option may take, from its choices, the app's autocomplete,
/// or the people, roles and channels a mention would offer.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub name: String,
    pub detail: String,
    pub picture: Option<String>,
    pub value: Value,
}

pub fn kind(value: &Value) -> u64 {
    value.get("type").and_then(Value::as_u64).unwrap_or(0)
}

pub fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or_default()
}

pub fn list<'a>(value: &'a Value, field: &str) -> &'a [Value] {
    value
        .get(field)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// What a `<@id>`, `<@&id>` or `<#id>` mention points at.
pub fn mention_id(mention: &str) -> Option<&str> {
    let inner = mention.strip_prefix('<')?.strip_suffix('>')?;
    inner
        .strip_prefix("@&")
        .or_else(|| inner.strip_prefix('@'))
        .or_else(|| inner.strip_prefix('#'))
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Numbers as Discord prints them: whole ones without a point.
pub fn number(value: &Value) -> String {
    match value.as_f64() {
        Some(float) if float.fract() == 0.0 && float.abs() < 1e15 => format!("{}", float as i64),
        Some(float) => float.to_string(),
        None => value.to_string(),
    }
}

impl AppState {
    /// Puts each kept message of `network`'s rooms back as its draft, and
    /// ends the command being written over it, as drafts are put away.
    pub fn give_back_kept_drafts(&mut self, network: Network) {
        let kept = self
            .slash
            .kept
            .extract_if(|room, _| Network::of(room) == network);
        for (room, body) in kept {
            self.slash.command.take_if(|command| command.room == room);
            self.drafts.insert(room, body);
        }
    }

    /// The command being written in the selected room's composer.
    pub fn command_draft(&self) -> Option<&CommandDraft> {
        let room = self.selected.as_deref()?;
        self.slash
            .command
            .as_ref()
            .filter(|command| command.room == room)
    }

    /// The `/` picker is open over the selected room's composer, with what
    /// follows the `/`.
    pub fn slash_query(&self) -> Option<&str> {
        let room = self.selected.as_deref()?;
        match &self.slash.query {
            Some((at, query))
                if at == room && !self.slash.dismissed && self.draft_in(room).starts_with('/') =>
            {
                Some(query)
            }
            _ => None,
        }
    }

    /// The values the focused option may take, matching what was typed.
    pub fn option_suggestions(&self) -> Vec<Suggestion> {
        self.option_suggestions_among(&OnceCell::new())
    }

    /// [`Self::option_suggestions`], with the people, roles and channels a
    /// mention would offer worked out at most once into `known`.
    pub fn option_suggestions_among(&self, known: &OnceCell<Vec<Candidate>>) -> Vec<Suggestion> {
        let Some(command) = self.command_draft() else {
            return vec![];
        };
        let Some(option) = command.options.get(command.focused) else {
            return vec![];
        };
        if command.choices_dismissed
            || option
                .chosen
                .as_ref()
                .is_some_and(|(text, _)| text == &option.text)
        {
            return vec![];
        }
        let typed = option.text.trim().to_lowercase();
        let choices = list(&option.spec, "choices");
        if !choices.is_empty() {
            return choices
                .iter()
                .filter(|choice| text(choice, "name").to_lowercase().contains(&typed))
                .map(|choice| Suggestion {
                    name: text(choice, "name").to_owned(),
                    detail: String::new(),
                    picture: None,
                    value: choice.get("value").cloned().unwrap_or(Value::Null),
                })
                .collect();
        }
        if option.spec.get("autocomplete") == Some(&Value::Bool(true)) {
            return command.suggested.clone();
        }
        match option.kind {
            BOOLEAN => [("True", true), ("False", false)]
                .into_iter()
                .filter(|(name, _)| name.to_lowercase().starts_with(&typed))
                .map(|(name, value)| Suggestion {
                    name: name.into(),
                    detail: String::new(),
                    picture: None,
                    value: Value::Bool(value),
                })
                .collect(),
            USER | ROLE | MENTIONABLE | CHANNEL => {
                let candidates: Vec<&Candidate> = known
                    .get_or_init(|| self.mention_candidates())
                    .iter()
                    .filter(|candidate| takes(option, candidate))
                    .collect();
                let typed = typed.trim_start_matches(['@', '#']);
                mention::matching(&candidates, typed, OPTION_SUGGESTIONS)
                    .into_iter()
                    .filter_map(|candidate| {
                        Some(Suggestion {
                            name: candidate.name.clone(),
                            detail: candidate.username.clone().unwrap_or_default(),
                            picture: candidate.avatar.clone(),
                            value: Value::String(mention_id(&candidate.mention)?.to_owned()),
                        })
                    })
                    .collect()
            }
            _ => vec![],
        }
    }

    /// The option's value as `/interactions` takes it, none when it's
    /// empty, or why it can't be sent. The wording is Icebreak's: Discord's
    /// own is not documented.
    pub fn option_value(&self, option: &OptionDraft) -> Result<Option<Value>, String> {
        self.option_value_among(option, &OnceCell::new())
    }

    /// [`Self::option_value`], with the people, roles and channels a
    /// mention would offer worked out at most once into `known`.
    pub fn option_value_among(
        &self,
        option: &OptionDraft,
        known: &OnceCell<Vec<Candidate>>,
    ) -> Result<Option<Value>, String> {
        if option.kind == ATTACHMENT {
            return Ok(option.file.as_ref().map(|_| Value::Null));
        }
        if let Some((text, value)) = &option.chosen
            && text == &option.text
        {
            return Ok(Some(value.clone()));
        }
        let typed = option.text.trim();
        if typed.is_empty() {
            return Ok(None);
        }
        let choices = list(&option.spec, "choices");
        if !choices.is_empty() {
            return choices
                .iter()
                .find(|choice| text(choice, "name").eq_ignore_ascii_case(typed))
                .and_then(|choice| choice.get("value").cloned())
                .map(Some)
                .ok_or_else(|| "Pick one of the choices".into());
        }
        let bound = |field: &str| option.spec.get(field).and_then(Value::as_f64);
        let in_range = |value: f64| -> Result<(), String> {
            if let Some(min) = bound("min_value").filter(|min| value < *min) {
                return Err(format!("Must be at least {}", number(&json!(min))));
            }
            if let Some(max) = bound("max_value").filter(|max| value > *max) {
                return Err(format!("Must be at most {}", number(&json!(max))));
            }
            Ok(())
        };
        match option.kind {
            STRING => {
                let length = typed.chars().count() as f64;
                if let Some(min) = bound("min_length").filter(|min| length < *min) {
                    return Err(format!("Must be at least {min} characters"));
                }
                if let Some(max) = bound("max_length").filter(|max| length > *max) {
                    return Err(format!("Must be at most {max} characters"));
                }
                Ok(Some(Value::String(typed.to_owned())))
            }
            INTEGER => {
                let value: i64 = typed
                    .parse()
                    .map_err(|_| "Must be a whole number".to_owned())?;
                in_range(value as f64)?;
                Ok(Some(json!(value)))
            }
            NUMBER => {
                let parsed: f64 = typed
                    .parse()
                    .ok()
                    .filter(|value: &f64| value.is_finite())
                    .ok_or_else(|| "Must be a number".to_owned())?;
                in_range(parsed)?;
                Ok(Some(json!(parsed)))
            }
            BOOLEAN => match typed.to_lowercase().as_str() {
                "true" => Ok(Some(Value::Bool(true))),
                "false" => Ok(Some(Value::Bool(false))),
                _ => Err("Pick True or False".into()),
            },
            USER | ROLE | MENTIONABLE | CHANNEL => {
                // A mention or an id pasted in names one Icebreak may not
                // have listed.
                let id = mention_id(typed)
                    .or_else(|| {
                        typed
                            .bytes()
                            .all(|byte| byte.is_ascii_digit())
                            .then_some(typed)
                    })
                    .filter(|id| id.len() >= 17);
                if let Some(id) = id {
                    return Ok(Some(Value::String(id.to_owned())));
                }
                let name = typed.trim_start_matches(['@', '#']);
                known
                    .get_or_init(|| self.mention_candidates())
                    .iter()
                    .filter(|candidate| takes(option, candidate))
                    .find(|candidate| candidate.name.eq_ignore_ascii_case(name))
                    .and_then(|candidate| mention_id(&candidate.mention).map(str::to_owned))
                    .map(|id| Some(Value::String(id)))
                    .ok_or_else(|| {
                        match option.kind {
                            USER => "Pick a member",
                            ROLE => "Pick a role",
                            CHANNEL => "Pick a channel",
                            _ => "Pick a member or a role",
                        }
                        .into()
                    })
            }
            _ => Err("Icebreak can't fill this option yet".into()),
        }
    }

    /// What's wrong with each option, for its pill: a value that can't be
    /// sent, or, once Enter was pressed, a required one left empty. The
    /// people and roles an option may name are listed once for all.
    pub fn option_errors(&self, command: &CommandDraft) -> Vec<Option<String>> {
        let known = OnceCell::new();
        command
            .options
            .iter()
            .map(|option| match self.option_value_among(option, &known) {
                Err(error) => Some(error),
                Ok(None) if option.required && command.tried => Some("Required".into()),
                Ok(_) => None,
            })
            .collect()
    }
}

/// Whether a mention candidate fits a user, role, mentionable or channel
/// option: a channel option with `channel_types` takes the channels of
/// those types.
pub fn takes(option: &OptionDraft, candidate: &Candidate) -> bool {
    let role = candidate.group && candidate.mention.starts_with("<@&");
    let person = !candidate.group;
    match option.kind {
        USER => person,
        ROLE => role,
        MENTIONABLE => person || role,
        CHANNEL => {
            candidate.channel
                && option.channels.as_ref().is_none_or(|ids| {
                    mention_id(&candidate.mention).is_some_and(|id| ids.contains(id))
                })
        }
        _ => false,
    }
}
