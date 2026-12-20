//! Apps' commands, as Discord's application command indexes list them: a
//! server's, the DM with a bot's, and those of the apps this account
//! installed for itself. See docs/discord/messages.md, "Apps' commands", and
//! <https://docs.discord.food/interactions/application-commands#application-command-index-object>.
//!
//! An index is fetched only once the person types `/` or opens a menu with
//! Apps (see [`crate::service::Discord::command_index`]), and kept until
//! Discord's client would count it out of date ([`Stale`]): then the next use
//! fetches it again. One that couldn't be had isn't asked for again for
//! [`RETRY_AFTER`]. Nothing here asks ahead or on its own.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::anyhow;

use serde::{Deserialize, Serialize};

use serde_json::{Number, Value};

use tokio::sync::{Mutex, broadcast};

use crate::service::Live;

use icebreak_discord_proto::ready::permission;

mod command_index;

pub use command_index::*;

/// `CHAT_INPUT`: a command typed after `/`.
pub const CHAT_INPUT: u8 = 1;

/// `USER`: a command a person's menu offers under Apps.
pub const USER: u8 = 2;

/// `MESSAGE`: a command a message's menu offers under Apps.
pub const MESSAGE: u8 = 3;

/// The kinds of a command's option, by its `type`.
pub mod option {
    pub const SUB_COMMAND: u8 = 1;
    pub const SUB_COMMAND_GROUP: u8 = 2;
    pub const STRING: u8 = 3;
    pub const INTEGER: u8 = 4;
    pub const BOOLEAN: u8 = 5;
    pub const USER: u8 = 6;
    pub const CHANNEL: u8 = 7;
    pub const ROLE: u8 = 8;
    pub const MENTIONABLE: u8 = 9;
    pub const NUMBER: u8 = 10;
    pub const ATTACHMENT: u8 = 11;
}

/// `USE_APPLICATION_COMMANDS`, which a server's commands need in a channel.
pub const USE_APPLICATION_COMMANDS: u64 = 1 << 31;

/// `GUILD_INSTALL` and `USER_INSTALL` among a command's `integration_types`.
const GUILD_INSTALL: u8 = 0;

const USER_INSTALL: u8 = 1;

/// The most indexes kept: a few servers' and DMs' besides this account's.
/// The one used longest ago goes first.
const KEPT: usize = 16;

/// How long an index that couldn't be had isn't asked for again, as
/// Discord's client waits.
pub const RETRY_AFTER: Duration = Duration::from_secs(5);

/// How often an index Discord is still building (a 202) is asked for, and
/// how long apart, as Discord's client asks.
const BUILDING_TRIES: usize = 3;

const BUILDING_WAIT: Duration = Duration::from_secs(5);

/// Where a command may be used, as a command's `contexts` list them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Context {
    /// A server's channel.
    Guild = 0,
    /// The DM with the app's own bot.
    BotDm = 1,
    /// Any other DM or group DM.
    PrivateChannel = 2,
}

/// An application command index, or several merged: the apps and their
/// commands. Each is shared with the index it came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandIndex {
    pub applications: Vec<Arc<CommandApp>>,
    pub commands: Vec<Arc<Command>>,
    /// The index's version, which GUILD_APPLICATION_COMMAND_INDEX_UPDATE
    /// names when it changed.
    pub version: String,
    /// The apps installed where the commands are used: those of the
    /// server's or the DM's index, rather than only this account's.
    pub installed_here: Vec<String>,
}

/// An app a command index lists.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CommandApp {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Its icon's hash, for `/app-icons/{id}/{icon}.png`.
    #[serde(default)]
    pub icon: Option<String>,
    /// Its bot's user id: a DM with that user is the app's [`Context::BotDm`].
    #[serde(default)]
    pub bot_id: Option<String>,
    /// Who may use its commands in the server, unless a command says
    /// otherwise.
    #[serde(default)]
    pub permissions: Option<Permissions>,
}

/// Who may use an app's commands, or one command, in a server: this
/// account's own override, its roles' (the server's id for @everyone) and
/// the channels' (the server's id less one for all of them).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub user: Option<bool>,
    #[serde(default)]
    pub roles: HashMap<String, bool>,
    #[serde(default)]
    pub channels: HashMap<String, bool>,
}

