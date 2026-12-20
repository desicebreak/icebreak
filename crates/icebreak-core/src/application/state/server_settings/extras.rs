//! Integrations (webhooks, bots and apps) and Server Template in a Discord
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::chat::{
    ServerIntegration, ServerSettingsExtraAction, ServerSettingsExtraOutcome, ServerTemplate,
    ServerWebhook,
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
    pub busy: bool,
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
