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
            DiscordCommand::LeaveGroup {
                room: place,
                silent: dialog.silent,
            }
        } else {
            DiscordCommand::LeaveServer { server: place }
        };
        vec![Effect::Backend(Command::Discord(command))]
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
        if !self.state.discord_online || !self.discord_server(&server) {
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
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SetServerPrivacy {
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
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::JoinThread {
                room,
                join,
                location,
            },
        ))]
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
        #[cfg(feature = "discord")]
        if let Some((server, Some(channel), _)) = self.discord_place(&room) {
            let flags = server.marks.notifications.of(channel).follow_flags(follow);
            return vec![Effect::Backend(Command::Discord(
                DiscordCommand::FollowChannel { room, flags },
            ))];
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
        #[cfg(feature = "discord")]
        if let Some((known, None, _)) = self.discord_place(&server) {
            let settings = &known.marks.notifications;
            let flags = settings.show_all_flags(show);
            let follow = if show || settings.follows_any() {
                vec![]
            } else {
                known
                    .text_channels()
                    .chain(known.voice_channels())
                    .filter(|channel| {
                        channel.marks.access != icebreak_discord_proto::ready::Access::Hidden
                    })
                    .map(|channel| {
                        let flags = settings.of(&channel.id).follow_flags(true);
                        (channel.id.clone(), flags)
                    })
                    .collect()
            };
            return vec![Effect::Backend(Command::Discord(
                DiscordCommand::ShowAllChannels {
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
        #[cfg(feature = "discord")]
        if let Some((server, Some(channel), _)) = self.discord_place(&room) {
            let flags = server.marks.notifications.of(channel).pin_flags(pin);
            return vec![Effect::Backend(Command::Discord(
                DiscordCommand::PinChannel { room, flags },
            ))];
        }
        vec![]
    }
}
