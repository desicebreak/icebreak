//! Apps' commands, as Discord's application command indexes list them: a
//! server's, the DM with a bot's, and those of the apps this account
//! installed for itself, and which of them the account may use where it is.
//! See docs/discord/messages.md, "Apps' commands", and
//! <https://docs.discord.food/interactions/application-commands#application-command-index-object>.
//! Fetching and keeping the indexes is `icebreak-discord-api`'s.

use std::{collections::HashMap, sync::Arc};

use serde::{Deserialize, Serialize};

use serde_json::{Number, Value};

/// The nonce an interaction or a message is sent with, which its echo
/// carries back: a snowflake for now, as Discord's client makes one, so it
/// sorts by time, a millisecond past the last when both are from the same
/// one, so no two this client makes match.
pub fn nonce() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;
    const MILLISECOND: u64 = 1 << 22;
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let now = now.saturating_sub(DISCORD_EPOCH_MS) * MILLISECOND;
    let last = LAST
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |last| {
            Some(now.max(last + MILLISECOND))
        })
        .unwrap_or_default();
    now.max(last + MILLISECOND).to_string()
}

/// The bits of Discord's permissions a command is checked against, as
/// `icebreak-discord-proto`'s `ready::permission` has them all.
pub(crate) mod permission {
    pub const ALL: u64 = u64::MAX;
    pub const ADMINISTRATOR: u64 = 1 << 3;
    pub const VIEW_CHANNEL: u64 = 1 << 10;
    pub const SEND_MESSAGES: u64 = 1 << 11;
    pub const SEND_MESSAGES_IN_THREADS: u64 = 1 << 38;
}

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
pub const GUILD_INSTALL: u8 = 0;

pub const USER_INSTALL: u8 = 1;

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

/// An app's bot, as a command index has it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct AppBot {
    /// Its picture's hash.
    #[serde(default)]
    pub avatar: Option<String>,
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
    /// That user, as the index has it.
    #[serde(default)]
    pub bot: Option<AppBot>,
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

impl CommandIndex {
    /// An index as `GET .../application-command-index` gives it, with
    /// `user_installed` for `/users/@me`'s. A command or app Icebreak can't
    /// read is left out.
    pub fn parse(value: &Value, user_installed: bool) -> Self {
        let each = |key: &str| value[key].as_array().into_iter().flatten();
        let applications: Vec<Arc<CommandApp>> = each("applications")
            .filter_map(|app| {
                CommandApp::deserialize(app)
                    .inspect_err(
                        |error| tracing::debug!(%error, "unreadable app in a command index"),
                    )
                    .ok()
            })
            .map(Arc::new)
            .collect();
        let commands = each("application_commands")
            .filter_map(|raw| {
                Command::deserialize(raw)
                    .inspect_err(|error| tracing::debug!(%error, "unreadable command in an index"))
                    .ok()
                    .map(|command| (command, raw))
            })
            .map(|(mut command, raw)| {
                command.user_installed = user_installed;
                command.raw = raw.to_string().into_boxed_str();
                Arc::new(command)
            })
            .collect();
        let installed_here = if user_installed {
            vec![]
        } else {
            applications.iter().map(|app| app.id.clone()).collect()
        };
        Self {
            applications,
            commands,
            version: value["version"].as_str().unwrap_or_default().to_owned(),
            installed_here,
        }
    }

    /// This account's own index, `self`, with a place's, in the place's
    /// order and then the account's: Discord's client takes a command in
    /// both from the account's, and its app from the place's, which says
    /// who may use it there. Each is shared.
    pub fn merged(&self, place: &CommandIndex) -> CommandIndex {
        let mut merged = CommandIndex {
            applications: place.applications.clone(),
            commands: place
                .commands
                .iter()
                .map(|command| self.command(&command.id).unwrap_or(command).clone())
                .collect(),
            version: place.version.clone(),
            installed_here: place.installed_here.clone(),
        };
        for app in &self.applications {
            if !merged.applications.iter().any(|kept| kept.id == app.id) {
                merged.applications.push(app.clone());
            }
        }
        for command in &self.commands {
            if !merged.commands.iter().any(|kept| kept.id == command.id) {
                merged.commands.push(command.clone());
            }
        }
        merged
    }

    pub fn app(&self, id: &str) -> Option<&CommandApp> {
        self.applications
            .iter()
            .find(|app| app.id == id)
            .map(|app| &**app)
    }

