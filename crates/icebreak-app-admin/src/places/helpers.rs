//! What the menus and dialogs ask of the account's servers and channels.

use super::*;
pub(super) trait PlacesHelpers {
    /// A listed Discord server.
    fn discord_server(&self, id: &str) -> bool;
    /// A listed channel of a Discord server.
    fn discord_channel(&self, id: &str) -> bool;
    /// The server menu: marking it read, inviting, its notifications, then
    /// copying.
    fn discord_server_choices(&self, id: &str, listed: &[MenuChoice]) -> Vec<MenuChoice>;
    /// A rail folder's menu: marking it read, as Discord's does, then the
    /// notifications of all its servers at once, while Discord is connected
    /// and knows each one's. Unmute shows once every one of them is muted.
    fn folder_choices(&self, id: &str, listed: Vec<MenuChoice>) -> Vec<MenuChoice>;
    /// Whether this account may leave a Discord server: any but one it
    /// owns, which Discord asks to hand on or delete instead.
    fn may_leave(&self, id: &str) -> bool;
    /// Whether this account may make, change and delete channels in a
    /// Discord server, category or channel, while Discord takes it.
    fn manages(&self, place: &str) -> bool;
    /// Whether a channel's or category's settings have a page this account
    /// may change: Overview with Manage Channels, Permissions with Manage
    /// Permissions there.
    fn edits(&self, place: &str) -> bool;
    /// A Discord channel's menu: a conversation's, with inviting to it and
    /// pinning it before its link, and its notifications after, as in
    /// Discord's menu.
    fn discord_channel_choices(&self, id: &str, listed: &[MenuChoice]) -> Vec<MenuChoice>;
    fn thread_edit_choices(&self, room: &str) -> Vec<MenuChoice>;
    /// What a Discord channel's or category's menu, by its room id, offers
    /// for the channel list while it shows only the channels this account
    /// follows, as Discord's client offers it: to stop following the
    /// category a channel is followed through, else to add the channel or
    /// category, or to remove it. None while Discord is away, and for a
    /// thread.
    fn list_choice(&self, id: &str) -> Option<MenuChoice>;
    /// The channel an invite from someone's menu lands them in, as Discord's
    /// client picks it: of the text and announcement channels this account
    /// may see and invite to, the first by position, else such a voice
    /// channel. Not the server's order in the channel list, which goes by
    /// category first.
    #[cfg(feature = "discord")]
    fn person_invite_channel<'a>(
        &'a self,
        server: &'a str,
    ) -> Option<&'a icebreak_discord_proto::ready::Channel>;
    /// A category's menu: marking its channels read, then its notification
    /// choices, then copying its id, as Discord's has them.
    fn category_choices(&self, id: &str, listed: &[MenuChoice]) -> Vec<MenuChoice>;
    /// The server id of the Discord server a room id names.
    fn server_of(&self, room: &str) -> Option<String>;
    fn open_channel_dialog(
        &mut self,
        place: &str,
        ask: ChannelAsk,
        name: String,
        kind: ChannelKind,
        settings: Option<ChannelSettings>,
    );
    fn thread_edit_error(&mut self, error: &str) -> Vec<Effect>;
}

impl PlacesHelpers for Application {
    fn discord_server(&self, id: &str) -> bool {
        self.state
            .servers
            .iter()
            .any(|server| server.discord && server.id == id)
    }

    fn discord_channel(&self, id: &str) -> bool {
        discord::parse_room(id).is_some_and(|(guild, _)| guild != discord::DM_GUILD)
            && self
                .state
                .rooms
                .iter()
                .any(|room| room.id == id && !room.direct)
    }

    fn discord_server_choices(&self, id: &str, listed: &[MenuChoice]) -> Vec<MenuChoice> {
        let mut choices = vec![];
        if listed.contains(&MenuChoice::MarkRead) {
            choices.push(MenuChoice::MarkRead);
        }
        if self.state.discord_online && self.invite_channel(id).is_some() {
            choices.push(MenuChoice::Invite);
        }
        // Discord takes changes only while it's connected.
        if self.state.discord_online
            && let Some(notifications) = self.server_notifications(id)
        {
            choices.push(if notifications.own.muted {
                MenuChoice::UnmuteServer
            } else {
                MenuChoice::MuteServer
            });
            choices.push(MenuChoice::ServerNotifications);
            choices.push(MenuChoice::ServerPrivacy);
            if notifications.show_all.is_some() {
                choices.push(MenuChoice::ShowAllChannels);
            }
            choices.push(MenuChoice::HideMuted);
        }
        if self.state.discord_online && !self.settings_sections(id).is_empty() {
            choices.push(MenuChoice::ServerSettings);
        }
        // One's own profile there, which anyone may change something of.
        if self.state.discord_online && self.state.discord_user.is_some() {
            choices.push(MenuChoice::EditServerProfile);
        }
        if self.manages(id) {
            choices.extend([MenuChoice::CreateChannel, MenuChoice::CreateCategory]);
        }
        if self.state.discord_online && self.may_leave(id) {
            choices.push(MenuChoice::LeaveServer);
        }
        choices.extend([MenuChoice::CopyLink, MenuChoice::CopyId]);
        choices
    }

