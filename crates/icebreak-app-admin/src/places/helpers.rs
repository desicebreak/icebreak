//! What the menus and dialogs ask of the account's servers and channels.

use super::*;
use icebreak_model::chat::ListFollow;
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
    /// A category's menu: marking its channels read, then its notification
    /// choices, then copying its id, as Discord's has them.
    fn category_choices(&self, id: &str, listed: &[MenuChoice]) -> Vec<MenuChoice>;
    /// Whether a channel or category keeps @everyone from `access`.
    fn keeps_out(&self, place: &str, access: u64) -> bool;
    /// What a new channel or category lets whom do: what its category does,
    /// and made private or not where that differs, as Private Channel does.
    fn new_overwrites(
        &self,
        parent: Option<&str>,
        server: &str,
        kind: ChannelKind,
        private: bool,
    ) -> Vec<ChannelOverwrite>;
    /// The server id of the server a room id names.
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
        ids::split_room(id).is_some_and(|(guild, _)| guild != ids::DM)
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
        if self.state.discord().online && self.invite_channel(id).is_some() {
            choices.push(MenuChoice::Invite);
        }
        // Discord takes changes only while it's connected.
        if self.state.discord().online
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
        if self.state.discord().online && !self.settings_sections(id).is_empty() {
            choices.push(MenuChoice::ServerSettings);
        }
        // One's own profile there, which anyone may change something of.
        if self.state.discord().online && self.state.discord().user.is_some() {
            choices.push(MenuChoice::EditServerProfile);
        }
        if self.manages(id) {
            choices.extend([MenuChoice::CreateChannel, MenuChoice::CreateCategory]);
        }
        if self.state.discord().online && self.may_leave(id) {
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
        if let (true, Some(all)) = (self.state.discord().online, notifications)
            && !all.is_empty()
        {
            listed.push(if all.iter().all(|known| known.own.muted) {
                MenuChoice::UnmuteFolder
            } else {
                MenuChoice::MuteFolder
            });
            listed.push(MenuChoice::FolderNotifications);
        }
        if self.state.discord().online && ids::split_folder(id).is_some() {
            listed.push(MenuChoice::FolderSettings);
        }
        listed
    }

    fn may_leave(&self, id: &str) -> bool {
        let directory = self.state.directory_of(id);
        ids::split_server(id).is_some()
            && directory.own_id().is_some()
            && directory
                .server_info(id)
                .is_some_and(|info| info.owner.as_deref() != directory.own_id())
    }

    fn manages(&self, place: &str) -> bool {
        self.state.discord().online && self.may(place, Permission::ManageChannels)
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
            if self.state.discord().online && joined {
                choices.splice(
                    at..at,
                    [MenuChoice::ChannelMute, MenuChoice::ChannelNotifications],
                );
            }
            if self.state.discord().online && !archived {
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
        if self.state.discord().online
            && self.invite_channel(id).is_some()
            && let Some(at) = choices
                .iter()
                .position(|choice| *choice == MenuChoice::CopyLink)
        {
            choices.insert(at, MenuChoice::Invite);
        }
        // Pinning it goes between inviting to it and its link, as in
        // Discord's menu; Discord takes it only while connected.
        if self.state.discord().online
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
            .or_else(|| ids::server_of(id).map(str::to_owned));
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
        if !self.state.discord().online {
            return vec![];
        }
        let Some(rights) = self.state.directory_of(room).thread_rights(room) else {
            return vec![];
        };
        [
            (rights.edit, MenuChoice::EditThread),
            (rights.tags, MenuChoice::EditThreadTags),
            (rights.close, MenuChoice::CloseThread),
            (rights.reopen, MenuChoice::ReopenThread),
            (rights.delete, MenuChoice::DeleteChannel),
        ]
        .into_iter()
        .filter_map(|(may, choice)| may.then_some(choice))
        .collect()
    }

    fn list_choice(&self, id: &str) -> Option<MenuChoice> {
        if !self.state.discord().online {
            return None;
        }
        Some(match self.state.directory_of(id).list_follow(id)? {
            ListFollow::ByCategory => MenuChoice::UnfollowCategory,
            ListFollow::Followed => MenuChoice::RemoveFromChannelList,
            ListFollow::NotFollowed => MenuChoice::AddToChannelList,
        })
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

    fn keeps_out(&self, place: &str, access: u64) -> bool {
        let everyone = ids::split_room(place).map_or("", |(guild, _)| guild);
        self.snapshot_overwrites(place)
            .unwrap_or_default()
            .iter()
            .any(|known| !known.member && known.id == everyone && known.deny & access == access)
    }

    fn new_overwrites(
        &self,
        parent: Option<&str>,
        server: &str,
        kind: ChannelKind,
        private: bool,
    ) -> Vec<ChannelOverwrite> {
        let own = parent
            .and_then(|parent| self.snapshot_overwrites(parent))
            .unwrap_or_default();
        if parent.is_some_and(|parent| self.keeps_out(parent, VIEW_CHANNEL)) == private {
            return own;
        }
        let everyone = ids::split_server(server).unwrap_or_default().to_owned();
        let access = if kind.is_voice() {
            VIEW_CHANNEL | CONNECT
        } else {
            VIEW_CHANNEL
        };
        let mut page = Overwrites::new(own, everyone);
        page.make_private(
            private,
            access,
            &self.overwrite_rules(parent.unwrap_or(server)),
        );
        page.draft()
    }

    fn server_of(&self, room: &str) -> Option<String> {
        ids::server_of(room).map(str::to_owned)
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
        let known = self.state.servers.iter().find(|known| known.id == server);
        let community = known.is_some_and(|known| known.community);
        let server_name = known.map(|known| known.name.clone()).unwrap_or_default();
        self.state.channel_dialog = Some(ChannelDialog {
            ask,
            server,
            server_name,
            name,
            kind,
            community,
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