    pub fn command(&self, id: &str) -> Option<&Arc<Command>> {
        self.commands.iter().find(|command| command.id == id)
    }

    /// The commands this account may use at `place`, in the index's
    /// order, as Discord's client decides; see [`Self::may_use`].
    pub fn usable<'a>(&'a self, place: &'a Place<'a>) -> impl Iterator<Item = &'a Arc<Command>> {
        self.commands
            .iter()
            .filter(move |command| self.may_use(command, place))
    }

    /// Whether this account may use `command` at `place`, step by step as
    /// Discord's client: where it may be used, whether it's age-restricted,
    /// then in a server, unless an administrator or it's installed for the
    /// account, the permissions to use commands and send there, the
    /// command's and then its app's overrides for the channel, the
    /// command's for the member, its app's for the member, which can only
    /// refuse, then `default_member_permissions`.
    pub fn may_use(&self, command: &Command, place: &Place<'_>) -> bool {
        let app = self.app(&command.application_id);
        let context = match (place.guild, place.recipient) {
            (Some(_), _) => Context::Guild,
            (None, Some(person)) if app.and_then(|app| app.bot_id.as_deref()) == Some(person) => {
                Context::BotDm
            }
            (None, _) => Context::PrivateChannel,
        };
        let allowed_here = match &command.contexts {
            Some(contexts) => contexts.contains(&(context as u8)),
            None => match context {
                Context::Guild => true,
                Context::BotDm => command.dm_permission != Some(false),
                Context::PrivateChannel => false,
            },
        };
        if !allowed_here || (command.nsfw && !place.nsfw) {
            return false;
        }
        let Some(guild) = place.guild else {
            return true;
        };
        if command.guild_id.as_deref().is_some_and(|its| its != guild) {
            return false;
        }
        let installs = command.integration_types.as_deref();
        if place.permissions == permission::ALL
            || place.permissions & permission::ADMINISTRATOR != 0
            || (command.user_installed
                && installs.is_some_and(|types| types.contains(&USER_INSTALL)))
        {
            return true;
        }
        let send = if place.parent.is_some() {
            permission::SEND_MESSAGES_IN_THREADS
        } else {
            permission::SEND_MESSAGES
        };
        let base = permission::VIEW_CHANNEL | USE_APPLICATION_COMMANDS | send;
        let installed = self.installed_here.contains(&command.application_id);
        if place.permissions & base != base
            && installed
            && installs.is_none_or(|types| types.contains(&GUILD_INSTALL))
        {
            return false;
        }
        let app = app.and_then(|app| app.permissions.as_ref());
        let own = command.permissions.as_ref();
        let channel = own.and_then(|own| channel_rule(own, guild, place));
        let app_channel = app.and_then(|app| channel_rule(app, guild, place));
        if channel == Some(false) || (channel.is_none() && app_channel == Some(false)) {
            return false;
        }
        if let Some(allowed) = own.and_then(|own| member_rule(own, guild, place)) {
            return allowed;
        }
        if app.and_then(|app| member_rule(app, guild, place)) == Some(false) {
            return false;
        }
        match &command.default_member_permissions {
            None => true,
            Some(needed) => needed
                .parse::<u64>()
                .is_ok_and(|needed| needed != 0 && place.permissions & needed == needed),
        }
    }
}

/// What a command's or app's permissions say of `place`'s channel: its own
/// (a thread its channel's), else all channels'.
fn channel_rule(permissions: &Permissions, guild: &str, place: &Place<'_>) -> Option<bool> {
    let channel = place.parent.unwrap_or(place.channel);
    permissions.channels.get(channel).copied().or_else(|| {
        let all = guild.parse::<u64>().ok()?.checked_sub(1)?.to_string();
        permissions.channels.get(&all).copied()
    })
}

/// What a command's or app's permissions say of this account: its own
/// override, else any of its roles allowed, else any denied, else
/// @everyone's.
fn member_rule(permissions: &Permissions, guild: &str, place: &Place<'_>) -> Option<bool> {
    if let Some(user) = permissions.user {
        return Some(user);
    }
    let mut roles = place
        .roles
        .iter()
        .filter_map(|role| permissions.roles.get(role).copied())
        .peekable();
    if roles.peek().is_some() {
        return Some(roles.any(|allowed| allowed));
    }
    permissions.roles.get(guild).copied()
}

#[cfg(test)]
mod tests;
