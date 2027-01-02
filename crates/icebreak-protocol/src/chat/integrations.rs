//! What Manage on Integrations changes: a Twitch or YouTube integration's
//! rules for its subscribers, and who may use an app's commands where.

use std::collections::HashMap;

/// What a Twitch or YouTube integration does with subscribers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceRules {
    /// Kick someone whose subscription ended, rather than take its role.
    pub kick: bool,
    /// The days they have before that: one of [`GRACE_DAYS`].
    pub grace_days: u8,
    /// Whether Twitch's emoji come too; none for another service.
    pub emoticons: Option<bool>,
}

/// The days of grace Discord takes.
pub const GRACE_DAYS: [u8; 5] = [1, 3, 7, 14, 30];

/// What a [`CommandOverwrite`] is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandScope {
    Role,
    User,
    Channel,
}

/// Whether a role, a member or a channel may use a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOverwrite {
    /// The server's own id is @everyone, and the one before it all channels.
    pub id: String,
    pub scope: CommandScope,
    pub allow: bool,
}

/// One of an app's commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppCommand {
    pub id: String,
    /// As it's used: `/ping`, or a menu's item.
    pub name: String,
}

/// An app's commands in a server and who may use them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandRules {
    pub commands: Vec<AppCommand>,
    /// By command, and under the app's own id those for every command
    /// without its own.
    pub overwrites: HashMap<String, Vec<CommandOverwrite>>,
}
