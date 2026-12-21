//! What the server settings pages ask of each other.

use super::*;
pub(super) trait ServerSettingsHelpers {
    /// Sends a choice on Safety Setup, which shows while Discord takes it.
    fn choose_safety(&mut self, choice: SafetyChoice) -> Vec<Effect>;
    /// The open Bans, if it's this server's.
    fn bans_page(&mut self, server: &str) -> Option<&mut BansPage>;
    /// What this account may do on the open settings' Roles.
    fn settings_rules(&self) -> RoleRules;
    /// The open page, unless Discord is taking its changes.
    fn editable_page(&mut self) -> Option<&mut Page>;
    /// Asks Discord for a page. Integrations asks only for what this
    /// account may see there.
    fn load_settings(&self, server: String, section: SettingsSection) -> Vec<Effect>;
}

impl ServerSettingsHelpers for Application {
    fn choose_safety(&mut self, choice: SafetyChoice) -> Vec<Effect> {
        let Some(server) = self
            .state
            .server_settings
            .as_ref()
            .map(|settings| settings.server.clone())
        else {
            return vec![];
        };
        let rule = self.mfa_rule(&server);
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        let Some(Page::Safety(page)) = settings.page.as_mut().filter(|_| !settings.saving) else {
            return vec![];
        };
        let Some(change) = page.choose(choice, rule) else {
            return vec![];
        };
        page.choosing = Some(choice);
        settings.saving = true;
        settings.error = None;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SaveServerSettings {
                server,
                change: Box::new(change),
            },
        ))]
    }

    fn bans_page(&mut self, server: &str) -> Option<&mut BansPage> {
        let settings = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.server == server)?;
        match settings.page.as_mut()? {
            Page::Bans(page) => Some(page),
            _ => None,
        }
    }

    fn settings_rules(&self) -> RoleRules {
        self.state
            .server_settings
            .as_ref()
            .map(|settings| self.role_rules(&settings.server))
            .unwrap_or_default()
    }

    fn editable_page(&mut self) -> Option<&mut Page> {
        self.state
            .server_settings
            .as_mut()
            .filter(|settings| !settings.saving)?
            .page
            .as_mut()
    }

    fn load_settings(&self, server: String, section: SettingsSection) -> Vec<Effect> {
        let command = match section {
            SettingsSection::Integrations => DiscordCommand::ServerIntegrations {
                webhooks: self.may(&server, Permission::ManageWebhooks),
                integrations: self.may(&server, Permission::ManageServer),
                server,
            },
            _ => DiscordCommand::ServerSettings { server, section },
        };
        vec![Effect::Backend(Command::Discord(command))]
    }
}