    fn folder_choices(&self, id: &str, mut listed: Vec<MenuChoice>) -> Vec<MenuChoice> {
        let notifications: Option<Vec<_>> = self
            .folder_notifications(id)
            .map(|(_, notifications)| notifications)
            .collect();
        if let (true, Some(all)) = (self.state.discord_online, notifications)
            && !all.is_empty()
        {
            listed.push(if all.iter().all(|known| known.own.muted) {
                MenuChoice::UnmuteFolder
            } else {
                MenuChoice::MuteFolder
            });
            listed.push(MenuChoice::FolderNotifications);
        }
        listed
    }

    fn may_leave(&self, id: &str) -> bool {
        #[cfg(feature = "discord")]
        if let Some((server, None, me)) = self.discord_place(id) {
            return server.owner_id.as_deref() != Some(me);
        }
        let _ = id;
        false
    }

    fn manages(&self, place: &str) -> bool {
        self.state.discord_online && self.may(place, Permission::ManageChannels)
    }

    fn edits(&self, place: &str) -> bool {
        !self.channel_sections(place).is_empty()
    }

    fn discord_channel_choices(&self, id: &str, listed: &[MenuChoice]) -> Vec<MenuChoice> {
        let mut choices = listed.to_vec();
        if let Some((joined, archived)) = self.thread_state(id) {
            if !choices.contains(&MenuChoice::CopyLink) {
                choices = vec![MenuChoice::CopyLink, MenuChoice::CopyId];
            }
            let at = choices
                .iter()
                .position(|choice| *choice == MenuChoice::CopyLink)
                .unwrap_or(choices.len());
            choices.splice(at..at, self.thread_edit_choices(id));
            if self.state.discord_online && joined {
                choices.splice(
                    at..at,
                    [MenuChoice::ChannelMute, MenuChoice::ChannelNotifications],
                );
            }
            if self.state.discord_online && !archived {
                let at = usize::from(choices.first() == Some(&MenuChoice::MarkRead));
                choices.insert(
                    at,
                    if joined {
                        MenuChoice::LeaveThread
                    } else {
                        MenuChoice::JoinThread
                    },
                );
            }
            return choices;
        }
        if self.state.discord_online
            && self.invite_channel(id).is_some()
            && let Some(at) = choices
                .iter()
                .position(|choice| *choice == MenuChoice::CopyLink)
        {
            choices.insert(at, MenuChoice::Invite);
        }
        // Pinning it goes between inviting to it and its link, as in
        // Discord's menu; Discord takes it only while connected.
        if self.state.discord_online
            && let Some(at) = choices
                .iter()
                .position(|choice| *choice == MenuChoice::CopyLink)
        {
            choices.insert(
                at,
                if self.channel_pinned(id) {
                    MenuChoice::UnpinChannel
                } else {
                    MenuChoice::PinChannel
                },
            );
        }
        // Then adding it to the channel list or taking it off, while the
        // list shows only the channels followed.
        if let Some(choice) = self.list_choice(id)
            && let Some(at) = choices
                .iter()
                .position(|choice| *choice == MenuChoice::CopyLink)
        {
            choices.insert(at, choice);
        }
        let notifying: Vec<MenuChoice> = choices
            .extract_if(.., |choice| {
                matches!(
                    choice,
                    MenuChoice::ChannelMute | MenuChoice::ChannelNotifications
                )
            })
            .collect();
        let at = choices
            .iter()
            .position(|choice| *choice == MenuChoice::CopyLink)
            .map_or(choices.len(), |at| at + 1);
        choices.splice(at..at, notifying);
        // Managing it goes after its notifications, before its id.
        let mut managing = vec![];
        if self.edits(id) {
            managing.push(MenuChoice::EditChannel);
        }
        if self.manages(id) {
            managing.push(MenuChoice::DuplicateChannel);
        }
        let around = self
            .category_of(id)
            .or_else(|| discord::parse_room(id).map(|(guild, _)| discord::server_id(guild)));
        if around.is_some_and(|place| self.manages(&place)) {
            managing.push(MenuChoice::CreateChannel);
        }
        if self.manages(id) {
            managing.push(MenuChoice::DeleteChannel);
        }
        // Taking it off Favorites goes after managing it, before its id, as
        // in Discord's channel menus.
        managing.extend(choices.extract_if(.., |choice| *choice == MenuChoice::RemoveFavorite));
        let at = choices
            .iter()
            .position(|choice| *choice == MenuChoice::CopyId)
            .unwrap_or(choices.len());
        choices.splice(at..at, managing);
        choices
    }

