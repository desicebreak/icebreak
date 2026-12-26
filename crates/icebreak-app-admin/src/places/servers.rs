//! Leaving, privacy, threads and pins of a server's channels.

use super::*;
use icebreak_model::chat::ServerPrivacy;

#[doc(hidden)]
pub trait PlacesActions {
    /// How each Discord server of a rail folder notifies this account, by
    /// its server id, in the rail's order; none for one Icebreak doesn't
    /// know the settings of.
    fn folder_notifications<'a>(
        &'a self,
        folder: &'a str,
    ) -> impl Iterator<Item = (&'a str, Option<ServerNotifications>)> + 'a;

    /// Asks before leaving a Discord server, from its menu.
    fn ask_leave(&mut self, server: String) -> Vec<Effect>;

    /// Leaves the server or group DM the dialog asked about. A server's
    /// GUILD_DELETE takes it out of the list, and Icebreak to the DMs if it
    /// was open; a group's CHANNEL_DELETE takes it out of the DM list.
    fn leave(&mut self) -> Vec<Effect>;

    fn left(&mut self, place: String, result: Result<(), String>);

    /// Opens the Privacy Settings dialog for a Discord server.
    fn open_server_privacy(&mut self, server: String) -> Vec<Effect>;

    /// Opens a rail folder's settings.
    fn open_folder_settings(&mut self, folder: String) -> Vec<Effect>;

    /// Saves the open folder's name and colour, and closes its settings.
    fn save_folder(&mut self, name: &str, color: Option<u32>) -> Vec<Effect>;

    /// Saves updated privacy switches for the open Privacy Settings dialog.
    fn set_server_privacy(&mut self, privacy: ServerPrivacy) -> Vec<Effect>;

    fn server_privacy_saved(&mut self, server: String, result: Result<(), String>);

    /// Joins a Discord thread from a menu, or leaves it. It lists, or
    /// stops listing, once Discord confirms it; one left stays open, as in
    /// Discord's client.
    fn join_thread(&self, room: String, join: bool, location: &'static str) -> Vec<Effect>;

    /// Asks Discord to add a channel or category to the channel list that
    /// shows only those this account follows, or to remove it, from its
    /// menu: its override's flags, as Discord's client writes them. The
    /// list changes when Discord confirms it.
    fn follow_channel(&self, room: String, follow: bool) -> Vec<Effect>;

    /// Asks Discord to show every channel of a server in its channel list,
    /// or only those this account follows, from the server's menu. Turning
    /// Show All Channels off with nothing followed follows every channel
    /// this account sees, as Discord's client does, so the list doesn't
    /// empty. The list changes when Discord confirms it.
    fn show_all_channels(&self, server: String, show: bool) -> Vec<Effect>;

    /// Asks Discord to pin a channel to the top of its server's channel
    /// list, or to unpin it, from its menu: its override's flags with the
    /// pin set or cleared, as Discord's client writes them. The list
    /// changes when Discord confirms it.
    fn pin_channel(&self, room: String, pin: bool) -> Vec<Effect>;
}
impl PlacesActions for Application {
    fn folder_notifications<'a>(
        &'a self,
        folder: &'a str,
    ) -> impl Iterator<Item = (&'a str, Option<ServerNotifications>)> + 'a {
        self.state
            .folder_servers(folder)
            .filter(|server| server.discord)
            .map(|server| (server.id.as_str(), self.server_notifications(&server.id)))
    }

    fn ask_leave(&mut self, server: String) -> Vec<Effect> {
        if !self
            .menu_choices(&server)
            .contains(&MenuChoice::LeaveServer)
        {
            return vec![];
        }
        let name = self
            .state
            .servers
            .iter()
            .find(|known| known.id == server)
            .map(|known| known.name.clone())
            .unwrap_or_default();
        self.state.leave = Some(LeaveDialog {
            place: server,
            name,
            group: false,
            silent: false,
            leaving: false,
            error: None,
        });
        vec![]
    }

    fn leave(&mut self) -> Vec<Effect> {
        let Some(dialog) = self.state.leave.as_mut().filter(|dialog| !dialog.leaving) else {
            return vec![];
        };
        dialog.leaving = true;
        dialog.error = None;
        let place = dialog.place.clone();
        let command = if dialog.group {
            Command::People(PeopleCommand::LeaveGroup {
                room: place,
                silent: dialog.silent,
            })
        } else {
            Command::Server(ServerCommand::LeaveServer { server: place })
        };
        vec![Effect::Backend(command)]
    }

    fn left(&mut self, place: String, result: Result<(), String>) {
        let Some(dialog) = self
            .state
            .leave
            .as_mut()
            .filter(|dialog| dialog.leaving && dialog.place == place)
        else {
            return;
        };
        match result {
            Ok(()) => self.state.leave = None,
            Err(error) => {
                dialog.leaving = false;
                dialog.error = Some(error);
            }
        }
    }

    fn open_server_privacy(&mut self, server: String) -> Vec<Effect> {
        if !self.state.discord().online || !self.discord_server(&server) {
            return vec![];
        }
        let name = self
            .state
            .servers
            .iter()
            .find(|listed| listed.id == server)
            .map(|listed| listed.name.clone())
            .unwrap_or_default();
        let privacy = self.server_privacy(&server);
        self.state.server_privacy = Some(ServerPrivacyDialog {
            server,
            name,
            privacy,
            saving: false,
            error: None,
        });
        vec![]
    }

    fn open_folder_settings(&mut self, folder: String) -> Vec<Effect> {
        let servers: Vec<&ChatServer> = self.state.folder_servers(&folder).collect();
        let Some(known) = servers.first().and_then(|server| server.folder.as_ref()) else {
            return vec![];
        };
        let names: Vec<&str> = servers.iter().map(|server| server.name.as_str()).collect();
        self.state.folder_dialog = Some(FolderDialog {
            name: known.name.clone(),
            color: known.color,
            placeholder: names.join(", "),
            folder,
        });
        vec![]
    }

    fn save_folder(&mut self, name: &str, color: Option<u32>) -> Vec<Effect> {
        let Some(dialog) = self.state.folder_dialog.take() else {
            return vec![];
        };
        let name: String = name.trim().chars().take(FOLDER_NAME_LIMIT).collect();
        let name = (!name.is_empty()).then_some(name);
        let Some(folder) = ids::split_folder(&dialog.folder) else {
            return vec![];
        };
        if dialog.name == name && dialog.color == color {
            return vec![];
        }
        vec![Effect::Backend(Command::Server(
            ServerCommand::EditFolder {
                folder: folder.to_owned(),
                name,
                color,
            },
        ))]
    }

    fn set_server_privacy(&mut self, privacy: ServerPrivacy) -> Vec<Effect> {
        let Some(dialog) = self.state.server_privacy.as_mut() else {
            return vec![];
        };
        if dialog.saving || dialog.privacy == privacy {
            return vec![];
        }
        dialog.privacy = privacy;
        dialog.saving = true;
        dialog.error = None;
        vec![Effect::Backend(Command::Server(
            ServerCommand::SetServerPrivacy {
                server: dialog.server.clone(),
                privacy,
            },
        ))]
    }

    fn server_privacy_saved(&mut self, server: String, result: Result<(), String>) {
        let fallback = self.server_privacy(&server);
        let Some(dialog) = self
            .state
            .server_privacy
            .as_mut()
            .filter(|dialog| dialog.server == server)
        else {
            return;
        };
        dialog.saving = false;
        if let Err(error) = result {
            dialog.privacy = fallback;
            dialog.error = Some(error);
        }
    }

    fn join_thread(&self, room: String, join: bool, location: &'static str) -> Vec<Effect> {
        let choice = if join {
            MenuChoice::JoinThread
        } else {
            MenuChoice::LeaveThread
        };
        if !self.menu_choices(&room).contains(&choice) {
            return vec![];
        }
        vec![Effect::Backend(Command::Room(RoomCommand::JoinThread {
            room,
            join,
            location,
        }))]
    }

    fn follow_channel(&self, room: String, follow: bool) -> Vec<Effect> {
        let choice = if follow {
            MenuChoice::AddToChannelList
        } else {
            MenuChoice::RemoveFromChannelList
        };
        if self.list_choice(&room) != Some(choice) {
            return vec![];
        }
        if let Some(flags) = self.state.directory_of(&room).follow_flags(&room, follow) {
            return vec![Effect::Backend(Command::Room(RoomCommand::FollowChannel {
                room,
                flags,
            }))];
        }
        vec![]
    }

    fn show_all_channels(&self, server: String, show: bool) -> Vec<Effect> {
        if !self
            .menu_choices(&server)
            .contains(&MenuChoice::ShowAllChannels)
            || self
                .server_notifications(&server)
                .and_then(|known| known.show_all)
                == Some(show)
        {
            return vec![];
        }
        if let Some((flags, follow)) = self
            .state
            .directory_of(&server)
            .show_all_change(&server, show)
        {
            return vec![Effect::Backend(Command::Server(
                ServerCommand::ShowAllChannels {
                    server,
                    flags,
                    follow,
                },
            ))];
        }
        vec![]
    }

    fn pin_channel(&self, room: String, pin: bool) -> Vec<Effect> {
        let choice = if pin {
            MenuChoice::PinChannel
        } else {
            MenuChoice::UnpinChannel
        };
        if !self.menu_choices(&room).contains(&choice) {
            return vec![];
        }
        if let Some(flags) = self.state.directory_of(&room).pin_flags(&room, pin) {
            return vec![Effect::Backend(Command::Room(RoomCommand::PinChannel {
                room,
                flags,
            }))];
        }
        vec![]
    }
}
