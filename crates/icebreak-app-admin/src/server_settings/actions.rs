//! Opening a server's settings, its pages, the audit log and the bans.

use super::*;

#[doc(hidden)]
pub trait ServerSettingsActions {
    /// Opens a Discord server's settings, by its server id or one of its
    /// channels' room ids, at their first page.
    fn open_server_settings(&mut self, place: String) -> Vec<Effect>;
    /// Goes to another page, unless the draft has changes, which the bar
    /// asks to reset or save first.
    fn server_settings_section(&mut self, section: SettingsSection) -> Vec<Effect>;
    /// Closes the settings, unless the draft has changes.
    fn close_server_settings(&mut self);
    fn server_settings_loaded(
        &mut self,
        server: String,
        section: SettingsSection,
        result: Result<ServerSettingsPage, String>,
    );
    /// Something done on Audit Log.
    fn audit_log_input(&mut self, input: AuditInput) -> Vec<Effect>;
    /// The audit log page asked for, unless another was asked for since.
    fn audit_log_loaded(
        &mut self,
        server: String,
        query: AuditQuery,
        result: Result<AuditLog, String>,
    );
    /// Changes a text of the page's draft.
    fn write_server_setting(&mut self, field: SettingsText, text: String);
    /// Flips a switch of the page's draft.
    fn toggle_server_setting(&mut self, toggle: SettingsToggle);
    /// Takes a choice from one of the page's lists; Safety Setup's goes
    /// to Discord at once.
    fn choose_server_setting(&mut self, choice: SettingsChoice) -> Vec<Effect>;
    /// Something done on Bans.
    fn ban_input(&mut self, input: BanInput) -> Vec<Effect>;
    fn bans_loaded(&mut self, server: String, searched: bool, result: Result<Vec<Ban>, String>);
    fn unbanned(&mut self, server: String, user: String, result: Result<(), String>);
    /// What the audit log says of a ban Bans asked about.
    fn ban_traced(&mut self, server: String, user: String, found: Option<BanRecord>);
    /// A ban made or lifted, for an open Bans.
    fn server_ban(&mut self, server: String, ban: Ban, banned: bool);
}
impl ServerSettingsActions for Application {
    fn open_server_settings(&mut self, place: String) -> Vec<Effect> {
        let Some(server) = ids::server_of(&place).map(str::to_owned) else {
            return vec![];
        };
        if !self
            .menu_choices(&server)
            .contains(&MenuChoice::ServerSettings)
        {
            return vec![];
        }
        let Some(&section) = self.settings_sections(&server).first() else {
            return vec![];
        };
        self.state.server_settings = Some(ServerSettings {
            server: server.clone(),
            section,
            page: None,
            reading: None,
            saving: false,
            error: None,
            nudge: 0,
            ownership: None,
        });
        self.load_settings(server, section)
    }

    fn server_settings_section(&mut self, section: SettingsSection) -> Vec<Effect> {
        let Some(server) = self
            .state
            .server_settings
            .as_ref()
            .map(|settings| settings.server.clone())
        else {
            return vec![];
        };
        if !self.settings_sections(&server).contains(&section) {
            return vec![];
        }
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        if settings.section == section {
            return vec![];
        }
        if settings.changed() || settings.saving {
            settings.nudge = settings.nudge.wrapping_add(1);
            return vec![];
        }
        settings.section = section;
        settings.ownership = None;
        settings.page = None;
        settings.reading = None;
        settings.error = None;
        self.load_settings(server, section)
    }

    fn close_server_settings(&mut self) {
        let Some(settings) = self.state.server_settings.as_mut() else {
            return;
        };
        if settings.changed() || settings.saving {
            settings.nudge = settings.nudge.wrapping_add(1);
            return;
        }
        // Not while Discord deletes the server or gives it away.
        if let Some(Ownership::Delete(DeleteAsk { sending: true, .. }))
        | Some(Ownership::Transfer(TransferAsk { sending: true, .. })) = &settings.ownership
        {
            return;
        }
        self.state.server_settings = None;
    }

