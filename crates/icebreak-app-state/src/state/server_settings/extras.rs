//! Integrations (webhooks, bots and apps) and Server Template in a Discord
//! (the behaviour is in the admin area; this file holds the types)

use icebreak_protocol::chat::{
    CommandOverwrite, CommandRules, CommandScope, LinkedAccount, PickedPicture, ServerIntegration,
    ServerTemplate, ServerWebhook, ServiceRules,
};

/// A webhook's name, as Discord's client caps it.
pub const WEBHOOK_NAME_LIMIT: usize = 80;
/// A template's title and description, as Discord's client caps them.
pub const TEMPLATE_NAME_LIMIT: usize = 100;
pub const TEMPLATE_DESCRIPTION_LIMIT: usize = 120;
/// The names Discord's client gives a new webhook when none is typed.
pub const WEBHOOK_NAMES: [&str; 2] = ["Spidey Bot", "Captain Hook"];

/// State for Server Settings > Integrations.
#[derive(Clone, Debug, Default)]
pub struct IntegrationsPage {
    /// `None` without Manage Webhooks.
    pub webhooks: Option<Vec<ServerWebhook>>,
    /// `None` without Manage Server.
    pub integrations: Option<Vec<ServerIntegration>>,
    pub new_name: String,
    pub new_channel: Option<String>,
    /// The webhook Delete asks about, by id.
    pub confirm: Option<String>,
    /// The webhook being changed.
    pub editing: Option<WebhookDraft>,
    /// The app or service whose Manage is open, by id, and whether Remove
    /// Integration asks about it.
    pub managing: Option<String>,
    pub removing: bool,
    /// This account's own Twitch and YouTube accounts.
    pub accounts: Vec<LinkedAccount>,
    /// The commands of the app whose Manage is open, once they came or
    /// didn't, and the one whose rules show, or none for all of them.
    pub commands: Option<Result<CommandRules, String>>,
    pub command: Option<String>,
    pub busy: bool,
}

/// A webhook as its card's fields have it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebhookDraft {
    pub id: String,
    pub name: String,
    pub channel: String,
    /// Another picture, or none of its own, when that changed.
    pub picture: Option<Option<PickedPicture>>,
}

impl IntegrationsPage {
    pub fn new(
        webhooks: Option<Vec<ServerWebhook>>,
        integrations: Option<Vec<ServerIntegration>>,
    ) -> Self {
        Self {
            webhooks,
            integrations,
            ..Self::default()
        }
    }

    pub fn webhook(&self, id: &str) -> Option<&ServerWebhook> {
        self.webhooks.as_ref()?.iter().find(|hook| hook.id == id)
    }

    /// The app or service whose Manage is open.
    pub fn managed(&self) -> Option<&ServerIntegration> {
        let id = self.managing.as_deref()?;
        self.integrations.as_ref()?.iter().find(|app| app.id == id)
    }

    /// The accounts the server could connect and hasn't.
    pub fn connectable(&self) -> impl Iterator<Item = &LinkedAccount> {
        let connected = self.integrations.as_deref().unwrap_or_default();
        self.accounts.iter().filter(move |account| {
            self.integrations.is_some()
                && !connected
                    .iter()
                    .any(|app| app.kind == account.kind && app.account == account.id)
        })
    }

    /// Who may use a command, by id, as Discord last said; none before the
    /// commands came.
    pub fn overwrites(&self, command: &str) -> Option<&[CommandOverwrite]> {
        let rules = self.commands.as_ref()?.as_ref().ok()?;
        Some(rules.overwrites.get(command).map_or(&[], Vec::as_slice))
    }

    /// Whether the webhook being changed differs from Discord's, and has a
    /// name.
    pub fn edited(&self) -> bool {
        self.editing.as_ref().is_some_and(|draft| {
            let name = draft.name.trim();
            !name.is_empty()
                && self.webhook(&draft.id).is_some_and(|hook| {
                    draft.picture.is_some()
                        || hook.name != name
                        || hook.channel_id.as_deref() != Some(&draft.channel)
                })
        })
    }
}

/// State for Server Settings > Server Template.
#[derive(Clone, Debug, Default)]
pub struct TemplatePage {
    pub template: Option<ServerTemplate>,
    pub new_name: String,
    pub new_description: String,
    /// Delete Template's question is open.
    pub confirm: bool,
    pub busy: bool,
}

impl TemplatePage {
    pub fn new(template: Option<ServerTemplate>) -> Self {
        Self {
            template,
            ..Self::default()
        }
    }

    /// Generate Template takes a title of at least 2 characters, as
    /// Discord's client has it.
    pub fn ready(&self) -> bool {
        !self.busy && self.new_name.trim().chars().count() >= 2
    }
}

/// Something done on Integrations or Server Template in Server Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerExtraInput {
    // Integrations
    WebhookName(String),
    WebhookChannel(String),
    CreateWebhook,
    /// Delete Webhook on a webhook: asks first, as Discord's client does.
    DeleteWebhook(String),
    /// Open a webhook's fields, by id, or close them.
    EditWebhook(Option<String>),
    WebhookRename(String),
    WebhookMove(String),
    SaveWebhook,
    /// Open an app's or a service's Manage, by id, or close it.
    Manage(Option<String>),
    /// Connect one of this account's own accounts on Twitch or YouTube.
    ConnectService {
        kind: String,
        id: String,
    },
    /// For the integration whose Manage is open: count its subscribers
    /// again, or change what it does with them.
    SyncService,
    ServiceRules(ServiceRules),
    /// For the app whose Manage is open: ask for its commands again, show
    /// one's rules or those of all, and let a role, a member or a channel
    /// use it, not use it, or go by the rest.
    LoadCommands,
    Command(Option<String>),
    Overwrite {
        id: String,
        scope: CommandScope,
        allow: Option<bool>,
    },
    /// Remove Integration: asks first.
    RemoveIntegration,
    // Server Template
    TemplateName(String),
    TemplateDescription(String),
    CreateTemplate,
    SyncTemplate,
    /// Delete Template: asks first, as Discord's client does.
    DeleteTemplate,
    /// Delete in the open question.
    ConfirmDelete,
    /// Closes the open question.
    Cancel,
}