    fn thread_edit_choices(&self, room: &str) -> Vec<MenuChoice> {
        #[cfg(feature = "discord")]
        if self.state.discord_online
            && let Some((server, Some(id), me)) = self.discord_place(room)
            && let Some(channel) = server.server.channel(id)
            && let Some(thread) = channel.thread.as_ref()
        {
            use icebreak_discord_proto::ready::permission::{
                MANAGE_THREADS, SEND_MESSAGES, SEND_MESSAGES_IN_THREADS,
            };
            let held = server.channel_permissions(channel, me, &server.marks.roles);
            let manages = held & MANAGE_THREADS != 0;
            let owns = thread.owner.as_deref() == Some(me);
            let mut choices = vec![];
            if !thread.archived && (manages || owns && !thread.locked) {
                choices.push(MenuChoice::EditThread);
                if channel
                    .parent
                    .as_deref()
                    .and_then(|parent| server.server.channel(parent))
                    .and_then(|parent| parent.forum.as_deref())
                    .is_some_and(|forum| forum.tags.iter().any(|tag| manages || !tag.moderated))
                {
                    choices.push(MenuChoice::EditThreadTags);
                }
                choices.push(MenuChoice::CloseThread);
            }
            // Discord checks both send permissions for an unlocked thread,
            // even for someone who hasn't joined it.
            let send = SEND_MESSAGES | SEND_MESSAGES_IN_THREADS;
            let reopens = if thread.locked {
                manages
            } else {
                held & send == send
            };
            if thread.archived && reopens {
                choices.push(MenuChoice::ReopenThread);
            }
            if manages {
                choices.push(MenuChoice::DeleteChannel);
            }
            return choices;
        }
        let _ = room;
        vec![]
    }

    fn list_choice(&self, id: &str) -> Option<MenuChoice> {
        #[cfg(feature = "discord")]
        if self.state.discord_online
            && let Some((server, Some(channel), _)) = self.discord_place(id)
            && server.follows_only()
        {
            let known = server.server.channel(channel);
            if known.is_some_and(|known| known.thread.is_some()) {
                return None;
            }
            let settings = &server.marks.notifications;
            let category = known.and_then(|known| known.parent.as_deref());
            return Some(
                if category.is_some_and(|category| settings.of(category).followed()) {
                    MenuChoice::UnfollowCategory
                } else if settings.of(channel).followed() {
                    MenuChoice::RemoveFromChannelList
                } else {
                    MenuChoice::AddToChannelList
                },
            );
        }
        let _ = id;
        None
    }

    #[cfg(feature = "discord")]
    fn person_invite_channel<'a>(
        &'a self,
        server: &'a str,
    ) -> Option<&'a icebreak_discord_proto::ready::Channel> {
        use icebreak_discord_proto::ready::permission::{CREATE_INSTANT_INVITE, VIEW_CHANNEL};
        let (server, None, me) = self.discord_place(server)? else {
            return None;
        };
        let wanted = VIEW_CHANNEL | CREATE_INSTANT_INVITE;
        let first = |channels: &'a [icebreak_discord_proto::ready::Channel]| {
            channels
                .iter()
                .filter(|channel| {
                    server.channel_permissions(channel, me, &server.marks.roles) & wanted == wanted
                })
                .min_by_key(|channel| (channel.position, &channel.id))
        };
        first(&server.text_channels).or_else(|| first(&server.voice_channels))
    }

    fn category_choices(&self, id: &str, listed: &[MenuChoice]) -> Vec<MenuChoice> {
        let mut choices = vec![];
        if !self.unread_in_category(id).is_empty() {
            choices.push(MenuChoice::MarkRead);
        }
        // Following it comes before its notifications, as in Discord's menu.
        choices.extend(self.list_choice(id));
        choices.extend_from_slice(listed);
        if self.edits(id) {
            choices.push(MenuChoice::EditChannel);
        }
        if self.manages(id) {
            choices.push(MenuChoice::DeleteChannel);
        }
        choices.push(MenuChoice::CopyId);
        choices
    }

    fn server_of(&self, room: &str) -> Option<String> {
        discord::parse_room(room).map(|(guild, _)| discord::server_id(guild))
    }

    fn open_channel_dialog(
        &mut self,
        place: &str,
        ask: ChannelAsk,
        name: String,
        kind: ChannelKind,
        settings: Option<ChannelSettings>,
    ) {
        let server = self.server_of(place).unwrap_or_else(|| place.to_owned());
        let server_name = self
            .state
            .servers
            .iter()
            .find(|known| known.id == server)
            .map(|known| known.name.clone())
            .unwrap_or_default();
        self.state.channel_dialog = Some(ChannelDialog {
            ask,
            server,
            server_name,
            name,
            kind,
            settings,
            saving: false,
            error: None,
        });
    }

    fn thread_edit_error(&mut self, error: &str) -> Vec<Effect> {
        if let Some(dialog) = self.state.channel_dialog.as_mut() {
            dialog.error = Some(error.to_owned());
        }
        vec![]
    }
}