    fn server_settings_loaded(
        &mut self,
        server: String,
        section: SettingsSection,
        result: Result<ServerSettingsPage, String>,
    ) {
        let waiting = |settings: &ServerSettings| {
            settings.server == server && settings.section == section && settings.loading()
        };
        if !self.state.server_settings.as_ref().is_some_and(waiting) {
            return;
        }
        // Audit Log's entries are put into words as they arrive, naming
        // the channels and roles the server has.
        let result = result.map(|page| match page {
            ServerSettingsPage::AuditLog(log) if section == SettingsSection::AuditLog => {
                let mut page = AuditLogPage::default();
                let known = Known {
                    app: self,
                    server: &server,
                };
                page.take(&AuditQuery::default(), log, &known);
                Some(Page::AuditLog(Box::new(page)))
            }
            page => Page::new(section, page),
        });
        let Some(settings) = self.state.server_settings.as_mut() else {
            return;
        };
        match result {
            Ok(page) => settings.page = page,
            Err(error) => settings.error = Some(error),
        }
        self.follow_emojis();
    }

    fn audit_log_input(&mut self, input: AuditInput) -> Vec<Effect> {
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        let server = settings.server.clone();
        let Some(Page::AuditLog(page)) = settings.page.as_mut() else {
            return vec![];
        };
        let query = match input {
            AuditInput::User(user) => page.filter(user, page.action),
            AuditInput::Action(action) => page.filter(page.user.clone(), action),
            AuditInput::More => page.more(),
            AuditInput::Toggle(row) => {
                page.toggle(row);
                None
            }
            AuditInput::Choose(row) => {
                page.choose(row);
                None
            }
        };
        query
            .map(|query| {
                Effect::Backend(Command::Server(ServerCommand::AuditLog { server, query }))
            })
            .into_iter()
            .collect()
    }

    fn audit_log_loaded(
        &mut self,
        server: String,
        query: AuditQuery,
        result: Result<AuditLog, String>,
    ) {
        let asked = |settings: &ServerSettings| {
            settings.server == server
                && matches!(&settings.page, Some(Page::AuditLog(page))
                    if page.asking.as_ref() == Some(&query))
        };
        let Some(settings) = self.state.server_settings.as_mut().filter(|s| asked(s)) else {
            return;
        };
        // Taken out while it's put into words, which reads the server.
        let Some(Page::AuditLog(mut page)) = settings.page.take() else {
            return;
        };
        match result {
            Ok(log) => {
                let known = Known {
                    app: self,
                    server: &server,
                };
                page.take(&query, log, &known);
            }
            Err(_) => page.refused(),
        }
        if let Some(settings) = self.state.server_settings.as_mut() {
            settings.page = Some(Page::AuditLog(page));
        }
    }

    fn write_server_setting(&mut self, field: SettingsText, text: String) {
        if let Some(Page::Profile(page)) = self.editable_page() {
            page.write(field, text);
        }
    }

    fn toggle_server_setting(&mut self, toggle: SettingsToggle) {
        match (self.editable_page(), toggle) {
            (Some(Page::Engagement(page)), SettingsToggle::SystemMessage(bit)) => page.toggle(bit),
            (Some(Page::Engagement(page)), SettingsToggle::ActivityFeed) => page.toggle_feed(),
            (Some(Page::Engagement(page)), SettingsToggle::Widget) => {
                if let Some(widget) = &mut page.widget {
                    widget.enabled = !widget.enabled;
                }
            }
            (Some(Page::BoostPerks(page)), SettingsToggle::ProgressBar) => {
                page.progress_bar = !page.progress_bar;
            }
            _ => {}
        }
    }

