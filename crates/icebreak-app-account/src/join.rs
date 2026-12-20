//! Joining a Discord server by an invite: Join a Server, from the "+" at the
//! foot of the server rail, takes a pasted link or code, and a clicked
//! invite link opens the same dialog with it. Either looks the invite up
//! and shows its server before anyone joins; joining waits for the click.

use crate::prelude::*;
use crate::*;
use icebreak_model::chat::DiscoveryPage;
use icebreak_model::chat::{InvitePreview, JoinedServer};
use icebreak_protocol::chat::PickedPicture;

#[doc(hidden)]
pub trait JoinActions {
    fn open_discover(&mut self) -> Vec<Effect>;
    fn discover_category(&mut self, category: u32) -> Vec<Effect>;
    fn discover_search(&mut self, more: bool) -> Vec<Effect>;
    fn discover_loaded(
        &mut self,
        category: Option<u32>,
        query: String,
        offset: u32,
        result: Result<DiscoveryPage, String>,
    );
    fn open_discovered_server(&mut self, guild_id: String) -> Vec<Effect>;
    /// Opens Join a Server, empty; nothing without a linked Discord account.
    fn open_join(&mut self) -> Vec<Effect>;
    /// Opens Create a Server, its name "{name}'s server" after the Discord
    /// account's name, or empty without one, as Discord's client suggests.
    fn open_create_server(&mut self) -> Vec<Effect>;
    fn create_server_name(&mut self, name: String) -> Vec<Effect>;
    /// A changed link invalidates the preview and any lookup still in flight.
    fn edit_invite(&mut self, typed: &str) -> Vec<Effect>;
    fn create_server_icon(&mut self, path: Option<PathBuf>) -> Vec<Effect>;
    fn server_create_icon_read(&mut self, result: Result<PickedPicture, String>);
    fn create_server(&mut self) -> Vec<Effect>;
    /// Closes Create a Server and opens the new server, now or once
    /// Discord's GUILD_CREATE lists it, as Discord's client goes to it.
    fn server_created(&mut self, result: Result<String, String>) -> Vec<Effect>;
    /// Looks up the invite in what someone typed or pasted into Join a
    /// Server.
    fn find_invite(&mut self, typed: String) -> Vec<Effect>;
    /// Opens the dialog for a clicked invite link, by its code, and looks
    /// the invite up.
    fn open_invite_link(&mut self, code: String) -> Vec<Effect>;
    fn resolve_inline_invite(&mut self, code: String) -> Vec<Effect>;
    fn accept_inline_invite(&mut self, code: String) -> Vec<Effect>;
    fn invite_resolved(
        &mut self,
        code: String,
        result: Result<InvitePreview, String>,
    ) -> Vec<Effect>;
    /// Opens the invite the dialog shows in the browser, where Discord's
    /// web app joins it, and its channel here once the server lists; or
    /// opens the server for a member. Accounts were signed out everywhere
    /// after an in-app join, so `ServerCommand::JoinServer`, with the
    /// captcha step and the onboarding it opens below, is left unreached
    /// until it matches Discord's client.
    fn join_server(&mut self) -> Vec<Effect>;
    fn join_captcha(&mut self, code: String, page: String) -> Vec<Effect>;
    /// Opens the captcha Discord asked for again, as linking's does.
    fn open_join_captcha(&self) -> Vec<Effect>;
    fn server_joined(&mut self, code: String, result: Result<JoinedServer, String>) -> Vec<Effect>;
}

trait JoinHelpers {
    fn resolve(&self, code: String, typed: Option<String>) -> Vec<Effect>;
    /// Closes the dialog and opens the invite's channel, now or once it
    /// lists, or else its server.
    fn open_joined(&mut self, server: &str, room: String) -> Vec<Effect>;
}

impl JoinActions for Application {
    fn open_discover(&mut self) -> Vec<Effect> {
        if !self.state.discord().online && !self.state.preview {
            return vec![];
        }
        let mut effects = Vec::new();
        if self.state.navigation != Navigation::DirectMessages {
            effects.extend(self.navigate(Navigation::DirectMessages));
        }
        effects.extend(self.open_dm_screen(DmScreen::Discover));
        if self.state.discover.is_none() {
            self.state.discover = Some(DiscoverState::default());
        }
        effects.extend(self.discover_search(false));
        effects
    }

