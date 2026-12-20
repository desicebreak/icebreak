//! Integrations (webhooks, bots and apps) and Server Template in a Discord
//! server's settings. Each page holds its state only while open and drops it
//! when leaving the section or closing settings.

use super::*;
use crate::application::state::server_settings::extras::{
    ServerExtraInput, TEMPLATE_DESCRIPTION_LIMIT, TEMPLATE_NAME_LIMIT, WEBHOOK_NAME_LIMIT,
    WEBHOOK_NAMES,
};
use crate::chat::{
    ServerIntegration, ServerSettingsExtraAction, ServerSettingsExtraOutcome, ServerTemplate,
    ServerWebhook,
};

#[doc(hidden)]
pub trait ServerSettingsExtrasActions {
    fn server_extra_input(&mut self, input: ServerExtraInput) -> Vec<Effect>;
    fn server_settings_extra_done(
        &mut self,
        server: String,
        result: Result<ServerSettingsExtraOutcome, String>,
    );
}

impl ServerSettingsExtrasActions for Application {
    fn server_extra_input(&mut self, input: ServerExtraInput) -> Vec<Effect> {
        let Some(server) = self
            .state
            .server_settings
            .as_ref()
            .map(|s| s.server.clone())
        else {
            return vec![];
        };
        let default_channel = self
            .settings_channels(&server, false)
            .into_iter()
            .next()
            .map(|(id, _)| id);
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        settings.error = None;
        let action = match (&mut settings.page, input) {
            (Some(Page::Integrations(page)), ServerExtraInput::WebhookName(text)) => {
                page.new_name = text.chars().take(WEBHOOK_NAME_LIMIT).collect();
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::WebhookChannel(channel)) => {
                page.new_channel = Some(channel);
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::CreateWebhook) => {
                let Some(hooks) = page.webhooks.as_ref().filter(|_| !page.busy) else {
                    return vec![];
                };
                let name = match page.new_name.trim() {
                    "" => WEBHOOK_NAMES[hooks.len() % WEBHOOK_NAMES.len()].to_owned(),
                    name => name.to_owned(),
                };
                let Some(channel_id) = page.new_channel.clone().or(default_channel) else {
                    settings.error = Some("Choose a text channel for this webhook.".to_owned());
                    return vec![];
                };
                page.busy = true;
                ServerSettingsExtraAction::CreateWebhook { channel_id, name }
            }
            (Some(Page::Integrations(page)), ServerExtraInput::DeleteWebhook(id)) => {
                if !page.busy && page.webhook(&id).is_some() {
                    page.confirm = Some(id);
                }
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::Cancel) => {
                page.confirm = None;
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::ConfirmDelete) => {
                let Some(id) = page.confirm.take().filter(|_| !page.busy) else {
                    return vec![];
                };
                page.busy = true;
                ServerSettingsExtraAction::DeleteWebhook { id }
            }
            (Some(Page::Template(page)), ServerExtraInput::TemplateName(text)) => {
                page.new_name = text.chars().take(TEMPLATE_NAME_LIMIT).collect();
                return vec![];
            }
            (Some(Page::Template(page)), ServerExtraInput::TemplateDescription(text)) => {
                page.new_description = text.chars().take(TEMPLATE_DESCRIPTION_LIMIT).collect();
                return vec![];
            }
            (Some(Page::Template(page)), ServerExtraInput::CreateTemplate) => {
                if page.template.is_some() || !page.ready() {
                    return vec![];
                }
                page.busy = true;
                ServerSettingsExtraAction::CreateTemplate {
                    name: page.new_name.trim().to_owned(),
                    description: page.new_description.trim().to_owned(),
                }
            }
            (Some(Page::Template(page)), ServerExtraInput::SyncTemplate) => {
                // Discord's client offers Sync only while the template is
                // behind the server.
                let Some(code) = page
                    .template
                    .as_ref()
                    .filter(|template| template.is_dirty && !page.busy)
                    .map(|template| template.code.clone())
                else {
                    return vec![];
                };
                page.busy = true;
                ServerSettingsExtraAction::SyncTemplate { code }
            }
            (Some(Page::Template(page)), ServerExtraInput::DeleteTemplate) => {
                page.confirm = page.template.is_some() && !page.busy;
                return vec![];
            }
            (Some(Page::Template(page)), ServerExtraInput::Cancel) => {
                page.confirm = false;
                return vec![];
            }
            (Some(Page::Template(page)), ServerExtraInput::ConfirmDelete) => {
                let confirmed = std::mem::take(&mut page.confirm);
                let Some(code) = page
                    .template
                    .as_ref()
                    .filter(|_| confirmed && !page.busy)
                    .map(|template| template.code.clone())
                else {
                    return vec![];
                };
                page.busy = true;
                ServerSettingsExtraAction::DeleteTemplate { code }
            }
            _ => return vec![],
        };
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::ServerSettingsExtra {
                server,
                action: Box::new(action),
            },
        ))]
    }

    fn server_settings_extra_done(
        &mut self,
        server: String,
        result: Result<ServerSettingsExtraOutcome, String>,
    ) {
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|s| s.server == server)
        else {
            return;
        };
        match &mut settings.page {
            Some(Page::Integrations(page)) => {
                page.busy = false;
                match result {
                    Ok(ServerSettingsExtraOutcome::WebhookCreated(webhook)) => {
                        if let Some(hooks) = page.webhooks.as_mut() {
                            hooks.push(webhook);
                        }
                        page.new_name.clear();
                    }
                    Ok(ServerSettingsExtraOutcome::WebhookDeleted(id)) => {
                        if let Some(hooks) = page.webhooks.as_mut() {
                            hooks.retain(|w| w.id != id);
                        }
                    }
                    Err(error) => settings.error = Some(error),
                    _ => {}
                }
            }
            Some(Page::Template(page)) => {
                page.busy = false;
                match result {
                    Ok(ServerSettingsExtraOutcome::TemplateChanged(template)) => {
                        page.template = template;
                        page.new_name.clear();
                        page.new_description.clear();
                    }
                    Err(error) => settings.error = Some(error),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
