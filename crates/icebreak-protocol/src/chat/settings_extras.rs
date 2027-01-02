//! What Integrations, Server Template and AutoMod list and change at once.

use super::*;

/// A webhook listed in Server Settings > Integrations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerWebhook {
    pub id: String,
    /// 1 incoming, 2 channel follower, 3 application.
    pub kind: u8,
    pub channel_id: Option<String>,
    pub name: String,
    pub token: Option<String>,
    /// Its picture's address, Discord's default one without.
    pub avatar: String,
    /// Who made it, when Discord says.
    pub user: Option<RoleMember>,
    /// The server and channel a Channel Follower posts from, when this
    /// account's server still knows them.
    pub source: Option<(String, String)>,
}

/// A connected bot or integration listed in Server Settings > Integrations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerIntegration {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub account_name: Option<String>,
    /// Its application's picture and what it says of itself.
    pub icon: Option<String>,
    pub description: String,
    /// Who added it, when Discord says.
    pub user: Option<RoleMember>,
    /// Its bot's user id, and whether Discord verified it.
    pub bot: Option<String>,
    pub verified: bool,
    /// What it was authorized for, as OAuth2 scopes.
    pub scopes: Vec<String>,
    /// The role a Twitch or YouTube integration gives subscribers, and how
    /// many there are.
    pub role: Option<String>,
    pub subscribers: Option<u64>,
    /// The application's id, or the account's on its service.
    pub account: String,
    /// What Twitch's and YouTube's do with subscribers, and when Discord
    /// last counted them, in Unix milliseconds.
    pub rules: Option<super::ServiceRules>,
    pub synced: Option<u64>,
}

impl ServerIntegration {
    /// Whether it's an app that may add commands to the server.
    pub fn has_commands(&self) -> bool {
        self.kind == "discord" && self.scopes.iter().any(|one| one == "applications.commands")
    }
}

/// A server template listed in Server Settings > Server Template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerTemplate {
    pub code: String,
    pub name: String,
    pub description: String,
    pub usage_count: u64,
    pub creator_name: String,
    pub is_dirty: bool,
}

/// What Integrations, Server Template and AutoMod change at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSettingsExtraAction {
    CreateWebhook {
        channel_id: String,
        name: String,
    },
    /// Renames a webhook and moves it to a channel.
    ModifyWebhook {
        id: String,
        name: String,
        channel_id: String,
        /// Another picture, or none of its own; left out, it stays.
        picture: Option<Option<super::PickedPicture>>,
    },
    DeleteWebhook {
        id: String,
    },
    /// Removes an app or a service, its bot and webhooks with it.
    DeleteIntegration {
        id: String,
    },
    /// Connects this account's Twitch or YouTube account to the server.
    ConnectService {
        kind: String,
        id: String,
    },
    SyncService {
        id: String,
    },
    ModifyService {
        id: String,
        rules: super::ServiceRules,
    },
    /// An app's commands and who may use them.
    LoadCommands {
        app: String,
    },
    /// Who may use a command, or all of the app's under the app's own id.
    SetCommand {
        app: String,
        command: String,
        overwrites: Vec<super::CommandOverwrite>,
    },
    CreateTemplate {
        name: String,
        description: String,
    },
    SyncTemplate {
        code: String,
    },
    DeleteTemplate {
        code: String,
    },
    EnableAutoMod {
        id: String,
        on: bool,
    },
    DeleteAutoMod {
        id: String,
    },
}

/// Result of a [`ServerSettingsExtraAction`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSettingsExtraOutcome {
    WebhookCreated(ServerWebhook),
    WebhookChanged(ServerWebhook),
    WebhookDeleted(String),
    IntegrationDeleted(String),
    /// The server's integrations, after one changed.
    Integrations(Vec<ServerIntegration>),
    /// An app's commands, or why Discord didn't send them.
    Commands {
        app: String,
        result: Result<super::CommandRules, String>,
    },
    CommandSet {
        app: String,
        command: String,
        overwrites: Vec<super::CommandOverwrite>,
    },
    TemplateChanged(Option<ServerTemplate>),
    AutoModChanged(Box<AutoModRule>),
    AutoModDeleted(String),
}