    fn discover_category(&mut self, category: u32) -> Vec<Effect> {
        if let Some(discover) = &mut self.state.discover {
            if discover.category == category && !discover.guilds.is_empty() && !discover.loading {
                return vec![];
            }
            discover.category = category;
            discover.error = None;
        }
        self.discover_search(false)
    }

    fn discover_search(&mut self, more: bool) -> Vec<Effect> {
        let Some(discover) = self.state.discover.as_mut() else {
            return vec![];
        };
        if more && (discover.loading || (discover.guilds.len() as u64) >= discover.total) {
            return vec![];
        }
        let offset = if more {
            discover.guilds.len() as u32
        } else {
            discover.guilds.clear();
            discover.total = 0;
            0
        };
        discover.loading = true;
        discover.error = None;
        let category = (discover.category > 0).then_some(discover.category);
        let query = discover.searched.clone();
        if self.state.preview {
            discover.loading = false;
            return vec![];
        }
        vec![Effect::Backend(Command::Server(
            ServerCommand::DiscoverServers {
                category,
                query,
                offset,
            },
        ))]
    }

    fn discover_loaded(
        &mut self,
        category: Option<u32>,
        query: String,
        offset: u32,
        result: Result<DiscoveryPage, String>,
    ) {
        let Some(discover) = self.state.discover.as_mut() else {
            return;
        };
        if (discover.category > 0).then_some(discover.category) != category
            || discover.searched != query
        {
            return;
        }
        discover.loading = false;
        match result {
            Ok(page) => {
                discover.total = page.total;
                if offset == 0 {
                    discover.guilds = page.guilds;
                } else {
                    for guild in page.guilds {
                        if !discover.guilds.iter().any(|known| known.id == guild.id) {
                            discover.guilds.push(guild);
                        }
                    }
                }
                discover.error = None;
            }
            Err(error) => discover.error = Some(error),
        }
    }

    fn open_discovered_server(&mut self, guild_id: String) -> Vec<Effect> {
        let server_id = discord::server_id(&guild_id);
        if self
            .state
            .servers
            .iter()
            .any(|server| server.id == server_id)
        {
            return self.navigate(Navigation::Server(server_id));
        }
        let vanity = self
            .state
            .discover
            .as_ref()
            .and_then(|discover| discover.guilds.iter().find(|guild| guild.id == guild_id))
            .and_then(|guild| guild.vanity_url.clone());
        let url = match vanity {
            Some(code) => format!("https://discord.gg/{code}"),
            None => format!("https://discord.com/servers/{guild_id}"),
        };
        vec![Effect::OpenPage(url)]
    }

    fn open_join(&mut self) -> Vec<Effect> {
        if self.state.discord().online || self.state.preview {
            self.state.create_server = None;
            self.state.join = Some(JoinDialog::default());
        }
        vec![]
    }

    fn open_create_server(&mut self) -> Vec<Effect> {
        if !self.state.discord().online || self.state.preview {
            return vec![];
        }
        self.state.join = None;
        let name = self
            .state
            .discord()
            .saved
            .iter()
            .find(|account| account.id == self.state.discord().active)
            .map(|account| account.name.as_str())
            .filter(|name| !name.is_empty())
            .map(|name| format!("{name}'s server"))
            .unwrap_or_default();
        self.state.create_server = Some(CreateServerDialog {
            name: name.chars().take(SERVER_NAME_LIMIT).collect(),
            ..CreateServerDialog::default()
        });
        vec![]
    }

    fn create_server_name(&mut self, name: String) -> Vec<Effect> {
        if let Some(dialog) = &mut self.state.create_server
            && !dialog.creating
        {
            dialog.name = name.chars().take(SERVER_NAME_LIMIT).collect();
            dialog.error = None;
        }
        vec![]
    }

    fn edit_invite(&mut self, typed: &str) -> Vec<Effect> {
        if let Some(join) = &mut self.state.join
            && !join.from_link
            && !join.joining
            && join.code != typed_code(typed)
        {
            *join = JoinDialog::default();
        }
        vec![]
    }

