//! What a member's menu asks of the account's permissions and the server.

use super::*;
pub(super) trait MembersHelpers {
    /// Whether someone's menu in `place` is a Discord server member's.
    #[cfg(feature = "discord")]
    fn is_member_place(&self, place: &str, user: &str) -> bool;
    /// A server member's menu, in the order of Discord's: who they are and
    /// how to reach them, in a voice channel they're in its mute, their
    /// nickname and how this account stands with them, their roles and
    /// where to move them, moderation in red, then copying their ID. This
    /// account's own leaves out what it can't do to itself.
    #[cfg(feature = "discord")]
    fn member_choices(&self, place: &str, user: &str) -> Vec<MenuChoice>;
    #[cfg(feature = "discord")]
    fn voice_mutes(&self, place: &str, me: bool, choices: &mut Vec<MenuChoice>);
    #[cfg(feature = "discord")]
    fn voice_moderation(&self, place: &str, user: &str, me: bool, choices: &mut Vec<MenuChoice>);
    /// Whether a member's call can start from their menu: their DM's, or a
    /// new DM's. Discord's menu doesn't offer an app a call.
    #[cfg(feature = "discord")]
    fn can_call(&self, user: &str) -> bool;
    /// Whether a call with someone can start a DM first: Discord's member
    /// menu offers Call for anyone but oneself, an app or someone blocked,
    /// not only friends.
    fn may_start_dm_call(&self, user: &str) -> bool;
    /// Whether a member of the Discord server a place names is timed out
    /// now, as far as Icebreak knows.
    #[cfg(feature = "discord")]
    fn timed_out(&self, place: &str, user: &str) -> bool;
    /// Whether a member is an administrator, or the owner, whom Discord
    /// doesn't let anyone time out.
    #[cfg(feature = "discord")]
    fn is_admin(&self, place: &str, user: &str) -> bool;
    /// Whether this account may act on another member as `permission`
    /// allows: it holds it and outranks them, which leaves out itself and
    /// the owner.
    #[cfg(feature = "discord")]
    fn may_moderate(&self, place: &str, user: &str, permission: Permission) -> bool;
    /// Whether this account may change a member's nickname: its own with
    /// Change Nickname, another's with Manage Nicknames over them.
    #[cfg(feature = "discord")]
    fn may_rename(&self, place: &str, user: &str) -> bool;
}

impl MembersHelpers for Application {
    #[cfg(feature = "discord")]
    fn is_member_place(&self, place: &str, user: &str) -> bool {
        let state = &self.state;
        !state.preview
            && state.discord().user.is_some()
            && !user.starts_with('@')
            && self.discord_place(place).is_some()
    }

    #[cfg(feature = "discord")]
    fn member_choices(&self, place: &str, user: &str) -> Vec<MenuChoice> {
        let state = &self.state;
        let me = state.relation(user) == Relation::Me;
        let mut choices = vec![MenuChoice::Profile];
        if !me {
            // Not from a server's settings, which cover the channel.
            if state.server_settings.is_none()
                && state
                    .selected_room()
                    .is_some_and(|room| state.writable(room))
            {
                choices.push(MenuChoice::Mention);
            }
            choices.push(MenuChoice::Message);
            if self.can_call(user) {
                choices.push(MenuChoice::Call);
            }
            choices.push(MenuChoice::AddNote);
            match state
                .discord()
                .friends
                .iter()
                .find(|friend| friend.id == user)
            {
                Some(friend) if friend.nickname.is_some() => choices.push(MenuChoice::EditNickname),
                Some(_) => choices.push(MenuChoice::AddNickname),
                None => {}
            }
        }
        // In a voice channel they're in: muting them or their soundboard
        // for this account, or its own mute and deafen in the call it's in
        // there.
        let in_voice = self.voice_person(place, user).is_some();
        if in_voice {
            self.voice_mutes(place, me, &mut choices);
        }
        // One's own, as Discord's menu has it, opens the per-server profile
        // editor, of which the nickname is a part.
        if me {
            if state.discord().online {
                choices.push(MenuChoice::EditServerProfile);
            }
        } else if self.may_rename(place, user) {
            choices.push(MenuChoice::ServerNickname);
        }
        if !me {
            choices.extend(state.relationship_choices(user));
        }
        if self.may_in_server(place, Permission::ManageRoles)
            && !self.server_roles(place).is_empty()
        {
            choices.push(MenuChoice::Roles);
        }
        if in_voice {
            self.voice_moderation(place, user, me, &mut choices);
        }
        if self.may_moderate(place, user, Permission::Moderate) && !self.is_admin(place, user) {
            choices.push(if self.timed_out(place, user) {
                MenuChoice::RemoveTimeout
            } else {
                MenuChoice::Timeout
            });
        }
        if self.may_moderate(place, user, Permission::Kick) {
            choices.push(MenuChoice::Kick);
        }
        if self.may_moderate(place, user, Permission::Ban) {
            choices.push(MenuChoice::Ban);
        }
        // Only from Members in the server's settings, as in Discord's.
        if self.tap_may_transfer_to(place, user) {
            choices.push(MenuChoice::TransferOwnership);
        }
        choices.push(MenuChoice::CopyId);
        choices
    }