/// A command as an index gives it, with the entry itself in `raw`, which
/// `POST /interactions` takes whole in `data.application_command`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Command {
    pub id: String,
    /// [`CHAT_INPUT`], [`USER`], [`MESSAGE`] or 4 for an Activity entry point.
    #[serde(rename = "type", default = "chat_input")]
    pub kind: u8,
    pub application_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
    /// In Discord's locale: the index sends `name_localized` as `name`.
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub options: Vec<CommandOption>,
    /// The permissions, as a decimal string, a member needs to use it in a
    /// server; `"0"` leaves it to administrators.
    #[serde(default)]
    pub default_member_permissions: Option<String>,
    /// Where it may be used. With none, as an older command made it:
    /// servers and its bot's DM, unless `dm_permission` is false.
    #[serde(default)]
    pub contexts: Option<Vec<u8>>,
    #[serde(default)]
    pub dm_permission: Option<bool>,
    #[serde(default)]
    pub integration_types: Option<Vec<u8>>,
    /// Age-restricted.
    #[serde(default)]
    pub nsfw: bool,
    #[serde(default)]
    pub permissions: Option<Permissions>,
    #[serde(default)]
    pub version: String,
    /// From this account's own index, `/users/@me`, rather than the
    /// place's: a server's permissions don't apply to it if it's installed
    /// for the account (`integration_types` has `USER_INSTALL`).
    #[serde(skip)]
    pub user_installed: bool,
    /// The entry as Discord sent it, which Discord's client sends back
    /// as it came.
    #[serde(skip)]
    pub raw: Box<str>,
}

fn chat_input() -> u8 {
    CHAT_INPUT
}

/// A command's option, or a subcommand or group of them with theirs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CommandOption {
    /// See [`option`].
    #[serde(rename = "type")]
    pub kind: u8,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub choices: Vec<Choice>,
    /// A subcommand's options, or a group's subcommands.
    #[serde(default)]
    pub options: Vec<CommandOption>,
    #[serde(default)]
    pub channel_types: Option<Vec<u64>>,
    #[serde(default)]
    pub min_value: Option<Number>,
    #[serde(default)]
    pub max_value: Option<Number>,
    #[serde(default)]
    pub min_length: Option<u32>,
    #[serde(default)]
    pub max_length: Option<u32>,
    #[serde(default)]
    pub autocomplete: bool,
}

/// One of the values an option takes, by the name it shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub name: String,
    /// A string, an integer or a number, as the option's kind.
    pub value: Value,
}

/// A command as the `/` picker lists it: a command without subcommands, or
/// one subcommand of it, with its options.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant<'a> {
    pub command: &'a Command,
    /// The group and subcommand names after the command's, as the options
    /// of `POST /interactions` nest them.
    pub path: Vec<&'a str>,
    pub description: &'a str,
    pub options: &'a [CommandOption],
}

impl Variant<'_> {
    /// What the picker shows after `/`: `config set`.
    pub fn name(&self) -> String {
        let mut name = self.command.name.clone();
        for part in &self.path {
            name.push(' ');
            name.push_str(part);
        }
        name
    }
}

impl Command {
    /// The command as Discord's index gave it.
    pub fn to_json(&self) -> Value {
        serde_json::from_str(&self.raw).unwrap_or_default()
    }

    /// The command itself, or each of its subcommands, groups' included, in
    /// Discord's order.
    pub fn variants(&self) -> Vec<Variant<'_>> {
        let sub = |option: &CommandOption| option.kind == option::SUB_COMMAND;
        let group = |option: &CommandOption| option.kind == option::SUB_COMMAND_GROUP;
        if !self
            .options
            .iter()
            .any(|option| sub(option) || group(option))
        {
            return vec![Variant {
                command: self,
                path: vec![],
                description: &self.description,
                options: &self.options,
            }];
        }
        let mut variants = vec![];
        for option in &self.options {
            if sub(option) {
                variants.push(Variant {
                    command: self,
                    path: vec![&option.name],
                    description: &option.description,
                    options: &option.options,
                });
            } else if group(option) {
                for inner in option.options.iter().filter(|inner| sub(inner)) {
                    variants.push(Variant {
                        command: self,
                        path: vec![&option.name, &inner.name],
                        description: &inner.description,
                        options: &inner.options,
                    });
                }
            }
        }
        variants
    }
}

/// Where this account is about to use a command, as far as which ones it
/// may use goes.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    /// The server; none in a DM or group DM.
    pub guild: Option<&'a str>,
    pub channel: &'a str,
    /// A thread's channel, whose command permissions the thread takes.
    pub parent: Option<&'a str>,
    /// In a one-to-one DM, the other person: the DM is the
    /// [`Context::BotDm`] of their app's commands.
    pub recipient: Option<&'a str>,
    /// This account's permissions in the channel; [`permission::ALL`] for
    /// an owner or administrator. Not read outside a server.
    pub permissions: u64,
    /// This account's roles in the server.
    pub roles: &'a [String],
    /// Age-restricted commands are offered here: the account may see
    /// age-restricted content, and the channel or server is age-restricted,
    /// or in a DM its settings offer them.
    pub nsfw: bool,
}

#[cfg(test)]
mod tests;