    fn choose_server_setting(&mut self, choice: SettingsChoice) -> Vec<Effect> {
        if let SettingsChoice::Safety(choice) = choice {
            return self.choose_safety(choice);
        }
        let Some(Page::Engagement(page)) = self.editable_page() else {
            return vec![];
        };
        match choice {
            SettingsChoice::SystemChannel(channel) => page.system_channel = channel,
            SettingsChoice::Notifications(level) if level <= 1 => {
                page.default_notifications = level;
            }
            SettingsChoice::AfkChannel(channel) => page.afk_channel = channel,
            SettingsChoice::WidgetStyle(style) => page.show_style(style),
            SettingsChoice::WidgetChannel(channel) => {
                if let Some(widget) = &mut page.widget {
                    widget.channel = channel;
                }
            }
            // Discord greys the timeout out without a channel.
            SettingsChoice::AfkTimeout(seconds)
                if AFK_TIMEOUTS.contains(&seconds) && page.afk_channel.is_some() =>
            {
                page.afk_timeout = seconds;
            }
            _ => {}
        }
        vec![]
    }

    fn ban_input(&mut self, input: BanInput) -> Vec<Effect> {
        let Some(settings) = self.state.server_settings.as_ref() else {
            return vec![];
        };
        let server = settings.server.clone();
        let may_unban = self.may(&server, Permission::Ban);
        let may_trace = self.may(&server, Permission::ViewAuditLog);
        let Some(Page::Bans(page)) = self
            .state
            .server_settings
            .as_mut()
            .and_then(|settings| settings.page.as_mut())
        else {
            return vec![];
        };
        let action = match input {
            BanInput::Query(query) => {
                page.write(query);
                None
            }
            BanInput::Search => page.search().map(BansAction::Search),
            BanInput::Seen(seen) => page.look(seen).map(BansAction::More),
            BanInput::More => page.fetch_more().map(BansAction::More),
            BanInput::Choose(user) => {
                page.chosen = Some(user);
                None
            }
            BanInput::Trace(user) if may_trace => page.trace(user).map(BansAction::Trace),
            BanInput::Trace(_) => None,
            BanInput::Open(user) => {
                page.open(user);
                None
            }
            BanInput::Close => {
                page.close();
                None
            }
            BanInput::Unban => {
                let user = page.open.clone().filter(|_| may_unban && !page.unbanning);
                if user.is_some() {
                    page.unbanning = true;
                    page.open_error = None;
                }
                user.map(BansAction::Unban)
            }
        };
        action
            .map(|action| Effect::Backend(Command::Server(ServerCommand::Bans { server, action })))
            .into_iter()
            .collect()
    }

    fn bans_loaded(&mut self, server: String, searched: bool, result: Result<Vec<Ban>, String>) {
        let error = match result {
            Ok(bans) => {
                if let Some(page) = self.bans_page(&server) {
                    page.take(bans, searched);
                }
                return;
            }
            Err(error) => error,
        };
        if let Some(page) = self.bans_page(&server) {
            page.refused(searched);
            if let Some(settings) = self.state.server_settings.as_mut() {
                settings.error = Some(error);
            }
        }
    }

    fn unbanned(&mut self, server: String, user: String, result: Result<(), String>) {
        let Some(page) = self.bans_page(&server) else {
            return;
        };
        match result {
            Ok(()) => {
                let ban = page.bans.iter().find(|ban| ban.user.id == user).cloned();
                if let Some(ban) = ban {
                    page.follow(ban, false);
                }
            }
            Err(error) if page.open.as_ref() == Some(&user) => {
                page.unbanning = false;
                page.open_error = Some(error);
            }
            Err(_) => {}
        }
    }

    fn ban_traced(&mut self, server: String, user: String, found: Option<BanRecord>) {
        if let Some(page) = self.bans_page(&server) {
            page.traced(&user, found);
        }
    }

    fn server_ban(&mut self, server: String, ban: Ban, banned: bool) {
        if let Some(page) = self.bans_page(&server) {
            page.follow(ban, banned);
        }
    }
}