    #[cfg(feature = "discord")]
    fn voice_mutes(&self, place: &str, me: bool, choices: &mut Vec<MenuChoice>) {
        let voice = &self.state.voice;
        if !me {
            choices.extend([
                MenuChoice::LocalMute,
                MenuChoice::SoundboardMute,
                MenuChoice::DisableVideo,
            ]);
        } else if voice.active() && voice.room.as_deref() == Some(place) {
            choices.extend([MenuChoice::SelfMute, MenuChoice::SelfDeafen]);
        }
    }

    #[cfg(feature = "discord")]
    fn voice_moderation(&self, place: &str, user: &str, me: bool, choices: &mut Vec<MenuChoice>) {
        if !self.move_targets(place, user).is_empty() {
            choices.push(MenuChoice::MoveTo);
        }
        if self.may(place, Permission::MuteMembers) {
            choices.push(MenuChoice::ServerMute);
        }
        if self.may(place, Permission::DeafenMembers) {
            choices.push(MenuChoice::ServerDeafen);
        }
        if !me && self.may(place, Permission::MoveMembers) {
            choices.push(MenuChoice::Disconnect);
        }
    }

    #[cfg(feature = "discord")]
    fn can_call(&self, user: &str) -> bool {
        let state = &self.state;
        if state.relation(user) == Relation::Bot {
            return false;
        }
        match state.dm_with(user) {
            Some(dm) => {
                state.can_join_voice(&dm.id)
                    && !(state.voice.active() && state.voice.room.as_ref() == Some(&dm.id))
            }
            None => self.may_start_dm_call(user),
        }
    }

    fn may_start_dm_call(&self, user: &str) -> bool {
        let state = &self.state;
        !user.starts_with('@')
            && !matches!(state.relation(user), Relation::Me | Relation::Bot)
            && !state.is_blocked(user)
            && state.discord().online
            && !state.busy
    }

    #[cfg(feature = "discord")]
    fn timed_out(&self, place: &str, user: &str) -> bool {
        if self.discord_place(place).is_none() {
            return false;
        }
        let until = self
            .state
            .directory(Network::Discord)
            .timed_out_until(place, user)
            .or_else(|| {
                self.state
                    .person(user)
                    .and_then(|person| person.timed_out_until)
            })
            .or_else(|| {
                self.listed_member(place, user)
                    .map(|member| member.timed_out_until)
            });
        until.is_some_and(|until| until > icebreak_text::clock::now_ms())
    }

    #[cfg(feature = "discord")]
    fn is_admin(&self, place: &str, user: &str) -> bool {
        use icebreak_discord_proto::ready::permission::ADMINISTRATOR;
        let roles = self.member_roles(place, user);
        self.discord_place(place).is_some_and(|(server, _, _)| {
            server.server_permissions(user, &roles) & ADMINISTRATOR != 0
        })
    }

    #[cfg(feature = "discord")]
    fn may_moderate(&self, place: &str, user: &str, permission: Permission) -> bool {
        self.may(place, permission) && self.outranks(place, user, &self.member_roles(place, user))
    }

    #[cfg(feature = "discord")]
    fn may_rename(&self, place: &str, user: &str) -> bool {
        if self.state.relation(user) == Relation::Me {
            self.may(place, Permission::ChangeNickname)
                || self.may(place, Permission::ManageNicknames)
        } else {
            self.may_moderate(place, user, Permission::ManageNicknames)
        }
    }
}