    fn create_server_icon(&mut self, path: Option<PathBuf>) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .create_server
            .as_mut()
            .filter(|dialog| !dialog.creating)
        else {
            return vec![];
        };
        dialog.error = None;
        match path {
            None => {
                dialog.icon = None;
                dialog.reading_icon = false;
                vec![]
            }
            Some(path) => {
                dialog.reading_icon = true;
                vec![Effect::Backend(Command::Server(
                    ServerCommand::ReadServerCreateIcon(path),
                ))]
            }
        }
    }

    fn server_create_icon_read(&mut self, result: Result<PickedPicture, String>) {
        let Some(dialog) = self.state.create_server.as_mut() else {
            return;
        };
        dialog.reading_icon = false;
        match result {
            Ok(picture) => {
                dialog.icon = Some(picture);
                dialog.error = None;
            }
            Err(error) => dialog.error = Some(error),
        }
    }

    fn create_server(&mut self) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .create_server
            .as_mut()
            .filter(|dialog| !dialog.creating && !dialog.reading_icon)
        else {
            return vec![];
        };
        let name = dialog.name.trim().to_owned();
        if name.chars().count() < 2 {
            dialog.error = Some("Server name must be at least 2 characters.".into());
            return vec![];
        }
        dialog.creating = true;
        dialog.error = None;
        let icon = dialog.icon.clone();
        vec![Effect::Backend(Command::Server(
            ServerCommand::CreateServer { name, icon },
        ))]
    }

    fn server_created(&mut self, result: Result<String, String>) -> Vec<Effect> {
        match result {
            Ok(guild) => {
                self.state.create_server = None;
                let server_id = discord::server_id(&guild);
                if self
                    .state
                    .servers
                    .iter()
                    .any(|server| server.id == server_id)
                {
                    return self.navigate(Navigation::Server(server_id));
                }
                self.pending_server = Some(server_id);
                vec![]
            }
            Err(error) => {
                if let Some(dialog) = &mut self.state.create_server {
                    dialog.creating = false;
                    dialog.error = Some(error);
                } else {
                    self.state.notice = Some(error);
                }
                vec![]
            }
        }
    }

    fn find_invite(&mut self, typed: String) -> Vec<Effect> {
        let Some(join) = self.state.join.as_mut().filter(|join| !join.joining) else {
            return vec![];
        };
        let Some(code) = typed_code(&typed) else {
            join.error = Some("Paste an invite link, such as https://discord.gg/icebreak.".into());
            return vec![];
        };
        *join = JoinDialog {
            code: Some(code.clone()),
            resolving: true,
            ..JoinDialog::default()
        };
        self.resolve(code, Some(typed))
    }

    fn open_invite_link(&mut self, code: String) -> Vec<Effect> {
        if !self.state.discord().online && !self.state.preview {
            return vec![];
        }
        self.state.join = Some(JoinDialog {
            code: Some(code.clone()),
            from_link: true,
            resolving: true,
            ..JoinDialog::default()
        });
        self.resolve(code, None)
    }

    fn resolve_inline_invite(&mut self, code: String) -> Vec<Effect> {
        if !self.state.discord().online
            || self.state.preview
            || self.state.inline_invites.contains_key(&code)
        {
            return vec![];
        }
        self.state
            .inline_invites
            .insert(code.clone(), InlineInvite::Loading);
        self.resolve(code, None)
    }

    fn accept_inline_invite(&mut self, code: String) -> Vec<Effect> {
        let Some(InlineInvite::Valid(preview)) = self.state.inline_invites.get(&code).cloned()
        else {
            return vec![];
        };
        let member = self
            .state
            .servers
            .iter()
            .any(|server| server.id == preview.server);
        if member {
            return self.open_joined(&preview.server, preview.room);
        }
        if self.state.preview {
            return vec![];
        }
        self.pending_open = Some(preview.room);
        vec![Effect::OpenPage(format!(
            "https://discord.gg/{}",
            preview.code
        ))]
    }

    fn invite_resolved(
        &mut self,
        code: String,
        result: Result<InvitePreview, String>,
    ) -> Vec<Effect> {
        if let Some(slot) = self.state.inline_invites.get_mut(&code) {
            *slot = match &result {
                Ok(preview) => InlineInvite::Valid(preview.clone()),
                Err(error) if not_a_server(error) => InlineInvite::NotAServer,
                Err(_) => InlineInvite::Invalid,
            };
        } else if let Ok(preview) = &result {
            self.state
                .inline_invites
                .insert(code.clone(), InlineInvite::Valid(preview.clone()));
        }
        let Some(join) = self
            .state
            .join
            .as_mut()
            .filter(|join| join.resolving && join.code.as_ref() == Some(&code))
        else {
            return vec![];
        };
        join.resolving = false;
        let preview = match result {
            Ok(preview) => preview,
            Err(error) => {
                join.error = Some(error);
                return vec![];
            }
        };
        join.member = self
            .state
            .servers
            .iter()
            .any(|server| server.id == preview.server);
        // A clicked link to a server this account is in goes there, as in
        // Discord.
        if join.member && join.from_link {
            return self.open_joined(&preview.server, preview.room);
        }
        join.preview = Some(preview);
        vec![]
    }

    fn join_server(&mut self) -> Vec<Effect> {
        let Some(join) = self.state.join.as_mut().filter(|join| !join.joining) else {
            return vec![];
        };
        let Some(preview) = join.preview.clone() else {
            return vec![];
        };
        if join.member {
            return self.open_joined(&preview.server, preview.room);
        }
        if self.state.preview {
            return vec![];
        }
        self.state.join = None;
        self.pending_open = Some(preview.room);
        vec![Effect::OpenPage(format!(
            "https://discord.gg/{}",
            preview.code
        ))]
    }

    fn join_captcha(&mut self, code: String, page: String) -> Vec<Effect> {
        let Some(join) = self
            .state
            .join
            .as_mut()
            .filter(|join| join.joining && join.code.as_ref() == Some(&code))
        else {
            return vec![];
        };
        join.captcha = Some(page.clone());
        vec![Effect::OpenPage(page)]
    }

    fn open_join_captcha(&self) -> Vec<Effect> {
        match self
            .state
            .join
            .as_ref()
            .and_then(|join| join.captcha.clone())
        {
            Some(page) => vec![Effect::OpenPage(page)],
            None => vec![],
        }
    }

    fn server_joined(&mut self, code: String, result: Result<JoinedServer, String>) -> Vec<Effect> {
        let Some(join) = self
            .state
            .join
            .as_mut()
            .filter(|join| join.joining && join.code.as_ref() == Some(&code))
        else {
            return vec![];
        };
        join.joining = false;
        join.captcha = None;
        let joined = match result {
            Ok(joined) => joined,
            Err(error) => {
                join.error = Some(error);
                return vec![];
            }
        };
        if joined.form {
            self.pending_onboarding = Some(joined.server.clone());
        }
        self.open_joined(&joined.server, joined.room)
    }
}

