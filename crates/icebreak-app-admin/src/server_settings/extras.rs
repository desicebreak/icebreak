//! Integrations (webhooks, bots and apps) and Server Template in a Discord
//! server's settings. Each page holds its state only while open and drops it
//! when leaving the section or closing settings.

use super::*;
use icebreak_app_state::state::server_settings::extras::{
    ServerExtraInput, TEMPLATE_DESCRIPTION_LIMIT, TEMPLATE_NAME_LIMIT, WEBHOOK_NAME_LIMIT,
    WEBHOOK_NAMES, WebhookDraft,
};
use icebreak_protocol::chat::{ServerSettingsExtraAction, ServerSettingsExtraOutcome};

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
        let may_roles = self.may(&server, Permission::ManageRoles);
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
            (Some(Page::Integrations(page)), ServerExtraInput::EditWebhook(id)) => {
                page.editing = id.and_then(|id| {
                    let hook = page.webhook(&id)?;
                    Some(WebhookDraft {
                        name: hook.name.clone(),
                        channel: hook.channel_id.clone().unwrap_or_default(),
                        picture: None,
                        id,
                    })
                });
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::WebhookRename(text)) => {
                if let Some(draft) = &mut page.editing {
                    draft.name = text.chars().take(WEBHOOK_NAME_LIMIT).collect();
                }
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::WebhookMove(channel)) => {
                if let Some(draft) = &mut page.editing {
                    draft.channel = channel;
                }
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::SaveWebhook) => {
                let ready = page.edited() && !page.busy;
                let Some(draft) = page.editing.as_ref().filter(|_| ready) else {
                    return vec![];
                };
                page.busy = true;
                ServerSettingsExtraAction::ModifyWebhook {
                    id: draft.id.clone(),
                    name: draft.name.trim().to_owned(),
                    channel_id: draft.channel.clone(),
                    picture: draft.picture.clone(),
                }
            }
            (Some(Page::Integrations(page)), ServerExtraInput::RemoveIntegration) => {
                page.removing = page.managed().is_some() && !page.busy;
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::ConfirmDelete) if page.removing => {
                page.removing = false;
                let Some(id) = page.managing.clone().filter(|_| !page.busy) else {
                    return vec![];
                };
                page.busy = true;
                ServerSettingsExtraAction::DeleteIntegration { id }
            }
            (Some(Page::Integrations(page)), ServerExtraInput::Cancel) => {
                page.confirm = None;
                page.removing = false;
                return vec![];
            }
            (Some(Page::Integrations(page)), ServerExtraInput::ConfirmDelete) => {
                let Some(id) = page.confirm.take().filter(|_| !page.busy) else {
                    return vec![];
                };
                page.busy = true;
                ServerSettingsExtraAction::DeleteWebhook { id }
            }
            (Some(Page::Integrations(page)), input) => {
                match super::manage::input(page, input, may_roles) {
                    Some(action) => action,
                    None => return vec![],
                }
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
        vec![Effect::Backend(Command::Server(
            ServerCommand::ServerSettingsExtra {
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
            Some(Page::AutoMod(_)) => managing::automod_done(settings, result),
            Some(Page::Integrations(page)) => {
                // Commands are read beside whatever else goes on.
                if !matches!(result, Ok(ServerSettingsExtraOutcome::Commands { .. })) {
                    page.busy = false;
                }
                let managed = page.managed().map(|app| app.account.clone());
                match result {
                    Ok(ServerSettingsExtraOutcome::Commands { app, result })
                        if managed.as_ref() == Some(&app) =>
                    {
                        page.commands = Some(result);
                    }
                    Ok(ServerSettingsExtraOutcome::CommandSet {
                        app,
                        command,
                        overwrites,
                    }) if managed.as_ref() == Some(&app) => {
                        if let Some(Ok(rules)) = &mut page.commands {
                            rules.overwrites.insert(command, overwrites);
                        }
                    }
                    Ok(ServerSettingsExtraOutcome::Integrations(list)) => {
                        page.integrations = Some(list);
                    }
                    Ok(ServerSettingsExtraOutcome::WebhookCreated(webhook)) => {
                        if let Some(hooks) = page.webhooks.as_mut() {
                            hooks.push(webhook);
                        }
                        page.new_name.clear();
                    }
                    Ok(ServerSettingsExtraOutcome::WebhookChanged(webhook)) => {
                        page.editing = None;
                        if let Some(known) = page
                            .webhooks
                            .iter_mut()
                            .flatten()
                            .find(|known| known.id == webhook.id)
                        {
                            *known = webhook;
                        }
                    }
                    Ok(ServerSettingsExtraOutcome::IntegrationDeleted(id)) => {
                        page.managing = None;
                        if let Some(apps) = page.integrations.as_mut() {
                            apps.retain(|app| app.id != id);
                        }
                    }
                    Ok(ServerSettingsExtraOutcome::WebhookDeleted(id)) => {
                        page.editing = None;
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
