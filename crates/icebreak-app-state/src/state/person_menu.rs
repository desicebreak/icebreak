//! What a person's own menu offers, away from a conversation's.

use icebreak_model::capability::AccountCapability;

use super::*;

impl AppState {
    /// What someone's menu offers, by Discord user id or Matrix ID: their
    /// profile when Icebreak knows them, a DM, Discord friendship and
    /// blocking, never for this account; in their DM, what the DM's menu
    /// offers.
    pub fn person_choices(&self, user: &str) -> Vec<MenuChoice> {
        // In their own DM, someone's menu is the DM's, less what's about it
        // as a conversation in the list; its ID is theirs.
        if let Some(dm) = self
            .selected_room()
            .filter(|room| room.direct && room.person.as_deref() == Some(user))
        {
            let mut choices = self.room_choices(&dm.id);
            choices.retain(|choice| !matches!(choice, MenuChoice::MarkRead | MenuChoice::CopyLink));
            return choices;
        }
        let me = self.discord().user.as_deref() == Some(user)
            || self.primary().signed_in.as_deref() == Some(user);
        let friend = self
            .discord()
            .friends
            .iter()
            .find(|friend| friend.id == user);
        let mut choices = vec![];
        // A profile comes from a conversation: the open one, or for a friend,
        // any that Discord's are asked for through.
        let listed = self.selected_room().is_some() && self.person(user).is_some();
        if listed || friend.is_some() && self.profile_room(user).is_some() {
            choices.push(MenuChoice::Profile);
        }
        let messages = !me && self.can_message(user);
        if messages {
            choices.push(MenuChoice::Message);
        }
        // Matrix IDs start with `@`; Discord user ids are numbers.
        if !me && !self.preview && !user.starts_with('@') && self.discord().user.is_some() {
            if messages && self.can_call(user) {
                choices.push(MenuChoice::Call);
            }
            if listed || friend.is_some() {
                choices.push(MenuChoice::AddNote);
            }
            choices.extend(friend.map(|friend| match friend.nickname {
                Some(_) => MenuChoice::EditNickname,
                None => MenuChoice::AddNickname,
            }));
            choices.extend(self.relationship_choices(user));
        }
        if !self.preview {
            choices.push(MenuChoice::CopyId);
        }
        choices
    }

    /// The conversation a friend's profile is asked for through: their DM,
    /// the open one, or any on a network with profiles, so a friend without
    /// a DM has theirs too.
    pub fn profile_room(&self, user: &str) -> Option<&str> {
        self.dm_with(user)
            .map(|room| room.id.as_str())
            .or(self.selected.as_deref())
            .or_else(|| {
                self.rooms
                    .iter()
                    .find(|room| {
                        room.network
                            .info()
                            .accounts
                            .contains(AccountCapability::Profiles)
                    })
                    .map(|room| room.id.as_str())
            })
    }

    /// Whether a call with someone can start from their menu: their DM's,
    /// or a new DM's. Discord's menu doesn't offer an app a call.
    pub fn can_call(&self, user: &str) -> bool {
        if self.relation(user) == Relation::Bot {
            return false;
        }
        match self.dm_with(user) {
            Some(dm) => {
                self.can_join_voice(&dm.id)
                    && !(self.voice.active() && self.voice.room.as_ref() == Some(&dm.id))
            }
            None => self.may_start_dm_call(user),
        }
    }

    /// Whether a call with someone can start a DM first: Discord's member
    /// menu offers Call for anyone but oneself, an app or someone blocked,
    /// not only friends.
    pub fn may_start_dm_call(&self, user: &str) -> bool {
        !user.starts_with('@')
            && !matches!(self.relation(user), Relation::Me | Relation::Bot)
            && !self.is_blocked(user)
            && self.discord().online
            && !self.busy
    }
}