impl JoinHelpers for Application {
    fn resolve(&self, code: String, typed: Option<String>) -> Vec<Effect> {
        if self.state.preview {
            return vec![];
        }
        vec![Effect::Backend(Command::Server(
            ServerCommand::ResolveInvite { code, typed },
        ))]
    }

    fn open_joined(&mut self, server: &str, room: String) -> Vec<Effect> {
        self.state.join = None;
        if self.state.rooms.iter().any(|listed| listed.id == room) {
            return self.dispatch(Action::Open(room));
        }
        if self.state.servers.iter().any(|listed| listed.id == server) {
            return self.dispatch(Action::Overlay(OverlayAction::Navigate(
                Navigation::Server(server.to_owned()),
            )));
        }
        self.pending_open = Some(room);
        vec![]
    }
}

/// The lookup's error says the invite is to a friend or a group DM.
fn not_a_server(error: &str) -> bool {
    #[cfg(feature = "discord")]
    {
        error == icebreak_discord_proto::invite::NOT_A_SERVER
    }
    #[cfg(not(feature = "discord"))]
    {
        let _ = error;
        false
    }
}

/// The invite code in what someone typed, as Discord reads it.
fn typed_code(typed: &str) -> Option<String> {
    #[cfg(feature = "discord")]
    {
        icebreak_discord_proto::invite::typed_code(typed).map(str::to_owned)
    }
    #[cfg(not(feature = "discord"))]
    {
        let _ = typed;
        None
    }
}
